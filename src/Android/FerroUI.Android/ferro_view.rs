//! The view that shows content of the framework in the view hierarchy.
//!
//! The view of the system is a class of the Java layer (`FerroView`, a
//! frame layout), which forwards what the system tells a view; this is the
//! object behind it.

use crate::ferro_access_helper::{FerroAccessHelper, JavaAccessibilityHost, TopLevelAccessView};
use crate::interop::java::{call_int, call_long, call_void, new_object, JavaClass, JavaObject, JavaValue};
use crate::interop::natives::{next_handle, FERRO_ACCESS_HELPER, FERRO_VIEW};
use crate::platform::skia_platform::TopLevelImpl;
use ferroui_accessibility_contracts::IAccessibilityNode;
use ferroui_geometry::PixelPoint;
use ferroui_platform_core::BoxedValue;
use ferroui_windowing_contracts::platform::ITopLevelImpl;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

/// Optional UI host attached to a [`FerroView`] (e.g. `EmbeddableControlRoot` registered by
/// `ferroui-platform-integration::android`).
///
/// Standalone `ferroui-android` consumers do not need to register a view host; they can interact
/// with [`FerroView::top_level_impl`] directly.
pub trait IAndroidViewHost: Any {
    fn invalidate_measure(&self);
    fn start_rendering(&self);
    fn stop_rendering(&self);
    fn content(&self) -> Option<BoxedValue>;
    fn set_content(&self, value: Option<BoxedValue>);
    fn dispose(&self);
    fn as_any(&self) -> &dyn Any;
}

/// Factory invoked when a [`FerroView`] is created to attach an optional UI view host and
/// root accessibility node.
pub type AndroidViewHostFactory =
    Rc<dyn Fn(&Rc<TopLevelImpl>) -> (Rc<dyn IAndroidViewHost>, Option<Rc<dyn IAccessibilityNode>>)>;

ferroui_platform_core::ferro_thread_local! {
    static VIEWS: RefCell<HashMap<i64, Rc<FerroView>>> = RefCell::new(HashMap::new());
    static VIEW_HOST_FACTORY: RefCell<Option<AndroidViewHostFactory>> = const { RefCell::new(None) };
}

/// Registers (or clears) the view host factory used by [`FerroView`] when created.
pub fn register_android_view_host_factory(factory: Option<AndroidViewHostFactory>) {
    VIEW_HOST_FACTORY.with(|slot| *slot.borrow_mut() = factory);
}

/// `View.VISIBLE`.
const VISIBLE: i32 = 0;

pub struct FerroView {
    handle: i64,
    java: JavaObject,
    host: RefCell<Option<Rc<dyn IAndroidViewHost>>>,
    view: Rc<TopLevelImpl>,
    access_helper: Rc<FerroAccessHelper>,

    is_rendering: Cell<bool>,
    surface_created: Cell<bool>,
}

impl FerroView {
    /// Creates a view in `context` (an activity, or another context of the
    /// system).
    pub fn new(context: &JavaObject) -> Rc<FerroView> {
        // The constructor of the Java view creates this object (`native_create`).
        let java = new_object(
            &JavaClass::find(FERRO_VIEW),
            "(Landroid/content/Context;)V",
            &[JavaValue::Object(Some(context))],
        );
        let handle = call_long(&java, "getNativeHandle", "()J", &[]);
        match Self::from_handle(handle) {
            Some(view) => view,
            None => panic!("Unknown error: the initialization of the view has failed."),
        }
    }

    /// The view behind the Java view whose `getNativeHandle()` is `handle`: how a host that
    /// creates the Java view (a platform view of a Flutter application, #1490) reaches it.
    pub fn from_native_handle(handle: i64) -> Option<Rc<FerroView>> {
        Self::from_handle(handle)
    }

    /// The view the Java view with `handle` belongs to.
    pub(crate) fn from_handle(handle: i64) -> Option<Rc<FerroView>> {
        VIEWS.with(|views| views.borrow().get(&handle).cloned())
    }

    /// The constructor of the Java view `java` runs, in `context`: creates
    /// the object of the view and returns its number.
    pub(crate) fn native_create(java: JavaObject, context: JavaObject) -> i64 {
        // `ViewImpl` of the reference: a top-level that raises the lost focus of the
        // top-level when its view loses the focus.
        let view = TopLevelImpl::new(&java, &context, false);
        view.set_focus_change(Some(Rc::new({
            let view = Rc::downgrade(&view);
            move |has_focus: bool| {
                if !has_focus {
                    let lost_focus = view.upgrade().and_then(|view| view.lost_focus());
                    if let Some(lost_focus) = lost_focus {
                        lost_focus();
                    }
                }
            }
        })));

        if let Some(surface_view) = view.view() {
            call_void(&java, "addView", "(Landroid/view/View;)V", &[JavaValue::Object(Some(&surface_view))]);
        }

        let (host, root_node) = VIEW_HOST_FACTORY
            .with(|slot| slot.borrow().clone())
            .map(|factory| {
                let (host, root_node) = factory(&view);
                (Some(host), root_node)
            })
            .unwrap_or((None, None));

        // The transparent background and the first configuration follow in the constructor
        // of the Java view, once this function has returned the number of the object.

        let handle = next_handle();

        // The access helper of the view, over the accessibility root of the top-level, and its
        // Java side as the accessibility delegate of the Java view.
        let java_access_helper = new_object(
            &JavaClass::find(FERRO_ACCESS_HELPER),
            "(Lorg/ferroui/android/FerroView;J)V",
            &[JavaValue::Object(Some(&java)), JavaValue::Long(handle)],
        )
        .to_global();
        let access_helper = FerroAccessHelper::new(
            Rc::new(TopLevelAccessView::new(Rc::downgrade(&view))),
            Rc::new(JavaAccessibilityHost::new(java_access_helper.clone())),
            root_node,
        );
        view.set_access_helper(Rc::downgrade(&access_helper));
        call_void(
            &java,
            "setAccessibilityDelegate",
            "(Landroid/view/View$AccessibilityDelegate;)V",
            &[JavaValue::Object(Some(&java_access_helper))],
        );

        let this = Rc::new(FerroView {
            handle,
            java,
            host: RefCell::new(host),
            view,
            access_helper,
            is_rendering: Cell::new(false),
            surface_created: Cell::new(false),
        });

        if let Some(internal_view) = this.view.internal_view() {
            let weak: Weak<FerroView> = Rc::downgrade(&this);
            internal_view.surface_window_created(Rc::new({
                let weak = weak.clone();
                move || {
                    if let Some(this) = weak.upgrade() {
                        this.internal_view_surface_window_created();
                    }
                }
            }));
            internal_view.surface_window_destroyed(Rc::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.internal_view_surface_window_destroyed();
                }
            }));
        }

        VIEWS.with(|views| views.borrow_mut().insert(handle, this));
        handle
    }

    fn internal_view_surface_window_created(&self) {
        self.surface_created.set(true);

        if call_int(&self.java, "getVisibility", "()I", &[]) == VISIBLE {
            self.on_visibility_changed(true);

            let host = self.host.borrow().clone();
            if let Some(host) = host {
                host.invalidate_measure();
            }
            call_void(&self.java, "invalidate", "()V", &[]);
        }
    }

    fn internal_view_surface_window_destroyed(&self) {
        self.on_visibility_changed(false);
        self.surface_created.set(false);
    }

    /// The Java view.
    pub fn java_object(&self) -> &JavaObject {
        &self.java
    }

    /// The platform top-level implementation backing this view.
    pub fn top_level_impl(&self) -> &Rc<TopLevelImpl> {
        &self.view
    }

    /// The attached UI view host, if a host factory was registered.
    pub fn view_host(&self) -> Option<Rc<dyn IAndroidViewHost>> {
        self.host.borrow().clone()
    }

    /// The accessibility helper backing this view.
    pub fn access_helper(&self) -> &Rc<FerroAccessHelper> {
        &self.access_helper
    }

    /// The number of the virtual view that stands for an accessibility node in the
    /// accessibility tree of the view.
    pub fn accessibility_virtual_view_id_for_node(&self, node: &Rc<dyn IAccessibilityNode>) -> i32 {
        self.access_helper.get_or_create_node_info_providers_from_node(node)
    }

    /// The content of the view.
    pub fn content(&self) -> Option<BoxedValue> {
        self.host.borrow().as_ref().and_then(|host| host.content())
    }

    /// Sets the content of the view.
    pub fn set_content(&self, value: Option<BoxedValue>) {
        let host = self.host.borrow().clone();
        if let Some(host) = host {
            host.set_content(value);
        }
    }

    /// Releases the top-level of the view. The view cannot be used
    /// afterwards.
    pub fn dispose(&self) {
        self.on_visibility_changed(false);
        self.surface_created.set(false);
        let host = self.host.borrow_mut().take();
        if let Some(host) = host {
            host.dispose();
        } else {
            ferroui_platform_core::IDisposable::dispose(&*self.view);
        }
        let removed = VIEWS.with(|views| views.borrow_mut().remove(&self.handle));
        drop(removed);
    }

    pub(crate) fn on_visibility_changed(&self, is_visible: bool) {
        let host = self.host.borrow().clone();
        if !self.surface_created.get() {
            return;
        }

        if is_visible && !self.is_rendering.get() {
            self.is_rendering.set(true);
            if let Some(host) = host {
                host.start_rendering();
            }

            if let Some(insets_manager) = self.view.insets_manager() {
                insets_manager.apply_status_bar_state();
            }
        } else if !is_visible && self.is_rendering.get() {
            self.is_rendering.set(false);
            if let Some(host) = host {
                host.stop_rendering();
            }
        }
    }

    /// The configuration of the view changed, or the view was attached to
    /// its window. `night` is whether the configuration is in night mode.
    pub(crate) fn send_configuration_changed(&self, has_configuration: bool, night: bool) {
        if let Some(insets_manager) = self.view.insets_manager() {
            insets_manager.set_default_system_light_mode(!(has_configuration && night));
        }
        if has_configuration {
            self.view.screens().on_changed();
        }
    }

    /// The layout of the view tree changed (`GlobalLayoutListener` of the
    /// activity in the reference).
    pub(crate) fn on_global_layout(&self) {
        self.view.resize(ITopLevelImpl::client_size(&*self.view));
    }

    /// The view was laid out at a position on the screen, in pixels.
    pub(crate) fn on_location_on_screen(&self, x: i32, y: i32) {
        self.view.set_position_on_screen(PixelPoint::new(x, y));
    }
}
