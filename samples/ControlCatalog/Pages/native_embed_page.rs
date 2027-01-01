//! Port of `Pages/NativeEmbedPage.xaml.cs`: the class of the document
//! `Pages/NativeEmbedPage.xaml`, the native control host of its samples and
//! the contract of the platform specific demo control.

use crate::markup::xaml_class;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::{IRoutedEventArgs, InteractiveImpl, RoutedEventArgs};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::rendering::composition::{
    NativeHostSliceEntry, OverlaySlicePlanner, OverlayVisualCandidate,
};
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, BoxedValue, FerroObjectImpl, FerroObjectImplExt,
    FerroPropertyChangedEventArgs, PixelRect, PixelRegion, Rect, Ref, StyledElementImpl, Visual, VisualImpl,
};
use ferroui_controls::platform::IPlatformHandle;
use ferroui_controls::primitives::TemplatedControlImpl;
use ferroui_controls::{
    CheckBox, ContentPage, ContextMenu, Control, ControlImpl, DockPanel, Grid, MenuItem, NativeControlHost,
    NativeControlHostImpl, NativeControlHostImplExt, PageImpl, TextBlock,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

#[repr(C)]
pub struct NativeEmbedPage {
    base: ContentPage,
}

ferro_class!(NativeEmbedPage: ContentPage);
ferro_impl_classes!(
    NativeEmbedPage: StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl,
    TemplatedControlImpl,
    PageImpl
);
ferro_class_info!(NativeEmbedPage {
    new: NativeEmbedPage::new,
    markup: {
        methods: [
            fn ShowPopupDelay(Option<BoxedValue>, Rc<dyn IRoutedEventArgs>) =>
                |this: &Ref<NativeEmbedPage>, sender: Option<BoxedValue>, args: Rc<dyn IRoutedEventArgs>| {
                    this.show_popup_delay(sender, args)
                },
            fn ShowPopup(Option<BoxedValue>, Rc<dyn IRoutedEventArgs>) =>
                |this: &Ref<NativeEmbedPage>, sender: Option<BoxedValue>, args: Rc<dyn IRoutedEventArgs>| {
                    this.show_popup(&sender, args.as_routed_event_args())
                },
            fn RefreshOverlayDiagnostics(Option<BoxedValue>, Rc<dyn IRoutedEventArgs>) =>
                |this: &Ref<NativeEmbedPage>, _sender: Option<BoxedValue>, _args: Rc<dyn IRoutedEventArgs>| {
                    this.refresh_overlay_diagnostics()
                },
        ],
    },
});
xaml_class!(NativeEmbedPage, "/Pages/NativeEmbedPage.xaml");

#[ferroui_base::ferro_override]
impl FerroObjectImpl for NativeEmbedPage {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);

        if change.property() == Visual::bounds_property().as_property() {
            let is_mobile = change.get_new_value::<Rect>().width < 1200.0;
            this.first_panel().classes().set("mobile", is_mobile);
            this.second_panel().classes().set("mobile", is_mobile);
        }
    }
}

impl NativeEmbedPage {
    pub fn construct() -> Self {
        Self { base: ContentPage::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();
        if let Some(stage) = this.find_control::<Grid>("OverlayStage") {
            let weak = this.downgrade();
            stage
                .property_changed(move |e| {
                    if e.property() == ferroui_base::Visual::bounds_property().as_property() {
                        if let Some(page) = weak.upgrade() {
                            page.refresh_overlay_diagnostics();
                        }
                    }
                })
                .detach();
        }
        this.refresh_overlay_diagnostics();
        this
    }

    /// Recomputes live `PixelRegion` Y-X band and `OverlaySlicePlanner` tile
    /// minimization diagnostics for the Overlay Slicing showcase HUD (#2504).
    pub fn refresh_overlay_diagnostics(&self) {
        let Some(hud_text) = self.find_control::<TextBlock>("OverlayHudText") else {
            return;
        };
        let show_infobar = self
            .find_control::<CheckBox>("OverlayInfoBarToggle")
            .and_then(|cb| cb.is_checked())
            .unwrap_or(false);
        let show_scrim = self
            .find_control::<CheckBox>("OverlayScrimToggle")
            .and_then(|cb| cb.is_checked())
            .unwrap_or(false);

        let stage_bounds = self
            .find_control::<Grid>("OverlayStage")
            .map(|g| g.bounds())
            .unwrap_or_else(|| self.bounds());
        let w = (stage_bounds.width.round() as i32).max(800);
        let h = (stage_bounds.height.round() as i32).max(480);

        let mut candidates = vec![
            OverlayVisualCandidate {
                visual_id: 10,
                z_order: 5,
                painted_region: PixelRegion::from_rect(PixelRect::new(16, 16, 172, 32)),
                hit_test_visible: true,
                is_modal_scrim: false,
            },
            OverlayVisualCandidate {
                visual_id: 11,
                z_order: 6,
                painted_region: PixelRegion::from_rect(PixelRect::new(w - 156, h - 56, 140, 40)),
                hit_test_visible: true,
                is_modal_scrim: false,
            },
        ];
        if show_infobar {
            candidates.push(OverlayVisualCandidate {
                visual_id: 12,
                z_order: 7,
                painted_region: PixelRegion::from_rect(PixelRect::new((w - 420).max(0) / 2, 56, 420, 64)),
                hit_test_visible: true,
                is_modal_scrim: false,
            });
        }
        if show_scrim {
            candidates.push(OverlayVisualCandidate {
                visual_id: 13,
                z_order: 20,
                painted_region: PixelRegion::from_rect(PixelRect::new(0, 0, w, h)),
                hit_test_visible: true,
                is_modal_scrim: true,
            });
        }

        // Prefer the attached `NativeControlHost`'s live `OverlayTargetCoordinator`
        // when mounted in a top-level; fall back to a local planner prior to layout.
        let plan = if let Some(coordinator) = self
            .find_control::<NativeControlHost>("OverlayHostSample")
            .and_then(|host| host.overlay_coordinator())
        {
            coordinator.plan_and_sync(PixelRect::new(0, 0, w, h), &candidates, 1.0)
        } else {
            let host = NativeHostSliceEntry {
                host_id: 1,
                bounds: PixelRect::new(0, 0, w, h),
                z_order: 1,
                visible: true,
            };
            let planner = OverlaySlicePlanner::new(4);
            planner.plan_frame(&[host], &candidates)
        };
        let mut union_region = PixelRegion::new();
        for tile in &plan.tiles {
            union_region.union_with(&tile.painted_region);
        }
        let tile_desc: String = plan
            .tiles
            .iter()
            .map(|t| format!("[{},{} {}x{}]", t.bounds.x, t.bounds.y, t.bounds.width, t.bounds.height))
            .collect::<Vec<_>>()
            .join(" ");
        let summary = format!(
            "PixelRegion Y-X bands: {} | Tiles: {} {} | Saved: {:.1}% | Scrim block: {}",
            union_region.band_count(),
            plan.tiles.len(),
            tile_desc,
            plan.saved_pixel_percent,
            if show_scrim { "ON" } else { "OFF" },
        );
        hud_text.set_text(Some(&summary));
    }

    fn first_panel(&self) -> Ref<DockPanel> {
        self.get_control::<DockPanel>("FirstPanel")
    }

    fn second_panel(&self) -> Ref<DockPanel> {
        self.get_control::<DockPanel>("SecondPanel")
    }

    /// Shows the popup three seconds later.
    pub fn show_popup_delay(&self, sender: Option<BoxedValue>, args: Rc<dyn IRoutedEventArgs>) {
        let this = self.to_ref();
        DispatcherTimer::run_once(
            move || this.show_popup(&sender, args.as_routed_event_args()),
            Duration::from_millis(3000),
            DispatcherPriority::NORMAL,
        )
        .detach();
    }

    /// # Panics
    /// Panics if the sender is not a control (an invalid cast in the managed
    /// original).
    pub fn show_popup(&self, sender: &Option<BoxedValue>, _args: &RoutedEventArgs) {
        let sender = sender
            .as_ref()
            .and_then(|sender| ValueTypes::as_object(&**sender))
            .and_then(|sender| sender.cast::<Control>())
            .expect("the sender of the event is a control");

        let menu = ContextMenu::new();
        for _ in 0..2 {
            let item = MenuItem::new();
            item.set_header(Some(Rc::new(String::from("Test")) as BoxedValue));
            menu.items().add(Some(Control::boxed(&item)));
        }
        menu.open_at(Some(&sender));
    }
}

ferroui_base::ferro_thread_local! {
    static IMPLEMENTATION: RefCell<Option<Rc<dyn INativeDemoControl>>> = const { RefCell::new(None) };
}

/// A native control host that shows the demo control of the platform.
#[repr(C)]
pub struct EmbedSample {
    base: NativeControlHost,
    is_second: Cell<bool>,
}

ferro_class!(EmbedSample: NativeControlHost);
ferro_impl_classes!(
    EmbedSample: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl
);
ferro_class_info!(EmbedSample {
    new: EmbedSample::new,
    markup: {
        properties: [
            IsSecond: bool {
                get: |this: &Ref<EmbedSample>| this.is_second(),
                set: |this: &Ref<EmbedSample>, value: bool| this.set_is_second(value)
            },
        ],
    },
});

#[ferroui_base::ferro_override]
impl NativeControlHostImpl for EmbedSample {
    fn create_native_control_core(this: &Self, parent: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformHandle> {
        match Self::implementation() {
            Some(implementation) => implementation.create_control(this.is_second(), parent.clone(), &|| {
                Self::parent_create_native_control_core(this, parent.clone())
            }),
            None => Self::parent_create_native_control_core(this, parent),
        }
    }

    fn destroy_native_control_core(this: &Self, control: Rc<dyn IPlatformHandle>) {
        Self::parent_destroy_native_control_core(this, control);
    }
}

impl EmbedSample {
    /// The demo control of the platform; set by the application of the
    /// platform.
    pub fn implementation() -> Option<Rc<dyn INativeDemoControl>> {
        IMPLEMENTATION.with(|implementation| implementation.borrow().clone())
    }

    pub fn set_implementation(value: Option<Rc<dyn INativeDemoControl>>) {
        IMPLEMENTATION.with(|implementation| *implementation.borrow_mut() = value);
    }

    pub fn construct() -> Self {
        Self { base: NativeControlHost::construct(), is_second: Cell::new(false) }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    pub fn is_second(&self) -> bool {
        self.is_second.get()
    }

    pub fn set_is_second(&self, value: bool) {
        self.is_second.set(value);
    }
}

pub trait INativeDemoControl {
    /// `is_second` specifies which control should be displayed as a demo.
    fn create_control(
        &self,
        is_second: bool,
        parent: Rc<dyn IPlatformHandle>,
        create_default: &dyn Fn() -> Rc<dyn IPlatformHandle>,
    ) -> Rc<dyn IPlatformHandle>;
}
