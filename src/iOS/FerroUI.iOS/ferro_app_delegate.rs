//! The application delegate: it builds the application when UIKit has
//! launched, gives each scene its delegate, and reports the activations of
//! the application.

use ferroui_platform_core::utilities::HandlerList;
use ferroui_platform_core::{Disposable, IDisposable};
use ferroui_windowing_contracts::platform::{
    ActivatedEventArgs, FileActivatedEventArgs, ProtocolActivatedEventArgs,
};
use ferroui_windowing_contracts::storage::IStorageItem;
use std::rc::{Rc, Weak};
use url::Url;

/// The events of an application delegate.
pub trait IFerroAppDelegate {
    /// The application was activated.
    fn activated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable>;

    /// The application was deactivated.
    fn deactivated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable>;
}

/// The two events of the application delegate, raised by the delegate class.
pub struct AppDelegateEvents {
    this: Weak<AppDelegateEvents>,
    on_activated: HandlerList<dyn Fn(&ActivatedEventArgs)>,
    on_deactivated: HandlerList<dyn Fn(&ActivatedEventArgs)>,
}

impl AppDelegateEvents {
    /// Creates the events without handlers.
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            on_activated: HandlerList::new(),
            on_deactivated: HandlerList::new(),
        })
    }

    /// Raises the activated event.
    pub fn on_activated(&self, args: ActivatedEventArgs) {
        for (_, handler) in self.on_activated.snapshot().iter() {
            handler(&args);
        }
    }

    /// Raises the deactivated event.
    pub fn on_deactivated(&self, args: ActivatedEventArgs) {
        for (_, handler) in self.on_deactivated.snapshot().iter() {
            handler(&args);
        }
    }

    /// The application was asked to open a URL: a file activation with
    /// the storage item `create_item` makes for a file URL, a protocol
    /// activation for any other. False for what is not a URL (a relative
    /// reference among them).
    pub fn open_url(&self, url: &str, create_item: impl FnOnce() -> Rc<dyn IStorageItem>) -> bool {
        if let Ok(uri) = Url::parse(url) {
            if uri.scheme() == "file" {
                self.on_activated(FileActivatedEventArgs::new(vec![create_item()]).into());
            } else {
                self.on_activated(ProtocolActivatedEventArgs::new(uri).into());
            }

            return true;
        }

        false
    }

    /// The application was asked to continue a user activity: a protocol
    /// activation with the URL of the web page of an activity of browsing
    /// the web. False for any other activity, and for a web page whose
    /// text is not a URL.
    pub fn continue_user_activity(&self, activity_type: &str, web_page_url: Option<&str>) -> bool {
        if activity_type == USER_ACTIVITY_TYPE_BROWSING_WEB {
            if let Some(uri) = web_page_url.and_then(|url| Url::parse(url).ok()) {
                self.on_activated(ProtocolActivatedEventArgs::new(uri).into());
                return true;
            }
        }

        false
    }

    fn subscribe(
        &self,
        select: fn(&AppDelegateEvents) -> &HandlerList<dyn Fn(&ActivatedEventArgs)>,
        handler: Rc<dyn Fn(&ActivatedEventArgs)>,
    ) -> Rc<dyn IDisposable> {
        let token = select(self).add(handler);
        let weak = self.this.clone();
        Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                select(&this).remove(token);
            }
        })
    }
}

impl IFerroAppDelegate for AppDelegateEvents {
    fn activated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable> {
        self.subscribe(|this| &this.on_activated, handler)
    }

    fn deactivated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable> {
        self.subscribe(|this| &this.on_deactivated, handler)
    }
}

/// The type of the user activity of browsing the web
/// (`NSUserActivityTypeBrowsingWeb`).
pub const USER_ACTIVITY_TYPE_BROWSING_WEB: &str = "NSUserActivityTypeBrowsingWeb";

#[cfg(target_os = "ios")]
pub(crate) use uikit::IFerroAppInternalDelegate;
#[cfg(target_os = "ios")]
pub use uikit::{run_application_standalone, FerroAppDelegate};

#[cfg(target_os = "ios")]
mod uikit {
    use super::{AppDelegateEvents, IFerroAppDelegate};
    use crate::ferro_scene_delegate::FerroSceneDelegate;
    use crate::platform::Platform;
    use block2::RcBlock;
    use ferroui_platform_core::IDisposable;
    use ferroui_rendering_contracts::platform::MemoryTrimLevel;
    use ferroui_windowing_contracts::platform::{ActivatedEventArgs, ActivationKind};
    use objc2::rc::{Allocated, Retained};
    use objc2::runtime::{AnyObject, ProtocolObject};
    use objc2::{define_class, msg_send, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message};
    use objc2_foundation::{
        NSArray, NSDictionary, NSNotification, NSNotificationCenter, NSNotificationName, NSObjectProtocol, NSString,
        NSURL, NSUserActivity,
    };
    use objc2_ui_kit::{
        UIApplication, UIApplicationDelegate, UIApplicationDidEnterBackgroundNotification,
        UIApplicationDidReceiveMemoryWarningNotification, UIApplicationLaunchOptionsKey,
        UIApplicationWillEnterForegroundNotification, UIMenuBuilder, UIResponder, UISceneConfiguration,
        UISceneConnectionOptions, UISceneSession, UIUserActivityRestoring, UIWindow,
    };
    use std::cell::RefCell;
    use std::ptr::NonNull;
    use std::rc::Rc;

    ferroui_platform_core::ferro_thread_local! {
        /// Launch callback provided to `run_application_standalone`: UIKit creates the
        /// delegate object itself, from the name of its class, so the delegate invokes
        /// this callback when `application:didFinishLaunchingWithOptions:` runs.
        static ON_LAUNCH: RefCell<Option<Rc<dyn Fn(Rc<dyn IFerroAppDelegate>)>>> = const { RefCell::new(None) };
    }

    /// The instance variables of the delegate.
    pub struct FerroAppDelegateIvars {
        events: Rc<AppDelegateEvents>,
        window: RefCell<Option<Retained<UIWindow>>>,
    }

    define_class!(
        // SAFETY: `UIResponder` has no requirements on a subclass that only
        // adds methods of the application delegate protocol, and the class
        // does not implement `Drop`.
        #[unsafe(super(UIResponder))]
        #[thread_kind = MainThreadOnly]
        #[name = "FerroAppDelegate"]
        #[ivars = FerroAppDelegateIvars]
        pub struct FerroAppDelegate;

        impl FerroAppDelegate {
            #[unsafe(method_id(init))]
            fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
                let events = AppDelegateEvents::new();
                let this = this.set_ivars(FerroAppDelegateIvars { events: events.clone(), window: RefCell::new(None) });
                // SAFETY: `init` of the superclass, on the object that was
                // just allocated and whose instance variables are set.
                let this: Option<Retained<Self>> = unsafe { msg_send![super(this), init] };

                // SAFETY: these notification names are constants of UIKit.
                let (entered_background, will_enter_foreground, memory_warning) = unsafe {
                    (
                        UIApplicationDidEnterBackgroundNotification,
                        UIApplicationWillEnterForegroundNotification,
                        UIApplicationDidReceiveMemoryWarningNotification,
                    )
                };
                observe(entered_background, {
                    let events = events.clone();
                    move || {
                        events.on_deactivated(ActivatedEventArgs::new(ActivationKind::Background));
                        Platform::notify_memory_trim(MemoryTrimLevel::Background);
                    }
                });
                observe(memory_warning, || {
                    Platform::notify_memory_trim(MemoryTrimLevel::Critical);
                });
                observe(will_enter_foreground, move || {
                    events.on_activated(ActivatedEventArgs::new(ActivationKind::Background))
                });

                this
            }

            #[unsafe(method_id(window))]
            fn window(&self) -> Option<Retained<UIWindow>> {
                self.ivars().window.borrow().clone()
            }

            #[unsafe(method(setWindow:))]
            fn set_window(&self, window: Option<&UIWindow>) {
                *self.ivars().window.borrow_mut() = window.map(|window| window.retain());
            }

            /// The menu bar of the iPad: the native menu of the top level
            /// (#1859).
            #[unsafe(method(buildMenuWithBuilder:))]
            fn build_menu_with_builder(&self, builder: &ProtocolObject<dyn UIMenuBuilder>) {
                // SAFETY: the method of the superclass this one overrides,
                // with its argument.
                let _: () = unsafe { msg_send![super(self), buildMenuWithBuilder: builder] };
                crate::ios_platform_menu::build_main_menu(builder, MainThreadMarker::from(self));
            }

            /// The action of a command of the menu bar.
            #[unsafe(method(ferroMenuCommand:))]
            fn ferro_menu_command(&self, sender: Option<&AnyObject>) {
                crate::ios_platform_menu::perform_main_menu_command(sender);
            }
        }

        unsafe impl NSObjectProtocol for FerroAppDelegate {}

        unsafe impl UIApplicationDelegate for FerroAppDelegate {
            #[unsafe(method_id(application:configurationForConnectingSceneSession:options:))]
            fn get_configuration(
                &self,
                _application: &UIApplication,
                connecting_scene_session: &UISceneSession,
                _options: &UISceneConnectionOptions,
            ) -> Retained<UISceneConfiguration> {
                let mtm = MainThreadMarker::from(self);
                let config = UISceneConfiguration::configurationWithName_sessionRole(
                    None,
                    &connecting_scene_session.role(),
                    mtm,
                );
                // SAFETY: the class is a scene delegate class
                // (`FerroSceneDelegate` implements the window scene
                // delegate protocol and has an `init`).
                unsafe { config.setDelegateClass(Some(FerroSceneDelegate::class())) };
                config
            }

            #[unsafe(method(application:didFinishLaunchingWithOptions:))]
            fn finished_launching(
                &self,
                _application: &UIApplication,
                _launch_options: Option<&NSDictionary<UIApplicationLaunchOptionsKey, AnyObject>>,
            ) -> bool {
                let on_launch = match ON_LAUNCH.with(|slot| slot.borrow().clone()) {
                    Some(on_launch) => on_launch,
                    None => panic!(
                        "The application delegate was created without a launch callback. \
                         Make sure the application was started with run_application_standalone or run_application."
                    ),
                };

                let app_delegate: Rc<dyn IFerroAppDelegate> = self.ivars().events.clone();
                on_launch(app_delegate);

                if let Some(window) = self.ivars().window.borrow().clone() {
                    window.makeKeyAndVisible();
                }

                // The response to the notification that launched the
                // application is delivered after the launch, to the
                // delegate the notification center has by then (#1867).
                crate::app_notification_manager::set_delegate_at_launch();

                true
            }

            #[unsafe(method(application:openURL:options:))]
            fn open_url(
                &self,
                _app: &UIApplication,
                url: &NSURL,
                _options: &NSDictionary<NSString, AnyObject>,
            ) -> bool {
                IFerroAppInternalDelegate::open_url(self, url)
            }

            #[unsafe(method(application:continueUserActivity:restorationHandler:))]
            fn continue_user_activity(
                &self,
                _application: &UIApplication,
                user_activity: &NSUserActivity,
                _completion_handler: &block2::DynBlock<dyn Fn(*mut NSArray<ProtocolObject<dyn UIUserActivityRestoring>>)>,
            ) -> bool {
                IFerroAppInternalDelegate::continue_user_activity(self, user_activity)
            }
        }
    );

    impl FerroAppDelegate {
        /// Creates a delegate, which observes the background and foreground
        /// notifications of the application from then on.
        pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
            // SAFETY: `init` of the class, which sets the instance
            // variables and calls `init` of the superclass, on an object
            // that was just allocated.
            unsafe { msg_send![mtm.alloc::<Self>(), init] }
        }
    }

    /// The events of the delegate, which it raises for the activations of
    /// the application.
    impl IFerroAppDelegate for FerroAppDelegate {
        fn activated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable> {
            self.ivars().events.activated(handler)
        }

        fn deactivated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable> {
            self.ivars().events.deactivated(handler)
        }
    }

    /// What the scene delegate asks of the application delegate: the
    /// activations a scene is connected with or receives.
    pub(crate) trait IFerroAppInternalDelegate {
        fn continue_user_activity(&self, user_activity: &NSUserActivity) -> bool;
        fn open_url(&self, url: &NSURL) -> bool;
    }

    impl IFerroAppInternalDelegate for FerroAppDelegate {
        fn open_url(&self, url: &NSURL) -> bool {
            let Some(absolute) = url.absoluteString() else {
                return false;
            };
            self.ivars().events.open_url(&absolute.to_string(), || {
                crate::storage::ios_storage_item::create_item(url.retain(), None)
            })
        }

        fn continue_user_activity(&self, user_activity: &NSUserActivity) -> bool {
            const _: () = assert!(super::USER_ACTIVITY_TYPE_BROWSING_WEB.len() == 29);
            let web_page_url =
                user_activity.webpageURL().and_then(|url| url.absoluteString()).map(|url| url.to_string());
            self.ivars()
                .events
                .continue_user_activity(&user_activity.activityType().to_string(), web_page_url.as_deref())
        }
    }

    /// Calls `handler` on the main thread for every notification of the
    /// name. The subscription lasts as long as the process, as the one of
    /// the reference does.
    fn observe(name: &NSNotificationName, handler: impl Fn() + 'static) {
        let block = RcBlock::new(move |_notification: NonNull<NSNotification>| handler());
        // SAFETY: the block takes the one argument of a notification block
        // and ignores it. No queue is given, so the block runs on the thread
        // that posts the notification, which for the notifications of the
        // application is the main thread.
        let observer = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(name),
                None,
                None,
                &block,
            )
        };
        // The notification center holds the block for as long as the
        // observer is registered; the token is never used to remove it.
        std::mem::forget(observer);
    }

    /// Starts `UIApplicationMain` with [`FerroAppDelegate`], invoking `on_launch`
    /// once UIKit finishes launching. Does not return.
    ///
    /// # Panics
    /// Panics when called on another thread than the main thread.
    pub fn run_application_standalone(on_launch: Rc<dyn Fn(Rc<dyn IFerroAppDelegate>)>) -> ! {
        let Some(mtm) = MainThreadMarker::new() else {
            panic!("An application is run on the main thread.");
        };
        ON_LAUNCH.with(|slot| *slot.borrow_mut() = Some(on_launch));
        // Registers the class with the runtime before UIKit looks it up by name.
        let delegate_class = FerroAppDelegate::class();
        let delegate_class_name = NSString::from_str(delegate_class.name().to_str().unwrap_or("FerroAppDelegate"));
        UIApplication::main(None, Some(&delegate_class_name), mtm)
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests of this file.
    use super::*;
    use ferroui_windowing_contracts::platform::ActivationKind;
    use std::cell::Cell;

    #[test]
    fn a_handler_is_called_until_its_subscription_is_disposed() {
        let events = AppDelegateEvents::new();
        let count = Rc::new(Cell::new(0));
        let subscription = events.activated({
            let count = count.clone();
            Rc::new(move |_: &ActivatedEventArgs| count.set(count.get() + 1))
        });

        events.on_activated(ActivatedEventArgs::new(ActivationKind::Background));
        events.on_deactivated(ActivatedEventArgs::new(ActivationKind::Background));
        assert_eq!(1, count.get());

        subscription.dispose();
        events.on_activated(ActivatedEventArgs::new(ActivationKind::Background));
        assert_eq!(1, count.get());
    }

    fn recorded(events: &Rc<AppDelegateEvents>) -> (Rc<std::cell::RefCell<Vec<String>>>, Rc<dyn IDisposable>) {
        let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = seen.clone();
        let subscription = events.activated(Rc::new(move |args: &ActivatedEventArgs| {
            let detail = match (args.as_protocol_activated(), args.as_file_activated()) {
                (Some(protocol), _) => format!("{:?} {}", args.kind(), protocol.uri()),
                (_, Some(file)) => format!("{:?} {} file(s)", args.kind(), file.files().len()),
                _ => format!("{:?}", args.kind()),
            };
            log.borrow_mut().push(detail);
        }));
        (seen, subscription)
    }

    #[test]
    fn a_url_of_a_scheme_is_a_protocol_activation() {
        let events = AppDelegateEvents::new();
        let (seen, _subscription) = recorded(&events);
        assert!(events.open_url("myapp://open/item?id=7", || panic!("not a file")));
        assert_eq!(vec!["OpenUri myapp://open/item?id=7".to_string()], *seen.borrow());
    }

    #[test]
    fn what_is_not_an_absolute_uri_is_not_opened() {
        let events = AppDelegateEvents::new();
        let (seen, _subscription) = recorded(&events);
        assert!(!events.open_url("relative/path", || panic!("not a file")));
        assert!(!events.open_url("", || panic!("not a file")));
        assert!(seen.borrow().is_empty());
    }

    #[test]
    fn only_an_activity_of_browsing_the_web_with_a_url_is_continued() {
        let events = AppDelegateEvents::new();
        let (seen, _subscription) = recorded(&events);
        assert!(events.continue_user_activity(USER_ACTIVITY_TYPE_BROWSING_WEB, Some("https://example.org/page")));
        assert!(!events.continue_user_activity(USER_ACTIVITY_TYPE_BROWSING_WEB, None));
        assert!(!events.continue_user_activity("com.example.editing", Some("https://example.org/page")));
        assert_eq!(vec!["OpenUri https://example.org/page".to_string()], *seen.borrow());
    }
}
