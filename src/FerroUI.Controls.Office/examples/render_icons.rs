//! Draws all icons on one picture, on dark when there is one more argument.
//!
//! `cargo run -p ferroui-controls-office --example render_icons -- FILE.png [dark]`

use ferroui_base::layout::Orientation;
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_controls::{AppBuilder, Application, Control, StackPanel, TextBlock, Window, WrapPanel};
use ferroui_controls_office::{icon_names, OfficeIcon};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_themes_fluent::FluentTheme;
use std::rc::Rc;

fn main() {
    let path = std::env::args_os().nth(1).expect("a file for the picture");
    let session = HeadlessUnitTestSession::start_new(|| {
        AppBuilder::configure::<Application>()
            .use_vello()
            .use_harfbuzz()
            .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
            .after_setup(|_| Application::current().unwrap().styles().add(FluentTheme::new().as_style()))
    });
    let drawn = session.dispatch(
        move || {
            let icons = WrapPanel::new();
            for name in icon_names() {
                let item = StackPanel::new();
                item.set_orientation(Orientation::Vertical);
                item.set_width(92.0);
                item.set_height(64.0);
                let (icon, text) = (OfficeIcon::of(name).expect("an icon"), TextBlock::new());
                icon.set_width(40.0);
                icon.set_height(40.0);
                text.set_text(Some(name));
                text.set_font_size(9.0);
                text.set_text_alignment(ferroui_base::media::TextAlignment::Center);
                item.children().add(icon.upcast::<Control>());
                item.children().add(text.upcast::<Control>());
                icons.children().add(item.upcast::<Control>());
            }
            let window = Window::new();
            window.set_width(1480.0);
            window.set_height(820.0);
            window.set_content(Some(Rc::new(icons)));
            if std::env::args_os().len() > 2 {
                window.set_requested_theme_variant(Some(ThemeVariant::dark()));
            }
            window.show();
            Dispatcher::ui_thread().run_jobs(None);
            let frame = window.capture_rendered_frame().expect("a frame");
            let mut file = std::fs::File::create(path).expect("the picture can be created");
            let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
            frame.save(&mut file, &options).expect("the picture can be saved");
            window.close();
        },
        CancellationToken::none(),
    );
    drawn.wait().expect("the picture is drawn");
}
