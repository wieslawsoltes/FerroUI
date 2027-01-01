//! WinUI's `Frame` (`dxaml/xcp/dxaml/lib/Frame_Partial.cpp`, `NavigationHistory.cpp` and
//! `NavigationCache.cpp` of microsoft-ui-xaml, commit `7e4b0c2096be402f51cc8f7d203ebf67cff183d0`;
//! MIT, Copyright (c) Microsoft Corporation, see NOTICE.md).

use crate::navigation::{
    NavigationTransitionInfo,
    FrameNavigationOptions, NavigatingCancelEventArgs, NavigationCacheMode, NavigationError, NavigationEventArgs,
    NavigationFailedEventArgs, NavigationMode, NavigationStack, PageStackEntry,
};
use crate::back_navigation::{BackNavigation, BackNavigationHandler};
use crate::primitives::TemplatedControlImpl;
use crate::{ContentControl, ContentControlImpl, Control, ControlImpl, FramePage, PageType};
use ferroui_base::layout::LayoutableImplExt;
use ferroui_base::media::MediaContext;
use ferroui_base::numerics::Vector3;
use ferroui_base::platform::{BackGestureEdge, BackGestureEventArgs, BackGestureTransition};
use ferroui_base::rendering::composition::ElementComposition;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{Rect, Size, StyledElement, Vector3D, Vector3Transition, VisualImplExt, VisualTreeAttachmentEventArgs};
use std::time::Duration;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::data::BindingPriority;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::logging::{LogArea, LogEventLevel, Logger};
use ferroui_base::metadata::{into_markup_value, MarkupDelegate};
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::threading::CancellationToken;
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, ferro_properties, instantiate, BoxedValue, DirectProperty,
    FerroObjectImpl, FerroObjectImplExt, FerroProperty, Ref, StyledElementImpl, StyledProperty, Visual, VisualImpl,
};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

/// Creates the pages of a type for a [`Frame`] (`Frame::register_page_factory`), with a recoverable
/// error, in place of the default constructor of the type.
pub type PageFactory = dyn Fn() -> Result<Ref<FramePage>, NavigationError>;

/// The cache size of WinUI's frame (`Frame::InitialTransientCacheSize`).
const INITIAL_TRANSIENT_CACHE_SIZE: i32 = 10;

/// A content control that navigates between pages of the WinUI model (WinUI's `Frame`): it shows a
/// [`FramePage`] of the type of a navigation and keeps a journal of the pages it showed (the back
/// and the forward stack) and a cache of pages (`CacheSize`, `FramePage::navigation_cache_mode`).
///
/// A navigation is synchronous: `navigate`, `go_back` and `go_forward` raise `Navigating`, which
/// can cancel it, call the callbacks of the old and the new page, raise `Navigated`, and return; a
/// navigation requested by one of those handlers while the frame navigates is ignored. The type
/// of a page is a [`PageType`] (`PageType::of::<MyPage>()`, WinUI's `TypeName`); a page is created
/// by the page factory registered for its type (`register_page_factory`) or by the default
/// constructor the page type carries. The upstream pages (`Page`, `NavigationPage`) are another model;
/// docs/porting/winui-controls.md, section 7, compares them.
///
/// The WinUI theme has the template (WinUI's `Frame` style of `generic.xaml`); the Fluent and Simple
/// themes have none. A navigation plays a [`NavigationTransitionInfo`] when it is asked for
/// ([`navigate_with_transition`](Self::navigate_with_transition)). Missing
/// (docs/porting/winui-controls.md, section 10.4): `ContentTransitions`, `GetNavigationState`
/// and `SetNavigationState`.
#[repr(C)]
pub struct Frame {
    base: ContentControl,
    back_stack: NavigationStack,
    forward_stack: NavigationStack,
    current: RefCell<Option<Ref<PageStackEntry>>>,
    pending: RefCell<Option<Ref<PageStackEntry>>>,
    in_navigate: Cell<bool>,
    committing: Cell<bool>,
    can_go_back: Cell<bool>,
    can_go_forward: Cell<bool>,
    back_stack_depth: Cell<i32>,
    source_page_type: Cell<Option<PageType>>,
    cache_size: Cell<i32>,
    factories: RefCell<HashMap<PageType, Rc<PageFactory>>>,
    permanent: RefCell<HashMap<PageType, Ref<FramePage>>>,
    transient: RefCell<VecDeque<(PageType, Ref<FramePage>)>>,
    navigating: HandlerList<dyn Fn(&NavigatingCancelEventArgs)>,
    navigated: HandlerList<dyn Fn(&NavigationEventArgs)>,
    navigation_stopped: HandlerList<dyn Fn(&NavigationEventArgs)>,
    navigation_failed: HandlerList<dyn Fn(&NavigationFailedEventArgs)>,
    /// Stops the transition that is playing when the next navigation starts.
    transition_cancellation: RefCell<Option<CancellationToken>>,
    /// The transition the last navigation played (the tests read it).
    last_transition: Cell<Option<NavigationTransitionInfo>>,
    /// The back gesture of the platform the frame follows (#1824).
    back_gesture: RefCell<BackGestureState>,
}

ferro_class!(Frame: ContentControl);
ferro_class_info!(Frame {
    new: Frame::new,
    markup: {
        namespace: "FerroUI.Controls",
        content: Content,
        properties: [
            BackStack: NavigationStack { get: Frame::back_stack },
            ForwardStack: NavigationStack { get: Frame::forward_stack },
            SourcePageType: Option<PageType> {
                get: Frame::source_page_type,
                set: |frame: &Ref<Frame>, value: Option<PageType>| frame.set_source_page_type_or_log(value)
            },
        ],
        methods: [
            try fn Navigate(PageType) -> bool => |frame: &Ref<Frame>, ty: PageType| frame.navigate(ty, None),
            try fn Navigate(PageType, Option<BoxedValue>) -> bool => |frame: &Ref<Frame>, ty: PageType, parameter: Option<BoxedValue>| frame.navigate(ty, parameter),
            try fn NavigateToType(PageType, Option<BoxedValue>, FrameNavigationOptions) -> bool => |frame: &Ref<Frame>, ty: PageType, parameter: Option<BoxedValue>, options: FrameNavigationOptions| frame.navigate_to_type(ty, parameter, &options),
            try fn GoBack() => Frame::go_back,
            try fn GoForward() => Frame::go_forward,
        ],
        events: [
            Navigating(Option<BoxedValue>, NavigatingCancelEventArgs) => |this: &Ref<Frame>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.navigating(move |args| { handler.invoke(&[into_markup_value(weak.upgrade()), into_markup_value(args.clone())]); })
            },
            Navigated(Option<BoxedValue>, NavigationEventArgs) => |this: &Ref<Frame>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.navigated(move |args| { handler.invoke(&[into_markup_value(weak.upgrade()), into_markup_value(args.clone())]); })
            },
            NavigationStopped(Option<BoxedValue>, NavigationEventArgs) => |this: &Ref<Frame>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.navigation_stopped(move |args| { handler.invoke(&[into_markup_value(weak.upgrade()), into_markup_value(args.clone())]); })
            },
            NavigationFailed(Option<BoxedValue>, NavigationFailedEventArgs) => |this: &Ref<Frame>, handler: MarkupDelegate| {
                let weak = this.downgrade();
                this.navigation_failed(move |args| { handler.invoke(&[into_markup_value(weak.upgrade()), into_markup_value(args.clone())]); })
            },
        ],
    },
});
ferro_impl_classes!(Frame: StyledElementImpl, InteractiveImpl, InputElementImpl, ControlImpl, TemplatedControlImpl, ContentControlImpl);

#[ferroui_base::ferro_override]
impl VisualImpl for Frame {
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        BackNavigation::register(this, &FrameBackNavigation);
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        this.finish_back_gesture();
        Self::parent_on_detached_from_visual_tree(this, e);
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for Frame {
    fn measure_override(this: &Self, available_size: Size) -> Size {
        let size = Self::parent_measure_override(this, available_size);
        for page in this.back_gesture_pages() {
            page.measure(available_size);
        }
        size
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let size = Self::parent_arrange_override(this, final_size);
        let pages = this.back_gesture_pages();
        if !pages.is_empty() {
            // The pages of the gesture take the place of the page the frame shows.
            let frame = this.to_ref().upcast::<Visual>();
            let place = this
                .presenter()
                .and_then(|presenter| {
                    let transform = presenter.transform_to_visual(&frame)?;
                    Some(Rect::from_size(presenter.bounds().size()).transform_to_aabb(transform))
                })
                .unwrap_or_else(|| Rect::from_size(final_size));
            for page in pages {
                page.arrange(place);
            }
        }
        size
    }
}

#[ferroui_base::ferro_override]
impl FerroObjectImpl for Frame {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        this.back_stack.attach(&this.to_ref());
        this.forward_stack.attach(&this.to_ref());
    }
}

ferro_properties! {
    impl Frame {
        /// Defines the `CanGoBack` property: whether the back stack has an entry (read-only).
        pub fn can_go_back_property() -> DirectProperty<Frame, bool> {
            FerroProperty::register_direct::<Frame, _>("CanGoBack", Frame::can_go_back, None, false)
        }
        /// Defines the `CanGoForward` property: whether the forward stack has an entry (read-only).
        pub fn can_go_forward_property() -> DirectProperty<Frame, bool> {
            FerroProperty::register_direct::<Frame, _>("CanGoForward", Frame::can_go_forward, None, false)
        }
        /// Defines the `BackStackDepth` property: the number of entries of the back stack (read-only).
        pub fn back_stack_depth_property() -> DirectProperty<Frame, i32> {
            FerroProperty::register_direct::<Frame, _>("BackStackDepth", Frame::back_stack_depth, None, 0)
        }
        /// Defines the `SourcePageType` property: the type of the page of the last navigation; setting
        /// it navigates to a page of the type. An invalid value is logged and ignored (WinUI's setter
        /// fails with the error of `Navigate`).
        pub fn source_page_type_property() -> DirectProperty<Frame, Option<PageType>> {
            FerroProperty::register_direct::<Frame, _>(
                "SourcePageType",
                Frame::source_page_type,
                Some(|frame, value| frame.set_source_page_type_or_log(value)),
                None,
            )
        }
        /// Defines the `CurrentSourcePageType` property: the type of the page the frame shows (read-only).
        pub fn current_source_page_type_property() -> DirectProperty<Frame, Option<PageType>> {
            FerroProperty::register_direct::<Frame, _>("CurrentSourcePageType", Frame::current_source_page_type, None, None)
        }
        /// Defines the `CacheSize` property: the number of pages of the cache mode `Enabled` the frame
        /// keeps, 10 by default. A negative value is coerced to 0 and logged.
        pub fn cache_size_property() -> DirectProperty<Frame, i32> {
            FerroProperty::register_direct::<Frame, _>(
                "CacheSize",
                Frame::cache_size,
                Some(|frame, value| frame.set_cache_size_or_log(value)),
                INITIAL_TRANSIENT_CACHE_SIZE,
            )
        }
        /// Defines the `IsNavigationStackEnabled` property: whether navigations are recorded in the
        /// journal. `true` by default.
        pub fn is_navigation_stack_enabled_property() -> StyledProperty<bool> {
            FerroProperty::register::<Frame, _>("IsNavigationStackEnabled", true)
        }
    }
}

/// Releases the navigation guard, also when an application callback unwinds.
struct NavigationGuard<'a>(&'a Frame);

impl Drop for NavigationGuard<'_> {
    fn drop(&mut self) {
        self.0.pending.borrow_mut().take();
        self.0.committing.set(false);
        self.0.in_navigate.set(false);
    }
}

/// Logs a value of a property of the frame that the frame does not take.
fn log_invalid(message: &str) {
    if let Some(logger) = Logger::try_get(LogEventLevel::Warning, LogArea::CONTROL) {
        logger.log(None, message);
    }
}

impl Frame {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: ContentControl::construct(),
            back_stack: NavigationStack::new(),
            forward_stack: NavigationStack::new(),
            current: RefCell::new(None),
            pending: RefCell::new(None),
            in_navigate: Cell::new(false),
            transition_cancellation: RefCell::new(None),
            last_transition: Cell::new(None),
            back_gesture: RefCell::new(BackGestureState::Idle),
            committing: Cell::new(false),
            can_go_back: Cell::new(false),
            can_go_forward: Cell::new(false),
            back_stack_depth: Cell::new(0),
            source_page_type: Cell::new(None),
            cache_size: Cell::new(INITIAL_TRANSIENT_CACHE_SIZE),
            factories: RefCell::new(HashMap::new()),
            permanent: RefCell::new(HashMap::new()),
            transient: RefCell::new(VecDeque::new()),
            navigating: HandlerList::new(),
            navigated: HandlerList::new(),
            navigation_stopped: HandlerList::new(),
            navigation_failed: HandlerList::new(),
        }
    }

    /// Creates a frame with an empty journal.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Gets the back stack (live; clones are the same list).
    pub fn back_stack(&self) -> NavigationStack {
        self.back_stack.clone()
    }

    /// Gets the forward stack (live; clones are the same list).
    pub fn forward_stack(&self) -> NavigationStack {
        self.forward_stack.clone()
    }

    /// Gets whether the back stack has an entry.
    pub fn can_go_back(&self) -> bool {
        self.can_go_back.get()
    }

    /// Gets whether the forward stack has an entry.
    pub fn can_go_forward(&self) -> bool {
        self.can_go_forward.get()
    }

    /// Gets the number of entries of the back stack.
    pub fn back_stack_depth(&self) -> i32 {
        self.back_stack_depth.get()
    }

    /// Gets the type of the page of the last navigation recorded in the journal.
    pub fn source_page_type(&self) -> Option<PageType> {
        self.source_page_type.get()
    }

    /// Gets the type of the page the frame shows, as recorded in the journal.
    pub fn current_source_page_type(&self) -> Option<PageType> {
        self.source_page_type.get()
    }

    /// Gets the number of pages of the cache mode `Enabled` the frame keeps.
    pub fn cache_size(&self) -> i32 {
        self.cache_size.get()
    }

    /// Gets whether navigations are recorded in the journal.
    pub fn is_navigation_stack_enabled(&self) -> bool {
        self.get_value(Self::is_navigation_stack_enabled_property())
    }

    /// Sets whether navigations are recorded in the journal.
    pub fn set_is_navigation_stack_enabled(&self, value: bool) {
        self.set_value(Self::is_navigation_stack_enabled_property(), value);
    }

    /// Gets the page the frame shows.
    pub fn current_page(&self) -> Option<Ref<FramePage>> {
        self.content().and_then(|content| ValueTypes::as_object(&*content)).and_then(|object| object.cast::<FramePage>())
    }

    /// Sets the number of pages of the cache mode `Enabled` the frame keeps, and drops the least
    /// recently shown pages beyond it (`NavigationCache::ChangeTransientCacheSize`). A negative size
    /// is an error and changes nothing.
    pub fn set_cache_size(&self, value: i32) -> Result<(), NavigationError> {
        if value < 0 {
            return Err(NavigationError::InvalidCacheSize(value));
        }
        // The pages dropped from the cache may run code when they are dropped: drop them outside
        // the borrow of the cache.
        let evicted = {
            let mut cache = self.transient.borrow_mut();
            let count = cache.len().saturating_sub(value as usize);
            cache.drain(..count).collect::<Vec<_>>()
        };
        self.set_and_raise_cell(Self::cache_size_property(), &self.cache_size, value);
        drop(evicted);
        Ok(())
    }

    /// The setter of the property `CacheSize` (markup, bindings, styles): WinUI reads the size as
    /// an unsigned number, so a negative size is an unbounded cache there; a value from markup must
    /// not end the application, so a negative size is coerced to 0 and logged.
    fn set_cache_size_or_log(&self, value: i32) {
        if value < 0 {
            log_invalid(&format!("Frame.CacheSize must be 0 or more; {value} is coerced to 0."));
        }
        // A size of 0 or more is always accepted.
        let _ = self.set_cache_size(value.max(0));
    }

    /// Navigates to a page of `value` unless the frame shows a page of it already. `None` is an
    /// error, as in WinUI's `Navigate`. Rust callers get the error; the property setter logs it.
    pub fn set_source_page_type(&self, value: Option<PageType>) -> Result<bool, NavigationError> {
        match value {
            Some(ty) if self.source_page_type() == Some(ty) => Ok(true),
            Some(ty) => self.navigate(ty, None),
            None => Err(NavigationError::MissingSourcePageType),
        }
    }

    /// The setter of the property `SourcePageType`: an invalid type or a failed navigation is
    /// logged, where WinUI's setter fails with the error of `Navigate`.
    fn set_source_page_type_or_log(&self, value: Option<PageType>) {
        if let Err(error) = self.set_source_page_type(value) {
            log_invalid(&format!("Frame.SourcePageType: {error}"));
        }
    }

    /// Registers how the frame creates the pages of `source_page_type`, in place of the default
    /// constructor of the type. Pages already in the cache stay there.
    pub fn register_page_factory(
        &self,
        source_page_type: impl Into<PageType>,
        factory: Rc<PageFactory>,
    ) -> Result<(), NavigationError> {
        let source_page_type = source_page_type.into();
        source_page_type.check_page()?;
        let previous = self.factories.borrow_mut().insert(source_page_type, factory);
        drop(previous);
        Ok(())
    }

    /// Removes the page factory of `source_page_type`; returns whether there was one.
    pub fn unregister_page_factory(&self, source_page_type: impl Into<PageType>) -> bool {
        let removed = self.factories.borrow_mut().remove(&source_page_type.into());
        removed.is_some()
    }

    /// Navigates to a page of `source_page_type` with `parameter` (WinUI's `Navigate`), for
    /// example `frame.navigate(PageType::of::<SettingsPage>(), None)`.
    ///
    /// `Ok(true)` when the request was taken, also when a handler cancelled it, as WinUI's
    /// `Navigate` returns; `Ok(false)` for a request made during a navigation and for a failure a
    /// `NavigationFailed` handler handled; the error of a failure no handler handled.
    ///
    /// A `&'static TypeInfo` converts to a [`PageType`] that creates the page by reflection, as
    /// before 0.5.
    pub fn navigate(&self, source_page_type: impl Into<PageType>, parameter: Option<BoxedValue>) -> Result<bool, NavigationError> {
        self.navigate_to_type(source_page_type, parameter, &FrameNavigationOptions::default())
    }

    /// Navigates to a page of `source_page_type` with `parameter` and `options` (WinUI's
    /// `NavigateToType`); returns as [`navigate`](Self::navigate).
    pub fn navigate_to_type(
        &self,
        source_page_type: impl Into<PageType>,
        parameter: Option<BoxedValue>,
        options: &FrameNavigationOptions,
    ) -> Result<bool, NavigationError> {
        let source_page_type = source_page_type.into();
        if self.in_navigate.replace(true) {
            return Ok(false);
        }
        let _guard = NavigationGuard(self);
        let entry = PageStackEntry::new(source_page_type, parameter);
        entry.set_frame(Some(&self.to_ref()));
        self.perform_navigation(entry, NavigationMode::New, options.is_navigation_stack_enabled())
    }

    /// Navigates to a page of `source_page_type` and brings it in with `transition` (WinUI's
    /// `Navigate(Type, Object, NavigationTransitionInfo)`); returns as
    /// [`navigate`](Self::navigate). Going back from the page plays the transition reversed.
    pub fn navigate_with_transition(
        &self,
        source_page_type: impl Into<PageType>,
        parameter: Option<BoxedValue>,
        transition: NavigationTransitionInfo,
    ) -> Result<bool, NavigationError> {
        let source_page_type = source_page_type.into();
        if self.in_navigate.replace(true) {
            return Ok(false);
        }
        let _guard = NavigationGuard(self);
        let entry = PageStackEntry::new(source_page_type, parameter);
        entry.set_frame(Some(&self.to_ref()));
        entry.set_navigation_transition_info(Some(transition));
        self.perform_navigation(entry, NavigationMode::New, true)
    }

    /// The transition of a navigation to `entry`: its own, or the reverse of the one of the
    /// entry that is left when going back.
    fn transition_of(&self, entry: &Ref<PageStackEntry>, mode: NavigationMode) -> Option<NavigationTransitionInfo> {
        match mode {
            NavigationMode::Back => self
                .current
                .borrow()
                .as_ref()
                .and_then(|current| current.navigation_transition_info())
                .map(NavigationTransitionInfo::reversed),
            _ => entry.navigation_transition_info(),
        }
    }

    /// Stops the transition that is playing and plays `transition` on `page`.
    fn play_transition(&self, page: &Ref<FramePage>, transition: Option<NavigationTransitionInfo>) {
        if let Some(previous) = self.transition_cancellation.borrow_mut().take() {
            previous.cancel();
        }
        let transition = transition.filter(|info| *info != NavigationTransitionInfo::Suppress);
        self.last_transition.set(transition);
        if let Some(transition) = transition {
            let cancellation = CancellationToken::new();
            *self.transition_cancellation.borrow_mut() = Some(cancellation.clone());
            transition.run(&page.clone().upcast::<Visual>(), cancellation);
        }
    }

    #[cfg(test)]
    pub(crate) fn last_transition(&self) -> Option<NavigationTransitionInfo> {
        self.last_transition.get()
    }

    /// Navigates to the newest entry of the back stack (WinUI's `GoBack`).
    pub fn go_back(&self) -> Result<(), NavigationError> {
        if self.in_navigate.replace(true) {
            return Ok(());
        }
        let _guard = NavigationGuard(self);
        let entry = self
            .back_stack
            .count()
            .checked_sub(1)
            .and_then(|index| self.back_stack.get(index))
            .ok_or(NavigationError::NoBackEntry)?;
        self.perform_navigation(entry, NavigationMode::Back, true).map(|_| ())
    }

    /// Navigates to the newest entry of the forward stack (WinUI's `GoForward`).
    pub fn go_forward(&self) -> Result<(), NavigationError> {
        if self.in_navigate.replace(true) {
            return Ok(());
        }
        let _guard = NavigationGuard(self);
        let entry = self
            .forward_stack
            .count()
            .checked_sub(1)
            .and_then(|index| self.forward_stack.get(index))
            .ok_or(NavigationError::NoForwardEntry)?;
        self.perform_navigation(entry, NavigationMode::Forward, true).map(|_| ())
    }

    /// `Frame::NavigateImpl` and `NavigateWithTransitionInfo`: `Navigating`, the page's
    /// `OnNavigatingFrom`, the page from the cache or a new one, the content, the journal,
    /// `Navigated`, the old page's `OnNavigatedFrom` and the new page's `OnNavigatedTo`.
    fn perform_navigation(
        &self,
        entry: Ref<PageStackEntry>,
        mode: NavigationMode,
        stack_enabled: bool,
    ) -> Result<bool, NavigationError> {
        // Another navigation ends the back gesture at once; going back to the page it shows
        // commits it.
        if !self.is_back_preview_of(&entry, mode) {
            self.finish_back_gesture();
        }
        *self.pending.borrow_mut() = Some(entry.clone());
        let cancel = NavigatingCancelEventArgs::new(mode, &entry);
        for (_, handler) in self.navigating.snapshot().iter() {
            handler(&cancel);
        }
        let old_page = self.current_page();
        if !cancel.cancel() {
            if let Some(page) = &old_page {
                page.on_navigating_from(&cancel);
            }
        }
        if cancel.cancel() {
            let args = NavigationEventArgs::new(None, mode, &entry);
            for (_, handler) in self.navigation_stopped.snapshot().iter() {
                handler(&args);
            }
            return Ok(true);
        }
        let preview = if mode == NavigationMode::Back { self.take_back_preview(&entry) } else { None };
        let page = match &preview {
            Some(preview) => {
                self.remove_back_gesture_page(&preview.page);
                Ok(preview.page.clone())
            }
            None => self.get_page(entry.source_page_type()),
        };
        let page = match page {
            Ok(page) => page,
            Err(error) => {
                let args = NavigationFailedEventArgs::new(entry.source_page_type(), error.clone());
                for (_, handler) in self.navigation_failed.snapshot().iter() {
                    handler(&args);
                }
                return if args.handled() { Ok(false) } else { Err(error) };
            }
        };
        // A back that completes a gesture finishes the gesture's own transition.
        let transition = if preview.is_some() { None } else { self.transition_of(&entry, mode) };
        page.prepare(&self.to_ref(), entry.source_page_type());
        self.set_content(Some(Control::boxed(page.clone())));
        self.play_transition(&page, transition);
        if let Some(preview) = preview {
            self.commit_back_preview(&preview);
        }
        if self.is_navigation_stack_enabled() && stack_enabled {
            self.commit(&entry, mode);
        }
        // A navigation outside the journal changes neither the source type nor the current entry.
        self.pending.borrow_mut().take();
        let args = NavigationEventArgs::new(Some(page.clone()), mode, &entry);
        for (_, handler) in self.navigated.snapshot().iter() {
            handler(&args);
        }
        if let Some(old_page) = old_page {
            old_page.on_navigated_from(&args);
        }
        page.on_navigated_to(&args);
        Ok(true)
    }

    /// `NavigationHistory::CommitNavigation`: the old entry goes to the back stack (a new or a
    /// forward navigation) or to the forward stack (a back navigation).
    fn commit(&self, entry: &Ref<PageStackEntry>, mode: NavigationMode) {
        self.committing.set(true);
        let old = self.current.replace(Some(entry.clone()));
        let (back, forward) = match mode {
            NavigationMode::New => (self.back_stack.count() + usize::from(old.is_some()), 0),
            NavigationMode::Back => {
                (self.back_stack.count().saturating_sub(1), self.forward_stack.count() + usize::from(old.is_some()))
            }
            NavigationMode::Forward => {
                (self.back_stack.count() + usize::from(old.is_some()), self.forward_stack.count().saturating_sub(1))
            }
            NavigationMode::Refresh => (self.back_stack.count(), self.forward_stack.count()),
        };
        self.set_flags(back, forward);
        self.set_source_type(Some(entry.source_page_type()));
        match mode {
            NavigationMode::New => {
                if let Some(old) = old {
                    self.back_stack.push_internal(old);
                }
                self.forward_stack.clear_internal();
            }
            NavigationMode::Back => {
                if let Some(old) = old {
                    self.forward_stack.push_internal(old);
                }
                self.back_stack.pop_internal();
            }
            NavigationMode::Forward => {
                if let Some(old) = old {
                    self.back_stack.push_internal(old);
                }
                self.forward_stack.pop_internal();
            }
            NavigationMode::Refresh => {}
        }
        self.committing.set(false);
    }

    /// `NavigationCache::GetContent`: the cached page of the type, or a new one from the factory
    /// or the default constructor of the page type, cached by its cache mode.
    fn get_page(&self, ty: PageType) -> Result<Ref<FramePage>, NavigationError> {
        ty.check_page()?;
        if let Some(page) = self.permanent.borrow().get(&ty).cloned() {
            return Ok(page);
        }
        {
            let mut cache = self.transient.borrow_mut();
            if let Some(index) = cache.iter().position(|(key, _)| *key == ty) {
                if let Some(cached) = cache.remove(index) {
                    let page = cached.1.clone();
                    cache.push_back(cached);
                    return Ok(page);
                }
            }
        }
        let factory = self.factories.borrow().get(&ty).cloned();
        let page = match factory {
            Some(factory) => factory()?,
            None => ty.create()?,
        };
        if !ty.is_assignable_from(page.get_type()) {
            return Err(NavigationError::FactoryTypeMismatch {
                expected: ty.display_name(),
                actual: page.get_type().full_name(),
            });
        }
        // The cache admits pages of the modes Required and Enabled only while CacheSize is not 0;
        // a Required page already admitted stays when the size goes down to 0.
        if self.cache_size() > 0 {
            match page.navigation_cache_mode() {
                NavigationCacheMode::Required => {
                    self.permanent.borrow_mut().insert(ty, page.clone());
                }
                NavigationCacheMode::Enabled => {
                    let removed = {
                        let mut cache = self.transient.borrow_mut();
                        let removed =
                            if cache.len() >= self.cache_size() as usize { cache.pop_front() } else { None };
                        cache.push_back((ty, page.clone()));
                        removed
                    };
                    drop(removed);
                }
                NavigationCacheMode::Disabled => {}
            }
        }
        Ok(page)
    }

    pub(crate) fn remove_cached_page(&self, ty: PageType) {
        let permanent = self.permanent.borrow_mut().remove(&ty);
        let transient = {
            let mut cache = self.transient.borrow_mut();
            cache.iter().position(|(key, _)| *key == ty).and_then(|index| cache.remove(index))
        };
        drop((permanent, transient));
    }

    pub(crate) fn is_navigation_pending(&self) -> bool {
        self.pending.borrow().is_some()
    }

    pub(crate) fn retains_entry(&self, entry: &PageStackEntry) -> bool {
        let entry = entry.to_ref();
        self.current.borrow().as_ref() == Some(&entry)
            || self.pending.borrow().as_ref() == Some(&entry)
            || self.back_stack.snapshot().contains(&entry)
            || self.forward_stack.snapshot().contains(&entry)
    }

    pub(crate) fn history_changed(&self) {
        if !self.committing.get() {
            self.set_flags(self.back_stack.count(), self.forward_stack.count());
        }
    }

    fn set_flags(&self, back: usize, forward: usize) {
        // The whole state is set before the handlers run: a handler of a change can edit the
        // journal again, and its newer state must not be overwritten or reported as stale.
        let next_back = back > 0;
        let next_forward = forward > 0;
        let next_depth = i32::try_from(back).unwrap_or(i32::MAX);
        let old_back = self.can_go_back.replace(next_back);
        let old_forward = self.can_go_forward.replace(next_forward);
        let old_depth = self.back_stack_depth.replace(next_depth);
        if old_back != next_back {
            self.raise_property_changed(
                Self::can_go_back_property().as_property(),
                Some(&old_back),
                &next_back,
                BindingPriority::LocalValue,
                true,
            );
        }
        if old_forward != next_forward && self.can_go_forward.get() == next_forward {
            self.raise_property_changed(
                Self::can_go_forward_property().as_property(),
                Some(&old_forward),
                &next_forward,
                BindingPriority::LocalValue,
                true,
            );
        }
        if old_depth != next_depth && self.back_stack_depth.get() == next_depth {
            self.raise_property_changed(
                Self::back_stack_depth_property().as_property(),
                Some(&old_depth),
                &next_depth,
                BindingPriority::LocalValue,
                true,
            );
        }
    }

    fn set_source_type(&self, ty: Option<PageType>) {
        let old = self.source_page_type.replace(ty);
        if old != ty {
            self.raise_property_changed(
                Self::source_page_type_property().as_property(),
                Some(&old),
                &ty,
                BindingPriority::LocalValue,
                true,
            );
            self.raise_property_changed(
                Self::current_source_page_type_property().as_property(),
                Some(&old),
                &ty,
                BindingPriority::LocalValue,
                true,
            );
        }
    }

    /// Adds a handler of `Navigating`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the frame.
    pub fn navigating(&self, handler: impl Fn(&NavigatingCancelEventArgs) + 'static) -> Subscription {
        let token = self.navigating.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(frame) = weak.upgrade() {
                frame.navigating.remove(token);
            }
        }))
    }

    /// Adds a handler of `Navigated`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the frame.
    pub fn navigated(&self, handler: impl Fn(&NavigationEventArgs) + 'static) -> Subscription {
        let token = self.navigated.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(frame) = weak.upgrade() {
                frame.navigated.remove(token);
            }
        }))
    }

    /// Adds a handler of `NavigationStopped` (a cancelled navigation). Dropping the returned guard
    /// removes the handler; [`Subscription::detach`] keeps it for the life of the frame.
    pub fn navigation_stopped(&self, handler: impl Fn(&NavigationEventArgs) + 'static) -> Subscription {
        let token = self.navigation_stopped.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(frame) = weak.upgrade() {
                frame.navigation_stopped.remove(token);
            }
        }))
    }

    /// Adds a handler of `NavigationFailed`. Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the frame.
    pub fn navigation_failed(&self, handler: impl Fn(&NavigationFailedEventArgs) + 'static) -> Subscription {
        let token = self.navigation_failed.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(frame) = weak.upgrade() {
                frame.navigation_failed.remove(token);
            }
        }))
    }
}

/// How far behind the page the previous page starts in the slide of a back gesture, as a part
/// of the width (iOS).
const BACK_PARALLAX: f64 = 0.3;
/// How much the page shrinks in the scale and slide of a back gesture (Android: to 90 %).
const BACK_SCALE: f64 = 0.1;
/// The margin of the slide of the scale and slide (Android: the page moves by a twentieth of
/// the width less 8 dp).
const BACK_SHIFT_MARGIN: f64 = 8.0;
/// How long a released back gesture takes to commit or to spring back.
const BACK_RELEASE_DURATION: Duration = Duration::from_millis(250);

/// The back gesture a frame follows.
#[derive(Default)]
enum BackGestureState {
    #[default]
    Idle,
    /// The gesture runs: the previous page is below the current one.
    Preview(Box<BackPreview>),
    /// The gesture was released: the pages animate to their places.
    Release(Rc<BackRelease>),
}

struct BackPreview {
    /// The entry of the back stack the gesture goes back to.
    entry: Ref<PageStackEntry>,
    /// The page of the entry, below the current page.
    page: Ref<FramePage>,
    /// The page the frame shows.
    current: Ref<FramePage>,
    transition: BackGestureTransition,
    /// 1 when the page moves to the right, -1 to the left.
    direction: f64,
    progress: Cell<f64>,
}

struct BackRelease {
    /// The pages whose composition transforms are reset when the animation ends.
    pages: Vec<Ref<FramePage>>,
    /// The pages the frame holds for the animation only, removed when it ends.
    remove: Vec<Ref<FramePage>>,
    timer: RefCell<Option<Subscription>>,
}

/// Where a page goes when a released back gesture animates.
struct BackTarget {
    page: Ref<FramePage>,
    translation: Vector3D,
    scale: Option<Vector3>,
}

/// The back of a frame for its top level (back_navigation.rs).
struct FrameBackNavigation;

impl BackNavigationHandler for FrameBackNavigation {
    fn can_go_back(&self, element: &Control) -> bool {
        element.downcast_ref::<Frame>().is_some_and(|frame| frame.can_go_back() && !frame.in_navigate.get())
    }

    fn go_back(&self, element: &Control) -> bool {
        element.downcast_ref::<Frame>().is_some_and(|frame| frame.go_back().is_ok())
    }

    fn begin_preview(&self, element: &Control, e: &BackGestureEventArgs, transition: BackGestureTransition) -> bool {
        element.downcast_ref::<Frame>().is_some_and(|frame| frame.begin_back_preview(e, transition))
    }

    fn update_preview(&self, element: &Control, e: &BackGestureEventArgs) {
        if let Some(frame) = element.downcast_ref::<Frame>() {
            frame.update_back_preview(e.progress());
        }
    }

    fn cancel_preview(&self, element: &Control) {
        if let Some(frame) = element.downcast_ref::<Frame>() {
            frame.spring_back();
        }
    }

    fn end_preview(&self, element: &Control) {
        if let Some(frame) = element.downcast_ref::<Frame>() {
            frame.spring_back();
        }
    }
}

/// The back gesture of the platform (#1824): while it runs the previous page is below the
/// current one, and both move with composition transforms (the `Translation`, `Scale` and
/// `CenterPoint` facades, which the compositor draws on the GPU); a released gesture animates
/// them with the facades' transitions.
impl Frame {
    /// Whether a back gesture runs or animates (the tests read it).
    #[cfg(test)]
    pub(crate) fn is_back_gesture_active(&self) -> bool {
        !matches!(*self.back_gesture.borrow(), BackGestureState::Idle)
    }

    /// Whether a back gesture runs and shows the way back.
    #[cfg(test)]
    pub(crate) fn is_back_preview_active(&self) -> bool {
        matches!(*self.back_gesture.borrow(), BackGestureState::Preview(_))
    }

    /// The pages the frame holds for a back gesture, besides its content.
    fn back_gesture_pages(&self) -> Vec<Ref<FramePage>> {
        match &*self.back_gesture.borrow() {
            BackGestureState::Idle => Vec::new(),
            BackGestureState::Preview(preview) => vec![preview.page.clone()],
            BackGestureState::Release(release) => release.remove.clone(),
        }
    }

    fn is_back_preview_of(&self, entry: &Ref<PageStackEntry>, mode: NavigationMode) -> bool {
        mode == NavigationMode::Back
            && matches!(&*self.back_gesture.borrow(), BackGestureState::Preview(preview) if preview.entry == *entry)
    }

    fn take_back_preview(&self, entry: &Ref<PageStackEntry>) -> Option<Box<BackPreview>> {
        if !self.is_back_preview_of(entry, NavigationMode::Back) {
            return None;
        }
        let state = std::mem::take(&mut *self.back_gesture.borrow_mut());
        match state {
            BackGestureState::Preview(preview) => Some(preview),
            _ => None,
        }
    }

    /// Shows the previous page below the current one; whether the frame follows the gesture.
    fn begin_back_preview(&self, e: &BackGestureEventArgs, transition: BackGestureTransition) -> bool {
        self.finish_back_gesture();
        if self.in_navigate.get() || !self.can_go_back() {
            return false;
        }
        let Some(current) = self.current_page() else { return false };
        if current.visual_parent().is_none() || current.bounds().width <= 0.0 {
            return false;
        }
        let Some(entry) = self.back_stack.count().checked_sub(1).and_then(|index| self.back_stack.get(index)) else {
            return false;
        };
        let Ok(page) = self.get_page(entry.source_page_type()) else { return false };
        if page == current || page.parent().is_some() || page.visual_parent().is_some() {
            return false;
        }
        if let Some(previous) = self.transition_cancellation.borrow_mut().take() {
            previous.cancel();
        }
        StyledElement::logical_children(self).add(page.clone().upcast());
        self.visual_children().insert(0, page.clone().upcast());
        let direction = if e.edge() == BackGestureEdge::Right { -1.0 } else { 1.0 };
        let preview = BackPreview { entry, page, current, transition, direction, progress: Cell::new(e.progress()) };
        Self::apply_back_progress(&preview);
        *self.back_gesture.borrow_mut() = BackGestureState::Preview(Box::new(preview));
        self.invalidate_measure();
        true
    }

    fn update_back_preview(&self, progress: f64) {
        if let BackGestureState::Preview(preview) = &*self.back_gesture.borrow() {
            preview.progress.set(progress.clamp(0.0, 1.0));
            Self::apply_back_progress(preview);
        }
    }

    /// The composition transforms of the pages at the progress of the gesture.
    fn apply_back_progress(preview: &BackPreview) {
        let progress = preview.progress.get();
        let size = preview.current.bounds().size();
        let width = size.width;
        match preview.transition {
            BackGestureTransition::Slide => {
                preview.current.set_translation(Vector3D::new(preview.direction * progress * width, 0.0, 0.0));
                preview.page.set_translation(Vector3D::new(
                    -preview.direction * BACK_PARALLAX * width * (1.0 - progress),
                    0.0,
                    0.0,
                ));
            }
            BackGestureTransition::ScaleAndSlide => {
                let scale = (1.0 - BACK_SCALE * progress) as f32;
                let shift = (width / 20.0 - BACK_SHIFT_MARGIN).max(0.0);
                preview.current.set_center_point(Vector3::new((width / 2.0) as f32, (size.height / 2.0) as f32, 0.0));
                preview.current.set_scale(Vector3::new(scale, scale, 1.0));
                preview.current.set_translation(Vector3D::new(preview.direction * shift * progress, 0.0, 0.0));
            }
        }
    }

    /// The gesture ended without going back: the pages animate back to their places.
    fn spring_back(&self) {
        let state = std::mem::take(&mut *self.back_gesture.borrow_mut());
        let preview = match state {
            BackGestureState::Preview(preview) => preview,
            other => {
                *self.back_gesture.borrow_mut() = other;
                return;
            }
        };
        let width = preview.current.bounds().width;
        let mut targets = vec![BackTarget {
            page: preview.current.clone(),
            translation: Vector3D::default(),
            scale: (preview.transition == BackGestureTransition::ScaleAndSlide).then_some(Vector3::ONE),
        }];
        if preview.transition == BackGestureTransition::Slide {
            targets.push(BackTarget {
                page: preview.page.clone(),
                translation: Vector3D::new(-preview.direction * BACK_PARALLAX * width, 0.0, 0.0),
                scale: None,
            });
        }
        self.release_back_gesture(targets, vec![preview.page.clone()]);
    }

    /// The gesture went back: the previous page is the content; the page that was shown leaves
    /// on top of it.
    fn commit_back_preview(&self, preview: &BackPreview) {
        let leaving = &preview.current;
        let width = leaving.bounds().width;
        let mut targets = vec![BackTarget {
            page: preview.page.clone(),
            translation: Vector3D::default(),
            scale: None,
        }];
        let mut remove = Vec::new();
        if leaving.parent().is_none() && leaving.visual_parent().is_none() {
            StyledElement::logical_children(self).add(leaving.clone().upcast());
            self.visual_children().add(leaving.clone().upcast());
            targets.push(BackTarget {
                page: leaving.clone(),
                translation: Vector3D::new(preview.direction * width, 0.0, 0.0),
                scale: None,
            });
            remove.push(leaving.clone());
        } else {
            Self::reset_back_transforms(leaving);
        }
        self.release_back_gesture(targets, remove);
    }

    /// Animates the pages of a released gesture to `targets` with the transitions of their
    /// facades, then resets them and removes `remove`. Without a compositor nothing animates and
    /// the gesture ends at once.
    fn release_back_gesture(&self, targets: Vec<BackTarget>, remove: Vec<Ref<FramePage>>) {
        let release = Rc::new(BackRelease {
            pages: targets.iter().map(|target| target.page.clone()).collect(),
            remove,
            timer: RefCell::new(None),
        });
        *self.back_gesture.borrow_mut() = BackGestureState::Release(release.clone());
        self.invalidate_measure();
        if ElementComposition::get_element_visual(self).is_none() {
            self.finish_back_gesture();
            return;
        }
        // A page moved to another parent gets a new composition visual, which takes its first
        // values without animating: the targets are set on the next frame.
        let weak_frame = self.to_ref().downgrade();
        let weak_release = Rc::downgrade(&release);
        MediaContext::instance().request_animation_frame(move |_| {
            let (Some(frame), Some(release)) = (weak_frame.upgrade(), weak_release.upgrade()) else { return };
            if !frame.is_back_release(&release) {
                return;
            }
            let transition = Some(Vector3Transition::with(BACK_RELEASE_DURATION, Default::default()));
            for target in &targets {
                target.page.set_translation_transition(transition);
                target.page.set_translation(target.translation);
                if let Some(scale) = target.scale {
                    target.page.set_scale_transition(transition);
                    target.page.set_scale(scale);
                }
            }
        });
        let weak_frame = self.to_ref().downgrade();
        let weak_release = Rc::downgrade(&release);
        // Two frames more than the animation: the targets are set on the next frame.
        let timer = DispatcherTimer::run_once(
            move || {
                if let (Some(frame), Some(release)) = (weak_frame.upgrade(), weak_release.upgrade()) {
                    if frame.is_back_release(&release) {
                        frame.finish_back_gesture();
                    }
                }
            },
            BACK_RELEASE_DURATION + Duration::from_millis(34),
            DispatcherPriority::NORMAL,
        );
        *release.timer.borrow_mut() = Some(timer);
    }

    fn is_back_release(&self, release: &Rc<BackRelease>) -> bool {
        matches!(&*self.back_gesture.borrow(), BackGestureState::Release(current) if Rc::ptr_eq(current, release))
    }

    /// Ends the back gesture at once: the pages are at their places without transforms and
    /// the frame holds no page besides its content.
    pub(crate) fn finish_back_gesture(&self) {
        let state = std::mem::take(&mut *self.back_gesture.borrow_mut());
        let (pages, remove) = match state {
            BackGestureState::Idle => return,
            BackGestureState::Preview(preview) => (vec![preview.current.clone(), preview.page.clone()], vec![preview.page.clone()]),
            BackGestureState::Release(release) => {
                drop(release.timer.borrow_mut().take());
                (release.pages.clone(), release.remove.clone())
            }
        };
        for page in &pages {
            Self::reset_back_transforms(page);
        }
        self.remove_back_gesture_pages(&remove);
    }

    fn remove_back_gesture_page(&self, page: &Ref<FramePage>) {
        self.remove_back_gesture_pages(std::slice::from_ref(page));
    }

    fn remove_back_gesture_pages(&self, pages: &[Ref<FramePage>]) {
        let frame = self.to_ref().upcast::<Visual>();
        for page in pages {
            if page.visual_parent().as_ref() == Some(&frame) {
                self.visual_children().remove(&page.clone().upcast());
                StyledElement::logical_children(self).remove(&page.clone().upcast());
            }
        }
        if !pages.is_empty() {
            self.invalidate_measure();
        }
    }

    /// Takes the composition transforms of a back gesture off a page.
    fn reset_back_transforms(page: &FramePage) {
        if page.translation_transition().is_some() {
            page.set_translation_transition(None);
        }
        if page.scale_transition().is_some() {
            page.set_scale_transition(None);
        }
        if page.translation() != Vector3D::default() {
            page.set_translation(Vector3D::default());
        }
        if page.scale() != Vector3::ONE {
            page.set_scale(Vector3::ONE);
        }
    }
}
