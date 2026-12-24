pub mod all_inputs;
pub mod animations_and_complex;
pub mod appium_parity;
pub mod basic_input;
pub mod collections;
pub mod dialogs_popups_windows;
pub mod golden_regression;
pub mod graphics_3d_ink;
pub mod navigation_layout;
pub mod os_drivers;
pub mod platform_and_interactions;
pub mod scripts;
pub mod shell;
pub mod sweep;
pub mod text;

use crate::runner::SuiteContext;

/// Runs all ControlCatalog deep interactive suites, portable `.fauto` scripts, optional OS checks,
/// and the full ~170-page exhaustive sweep.
pub fn run_all(ctx: &mut SuiteContext<'_>) {
    println!("\n=== 1. Shell, Navigation, Search, Themes & Responsive Layout ===");
    shell::run(ctx);

    println!("\n=== 2. Basic Input Controls (Buttons, CheckBox, Slider, ComboBox, NumberBox, Rating...) ===");
    basic_input::run(ctx);

    println!("\n=== 3. Text & Rich Editing Controls ===");
    text::run(ctx);

    println!("\n=== 4. Collections, Data Grids, Charts & Maps ===");
    collections::run(ctx);

    println!("\n=== 5. Navigation, Menus, Flyouts, Dialogs, Layout & Feedback ===");
    navigation_layout::run(ctx);

    println!("\n=== 5b. Deep Dialogs, Popups, Flyouts, ContextMenus, Notifications, Validation & Multi-Window ===");
    dialogs_popups_windows::run(ctx);

    println!("\n=== 6. InkCanvas (Mouse + Pen + Touch Strokes & Snapshots) ===");
    graphics_3d_ink::run_ink(ctx);

    println!("\n=== 7. Multi-Modal Inputs (Keyboard/IME, Mouse, Touch/Multi-Touch, Pen/Stylus, Gamepad/Remote) ===");
    all_inputs::run(ctx);

    println!("\n=== 8. Portable Declarative Scripts (.fauto + JSON round-trip) ===");
    scripts::run(ctx);

    println!("\n=== 8b. Deep Platform & Interaction Controls (Focus, DragDrop, Gestures, Progress, Nav, Settings) ===");
    platform_and_interactions::run(ctx);

    println!("\n=== 8c. Animations, Transitions, Shaders, Lighting, Backdrops & Complex Layouts ===");
    animations_and_complex::run_2d(ctx);

    if ctx.config.all_pages {
        println!("\n=== 9. Exhaustive ALL-Pages Sweep (Every ControlCatalog Page) ===");
        sweep::run(ctx);
    } else {
        ctx.record_skipped("sweep", "all_pages_sweep", "--no-all-pages was passed");
    }

    println!("\n=== 10. Composition, Custom Effects, Media & 3D ===");
    graphics_3d_ink::run_composition_and_3d(ctx);

    println!("\n=== 10b. Interactive 3D Orbit & Animated 3D Transforms ===");
    animations_and_complex::run_3d(ctx);
}
