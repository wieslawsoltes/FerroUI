//! The delegate of a window scene: it creates the window of the scene
//! with the view of the application in it.
//!
//! Stage 2 of `docs/porting/ios-platform.md` adds the activations of the
//! reference's delegate: the user activities and the URLs a scene is
//! connected with or receives later, which become file and protocol
//! activations of the activatable lifetime.

use crate::ferro_app_delegate::{FerroAppDelegate, IFerroAppInternalDelegate};
use crate::ferro_view::FerroView;
use crate::view_controller::DefaultFerroViewController;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_foundation::{NSObjectProtocol, NSSet, NSUserActivity};
use objc2_ui_kit::{
    UIApplication, UIOpenURLContext, UIResponder, UIScene, UISceneConnectionOptions, UISceneDelegate, UISceneSession,
    UIWindow, UIWindowScene, UIWindowSceneDelegate, UIWindowSceneSessionRoleApplication,
};
use std::cell::RefCell;
use std::rc::Rc;

/// Callback invoked by [`FerroSceneDelegate`] when a new application [`UIWindowScene`]
/// connects, allowing the UI layer (`ferroui-platform-integration`) or a standalone host
/// to attach its [`FerroView`] and root view controller.
pub type SceneWindowInitHook = Rc<dyn Fn(&UIWindow, MainThreadMarker)>;

ferroui_platform_core::ferro_thread_local! {
    static SCENE_WINDOW_INIT_HOOK: RefCell<Option<SceneWindowInitHook>> = const { RefCell::new(None) };
}

/// Registers a hook that populates a newly connected scene's [`UIWindow`].
///
/// When no hook is registered, [`FerroSceneDelegate`] creates a standalone [`FerroView`]
/// inside a [`DefaultFerroViewController`].
pub fn register_scene_window_init_hook(hook: Option<SceneWindowInitHook>) {
    SCENE_WINDOW_INIT_HOOK.with(|slot| *slot.borrow_mut() = hook);
}

/// The instance variables of the delegate.
#[derive(Default)]
pub struct FerroSceneDelegateIvars {
    window: RefCell<Option<Retained<UIWindow>>>,
}

define_class!(
    // SAFETY: `UIResponder` has no requirements on a subclass that only
    // adds methods of the scene delegate protocols, and the class does not
    // implement `Drop`.
    #[unsafe(super(UIResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "FerroSceneDelegate"]
    #[ivars = FerroSceneDelegateIvars]
    pub struct FerroSceneDelegate;

    impl FerroSceneDelegate {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(FerroSceneDelegateIvars::default());
            // SAFETY: `init` of the superclass, on the object that was just
            // allocated and whose instance variables are set.
            unsafe { msg_send![super(this), init] }
        }

        #[unsafe(method_id(window))]
        fn window(&self) -> Option<Retained<UIWindow>> {
            self.ivars().window.borrow().clone()
        }

        #[unsafe(method(setWindow:))]
        fn set_window(&self, window: Option<&UIWindow>) {
            *self.ivars().window.borrow_mut() = window.map(|window| window.retain());
        }
    }

    unsafe impl NSObjectProtocol for FerroSceneDelegate {}

    unsafe impl UISceneDelegate for FerroSceneDelegate {
        #[unsafe(method(scene:willConnectToSession:options:))]
        fn will_connect(
            &self,
            scene: &UIScene,
            session: &UISceneSession,
            connection_options: &UISceneConnectionOptions,
        ) {
            let mtm = MainThreadMarker::from(self);

            // Protect against non-application scenes, which can be created
            // by the system for external displays, CarPlay, etc.
            // SAFETY: the role is a constant of UIKit.
            let application_role = unsafe { UIWindowSceneSessionRoleApplication };
            if !session.role().isEqualToString(application_role) || session.configuration().name().is_some() {
                return;
            }
            let Some(window_scene) = scene.downcast_ref::<UIWindowScene>() else {
                return;
            };

            let window = UIWindow::initWithWindowScene(mtm.alloc(), window_scene);
            let hook = SCENE_WINDOW_INIT_HOOK.with(|slot| slot.borrow().clone());
            if let Some(hook) = hook {
                hook(&window, mtm);
            } else {
                init_standalone_window(&window, mtm);
            }
            *self.ivars().window.borrow_mut() = Some(window.clone());

            window.makeKeyAndVisible();

            dispatch_connection_options(connection_options, mtm);
        }

        #[unsafe(method(scene:continueUserActivity:))]
        fn continue_user_activity(&self, _scene: &UIScene, user_activity: &NSUserActivity) {
            with_app_delegate(self.mtm(), |app_delegate| {
                app_delegate.continue_user_activity(user_activity);
            });
        }

        #[unsafe(method(scene:openURLContexts:))]
        fn open_url_contexts(&self, _scene: &UIScene, url_contexts: &NSSet<UIOpenURLContext>) {
            with_app_delegate(self.mtm(), |app_delegate| {
                for ctx in url_contexts.iter() {
                    app_delegate.open_url(&ctx.URL());
                }
            });
        }
    }

    unsafe impl UIWindowSceneDelegate for FerroSceneDelegate {}
);

/// Calls `action` with the delegate of the application when it is the
/// delegate of the platform.
fn with_app_delegate(mtm: MainThreadMarker, action: impl FnOnce(&FerroAppDelegate)) {
    // SAFETY: the delegate of the shared application, read on the main
    // thread.
    let delegate = unsafe { UIApplication::sharedApplication(mtm).delegate() };
    let delegate: Option<&AnyObject> = delegate.as_deref().map(|delegate| delegate.as_ref());
    if let Some(app_delegate) = delegate.and_then(|delegate| delegate.downcast_ref::<FerroAppDelegate>()) {
        action(app_delegate);
    }
}

/// What reads the options a scene is connected with for a service the
/// application registered: the shortcut item of the jump list (#1276),
/// set by the service when it is registered, so that an application
/// without it reads nothing more.
pub(crate) static CONNECTION_OPTIONS_OBSERVER: std::sync::OnceLock<fn(&UISceneConnectionOptions)> =
    std::sync::OnceLock::new();

/// The activations a scene is connected with: its user activities and
/// the URLs it is to open.
fn dispatch_connection_options(connection_options: &UISceneConnectionOptions, mtm: MainThreadMarker) {
    if let Some(observer) = CONNECTION_OPTIONS_OBSERVER.get() {
        observer(connection_options);
    }
    with_app_delegate(mtm, |app_delegate| {
        // SAFETY: the two properties of the connection options, each a
        // set of the type of its elements or null.
        let (activities, url_contexts): (Option<Retained<NSSet<NSUserActivity>>>, Option<Retained<NSSet<UIOpenURLContext>>>) =
            unsafe { (msg_send![connection_options, userActivities], msg_send![connection_options, URLContexts]) };

        if let Some(activities) = activities {
            for activity in activities.iter() {
                app_delegate.continue_user_activity(&activity);
            }
        }

        if let Some(url_contexts) = url_contexts {
            for ctx in url_contexts.iter() {
                app_delegate.open_url(&ctx.URL());
            }
        }
    });
}

/// Gives `window` a standalone [`FerroView`] under a [`DefaultFerroViewController`].
pub fn init_standalone_window(window: &UIWindow, mtm: MainThreadMarker) -> Retained<FerroView> {
    let view = FerroView::new(mtm);
    let controller = DefaultFerroViewController::new(mtm);
    controller.setView(Some(&view));
    window.setRootViewController(Some(&controller));
    view.init_with_controller(controller.controller());
    view
}
