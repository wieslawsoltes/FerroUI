//! Tests of the controls in a window that draws into memory.

use crate::{
    recent_colors, ColorButton, ColorPalette, DiagramOutline, DiagramSource, FontBox, FontSizeBox, OfficeIcon,
    PaletteColor, ShapeGallery, TableSizePicker, Tile, TileGallery, TileGroup, THEME_COLORS,
};
use ferroui_base::input::{Key, MouseButton, PhysicalKey, RawInputModifiers};
use ferroui_base::media::Color;
use ferroui_base::media::Geometry;
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::{IntoRef, Point, Ref};
use ferroui_controls::{AppBuilder, Application, Control, StackPanel, Window};
use ferroui_drawingml::color::{ColorContext, ColorMap, ColorScheme, DrawingColor, SchemeColor, TransformKind};
use ferroui_openxml_diagram::{Diagram, LayoutKind, OutlineEntry};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_themes_fluent::FluentTheme;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

const NONE: RawInputModifiers = RawInputModifiers::NONE;

/// Runs a test in the one application of the tests, one after the other.
#[track_caller]
pub(crate) fn run(test: impl FnOnce() + Send + 'static) {
    static SESSION: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    let session = SESSION.get_or_init(|| {
        HeadlessUnitTestSession::start_new(|| {
            AppBuilder::configure::<Application>()
                .use_vello()
                .use_harfbuzz()
                .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
                .after_setup(|_| Application::current().unwrap().styles().add(FluentTheme::new().as_style()))
        })
    });
    session.dispatch(test, CancellationToken::none()).wait().expect("the test runs to its end");
}

pub(crate) fn window_with(control: impl IntoRef<Control>) -> Ref<Window> {
    let window = Window::new();
    window.set_width(600.0);
    window.set_height(700.0);
    let panel = StackPanel::new();
    panel.children().add(control.into_ref());
    window.set_content(Some(Rc::new(panel)));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    window
}

fn click(window: &Window, at: Point) {
    window.mouse_move(at, NONE);
    window.mouse_down(at, MouseButton::Left, NONE);
    window.mouse_up(at, MouseButton::Left, NONE);
    Dispatcher::ui_thread().run_jobs(None);
}

/// What handlers were called with.
fn log<T: 'static>() -> (Rc<RefCell<Vec<T>>>, impl Fn(T)) {
    let list = Rc::new(RefCell::new(Vec::new()));
    let own = Rc::clone(&list);
    (list, move |value| own.borrow_mut().push(value))
}

/// The colors of an SVG image that is drawn at its size, at some points.
fn svg_pixels<const N: usize>(source: &str, points: [(i32, i32); N]) -> [u32; N] {
    use ferroui_base::media::imaging::RenderTargetBitmap;
    let image =
        ferroui_drawingml::drawing::Image { data: source.as_bytes().into(), content_type: "image/svg+xml".into() };
    let render = ferroui_base::platform::render_interface();
    let (scene, size) = crate::svg_reader()(&image, &*render).expect("the image is read");
    let pixels = ferroui_base::PixelSize::new(size.width as i32, size.height as i32);
    let bitmap = RenderTargetBitmap::new(pixels);
    {
        let mut context = bitmap.create_platform_drawing_context(true);
        context.clear(Color::from_argb(0, 0, 0, 0));
        scene.draw_to(&mut *context);
        context.dispose();
    }
    let stride = pixels.width * 4;
    let mut data = vec![0_u8; (stride * pixels.height) as usize];
    bitmap.copy_pixels(ferroui_base::PixelRect::new(0, 0, pixels.width, pixels.height), &mut data, stride);
    let is_rgba = bitmap.format() == Some(ferroui_base::platform::PixelFormat::RGBA8888);
    points.map(|(x, y)| {
        let at = (y * stride + x * 4) as usize;
        let (red, blue) = if is_rgba { (at, at + 2) } else { (at + 2, at) };
        u32::from_be_bytes([data[at + 3], data[red], data[at + 1], data[blue]])
    })
}

#[test]
fn svg_images_are_scenes() {
    run(|| {
        let source = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" viewBox="0 0 200 100">
            <defs>
                <clipPath id="c"><rect x="0" y="0" width="50" height="50"/></clipPath>
                <linearGradient id="g"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient>
                <pattern id="p" width="10" height="10" patternUnits="userSpaceOnUse"><rect width="10" height="10" fill="lime"/></pattern>
                <mask id="m"><rect x="150" y="50" width="25" height="50" fill="white"/></mask>
            </defs>
            <rect width="100" height="100" fill="#00ff00" clip-path="url(#c)"/>
            <rect x="100" width="100" height="40" fill="url(#g)"/>
            <rect x="60" y="50" width="40" height="50" fill="url(#p)"/>
            <rect x="150" y="50" width="50" height="50" fill="black" mask="url(#m)"/>
            <g opacity="0.5" transform="translate(100 50)"><rect width="40" height="40" fill="#0000ff"/></g>
        </svg>"##;
        let points = [(10, 10), (10, 40), (52, 10), (97, 10), (40, 40), (80, 40), (95, 40), (60, 35)];
        let [clipped, outside, left, right, pattern, masked, hidden, half] = svg_pixels(source, points);
        assert_eq!((clipped, outside), (0xFF00_FF00, 0), "{clipped:08x} {outside:08x}");
        assert!(left >> 16 & 0xFF > 0xE0 && right & 0xFF > 0xE0, "{left:08x} {right:08x}");
        assert_eq!(pattern, 0xFF00_FF00, "{pattern:08x}");
        assert_eq!((masked, hidden), (0xFF00_0000, 0), "{masked:08x} {hidden:08x}");
        assert!((0x7E..=0x81).contains(&(half >> 24)), "{half:08x}");
        let picture =
            ferroui_drawingml::drawing::Image { data: b"no".as_slice().into(), content_type: "image/png".into() };
        assert!(crate::svg_reader()(&picture, &*ferroui_base::platform::render_interface()).is_none());
    });
}

#[test]
fn colors_of_the_palette_are_found_again_in_a_document() {
    let (scheme, map) = (ColorScheme::default(), ColorMap::default());
    let context = ColorContext { scheme: &scheme, map: &map, placeholder: None };
    for color in THEME_COLORS {
        let base = PaletteColor::Theme(color, 0);
        for change in PaletteColor::changes(base.resolve(&context).unwrap()).into_iter().chain([0]) {
            let color = PaletteColor::Theme(color, change);
            assert_eq!(PaletteColor::from_drawing(&color.to_drawing().unwrap()), Some(color));
        }
    }
    let green = DrawingColor::rgb(0x00_B050).with(TransformKind::Alpha, 50_000);
    assert_eq!(PaletteColor::from_drawing(&green).unwrap().name(), "Green");
    assert_eq!(PaletteColor::from_drawing(&DrawingColor::rgb(0xFF).with(TransformKind::Tint, 50_000)), None);
    assert_eq!(PaletteColor::from_drawing(&DrawingColor::scheme(SchemeColor::Placeholder)), None);
    assert_eq!(PaletteColor::Theme(THEME_COLORS[4], 60).name(), "Accent 1, Lighter 60%");
    assert_eq!(PaletteColor::Theme(THEME_COLORS[0], -15).name(), "Background 1, Darker 15%");
    // The numbers of Office for the blue of its theme, 60 % lighter.
    let blue = PaletteColor::Theme(THEME_COLORS[4], 60).resolve(&ColorContext {
        scheme: &{
            let mut scheme = ColorScheme::default();
            let slot = ferroui_drawingml::color::SchemeSlot::Accent1;
            scheme.set_color(slot, ferroui_drawingml::color::Rgba::from_rgb(0x44_72C4));
            scheme
        },
        map: &map,
        placeholder: None,
    });
    assert_eq!(blue, Some(Color::from_rgb(0xB4, 0xC7, 0xE7)));
}

#[test]
fn a_color_is_chosen_with_the_pointer_and_with_keys() {
    run(|| {
        let palette = ColorPalette::new();
        palette.set_none(Some("No Fill"));
        palette.set_automatic(Some(Color::from_rgb(0, 0, 0)));
        let (picked, pick) = log();
        palette.picked(pick).detach();
        let window = window_with(palette.clone());
        let gallery = palette.gallery_for_tests();
        let origin = gallery.translate_point(Point::new(0.0, 0.0), &window).unwrap();
        let center = gallery.place_of(4).unwrap().center();
        click(&window, Point::new(origin.x + center.x, origin.y + center.y));
        assert_eq!(*picked.borrow(), [PaletteColor::Theme(THEME_COLORS[4], 0)]);
        gallery.focus();
        for key in [Key::Right, Key::Down, Key::Enter] {
            window.key_press(key, NONE, PhysicalKey::None, None);
        }
        let Some(PaletteColor::Theme(color, change)) = picked.borrow().last().copied() else { panic!() };
        assert!(color == THEME_COLORS[5] && change != 0);
        // A color that is not in the palette is one of the last ones from now on.
        let count = gallery.count();
        palette.pick(PaletteColor::Rgb(0x12_3456));
        assert_eq!(recent_colors(), [0x12_3456]);
        assert_eq!(gallery.count(), count + 1);
        window.close();
    });
}

#[test]
fn a_color_button_shows_what_was_chosen() {
    run(|| {
        let button = ColorButton::new();
        let window = window_with(button.clone());
        let (picked, pick) = log();
        button.palette().picked(pick).detach();
        let middle = Point::new(button.bounds().width / 2.0, button.bounds().height / 2.0);
        click(&window, middle);
        assert!(button.flyout().unwrap().is_open());
        button.palette().pick(PaletteColor::Rgb(0xFF_0000));
        assert!(!button.flyout().unwrap().is_open());
        assert_eq!(*picked.borrow(), [PaletteColor::Rgb(0xFF_0000)]);
        window.close();
    });
}

#[test]
fn fonts_and_sizes_are_written_and_shown() {
    run(|| {
        let (font, size) = (FontBox::new(), FontSizeBox::new());
        let panel = StackPanel::new();
        panel.children().add(font.clone());
        panel.children().add(size.clone());
        let window = window_with(panel);
        let (fonts, pick) = log();
        font.picked(move |name| pick(name.to_owned())).detach();
        let (sizes, pick) = log();
        size.picked(pick).detach();
        font.set_font(Some("Carlito"));
        size.set_size(Some(18.0), true);
        assert_eq!((font.text().as_deref(), size.text().as_deref()), (Some("Carlito"), Some("18+")));
        assert!(fonts.borrow().is_empty() && sizes.borrow().is_empty(), "what is shown was not chosen");
        size.set_is_drop_down_open(true);
        size.set_selected_index(3);
        assert_eq!(*sizes.borrow(), [10.5]);
        font.set_is_drop_down_open(true);
        assert!(font.item_count() > 0);
        font.set_selected_index(0);
        assert_eq!(fonts.borrow().len(), 1);
        window.close();
    });
}

#[test]
fn shapes_and_tables_are_chosen() {
    run(|| {
        let shapes = ShapeGallery::new();
        let (picked, pick) = log();
        shapes.picked(pick).detach();
        let window = window_with(shapes.clone());
        assert!(shapes.gallery().count() > 150);
        shapes.gallery().pick(0);
        assert_eq!(picked.borrow()[0].name(), "rect");
        window.close();

        let table = TableSizePicker::new();
        let (picked, pick) = log();
        table.picked(move |columns, rows| pick((columns, rows))).detach();
        let window = window_with(table.clone());
        let origin = table.translate_point(Point::new(0.0, 0.0), &window).unwrap();
        click(&window, Point::new(origin.x + 70.0, origin.y + 26.0 + 30.0));
        assert_eq!(*picked.borrow(), [(4, 2)]);
        window.close();
    });
}

#[test]
fn icons_are_on_their_grid() {
    run(|| {
        let mut names: Vec<_> = crate::icon_names().collect();
        let count = names.len();
        for name in &names {
            let text = crate::icon_text(name).unwrap();
            assert!(text.starts_with("[viewBox=20"), "{name}");
            for layer in text.split('|') {
                let path = &layer[layer.find(']').unwrap() + 1..];
                let bounds = Geometry::parse(path).unwrap_or_else(|_| panic!("{name}: {path}")).bounds();
                let is_inside = bounds.x >= 1.0 && bounds.y >= 1.0 && bounds.right() <= 19.0 && bounds.bottom() <= 19.0;
                assert!(is_inside, "{name}: {bounds:?}");
            }
        }
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
        assert!(OfficeIcon::of("Cut").is_some() && OfficeIcon::of("None").is_none());
    });
}

#[test]
fn a_screen_reader_finds_the_tiles_of_a_gallery() {
    use ferroui_controls::automation::peers::{AutomationControlType, ControlAutomationPeer};
    use ferroui_controls::automation::provider::{ISelectionItemProvider, ISelectionProvider};

    run(|| {
        let gallery = TileGallery::new();
        let tile = |name: &str| Tile::new(name, |_, _| {});
        gallery.set_groups(vec![
            TileGroup::new("Lines", vec![tile("Line"), tile("Arrow")]),
            TileGroup::new("Areas", vec![tile("Circle")]),
        ]);
        let window = window_with(gallery.clone());
        let (picked, pick) = log();
        gallery.picked(pick).detach();
        let peer = ControlAutomationPeer::create_peer_for_element(&gallery);
        let tiles = peer.get_children();
        let names: Vec<String> = tiles.iter().map(|tile| tile.get_name()).collect();
        assert_eq!(names, ["Line", "Arrow", "Circle"]);
        assert_eq!(tiles[2].get_automation_control_type(), AutomationControlType::ListItem);
        assert_eq!(tiles[2].get_full_description().as_deref(), Some("Areas"));
        tiles[2].get_provider::<dyn ISelectionItemProvider>().unwrap().select().unwrap();
        assert_eq!(*picked.borrow(), [2]);
        let selection = peer.get_provider::<dyn ISelectionProvider>().unwrap();
        assert_eq!(selection.get_selection(), [tiles[2].clone()]);
        // The same tile keeps its peer.
        assert_eq!(peer.get_children(), tiles);
        window.close();
    });
}

/// A diagram by itself, with what was done to it.
struct Source {
    diagram: RefCell<Diagram>,
    selected: RefCell<String>,
}

impl DiagramSource for Source {
    fn outline(&self) -> Option<Vec<OutlineEntry>> {
        Some(self.diagram.borrow().outline())
    }

    fn change(&self, _is_typed: bool, change: &mut dyn FnMut(&mut Diagram) -> bool) -> bool {
        change(&mut self.diagram.borrow_mut())
    }

    fn select(&self, node: &str) {
        node.clone_into(&mut self.selected.borrow_mut());
    }

    fn selected(&self) -> Option<String> {
        Some(self.selected.borrow().clone())
    }
}

#[test]
fn the_nodes_of_a_diagram_are_written_as_lines() {
    run(|| {
        let diagram = Diagram::create(LayoutKind::HierarchyList, &[(0, "One"), (1, "Deeper"), (0, "Two")]);
        let source = Rc::new(Source { diagram: RefCell::new(diagram), selected: RefCell::default() });
        let outline = DiagramOutline::new();
        outline.set_source(Some(source.clone()));
        let window = Window::new();
        window.set_width(300.0);
        window.set_height(300.0);
        window.set_content(Some(Rc::new(outline.clone())));
        window.show();
        let settle = || Dispatcher::ui_thread().run_jobs(None);
        settle();
        let lines = || {
            let all = source.diagram.borrow().outline();
            all.into_iter().map(|entry| format!("{}{}", "-".repeat(entry.level), entry.text)).collect::<Vec<_>>()
        };
        let press = |key: Key, modifiers| {
            window.key_press(key, modifiers, PhysicalKey::None, None);
            settle();
        };
        outline.go_to(0, 2);
        settle();
        assert_eq!(*source.selected.borrow(), &*source.diagram.borrow().outline()[0].id);
        window.key_text_input("x");
        settle();
        assert_eq!(lines(), ["Onxe", "-Deeper", "Two"]);
        // A line is split, and the new one is behind the children of the old one.
        press(Key::Enter, NONE);
        assert_eq!(lines(), ["Onx", "-Deeper", "e", "Two"]);
        window.key_text_input("lse");
        settle();
        press(Key::Tab, NONE);
        assert_eq!(lines(), ["Onx", "-Deeper", "-lsee", "Two"]);
        press(Key::Tab, RawInputModifiers::SHIFT);
        assert_eq!(lines(), ["Onx", "-Deeper", "lsee", "Two"]);
        // Two lines become one at the end of the first and at the start of the second.
        outline.go_to(2, 4);
        press(Key::Delete, NONE);
        assert_eq!(lines(), ["Onx", "-Deeper", "lseeTwo"]);
        outline.go_to(2, 0);
        press(Key::Back, NONE);
        assert_eq!(lines(), ["Onx", "-DeeperlseeTwo"]);
        press(Key::Enter, RawInputModifiers::SHIFT);
        assert_eq!(source.diagram.borrow().outline()[1].text, "Deeper\u{B}lseeTwo");
        assert_eq!(outline.inputs()[1].text().unwrap(), "Deeper\u{2028}lseeTwo");
        window.close();
    });
}
