//! The view: a `UIView` with a Metal layer, or an EAGL layer when the
//! graphics of the platform are those of OpenGL ES, that hosts a top-level
//! of the framework and can be embedded into the view tree of an
//! application.
//!
//! The view is the accessibility container of its top-level: it answers
//! the questions of the container protocol from the wrapper of the root
//! automation peer (`automation_peer_wrapper.rs`). The swipe gestures of a
//! remote, which the reference adds on tvOS, are not ported.

use crate::automation_peer_wrapper::{
    accessibility_elements_of, index_of_element, object_of_child, AutomationPeerWrapper, ViewWrapperHost, NOT_FOUND,
};
use crate::display_link_timer::DisplayLinkTimer;
use crate::eagl::{eagl_layer_class, EaglLayerSurface, SharedEaglLayer};
use crate::input_handler::InputHandler;
use crate::ios_back_gesture::IosSystemNavigationManager;
use crate::insets_manager::InsetsManager;
use crate::ios_launcher::IosLauncher;
use crate::ios_platform_feedback::IosPlatformFeedback;
#[cfg(feature = "system-pickers")]
use crate::ios_platform_picker::IosPlatformPicker;
use crate::metal::{FrameCapture, MetalPlatformSurface, SurfaceShared};
use crate::native_control_host_impl::{NativeControlHostImpl, UIViewControlHandle};
use crate::clipboard::clipboard_impl::ClipboardImpl;
use crate::platform::Platform;
use crate::storage::ios_storage_provider::IosStorageProvider;
use crate::text_input_responder::{current_ferro_responder, set_current_ferro_responder, TextInputResponder};
use crate::ui_kit_input_pane::UIKitInputPane;
use crate::view_controller::{IFerroViewController, StatusBarStyle};
use ferroui_base::data::BindingPriority;
use ferroui_base::input::platform::{Clipboard, IClipboard};
use ferroui_base::input::raw::IRawInputEventArgs;
use ferroui_base::input::text_input::{ITextInputMethodImpl, TextInputMethodClient, TextInputOptions};
use ferroui_base::input::IInputRoot;
use ferroui_base::media::FlowDirection;
use ferroui_base::platform::storage::{ILauncher, IStorageProvider};
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{ICursorImpl, IOptionalFeatureProvider, ISystemNavigationManagerImpl};
use ferroui_base::reactive::IDisposable;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::{FerroLocator, LocatorExtensions, PixelPoint, PixelSize, Point, Rect, Ref, Size};
use ferroui_controls::automation::peers::ControlAutomationPeer;
use ferroui_controls::embedding::EmbeddableControlRoot;
use ferroui_controls::platform::{
    IInputPane, IInsetsManager, INativeControlHostImpl, IPlatformFeedback, IPlatformHandle, IPopupImpl, IScreenImpl, ITopLevelImpl, PlatformThemeVariant,
};
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::{
    AcrylicPlatformCompensationLevels, Control, TopLevel, WindowResizeReason, WindowTransparencyLevel,
};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{define_class, msg_send, sel, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_foundation::{NSArray, NSDictionary, NSInteger, NSNumber, NSObjectProtocol, NSSet, NSString};
#[allow(deprecated)]
use objc2_open_gl_es::{
    kEAGLColorFormatRGBA8, kEAGLDrawablePropertyColorFormat, kEAGLDrawablePropertyRetainedBacking, EAGLDrawable,
};
use objc2_quartz_core::{CADisplayLink, CAMetalLayer};
use objc2_ui_kit::{
    UIEvent, UIPanGestureRecognizer, UIPasteboard, UIPress, UIPressesEvent, UIResponder, UIScreen, UIScrollTypeMask, UITouch,
    UITraitCollection, UIView, UIWindow,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

type Callback<T> = RefCell<Option<Rc<T>>>;

/// What a view holds once it is created.
struct ViewState {
    top_level_impl: Rc<TopLevelImpl>,
    top_level: Ref<EmbeddableControlRoot>,
    input: InputHandler,
    access_wrapper: Rc<AutomationPeerWrapper>,
}

/// The instance variables of the view.
#[derive(Default)]
pub struct FerroViewIvars {
    state: OnceCell<ViewState>,
    controller: RefCell<Option<Rc<dyn IFerroViewController>>>,
    input_root: RefCell<Option<Rc<dyn IInputRoot>>>,
    latest_scaling: Cell<f64>,
    last_layout_painted: Cell<Option<(PixelSize, f64)>>,
    disposed_value: Cell<bool>,
    client: RefCell<Option<Rc<dyn TextInputMethodClient>>>,
    cursor_rect: Cell<Rect>,
    options: RefCell<Option<TextInputOptions>>,
}

define_class!(
    // SAFETY: `UIView` may be subclassed; the overrides call the superclass
    // where UIKit asks for it (`layoutSubviews`), and the class does not
    // implement `Drop`.
    #[unsafe(super(UIView))]
    #[thread_kind = MainThreadOnly]
    #[name = "FerroView"]
    #[ivars = FerroViewIvars]
    pub struct FerroView;

    impl FerroView {
        #[unsafe(method(layerClass))]
        fn layer_class() -> &'static AnyClass {
            if Platform::eagl_graphics().is_some() {
                eagl_layer_class()
            } else {
                CAMetalLayer::class()
            }
        }

        #[unsafe(method(canBecomeFirstResponder))]
        fn can_become_first_responder(&self) -> bool {
            true
        }

        /// The key commands of the shortcuts of the focused element's scope
        /// (#1859), which the shortcuts overlay of the Command key lists.
        #[unsafe(method_id(keyCommands))]
        fn key_commands(&self) -> Option<Retained<objc2_foundation::NSArray<objc2_ui_kit::UIKeyCommand>>> {
            crate::ios_platform_menu::scope_key_commands_of(self)
        }

        /// A key command of the scope: its keys go to the framework as a key
        /// press (#1859).
        #[unsafe(method(ferroKeyCommand:))]
        fn ferro_key_command(&self, sender: Option<&objc2::runtime::AnyObject>) {
            crate::ios_platform_menu::perform_scope_key_command(self, sender);
        }

        #[unsafe(method(canPerformAction:withSender:))]
        fn can_perform_action(&self, action: objc2::runtime::Sel, sender: Option<&objc2::runtime::AnyObject>) -> bool {
            // The standard edit actions of the open text menu of the platform (#1795).
            crate::ios_text_menu::responder_can_perform(
                // SAFETY: the method of the superclass this one overrides.
                || unsafe { msg_send![super(self), canPerformAction: action, withSender: sender] },
                action,
            )
        }

        #[unsafe(method(cut:))]
        fn text_menu_cut(&self, _sender: Option<&objc2::runtime::AnyObject>) {
            crate::ios_text_menu::perform(objc2::sel!(cut:));
        }

        #[unsafe(method(copy:))]
        fn text_menu_copy(&self, _sender: Option<&objc2::runtime::AnyObject>) {
            crate::ios_text_menu::perform(objc2::sel!(copy:));
        }

        #[unsafe(method(paste:))]
        fn text_menu_paste(&self, _sender: Option<&objc2::runtime::AnyObject>) {
            crate::ios_text_menu::perform(objc2::sel!(paste:));
        }

        #[unsafe(method(selectAll:))]
        fn text_menu_select_all(&self, _sender: Option<&objc2::runtime::AnyObject>) {
            crate::ios_text_menu::perform(objc2::sel!(selectAll:));
        }

        #[unsafe(method(delete:))]
        fn text_menu_delete(&self, _sender: Option<&objc2::runtime::AnyObject>) {
            crate::ios_text_menu::perform(objc2::sel!(delete:));
        }

        /// Look Up and Share of the text menu on iOS 13 to 15 (`UIMenuItem`, #1807).
        #[unsafe(method(ferroLookUp:))]
        fn text_menu_look_up(&self, _sender: Option<&objc2::runtime::AnyObject>) {
            crate::ios_text_menu::perform(objc2::sel!(ferroLookUp:));
        }

        #[unsafe(method(ferroShare:))]
        fn text_menu_share(&self, _sender: Option<&objc2::runtime::AnyObject>) {
            crate::ios_text_menu::perform(objc2::sel!(ferroShare:));
        }

        #[unsafe(method(canResignFirstResponder))]
        fn can_resign_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            // SAFETY: the method of the superclass this one overrides.
            let res: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if res {
                let this: Retained<UIView> = Retained::into_super(Message::retain(self));
                set_current_ferro_responder(Some(Retained::into_super(this)));
            }
            res
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            // SAFETY: the method of the superclass this one overrides.
            let res: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            if res && self.is_current_ferro_responder() {
                set_current_ferro_responder(None);
            }
            res
        }

        #[unsafe(method(touchesBegan:withEvent:))]
        fn touches_began(&self, touches: &NSSet<UITouch>, evt: Option<&UIEvent>) {
            // The haptics the interaction may play are prepared as it begins (#1837).
            if let Some(state) = self.ivars().state.get() {
                state.top_level_impl.feedback.prepare();
            }
            self.handle_touches(touches, evt);
        }

        #[unsafe(method(touchesMoved:withEvent:))]
        fn touches_moved(&self, touches: &NSSet<UITouch>, evt: Option<&UIEvent>) {
            self.handle_touches(touches, evt);
        }

        #[unsafe(method(touchesEnded:withEvent:))]
        fn touches_ended(&self, touches: &NSSet<UITouch>, evt: Option<&UIEvent>) {
            self.handle_touches(touches, evt);
        }

        #[unsafe(method(touchesCancelled:withEvent:))]
        fn touches_cancelled(&self, touches: &NSSet<UITouch>, evt: Option<&UIEvent>) {
            self.handle_touches(touches, evt);
        }

        #[unsafe(method(pressesBegan:withEvent:))]
        fn presses_began(&self, presses: &NSSet<UIPress>, evt: Option<&UIPressesEvent>) {
            if !self.handle_presses(presses, evt) {
                // SAFETY: the method of the superclass this one overrides,
                // with its arguments.
                let _: () = unsafe { msg_send![super(self), pressesBegan: presses, withEvent: evt] };
            }
        }

        #[unsafe(method(pressesChanged:withEvent:))]
        fn presses_changed(&self, presses: &NSSet<UIPress>, evt: Option<&UIPressesEvent>) {
            if !self.handle_presses(presses, evt) {
                // The reference passes a changed press on as one that
                // began (DEVIATIONS.md, iOS platform).
                // SAFETY: as above.
                let _: () = unsafe { msg_send![super(self), pressesChanged: presses, withEvent: evt] };
            }
        }

        #[unsafe(method(pressesEnded:withEvent:))]
        fn presses_ended(&self, presses: &NSSet<UIPress>, evt: Option<&UIPressesEvent>) {
            if !self.handle_presses(presses, evt) {
                // SAFETY: as above.
                let _: () = unsafe { msg_send![super(self), pressesEnded: presses, withEvent: evt] };
            }
        }

        #[unsafe(method(pressesCancelled:withEvent:))]
        fn presses_cancelled(&self, presses: &NSSet<UIPress>, evt: Option<&UIPressesEvent>) {
            if !self.handle_presses(presses, evt) {
                // SAFETY: as above.
                let _: () = unsafe { msg_send![super(self), pressesCancelled: presses, withEvent: evt] };
            }
        }

        // Deprecated since iOS 17 in favour of the registration of trait
        // changes; it is what the reference overrides, and it is called
        // on every system the port runs on.
        #[unsafe(method(traitCollectionDidChange:))]
        fn trait_collection_did_change(&self, previous_trait_collection: Option<&UITraitCollection>) {
            // SAFETY: the method of the superclass this one overrides,
            // with its argument.
            let _: () = unsafe { msg_send![super(self), traitCollectionDidChange: previous_trait_collection] };

            if let Some(settings) = Platform::settings() {
                settings.trait_collection_did_change();
            }
        }

        #[unsafe(method(tintColorDidChange))]
        fn tint_color_did_change(&self) {
            // SAFETY: the method of the superclass this one overrides.
            let _: () = unsafe { msg_send![super(self), tintColorDidChange] };

            if let Some(settings) = Platform::settings() {
                settings.trait_collection_did_change();
            }
        }

        /// The action of the pan gesture that only takes scroll events.
        #[unsafe(method(ferroHandleScrollWheel:))]
        fn ferro_handle_scroll_wheel(&self, recognizer: &UIPanGestureRecognizer) {
            if let Some(state) = self.ivars().state.get() {
                state.input.handle_scroll_wheel(recognizer);
            }
        }

        /// The tick of the display link of inertia scrolling.
        #[unsafe(method(ferroUpdateInertiaScrolling:))]
        fn ferro_update_inertia_scrolling(&self, link: &CADisplayLink) {
            if let Some(state) = self.ivars().state.get() {
                // The time of the frame the link is preparing (#1842).
                let elapsed = std::time::Duration::try_from_secs_f64(link.targetTimestamp() - link.timestamp())
                    .unwrap_or_default();
                state.input.update_inertia_scrolling(elapsed);
            }
        }

        #[unsafe(method(willMoveToWindow:))]
        fn will_move_to_window(&self, window: Option<&UIWindow>) {
            // SAFETY: the method of the superclass this one overrides.
            let _: () = unsafe { msg_send![super(self), willMoveToWindow: window] };
            if window.is_none() {
                if let Some(state) = self.ivars().state.get() {
                    state.input.reset_touches();
                }
            }
        }

        #[unsafe(method(didMoveToWindow))]
        fn did_move_to_window(&self) {
            // SAFETY: the method of the superclass this one overrides.
            let _: () = unsafe { msg_send![super(self), didMoveToWindow] };
            let screen = self.window().and_then(|window| window.windowScene()).map(|scene| scene.screen());
            DisplayLinkTimer::warn_if_limited_to_60_hz(self.mtm(), screen.as_deref());
        }

        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            if let Some(state) = self.ivars().state.get() {
                let top_level_impl = &state.top_level_impl;
                let resized = top_level_impl.resized.borrow().clone();
                if let Some(resized) = resized {
                    resized(top_level_impl.client_size(), WindowResizeReason::Layout);
                }
                let scaling = self.contentScaleFactor();
                if self.ivars().latest_scaling.get() != scaling {
                    objc2_quartz_core::CATransaction::begin();
                    objc2_quartz_core::CATransaction::setDisableActions(true);
                    self.layer().setContentsScale(scaling);
                    objc2_quartz_core::CATransaction::commit();
                    let scaling_changed = top_level_impl.scaling_changed.borrow().clone();
                    if let Some(scaling_changed) = scaling_changed {
                        scaling_changed(scaling);
                    }
                }

                self.ivars().latest_scaling.set(scaling);
                let bounds = self.bounds();
                let layout = (layout_pixel_size(bounds.size.width, bounds.size.height, scaling), scaling);
                top_level_impl.shared.set_pending_layout(layout);
                // Cooperative resize: only run a synchronous main-thread repaint when the view's
                // pixel size or scale actually changed (or on initial layout), avoiding 5-16 ms
                // layoutSubviews stalls during scrolling and unrelated view-hierarchy passes.
                if self.ivars().last_layout_painted.get() != Some(layout) {
                    self.ivars().last_layout_painted.set(Some(layout));
                    let paint = top_level_impl.paint.borrow().clone();
                    if let Some(paint) = paint {
                        let size = top_level_impl.client_size();
                        paint(Rect::new(0.0, 0.0, size.width, size.height));
                    }
                }
            }

            // SAFETY: the method of the superclass this one overrides.
            let _: () = unsafe { msg_send![super(self), layoutSubviews] };
        }

        // The view as an accessibility container: the four members of
        // the container protocol, answered by the wrapper of the root
        // automation peer.

        #[unsafe(method(accessibilityContainerType))]
        fn accessibility_container_type(&self) -> NSInteger {
            self.ivars().state.get().map_or(0, |state| state.access_wrapper.accessibility_container_type() as NSInteger)
        }

        #[unsafe(method(accessibilityElementCount))]
        fn accessibility_element_count(&self) -> NSInteger {
            self.ivars().state.get().map_or(0, |state| state.access_wrapper.accessibility_element_count())
        }

        #[unsafe(method_id(accessibilityElementAtIndex:))]
        fn get_accessibility_element_at(&self, index: NSInteger) -> Option<Retained<AnyObject>> {
            let child =
                self.ivars().state.get().and_then(|state| state.access_wrapper.get_accessibility_child_at(index));
            child.and_then(|child| object_of_child(&child))
        }

        #[unsafe(method(indexOfAccessibilityElement:))]
        fn get_index_of_accessibility_element(&self, element: &AnyObject) -> NSInteger {
            match self.ivars().state.get() {
                Some(state) => index_of_element(&state.access_wrapper, element),
                None => NOT_FOUND,
            }
        }

        #[unsafe(method_id(accessibilityElements))]
        fn accessibility_elements(&self) -> Option<Retained<NSArray<AnyObject>>> {
            self.ivars().state.get().map(|state| accessibility_elements_of(&state.access_wrapper))
        }
    }

    unsafe impl NSObjectProtocol for FerroView {}
);

/// The size in pixels of a view of a size in points at a scaling.
pub(crate) fn layout_pixel_size(width: f64, height: f64, scaling: f64) -> PixelSize {
    PixelSize::new((width * scaling).round() as i32, (height * scaling).round() as i32)
}

impl FerroView {
    /// Creates a view with a top-level of its own, ready for content.
    ///
    /// # Panics
    /// Panics when the platform was not initialized (`use_ios`).
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(FerroViewIvars::default());
        // SAFETY: `init` of the superclass, on the object that was just
        // allocated and whose instance variables are set.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };

        let top_level_impl = TopLevelImpl::new(&this);
        ferroui_controls::PlatformMenu::enable();
        let input = InputHandler::new(Weak::from_retained(&this), top_level_impl.clone());
        let platform_impl: Rc<dyn ITopLevelImpl> = top_level_impl.clone();
        let top_level = EmbeddableControlRoot::with_impl(platform_impl);
        top_level_impl.set_top_level(&top_level);
        let access_wrapper =
            AutomationPeerWrapper::new(ViewWrapperHost::new(&this), ControlAutomationPeer::create_peer_for_element(&top_level));
        let _ =
            this.ivars().state.set(ViewState { top_level_impl, top_level: top_level.clone(), input, access_wrapper });

        top_level.prepare();

        top_level.start_rendering();

        this.init_layer_surface(mtm);

        // The reference adds the swipe gestures of a remote on tvOS,
        // which is not a target of the port.
        this.setMultipleTouchEnabled(true);

        // SAFETY: the view responds to the selector (its class declares
        // `ferroHandleScrollWheel:`, which takes the recognizer, the one
        // argument of an action of a gesture recognizer); a recognizer
        // does not retain its target, and the view, which is the target,
        // owns the recognizer.
        let scroll_gesture_recognizer = unsafe {
            UIPanGestureRecognizer::initWithTarget_action(
                mtm.alloc(),
                Some(&this),
                Some(sel!(ferroHandleScrollWheel:)),
            )
        };
        // Only respond to scroll events, not touches
        scroll_gesture_recognizer.setMaximumNumberOfTouches(0);
        scroll_gesture_recognizer.setAllowedScrollTypesMask(UIScrollTypeMask::Discrete | UIScrollTypeMask::Continuous);
        this.addGestureRecognizer(&scroll_gesture_recognizer);

        this
    }

    fn state(&self) -> &ViewState {
        match self.ivars().state.get() {
            Some(state) => state,
            None => panic!("The view was not created by FerroView::new."),
        }
    }

    // OpenGL ES and its bindings are deprecated (`eagl`).
    #[allow(deprecated)]
    fn init_layer_surface(&self, mtm: MainThreadMarker) {
        let l = self.layer();
        // The main screen, as the reference: the view is in no window yet.
        let scale = UIScreen::mainScreen(mtm).scale();
        l.setContentsScale(scale);
        // SAFETY: `kCAGravityTopLeft` is a Core Animation constant string.
        l.setContentsGravity(unsafe { objc2_quartz_core::kCAGravityTopLeft });
        l.setOpaque(true);
        if let Some(eagl_layer) = SharedEaglLayer::new(l.clone()) {
            let no = NSNumber::new_bool(false);
            let retained_backing: &AnyObject = &no;
            // SAFETY: the keys and the colour format are constants of EAGL,
            // and the dictionary maps the keys of drawable properties to
            // values of the types EAGL documents for them (a number and a
            // string); the layer is set up on the main thread before any
            // other thread has it.
            unsafe {
                let color_format: &AnyObject = kEAGLColorFormatRGBA8;
                let properties = NSDictionary::<NSString, AnyObject>::from_slices(
                    &[kEAGLDrawablePropertyRetainedBacking, kEAGLDrawablePropertyColorFormat],
                    &[retained_backing, color_format],
                );
                eagl_layer.drawable().setDrawableProperties(Some(&properties));
            }
            let top_level_impl = &self.state().top_level_impl;
            // What the reference's surface finds in the platform, a static
            // class, on the thread that renders.
            let (Some(graphics), Some(timer)) = (Platform::eagl_graphics(), Platform::timer()) else {
                panic!("iOS backend wasn't initialized. Make sure use_ios was called.");
            };
            let surface: Arc<dyn IPlatformRenderSurface> =
                EaglLayerSurface::new(Arc::new(eagl_layer), graphics, timer, top_level_impl.shared.clone());
            top_level_impl.set_surfaces(vec![surface]);
        } else if let Ok(metal_layer) = l.downcast::<CAMetalLayer>() {
            // Default to opaque so iOS CoreAnimation can promote the CAMetalLayer to
            // Direct-to-Display scanout (zero compositor alpha-blend pass).
            metal_layer.setOpaque(true);
            // Disable implicit CALayer animations on geometry/drawable updates.
            let null = objc2_foundation::NSNull::null();
            let null_obj: &AnyObject = &null;
            let keys: [&NSString; 5] = [
                objc2_foundation::ns_string!("bounds"),
                objc2_foundation::ns_string!("position"),
                objc2_foundation::ns_string!("contentsScale"),
                objc2_foundation::ns_string!("drawableSize"),
                objc2_foundation::ns_string!("opaque"),
            ];
            let values: [&AnyObject; 5] = [null_obj, null_obj, null_obj, null_obj, null_obj];
            let actions = NSDictionary::from_slices(&keys, &values);
            // SAFETY: `setActions:` accepts an `NSDictionary<NSString*, id<CAAction>>*` where
            // `NSNull` disables implicit animations for each named property.
            let _: () = unsafe { msg_send![&*metal_layer, setActions: &*actions] };
            let top_level_impl = &self.state().top_level_impl;
            #[cfg(feature = "dawn")]
            let surfaces = {
                let hooks = FerroLocator::current()
                    .get_service::<Arc<dyn crate::dawn::IosDawnSurfaceHooks>>()
                    .map(|h| (*h).clone());
                let dawn_surface: Arc<dyn IPlatformRenderSurface> = crate::dawn::IosDawnSurface::from_metal_layer(
                    metal_layer.clone(),
                    top_level_impl.shared.clone(),
                    hooks,
                );
                let metal_surface: Arc<dyn IPlatformRenderSurface> =
                    MetalPlatformSurface::new(metal_layer, top_level_impl.shared.clone());
                vec![metal_surface, dawn_surface]
            };
            #[cfg(not(feature = "dawn"))]
            let surfaces = {
                let surface: Arc<dyn IPlatformRenderSurface> =
                    MetalPlatformSurface::new(metal_layer, top_level_impl.shared.clone());
                vec![surface]
            };
            top_level_impl.set_surfaces(surfaces);
        }
    }

    fn handle_touches(&self, touches: &NSSet<UITouch>, evt: Option<&UIEvent>) {
        if let Some(state) = self.ivars().state.get() {
            state.input.handle(touches, evt);
        }
    }

    /// Whether the layout of the top level is right to left: its leading
    /// edge is the right one.
    pub(crate) fn is_right_to_left(&self) -> bool {
        self.ivars()
            .state
            .get()
            .is_some_and(|state| state.top_level.flow_direction() == FlowDirection::RightToLeft)
    }

    fn is_current_ferro_responder(&self) -> bool {
        current_ferro_responder().is_some_and(|current| {
            std::ptr::eq(Retained::as_ptr(&current).cast::<FerroView>(), self as *const FerroView)
        })
    }

    /// The text input responder that is the first responder, when it is
    /// one of this view.
    fn driving_responder(&self) -> Option<Retained<TextInputResponder>> {
        let responder = current_ferro_responder()?.downcast::<TextInputResponder>().ok()?;
        responder.is_of_view(self).then_some(responder)
    }

    /// Whether a text input responder of this view is the first
    /// responder: whether the keyboard writes into a client of this view.
    pub fn is_driving_text(&self) -> bool {
        self.driving_responder().is_some()
    }

    /// The responder UIKit sends the text of the keyboard to, while a
    /// client of this view has the text input: an object that implements
    /// `UITextInput`. An addition of the port, for an application that
    /// tests itself.
    pub fn text_input_responder(&self) -> Option<Retained<UIResponder>> {
        self.driving_responder().map(Retained::into_super)
    }

    /// The marked text of the text input responder of this view. An
    /// addition of the port, for an application that tests itself.
    pub fn marked_text(&self) -> Option<String> {
        self.driving_responder().and_then(|responder| responder.marked_text())
    }

    /// The rectangle of the caret the text input method was given.
    pub(crate) fn cursor_rect(&self) -> Rect {
        self.ivars().cursor_rect.get()
    }

    /// The text content type of the focused field of a form in the autofill of the platform
    /// (#1819), once a text box of the view took part in it.
    #[cfg(feature = "autofill")]
    pub(crate) fn autofill_content_type(&self) -> Option<crate::text_input_responder::AutofillTextContentType> {
        self.ivars().state.get()?.top_level_impl.autofill.get()?.content_type()
    }

    /// No autofill without the `autofill` feature.
    #[cfg(not(feature = "autofill"))]
    #[inline(always)]
    pub(crate) fn autofill_content_type(&self) -> Option<crate::text_input_responder::AutofillTextContentType> {
        None
    }

    /// Ends the editing of the keyboard of this view, as `set_client(None)` does: the view takes
    /// the first responder back from the text input responder (#1819, a committed form).
    #[cfg(feature = "autofill")]
    pub(crate) fn end_text_input(&self) {
        if self.is_driving_text() {
            self.becomeFirstResponder();
        }
    }

    /// The text input options the text input method was given.
    pub(crate) fn text_input_options(&self) -> Option<TextInputOptions> {
        self.ivars().options.borrow().clone()
    }

    /// Passes a raw input event to the top-level.
    pub(crate) fn invoke_input(&self, args: Rc<dyn IRawInputEventArgs>) {
        if let Some(input) = self.state().top_level_impl.input() {
            input(args);
        }
    }

    fn set_client(&self, client: Option<Rc<dyn TextInputMethodClient>>) {
        *self.ivars().client.borrow_mut() = client.clone();
        if client.is_none() && self.is_driving_text() {
            self.becomeFirstResponder();
        }

        if let Some(client) = client {
            TextInputResponder::new(self, client).becomeFirstResponder();
        }
    }

    fn set_cursor_rect(&self, rect: Rect) {
        self.ivars().cursor_rect.set(rect);
    }

    fn set_options(&self, options: &TextInputOptions) {
        *self.ivars().options.borrow_mut() = Some(options.clone());
        // A client of the exact-edit connection gets its options (and input scopes)
        // again while it keeps the keyboard: UIKit reads the traits of the responder
        // anew. Upstream stores the options only, which every other client keeps
        // (R12 of docs/porting/winui-rich-text.md, decision D5). The borrow of the
        // options is released before UIKit asks for them.
        if let Some(responder) = self.driving_responder().filter(|responder| responder.uses_connection()) {
            responder.reloadInputViews();
        }
    }

    /// Nothing to do: asking for first responder here hid the keyboard while focus moved from
    /// one text box to another.
    fn reset(&self) {}

    fn handle_presses(&self, presses: &NSSet<UIPress>, evt: Option<&UIPressesEvent>) -> bool {
        match self.ivars().state.get() {
            Some(state) => state.input.handle_presses(presses, evt),
            None => false,
        }
    }

    /// Sends a press of `key` with `modifiers` to the top level: the keys of
    /// a key command, which UIKit took from the presses (#1859).
    pub(crate) fn send_key_press(&self, key: ferroui_base::input::Key, modifiers: ferroui_base::input::KeyModifiers) {
        if let Some(state) = self.ivars().state.get() {
            state.input.send_key_press(key, modifiers);
        }
    }

    /// The input root of the top-level.
    ///
    /// # Panics
    /// Panics before the top-level set its input root.
    pub(crate) fn input_root(&self) -> Rc<dyn IInputRoot> {
        match self.ivars().input_root.borrow().clone() {
            Some(input_root) => input_root,
            None => panic!("set_input_root must have been called"),
        }
    }

    /// The top-level of the view.
    pub fn top_level(&self) -> Ref<TopLevel> {
        self.state().top_level.clone().upcast()
    }

    /// The top-level of the view, once the view is created.
    pub(crate) fn try_top_level(&self) -> Option<Ref<TopLevel>> {
        self.ivars().state.get().map(|state| state.top_level.clone().upcast())
    }

    /// Gives the view the view controller that shows it.
    pub fn init_with_controller(&self, controller: Rc<dyn IFerroViewController>) {
        *self.ivars().controller.borrow_mut() = Some(controller.clone());
        self.state().top_level_impl.insets_manager.init_with_controller(controller);
    }

    /// The content of the view.
    ///
    /// # Panics
    /// Panics when the content of the top-level is not a control.
    pub fn content(&self) -> Option<Ref<Control>> {
        let content = self.state().top_level.content()?;
        match Control::from_boxed(&content) {
            Some(control) => Some(control),
            None => panic!("Unable to cast the content of the view to a control."),
        }
    }

    /// Sets the content of the view.
    pub fn set_content(&self, value: Option<Ref<Control>>) {
        self.state().top_level.set_content(value.map(Control::boxed));
    }

    /// Releases the top-level of the view.
    pub fn dispose(&self) {
        if !self.ivars().disposed_value.replace(true) {
            self.state().input.reset_touches();
            self.state().top_level.dispose();
        }
    }

    /// The number of frames that were presented on the layer of the view.
    /// An addition of the port, for an application that tests itself.
    pub fn frames_presented(&self) -> u64 {
        self.state().top_level_impl.shared.frames_presented()
    }

    /// The number of frames that were begun on the layer of the view (a
    /// frame that was begun and not presented was not finished by the
    /// renderer). An addition of the port, for diagnostics.
    pub fn frames_begun(&self) -> u64 {
        self.state().top_level_impl.shared.frames_begun()
    }

    /// The layout the next frame is drawn for: the size in pixels and the
    /// scaling. An addition of the port, for diagnostics.
    pub fn pending_layout(&self) -> (PixelSize, f64) {
        self.state().top_level_impl.shared.pending_layout()
    }

    /// Asks for the pixels of the next frame that is drawn; `callback` is
    /// called with them on the thread that renders, before the frame is
    /// presented. An addition of the port, for an application that tests
    /// itself.
    pub fn capture_next_frame(&self, callback: impl FnOnce(FrameCapture) + Send + 'static) {
        self.state().top_level_impl.shared.request_capture(Box::new(callback));
    }
}

/// The text input method of a view. The reference's view is the text
/// input method itself; a view of the port is an object of the
/// Objective-C runtime, and the contract is implemented by this object,
/// which forwards to its view.
struct ViewTextInputMethod {
    view: Weak<FerroView>,
}

impl ITextInputMethodImpl for ViewTextInputMethod {
    fn set_client(&self, client: Option<Rc<dyn TextInputMethodClient>>) {
        if let Some(view) = self.view.load() {
            view.set_client(client);
        }
    }

    fn set_cursor_rect(&self, rect: Rect) {
        if let Some(view) = self.view.load() {
            view.set_cursor_rect(rect);
        }
    }

    fn set_options(&self, options: &TextInputOptions) {
        if let Some(view) = self.view.load() {
            view.set_options(options);
        }
    }

    fn reset(&self) {
        if let Some(view) = self.view.load() {
            view.reset();
        }
    }
}

/// The top-level implementation of a view.
pub struct TopLevelImpl {
    view: Weak<FerroView>,
    pub(crate) insets_manager: Rc<InsetsManager>,
    feedback: Rc<IosPlatformFeedback>,
    /// The edge swipe back (#1827).
    system_navigation: Rc<IosSystemNavigationManager>,
    /// The pointer of the iPad over the controls (#1861); none elsewhere.
    _pointer: Option<crate::ios_pointer_interaction::IosPointerInteraction>,
    /// The alerts and action sheets of the platform (#1864), created on first use; the `alerts`
    /// feature.
    #[cfg(feature = "alerts")]
    dialog: OnceCell<Rc<crate::ios_platform_dialog::IosPlatformDialog>>,
    /// The share sheet (#1847), created on first use; the `share` feature.
    #[cfg(feature = "share")]
    share: OnceCell<Rc<crate::ios_share::IosShare>>,
    /// The pickers of the platform (#1854), created on first use; the `system-pickers` feature.
    #[cfg(feature = "system-pickers")]
    picker: OnceCell<Rc<IosPlatformPicker>>,
    /// The edit menu of the system (#1795).
    text_menu: Rc<crate::ios_text_menu::IosTextMenu>,
    /// The password AutoFill of the system (#1819), created when a text box first takes part;
    /// the `autofill` feature.
    #[cfg(feature = "autofill")]
    autofill: OnceCell<Rc<crate::ios_autofill::IosAutofill>>,
    /// The context menus and edit menus of the menus of the framework (#1859).
    menu: Rc<crate::ios_platform_menu::IosPlatformMenu>,
    text_input_method: Rc<dyn ITextInputMethodImpl>,
    input_pane: Rc<dyn IInputPane>,
    storage_provider: Rc<dyn IStorageProvider>,
    clipboard: Rc<dyn IClipboard>,
    native_control_host: Rc<dyn INativeControlHostImpl>,
    overlay_surface_provider: RefCell<Option<Rc<crate::overlay_surface_provider::IosOverlaySurfaceProvider>>>,
    pub(crate) shared: Arc<SurfaceShared>,
    top_level: RefCell<Option<ferroui_base::WeakRef<EmbeddableControlRoot>>>,
    padding_insets: Rc<RefCell<Option<Rc<dyn IDisposable>>>>,
    surfaces: Arc<Mutex<Vec<Arc<dyn IPlatformRenderSurface>>>>,
    acrylic_compensation_levels: AcrylicPlatformCompensationLevels,
    // The subscription of the reference lives as long as the manager.
    _edge_to_edge_subscription: RefCell<Option<Rc<dyn IDisposable>>>,

    input: Callback<dyn Fn(Rc<dyn IRawInputEventArgs>)>,
    paint: Callback<dyn Fn(Rect)>,
    pub(crate) resized: Callback<dyn Fn(Size, WindowResizeReason)>,
    pub(crate) scaling_changed: Callback<dyn Fn(f64)>,
    transparency_level_changed: Callback<dyn Fn(WindowTransparencyLevel)>,
    closed: Callback<dyn Fn()>,
    lost_focus: Callback<dyn Fn()>,
}

impl TopLevelImpl {
    fn new(view: &Retained<FerroView>) -> Rc<Self> {
        let insets_manager = InsetsManager::new();
        let this = Rc::new(Self {
            view: Weak::from_retained(view),
            insets_manager: insets_manager.clone(),
            feedback: Rc::new(IosPlatformFeedback::new(Weak::from_retained(view))),
            system_navigation: {
                let system_navigation = IosSystemNavigationManager::new();
                system_navigation.set_view(Weak::from_retained(view));
                system_navigation
            },
            _pointer: crate::ios_pointer_interaction::IosPointerInteraction::attach(view),
            #[cfg(feature = "alerts")]
            dialog: OnceCell::new(),
            #[cfg(feature = "share")]
            share: OnceCell::new(),
            #[cfg(feature = "system-pickers")]
            picker: OnceCell::new(),
            text_menu: Rc::new(crate::ios_text_menu::IosTextMenu::new(Weak::from_retained(view))),
            #[cfg(feature = "autofill")]
            autofill: OnceCell::new(),
            menu: crate::ios_platform_menu::IosPlatformMenu::new(view),
            text_input_method: Rc::new(ViewTextInputMethod { view: Weak::from_retained(view) }),
            input_pane: UIKitInputPane::instance(),
            storage_provider: IosStorageProvider::new(Weak::from_retained(view)),
            native_control_host: NativeControlHostImpl::new(Weak::from_retained(view)),
            overlay_surface_provider: RefCell::new(None),
            clipboard: Clipboard::new(Rc::new(ClipboardImpl::new(UIPasteboard::generalPasteboard()))),
            shared: SurfaceShared::new(),
            top_level: RefCell::new(None),
            padding_insets: Rc::new(RefCell::new(None)),
            surfaces: Arc::new(Mutex::new(Vec::new())),
            acrylic_compensation_levels: AcrylicPlatformCompensationLevels::default(),
            _edge_to_edge_subscription: RefCell::new(None),
            input: RefCell::new(None),
            paint: RefCell::new(None),
            resized: RefCell::new(None),
            scaling_changed: RefCell::new(None),
            transparency_level_changed: RefCell::new(None),
            closed: RefCell::new(None),
            lost_focus: RefCell::new(None),
        });

        let weak = Rc::downgrade(&this);
        let subscription = insets_manager.display_edge_to_edge_changed(Rc::new(move |edge_to_edge| {
            let Some(this) = weak.upgrade() else {
                return;
            };
            // iOS doesn't add any paddings/margins to the application by
            // itself. The application is fully responsible for safe area
            // paddings. So, unlike on Android, the safe area insets are
            // "faked" when edge to edge is disabled.
            let old = this.padding_insets.borrow_mut().take();
            if let Some(old) = old {
                old.dispose();
            }
            let controller = this.view().and_then(|view| view.ivars().controller.borrow().clone());
            let top_level = this.top_level.borrow().as_ref().and_then(|top_level| top_level.upgrade());
            if let (false, Some(controller), Some(top_level)) = (edge_to_edge, controller, top_level) {
                // A lower priority, so that it can be redefined by the
                // user.
                let padding_insets = top_level.set_value_with_priority(
                    TemplatedControl::padding_property(),
                    controller.safe_area_padding(),
                    BindingPriority::Style,
                );
                *this.padding_insets.borrow_mut() = padding_insets;
            }
        }));
        *this._edge_to_edge_subscription.borrow_mut() = Some(subscription);

        this
    }

    fn set_top_level(&self, top_level: &Ref<EmbeddableControlRoot>) {
        *self.top_level.borrow_mut() = Some(top_level.downgrade());
    }

    fn set_surfaces(&self, surfaces: Vec<Arc<dyn IPlatformRenderSurface>>) {
        *self.surfaces.lock().unwrap_or_else(PoisonError::into_inner) = surfaces;
    }

    /// The view of the top-level, while it lives.
    pub fn view(&self) -> Option<Retained<FerroView>> {
        self.view.load()
    }

    /// Does nothing, as in the reference: the compositor of the platform
    /// decides what is drawn. The contract of the port has no such member;
    /// kept as the reference has it.
    pub fn invalidate(&self, _rect: Rect) {
        // No-op
    }

    /// The size of the frame of a window: none, a view has no frame. The
    /// contract of the port has it for windows only; kept as the reference
    /// has it.
    pub fn frame_size(&self) -> Option<Size> {
        None
    }
}

impl IDisposable for TopLevelImpl {
    fn dispose(&self) {
        // No-op
    }
}

impl IOptionalFeatureProvider for TopLevelImpl {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn ITextInputMethodImpl>() {
            return Some(Rc::new(self.text_input_method.clone()));
        }

        if feature_type == TypeId::of::<dyn IClipboard>() {
            return Some(Rc::new(self.clipboard.clone()));
        }

        if feature_type == TypeId::of::<dyn IStorageProvider>() {
            return Some(Rc::new(self.storage_provider.clone()));
        }

        if feature_type == TypeId::of::<dyn IInputPane>() {
            return Some(Rc::new(self.input_pane.clone()));
        }

        if feature_type == TypeId::of::<dyn INativeControlHostImpl>() {
            return Some(Rc::new(self.native_control_host.clone()));
        }

        if feature_type == TypeId::of::<dyn ferroui_base::rendering::composition::INativeOverlaySurfaceProvider>() {
            let provider: Rc<dyn ferroui_base::rendering::composition::INativeOverlaySurfaceProvider> = self
                .overlay_surface_provider
                .borrow_mut()
                .get_or_insert_with(|| {
                    crate::overlay_surface_provider::IosOverlaySurfaceProvider::new(
                        crate::overlay_surface_provider::IosOverlayLayerKind::CaMetalLayer,
                    )
                })
                .clone();
            return Some(Rc::new(provider));
        }

        if feature_type == TypeId::of::<dyn IInsetsManager>() {
            let insets_manager: Rc<dyn IInsetsManager> = self.insets_manager.clone();
            return Some(Rc::new(insets_manager));
        }

        if feature_type == TypeId::of::<dyn ILauncher>() {
            let launcher: Rc<dyn ILauncher> = Rc::new(IosLauncher::new());
            return Some(Rc::new(launcher));
        }

        if feature_type == TypeId::of::<dyn IScreenImpl>() {
            let service = FerroLocator::current().get_required_service::<dyn IScreenImpl>();
            return Some(Rc::new(service));
        }

        if feature_type == TypeId::of::<dyn ISystemNavigationManagerImpl>() {
            let system_navigation: Rc<dyn ISystemNavigationManagerImpl> = self.system_navigation.clone();
            return Some(Rc::new(system_navigation));
        }

        // The alerts of the platform with the `alerts` feature only: this arm names them, so an
        // application built without the feature links none of it.
        #[cfg(feature = "alerts")]
        if feature_type == TypeId::of::<dyn ferroui_controls::platform::IPlatformDialogImpl>() {
            let dialog = self.dialog.get_or_init(|| crate::ios_platform_dialog::IosPlatformDialog::new(self.view.clone()));
            let dialog: Rc<dyn ferroui_controls::platform::IPlatformDialogImpl> = dialog.clone();
            return Some(Rc::new(dialog));
        }

        // The share sheet with the `share` feature only: this arm names the share, so an
        // application built without the feature links none of it.
        #[cfg(feature = "share")]
        if feature_type == TypeId::of::<dyn ferroui_base::platform::IShareImpl>() {
            let share = self.share.get_or_init(|| crate::ios_share::IosShare::new(self.view.clone()));
            let share: Rc<dyn ferroui_base::platform::IShareImpl> = share.clone();
            return Some(Rc::new(share));
        }

        // The pickers with the `system-pickers` feature only: this arm names them, so an
        // application built without the feature links none of them.
        #[cfg(feature = "system-pickers")]
        if feature_type == TypeId::of::<dyn ferroui_base::platform::IPlatformPickerImpl>() {
            let picker = self.picker.get_or_init(|| IosPlatformPicker::new(self.view.clone()));
            let picker: Rc<dyn ferroui_base::platform::IPlatformPickerImpl> = picker.clone();
            return Some(Rc::new(picker));
        }

        if feature_type == TypeId::of::<dyn IPlatformFeedback>() {
            let feedback: Rc<dyn IPlatformFeedback> = self.feedback.clone();
            return Some(Rc::new(feedback));
        }

        if feature_type == TypeId::of::<dyn ferroui_base::platform::IPlatformMenuImpl>() {
            let menu: Rc<dyn ferroui_base::platform::IPlatformMenuImpl> = self.menu.clone();
            return Some(Rc::new(menu));
        }

        if feature_type == TypeId::of::<dyn ferroui_controls::platform::ITopLevelNativeMenuExporter>() {
            let exporter: Rc<dyn ferroui_controls::platform::ITopLevelNativeMenuExporter> =
                Rc::new(crate::ios_platform_menu::IosNativeMenuExporter);
            return Some(Rc::new(exporter));
        }

        if feature_type == TypeId::of::<dyn ferroui_base::platform::ITextMenuImpl>() {
            let text_menu: Rc<dyn ferroui_base::platform::ITextMenuImpl> = self.text_menu.clone();
            return Some(Rc::new(text_menu));
        }

        // Printing (#1889, the feature `printing`): the print sheet of the system; created when the
        // print provider of the top level is first asked for.
        #[cfg(feature = "printing")]
        if feature_type == TypeId::of::<dyn ferroui_printing::IPrintProvider>() {
            let provider: Rc<dyn ferroui_printing::IPrintProvider> =
                Rc::new(crate::ios_print_provider::IosPrintProvider::new(self.view.clone()));
            return Some(Rc::new(provider));
        }

        // The password AutoFill with the `autofill` feature only: this arm names the autofill, so
        // an application built without the feature links none of it.
        #[cfg(feature = "autofill")]
        if feature_type == TypeId::of::<dyn ferroui_base::platform::IAutofillImpl>() {
            let autofill = self
                .autofill
                .get_or_init(|| Rc::new(crate::ios_autofill::IosAutofill::new(self.view.clone())))
                .clone();
            let autofill: Rc<dyn ferroui_base::platform::IAutofillImpl> = autofill;
            return Some(Rc::new(autofill));
        }

        // The passkeys of AuthenticationServices (#1821), made for each request of the feature; with
        // the `passkeys` feature only: this arm names the passkeys, so an application built
        // without the feature links none of it.
        #[cfg(feature = "passkeys")]
        if feature_type == TypeId::of::<dyn ferroui_base::platform::ICredentialImpl>() {
            let credentials: Rc<dyn ferroui_base::platform::ICredentialImpl> =
                Rc::new(crate::ios_credentials::IosCredentials::new(self.view.clone()));
            return Some(Rc::new(credentials));
        }

        None
    }
}

impl ITopLevelImpl for TopLevelImpl {
    fn desktop_scaling(&self) -> f64 {
        self.render_scaling()
    }

    fn handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        // The reference creates the handle with the top-level. A handle
        // retains its view, and the view holds its top-level, so the port
        // makes the handle when it is asked for.
        let view: Retained<UIView> = Retained::into_super(self.view()?);
        Some(Rc::new(UIViewControlHandle::new(view)))
    }

    fn client_size(&self) -> Size {
        match self.view() {
            Some(view) => {
                let bounds = view.bounds();
                Size::new(bounds.size.width, bounds.size.height)
            }
            None => Size::default(),
        }
    }

    fn render_scaling(&self) -> f64 {
        self.view().map_or(1.0, |view| view.contentScaleFactor())
    }

    fn surfaces(&self) -> Vec<Arc<dyn IPlatformRenderSurface>> {
        self.surfaces.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn render_surfaces(&self) -> Arc<dyn Fn() -> Vec<Arc<dyn IPlatformRenderSurface>> + Send + Sync> {
        let surfaces = self.surfaces.clone();
        Arc::new(move || surfaces.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }

    fn compositor(&self) -> Option<Rc<Compositor>> {
        match Platform::compositor() {
            Some(compositor) => Some(compositor),
            None => panic!("iOS backend wasn't initialized. Make sure use_ios was called."),
        }
    }

    fn input(&self) -> Option<Rc<dyn Fn(Rc<dyn IRawInputEventArgs>)>> {
        self.input.borrow().clone()
    }

    fn set_input(&self, value: Option<Rc<dyn Fn(Rc<dyn IRawInputEventArgs>)>>) {
        *self.input.borrow_mut() = value;
    }

    fn paint(&self) -> Option<Rc<dyn Fn(Rect)>> {
        self.paint.borrow().clone()
    }

    fn set_paint(&self, value: Option<Rc<dyn Fn(Rect)>>) {
        *self.paint.borrow_mut() = value;
    }

    fn resized(&self) -> Option<Rc<dyn Fn(Size, WindowResizeReason)>> {
        self.resized.borrow().clone()
    }

    fn set_resized(&self, value: Option<Rc<dyn Fn(Size, WindowResizeReason)>>) {
        *self.resized.borrow_mut() = value;
    }

    fn scaling_changed(&self) -> Option<Rc<dyn Fn(f64)>> {
        self.scaling_changed.borrow().clone()
    }

    fn set_scaling_changed(&self, value: Option<Rc<dyn Fn(f64)>>) {
        *self.scaling_changed.borrow_mut() = value;
    }

    fn transparency_level_changed(&self) -> Option<Rc<dyn Fn(WindowTransparencyLevel)>> {
        self.transparency_level_changed.borrow().clone()
    }

    fn set_transparency_level_changed(&self, value: Option<Rc<dyn Fn(WindowTransparencyLevel)>>) {
        *self.transparency_level_changed.borrow_mut() = value;
    }

    fn set_input_root(&self, input_root: Rc<dyn IInputRoot>) {
        if let Some(view) = self.view() {
            *view.ivars().input_root.borrow_mut() = Some(input_root);
        }
    }

    fn point_to_client(&self, point: PixelPoint) -> Point {
        Point::new(f64::from(point.x), f64::from(point.y))
    }

    fn point_to_screen(&self, point: Point) -> PixelPoint {
        PixelPoint::new(point.x as i32, point.y as i32)
    }

    fn set_cursor(&self, _cursor: Option<Rc<dyn ICursorImpl>>) {
        // no-op
    }

    fn closed(&self) -> Option<Rc<dyn Fn()>> {
        self.closed.borrow().clone()
    }

    fn set_closed(&self, value: Option<Rc<dyn Fn()>>) {
        *self.closed.borrow_mut() = value;
    }

    fn lost_focus(&self) -> Option<Rc<dyn Fn()>> {
        self.lost_focus.borrow().clone()
    }

    fn set_lost_focus(&self, value: Option<Rc<dyn Fn()>>) {
        *self.lost_focus.borrow_mut() = value;
    }

    fn create_popup(&self) -> Option<Rc<dyn IPopupImpl>> {
        // In-window popups
        None
    }

    fn set_transparency_level_hint(&self, _transparency_levels: &[WindowTransparencyLevel]) {
        // No-op
    }

    fn transparency_level(&self) -> WindowTransparencyLevel {
        WindowTransparencyLevel::none()
    }

    fn acrylic_compensation_levels(&self) -> AcrylicPlatformCompensationLevels {
        self.acrylic_compensation_levels
    }

    fn set_frame_theme_variant(&self, theme_variant: Option<PlatformThemeVariant>) {
        // TODO adjust status bar depending on full screen mode.
        let controller = self.view().and_then(|view| view.ivars().controller.borrow().clone());
        if let Some(controller) = controller {
            controller.set_preferred_status_bar_style(match theme_variant {
                Some(PlatformThemeVariant::Light) => StatusBarStyle::DarkContent,
                Some(PlatformThemeVariant::Dark) => StatusBarStyle::LightContent,
                None => StatusBarStyle::Default,
            });
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
