//! The scene of the check of #1139, shared by the browser example (`shadow_scene`) and the desktop
//! one (`ferroui-desktop`, example `shadow_scene`): a grid of boxes with box shadows of several
//! blur radii, outer and inset, with spread, colour and two shadows on one box, and the report
//! of the frames the Vello backend drew.
//!
//! The grid moves by half a pixel at every tick of a timer when it is animated, so every frame
//! draws the shadows again; still, it is the picture the browser test compares between the
//! WebGL2 route and the CPU mode.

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
    start(&rows, animate);
    page.upcast()
}

/// Counts the ticks, moves the grid when animated, and writes the report after the counted ticks.
fn start(rows: &Ref<StackPanel>, animate: bool) {
    let transform = TranslateTransform::new();
    rows.set_render_transform(Some(transform.clone().into()));
    let ticks = Rc::new(Cell::new(0u32));
    let timer = DispatcherTimer::run(
        move || {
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
