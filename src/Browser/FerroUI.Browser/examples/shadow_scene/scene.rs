//! The scene of the check of #1139, shared by the browser example (`shadow_scene`) and the desktop
//! one (`ferroui-desktop`, example `shadow_scene`): a grid of boxes with box shadows of several
//! blur radii, outer and inset, with spread, colour and two shadows on one box, and the report
//! of the frames the Vello backend drew.
//!
//! The grid moves by half a pixel at every tick of a timer when it is animated, so every frame
//! draws the shadows again; still, it is the picture the browser test compares between the
//! WebGL2 route and the CPU mode.
//!
//! The scene `lights` (#1158) is a grid of plain boxes under twelve point and spot lights and an
//! ambient light, more than the uniform block of the lighting programs holds: the check that the
//! lights are evaluated by the backend in a browser, not left to the compositor's light map.

use ferroui_base::layout::Orientation;
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{BoxShadows, Color, TranslateTransform};
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{CornerRadius, Ref, Thickness, Upcast};
use ferroui_controls::{Border, Control, StackPanel};
use ferroui_vello::perf::{self, Phase};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// The shadows of the columns: blurs of 4 to 80, offsets, spread, colour, inset, and two on one box.
const SHADOWS: [&str; 8] = [
    "0 2 4 0 #66000000",
    "2 4 12 0 #80000000",
    "4 8 24 2 #73000000",
    "0 0 32 4 #800050FF",
    "6 10 48 0 #66000000",
    "0 16 80 0 #59000000",
    "inset 0 0 12 0 #80000000",
    "inset 3 3 24 2 #6600A000, 0 4 16 0 #66000000",
];
/// The corner radius of the rows.
const CORNERS: [f64; 6] = [0.0, 4.0, 8.0, 12.0, 20.0, 32.0];

/// The ticks of the timer before the frames are counted, and the ticks that are counted.
pub const WARM_UP_TICKS: u32 = 60;
pub const COUNTED_TICKS: u32 = 300;

ferroui_base::ferro_thread_local! {
    static REPORT: RefCell<Option<String>> = const { RefCell::new(None) };
    static TIMER: RefCell<Option<ferroui_base::reactive::Subscription>> = const { RefCell::new(None) };
    /// The lights of the scene `lights`, kept while it runs.
    static LIGHTS: RefCell<Vec<Box<dyn std::any::Any>>> = const { RefCell::new(Vec::new()) };
}

/// Turns the counters of the backend on: before its first frame, so that a shadow drawn by the
/// CPU in a GPU mode is counted (`Phase::ShadowOnCpu`).
pub fn enable_counters() {
    std::env::set_var("FERROUI_VELLO_PERF", "1");
}

/// The grid of boxes.
pub fn create(animate: bool) -> Ref<Control> {
    let rows = StackPanel::new();
    rows.set_margin(Thickness::uniform(24.0));
    for corner in CORNERS {
        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        for shadow in SHADOWS {
            let shadowed = Border::new();
            shadowed.set_width(96.0);
            shadowed.set_height(64.0);
            shadowed.set_margin(Thickness::uniform(18.0));
            shadowed.set_corner_radius(CornerRadius::uniform(corner));
            shadowed.set_background(Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(255, 255, 255)))));
            shadowed.set_box_shadow(BoxShadows::parse(shadow).expect("a box shadow"));
            row.children().add(shadowed);
        }
        rows.children().add(row);
    }
    let page = Border::new();
    page.set_background(Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(0xf0, 0xf0, 0xf0)))));
    page.set_child(Some(rows.clone().upcast()));
    start(&rows, animate, None);
    page.upcast()
}

/// The colours of the boxes of the scene `lights`.
const LIT_COLORS: [(u8, u8, u8); 6] =
    [(0xE8, 0x5D, 0x3A), (0x2E, 0x86, 0xDE), (0x3F, 0x9E, 0x5A), (0xF2, 0xC1, 0x4E), (0x9B, 0x59, 0xB6), (0xEC, 0xF0, 0xF1)];

/// The scene `lights`: a grid of plain boxes lit by more lights than the uniform block of the
/// lighting programs holds (#1158). The lights are added when the page has its composition visual.
pub fn create_lit(animate: bool) -> Ref<Control> {
    let rows = StackPanel::new();
    rows.set_margin(Thickness::uniform(24.0));
    for (row_index, corner) in CORNERS.into_iter().enumerate() {
        let row = StackPanel::new();
        row.set_orientation(Orientation::Horizontal);
        for column in 0..SHADOWS.len() {
            let (r, g, b) = LIT_COLORS[(row_index + column) % LIT_COLORS.len()];
            let lit = Border::new();
            lit.set_width(96.0);
            lit.set_height(64.0);
            lit.set_margin(Thickness::uniform(18.0));
            lit.set_corner_radius(CornerRadius::uniform(corner));
            lit.set_background(Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(r, g, b)))));
            row.children().add(lit);
        }
        rows.children().add(row);
    }
    let page = Border::new();
    page.set_background(Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(0xB0, 0xB4, 0xC0)))));
    page.set_child(Some(rows.clone().upcast()));
    start(&rows, animate, Some(page.clone()));
    page.upcast()
}

/// Adds an ambient light and twelve point and spot lights over the page, in its coordinates.
/// `false` while the page has no composition visual yet.
fn add_lights(page: &Ref<Border>) -> bool {
    use ferroui_base::Vector3D;
    use ferroui_controls::hosting::ElementCompositionPreview;
    let Some(visual) = ElementCompositionPreview::get_element_visual(page) else {
        return false;
    };
    let compositor = visual.compositor().clone();
    let mut lights: Vec<Box<dyn std::any::Any>> = Vec::new();
    let ambient = compositor.create_ambient_light();
    ambient.set_color(Color::from_rgb(0x30, 0x30, 0x38));
    ambient.targets().add(visual.clone());
    lights.push(Box::new(ambient));
    for index in 0..12u8 {
        let at = f64::from(index);
        let offset = Vector3D::new(60.0 + f64::from(index % 4) * 300.0, 80.0 + f64::from(index / 4) * 240.0, 90.0 + at * 4.0);
        let tint = 0x40 + index * 0x10;
        if index % 3 == 2 {
            let light = compositor.create_spot_light();
            light.set_offset(offset);
            light.set_direction(Vector3D::new(0.1, 0.2, -1.0));
            light.set_inner_cone_angle_in_degrees(20.0);
            light.set_outer_cone_angle_in_degrees(48.0);
            light.set_inner_cone_color(Color::from_rgb(0xFF, 0xF0, tint));
            light.set_outer_cone_color(Color::from_rgb(0x30, 0x50, 0xA0));
            light.set_coordinate_space(Some(visual.clone()));
            light.targets().add(visual.clone());
            lights.push(Box::new(light));
        } else {
            let light = compositor.create_point_light();
            light.set_color(Color::from_rgb(tint, 0xC0, 0xFF - tint));
            light.set_offset(offset);
            light.set_coordinate_space(Some(visual.clone()));
            light.targets().add(visual.clone());
            lights.push(Box::new(light));
        }
    }
    LIGHTS.with(|slot| *slot.borrow_mut() = lights);
    true
}

/// Counts the ticks, moves the grid when animated, adds the lights of `lit` once it has its
/// composition visual, and writes the report after the counted ticks.
fn start(rows: &Ref<StackPanel>, animate: bool, lit: Option<Ref<Border>>) {
    let transform = TranslateTransform::new();
    rows.set_render_transform(Some(transform.clone().into()));
    let ticks = Rc::new(Cell::new(0u32));
    let lit = RefCell::new(lit);
    let timer = DispatcherTimer::run(
        move || {
            let added = lit.borrow().as_ref().is_some_and(add_lights);
            if added {
                *lit.borrow_mut() = None;
            }
            let tick = ticks.get() + 1;
            ticks.set(tick);
            if animate {
                transform.set_x(f64::from(tick % 40) * 0.5);
            }
            if tick == WARM_UP_TICKS {
                // The warm-up frames are not counted.
                let _ = perf::take_summary();
            }
            if tick == WARM_UP_TICKS + COUNTED_TICKS {
                let summary = perf::take_summary();
                let mut report = summary.report();
                report.push_str(&format!(
                    "shadows on the CPU in a GPU mode: {} (pixels {})\n",
                    summary.phase(Phase::ShadowOnCpu).count,
                    summary.phase(Phase::ShadowOnCpu).bytes / 4
                ));
                report.push_str(&format!(
                    "lighting evaluated by the context: {} (lights {}); left to the compositor's light map: {}\n",
                    summary.phase(Phase::LightingOnDevice).count,
                    summary.phase(Phase::LightingOnDevice).bytes,
                    summary.phase(Phase::LightingLeftToCompositor).count
                ));
                println!("{report}");
                REPORT.with(|slot| *slot.borrow_mut() = Some(report));
                return false;
            }
            true
        },
        Duration::from_millis(16),
        DispatcherPriority::NORMAL,
    );
    TIMER.with(|slot| *slot.borrow_mut() = Some(timer));
}

/// The report, once the counted ticks are over.
pub fn report() -> Option<String> {
    REPORT.with(|slot| slot.borrow().clone())
}
