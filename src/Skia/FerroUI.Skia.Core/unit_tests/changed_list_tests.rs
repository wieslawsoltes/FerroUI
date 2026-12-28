//! What a window shows after its elements changed places, their looks or what is around them: the pixels are those of a
//! window that is made with the elements as they are now (docs/porting/desktop-performance.md, sections 9.42 and 9.128).

use super::mock_platform_render_interface;
use crate::framebuffer_render_target::RECTS_APART_FOR_TESTS;
use crate::SkiaPlatform;
use ferroui_base::data::TemplateBinding;
use ferroui_base::media::imaging::WriteableBitmap;
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Brushes, Color, IBrush, IImage, MediaContext};
use ferroui_base::platform::surfaces::{
    FramebufferLockProperties, FuncFramebufferRenderTarget, IFramebufferPlatformSurface, IFramebufferRenderTarget,
    IPlatformRenderSurface,
};
use ferroui_base::platform::{AlphaFormat, IPlatformRenderInterface, PixelFormats, RetainedFramebuffer};
use ferroui_base::reactive::IDisposable;
use ferroui_base::{
    CornerRadius, FerroLocator, FerroObject, IntoRef, LocatorExtensions, ObjectType, PixelSize, Point, Rect, Ref, Size, Vector,
};
use ferroui_controls::embedding::EmbeddableControlRoot;
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::templates::FuncControlTemplate;
use ferroui_controls::testing::{CompositorTestServices, MockImplKind, MockWindowImpl};
use ferroui_controls::{Border, Canvas, ContentControl, Control, Image};
use std::any::Any;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// The width and the height of a window.
const SIDE: i32 = 96;

/// The steps of a colour and the pixels that the rounding of a curved edge may change: the raster backend chooses how it rounds the edge by the
/// clip around the shape, which is another one where a part of the window is drawn again (`held_drawing_tests`). An edge that ends at that clip may
/// have a step more or less, and every coverage above 247 is made a full one: that step is one of eight then.
const ROUNDING: u8 = 32;
const ROUNDED_PIXELS: usize = 8;

/// The services of a test; the ones before are back at its end.
struct Scope {
    services: CompositorTestServices,
    locator: Rc<dyn IDisposable>,
}

impl Scope {
    fn new() -> Scope {
        let locator = FerroLocator::enter_scope();
        SkiaPlatform::initialize();
        let skia = FerroLocator::current().get_required_service::<dyn IPlatformRenderInterface>();
        let services = CompositorTestServices::start(mock_platform_render_interface().with_render_interface(skia));
        Scope { services, locator }
    }

    /// The changes since the last commit are a batch of their own: the next frame has more than one.
    fn commit(&self, shown: &Shown) {
        shown.top_level.update_layout();
        self.services.compositor().commit();
    }

    /// Draws frames until no change is on its way. A change that is made while a batch waits for the render thread is in the
    /// batch after it, and that one is drawn a frame later (docs/porting/desktop-performance.md, section 9.33).
    fn draw(&self) {
        for _ in 0..8 {
            self.services.run_jobs();
            if !MediaContext::instance().has_composition_batches_in_flight() {
                return;
            }
        }
        panic!("a change is on its way after eight frames");
    }

    /// Panics where `shown` does not show what a new window with the same elements shows: every pixel, but for the rounding of a few at the
    /// rounded corners of its elements.
    fn assert_shows_what_a_new_window_shows(&self, shown: &Shown, content: &Control, what: &dyn std::fmt::Debug) {
        if let Some(other) = self.other_than_a_new_window(shown, content) {
            panic!("{other}, after {what:?}");
        }
    }

    /// The pixels in which `shown` is other than a new window with the same elements, in words.
    fn other_than_a_new_window(&self, shown: &Shown, content: &Control) -> Option<String> {
        let new = Shown::new(self, &copy(content));
        self.draw();
        let (shown, wanted) = (shown.pixels(), new.pixels());
        let differs = |index: &usize| shown[index * 4..index * 4 + 4] != wanted[index * 4..index * 4 + 4];
        let other: Vec<usize> = (0..shown.len() / 4).filter(differs).collect();
        let mut corners = Vec::new();
        // The content fills the window. It is in no canvas, so the place it has in one, which a change may have given it, places nothing.
        rounded_corners(content, (-Canvas::get_left(content), -Canvas::get_top(content)), &mut corners);
        let is_rounding = other.len() <= ROUNDED_PIXELS
            && other.iter().all(|index| {
                let at = Point::new((index % SIDE as usize) as f64 + 0.5, (index / SIDE as usize) as f64 + 0.5);
                (index * 4..index * 4 + 4).all(|index| shown[index].abs_diff(wanted[index]) <= ROUNDING)
                    && corners.iter().any(|corner| corner.contains(at))
            });
        // The coverage of an edge between the pixels is worked out from the part of the shape in the clip, too, and one step of it is one of 255: an
        // edge that is cut by a rectangle, or drawn twice, is a quarter of a pixel off, which is many steps.
        let is_step = !content.use_layout_rounding()
            && other.iter().all(|index| (index * 4..index * 4 + 4).all(|index| shown[index].abs_diff(wanted[index]) <= 1));
        let first = other.first().filter(|_| !is_rounding && !is_step)?;
        let pixel = |pixels: &[u8]| pixels[first * 4..first * 4 + 4].to_vec();
        let at = (first % SIDE as usize, first / SIDE as usize);
        Some(format!("{} pixels, the first at {at:?}: {:?}, not {:?}", other.len(), pixel(&shown), pixel(&wanted)))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        self.services.dispose();
        self.locator.dispose();
    }
}

/// The surface of a window in memory: the pixels of the frame it was given last.
struct Screen(Arc<Mutex<Vec<u8>>>);

impl IPlatformRenderSurface for Screen {
    fn as_framebuffer_surface(&self) -> Option<&dyn IFramebufferPlatformSurface> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IFramebufferPlatformSurface for Screen {
    fn create_framebuffer_render_target(&self) -> Rc<dyn IFramebufferRenderTarget> {
        let framebuffer = RetainedFramebuffer::new(PixelSize::new(SIDE, SIDE), PixelFormats::RGBA8888, AlphaFormat::Premul);
        let shown = self.0.clone();
        let lock = move |_: &_| {
            let shown = shown.clone();
            let locked = framebuffer.lock(Vector::new(96.0, 96.0), move |framebuffer| {
                let length = framebuffer.row_bytes() as usize * framebuffer.size().height as usize;
                // SAFETY: the framebuffer has that many bytes, and nothing writes to them while it is presented.
                let pixels = unsafe { std::slice::from_raw_parts(framebuffer.address(), length) };
                *shown.lock().unwrap() = pixels.to_vec();
            });
            (locked, FramebufferLockProperties::default())
        };
        Rc::new(FuncFramebufferRenderTarget::with_scene_info(lock, false))
    }
}

/// A window.
struct Shown {
    top_level: Ref<EmbeddableControlRoot>,
    screen: Arc<Mutex<Vec<u8>>>,
}

impl Shown {
    fn new(scope: &Scope, content: &Control) -> Shown {
        let screen = Arc::new(Mutex::new(Vec::new()));
        let window = MockWindowImpl::bare(MockImplKind::TopLevel);
        window.client_size.set(Size::new(f64::from(SIDE), f64::from(SIDE)));
        window.setup_surfaces(vec![Arc::new(Screen(screen.clone())) as Arc<dyn IPlatformRenderSurface>]);
        scope.services.setup(&window);

        let top_level = EmbeddableControlRoot::with_impl(window);
        top_level.set_template(Some(FuncControlTemplate::new(|_, scope| {
            let presenter = ContentPresenter::new();
            presenter.bind_binding(
                ContentPresenter::content_property().as_property(),
                &TemplateBinding::new(ContentControl::content_property().as_property()),
            );
            scope.register("PART_ContentPresenter", presenter.clone().upcast::<FerroObject>());
            presenter.upcast()
        })));
        top_level.prepare();
        top_level.start_rendering();
        top_level.set_content(Some(Control::boxed(content.to_ref())));
        Shown { top_level, screen }
    }

    fn pixels(&self) -> Vec<u8> {
        let pixels = self.screen.lock().unwrap().clone();
        assert_eq!((SIDE * SIDE * 4) as usize, pixels.len(), "the window was drawn");
        pixels
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.top_level.stop_rendering();
            self.top_level.dispose();
        }
    }
}

/// An element at a place of a canvas.
fn placed<T: ObjectType>(element: Ref<T>, left: f64, top: f64, width: f64, height: f64) -> Ref<Control>
where
    Ref<T>: IntoRef<Control>,
{
    let element: Ref<Control> = element.into_ref();
    Canvas::set_left(&element, left);
    Canvas::set_top(&element, top);
    element.set_width(width);
    element.set_height(height);
    element
}

/// The canvas in the border `element`, for its children.
fn inside(element: &Control) -> Option<Ref<Canvas>> {
    element.to_ref().cast::<Border>()?.child()?.cast::<Canvas>()
}

/// The squares at the rounded corners of `element`, which is in something at `at`, and of the elements in it, a pixel wider on every side.
fn rounded_corners(element: &Control, at: (f64, f64), corners: &mut Vec<Rect>) {
    let (left, top) = (at.0 + Canvas::get_left(element), at.1 + Canvas::get_top(element));
    let of_presenter = || element.to_ref().cast::<ContentPresenter>().map(|presenter| presenter.corner_radius());
    let radius = element.to_ref().cast::<Border>().map(|border| border.corner_radius()).or_else(of_presenter);
    let radius = radius.map_or(0.0, |radius| radius.top_left);
    if radius != 0.0 {
        let (right, bottom) = (left + element.width() - radius, top + element.height() - radius);
        for (x, y) in [(left, top), (right, top), (left, bottom), (right, bottom)] {
            corners.push(Rect::new(x, y, radius, radius).inflate(1.0));
        }
    }
    if let Some(canvas) = inside(element) {
        canvas.children().for_each(|child| rounded_corners(child, (left, top), corners));
    }
}

/// An element like `element` as it is now, with elements like those in it.
fn copy(element: &Control) -> Ref<Control> {
    let copied: Ref<Control> = if let Some(image) = element.to_ref().cast::<Image>() {
        let copied = Image::new();
        copied.set_source(image.source());
        copied.into_ref()
    } else if let Some(presenter) = element.to_ref().cast::<ContentPresenter>() {
        let copied = ContentPresenter::new();
        copied.set_corner_radius(presenter.corner_radius());
        copied.set_content(presenter.child().map(|child| Control::boxed(copy(&child))));
        copied.into_ref()
    } else {
        let border = element.to_ref().cast::<Border>().expect("a border or an image");
        let copied = Border::new();
        copied.set_background(border.background());
        copied.set_corner_radius(border.corner_radius());
        if let Some(canvas) = inside(element) {
            let children = Canvas::new();
            canvas.children().for_each(|child| children.children().add(copy(child)));
            copied.set_child(children);
        }
        copied.into_ref()
    };
    copied.set_clip_to_bounds(element.clip_to_bounds());
    copied.set_is_visible(element.is_visible());
    copied.set_opacity(element.opacity());
    copied.set_z_index(element.z_index());
    copied.set_use_layout_rounding(element.use_layout_rounding());
    placed(copied, Canvas::get_left(element), Canvas::get_top(element), element.width(), element.height())
}

/// A picture of eight by eight pixels.
fn picture() -> Rc<WriteableBitmap> {
    let (size, dpi) = (PixelSize::new(8, 8), Vector::new(96.0, 96.0));
    Rc::new(WriteableBitmap::new(size, dpi, Some(PixelFormats::RGBA8888), Some(AlphaFormat::Premul)))
}

/// Writes `color` to each pixel of `picture`. Nothing else than an element that is drawn again shows it.
fn paint(picture: &WriteableBitmap, color: [u8; 4]) {
    let locked = picture.lock();
    locked.with_data(&mut |data| data.chunks_exact_mut(4).for_each(|pixel| pixel.copy_from_slice(&color)));
    locked.dispose();
}

/// An element that draws the same drawing again, of which the picture in it is another one, between two others that change
/// places in the same frame: it is in the range of the list that is another one, and stays where it is.
#[test]
fn an_element_between_two_moves_that_is_drawn_again_is_shown() {
    let scope = Scope::new();
    let picture = picture();
    paint(&picture, [255, 0, 0, 255]);
    let canvas = Canvas::new();
    for index in 0..16 {
        let (left, top) = (f64::from(index % 4) * 20.0, f64::from(index / 4) * 20.0);
        let element = if index == 6 {
            let image = Image::new();
            image.set_source(Some(picture.clone()));
            placed(image, left, top, 16.0, 16.0)
        } else {
            let border = Border::new();
            border.set_background(Some(if index % 2 == 0 { Brushes::green() } else { Brushes::yellow() }));
            // Over the element after it.
            placed(border, left, top, 25.0, 16.0)
        };
        canvas.children().add(element);
    }
    let content = Border::new();
    content.set_child(canvas.clone());
    let content = placed(content, 0.0, 0.0, f64::from(SIDE), f64::from(SIDE));
    let shown = Shown::new(&scope, &content);
    scope.services.run_jobs();
    scope.assert_shows_what_a_new_window_shows(&shown, &content, &"the start");

    let image = canvas.children().get(6);
    let at = (4 * (SIDE * 28 + 48)) as usize;
    for (round, color) in [[0, 0, 255, 255], [0, 255, 255, 255], [255, 0, 255, 255]].into_iter().enumerate() {
        paint(&picture, color);
        image.invalidate_visual();
        canvas.children().move_item(round, round + 1);
        canvas.children().move_item(11 + round, 12 + round);
        scope.services.run_jobs();
        assert_eq!(color, shown.pixels()[at..at + 4], "round {round}");
        scope.assert_shows_what_a_new_window_shows(&shown, &content, &round);
    }
}

/// A clip with other corners shows other pixels of what is under it, also where the element that clips draws nothing itself: as an item
/// (section 9.115), and as a composition visual, which it is with an element of some opacity under it.
#[test]
fn a_clip_with_other_corners_is_shown() {
    let scope = Scope::new();
    for opacity in [1.0, 0.5] {
        let under = Border::new();
        under.set_background(Some(Brushes::green()));
        under.set_opacity(opacity);
        let canvas = Canvas::new();
        canvas.children().add(placed(under, -8.0, -8.0, f64::from(SIDE), f64::from(SIDE)));
        let clip = Border::new();
        clip.set_clip_to_bounds(true);
        clip.set_child(canvas);
        let content = placed(clip.clone(), 0.0, 0.0, f64::from(SIDE), f64::from(SIDE));
        let shown = Shown::new(&scope, &content);
        scope.draw();
        scope.assert_shows_what_a_new_window_shows(&shown, &content, &(opacity, "the start"));
        for corners in [12.0, 30.0, 0.0] {
            clip.set_corner_radius(CornerRadius::uniform(corners));
            scope.draw();
            scope.assert_shows_what_a_new_window_shows(&shown, &content, &(opacity, corners));
        }
    }
}

/// The same for a presenter, whose corners, clip and opacity change in any order, in its tree or out of it.
#[test]
fn a_presenter_shows_its_corners_after_any_changes() {
    let scope = Scope::new();
    // As many as usual, or `FERROUI_TEST_SEEDS` times as many.
    let times = std::env::var("FERROUI_TEST_SEEDS").map_or(1, |times| times.parse::<u64>().expect("a number"));
    for seed in 1..=24 * times {
        let mut dice = seed;
        let mut below = |count: usize| {
            dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (dice >> 33) as usize % count
        };
        let under = Border::new();
        under.set_background(Some(Brushes::green()));
        let presenter = ContentPresenter::new();
        presenter.set_content(Some(Control::boxed(under)));
        let presenter = placed(presenter, 8.0, 8.0, 64.0, 64.0);
        let canvas = Canvas::new();
        canvas.children().add(presenter.clone());
        let content = Border::new();
        content.set_child(canvas.clone());
        let content = placed(content, 0.0, 0.0, f64::from(SIDE), f64::from(SIDE));
        let shown = Shown::new(&scope, &content);
        let target = presenter.clone().cast::<ContentPresenter>().expect("a presenter");
        for step in 0..12 {
            let mut changes = Vec::new();
            for _ in 0..1 + below(3) {
                let change = (below(6), below(3));
                changes.push(change);
                match change {
                    (0 | 1, _) => target.set_clip_to_bounds(!target.clip_to_bounds()),
                    (2 | 3, radius) => target.set_corner_radius(CornerRadius::uniform(radius as f64 * 12.0)),
                    (4, _) => target.set_opacity(1.5 - target.opacity()),
                    (_, 0) => scope.commit(&shown),
                    _ if canvas.children().count() == 1 => {
                        canvas.children().remove(presenter.clone());
                    }
                    _ => canvas.children().add(presenter.clone()),
                }
            }
            scope.draw();
            scope.assert_shows_what_a_new_window_shows(&shown, &content, &(seed, step, changes));
        }
    }
}

/// After any changes, in one batch or several, a window shows in every pixel what a new one shows.
#[test]
fn a_window_shows_what_a_new_one_shows_after_any_changes() {
    any_changes(false, false);
}

/// The same with elements that get rounded corners and lose them, at which the renderer may round a pixel in another way.
#[test]
fn a_window_shows_what_a_new_one_shows_after_any_changes_of_rounded_elements() {
    any_changes(true, false);
}

/// The same where each place that changed is drawn by itself, as on a GPU: what is outside of a rectangle is kept, what is in it is cleared and
/// drawn (docs/porting/desktop-performance.md, section 9.150).
#[test]
fn a_window_that_is_drawn_place_by_place_shows_what_a_new_one_shows() {
    place_by_place(|| any_changes(false, false));
}

/// The same with elements between the pixels: an edge that covers a part of a pixel is not cut by a rectangle that ends there.
#[test]
fn a_window_that_is_drawn_place_by_place_has_the_soft_edges_of_a_new_one() {
    place_by_place(|| any_changes(false, true));
}

/// Has the frames of the windows that `test` makes drawn one changed rectangle at a time.
fn place_by_place(test: impl FnOnce()) {
    RECTS_APART_FOR_TESTS.set(Some(0));
    test();
    assert!(RECTS_APART_FOR_TESTS.take().is_some_and(|frames| frames > 0), "no frame was drawn that way");
}

/// `is_soft`: the elements begin and end between the pixels.
fn any_changes(has_corners: bool, is_soft: bool) {
    struct Dice(u64);

    impl Dice {
        fn below(&mut self, count: usize) -> usize {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 33) as usize % count
        }

        fn length(&mut self, count: usize) -> f64 {
            self.below(count) as f64
        }

        /// A part of a pixel, in quarters.
        fn part(&mut self, is_soft: bool) -> f64 {
            if is_soft { self.length(4) / 4.0 } else { 0.0 }
        }
    }

    let brushes: Vec<Option<Rc<dyn IBrush>>> = vec![
        None,
        Some(Brushes::red()),
        Some(Brushes::green()),
        Some(Brushes::blue()),
        Some(Brushes::yellow()),
        Some(Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(0x80, 0xFF, 0x00, 0xFF)))),
    ];
    let element = |random: &mut Dice, pictures: &mut Vec<Rc<WriteableBitmap>>| -> Ref<Control> {
        let (left, top) = (random.length(90) - 10.0, random.length(90) - 10.0);
        let (width, height) = (6.0 + random.length(50), 6.0 + random.length(50));
        let (left, top) = (left + random.part(is_soft), top + random.part(is_soft));
        let (width, height) = (width + random.part(is_soft), height + random.part(is_soft));
        if random.below(8) == 0 {
            pictures.push(picture());
            let image = Image::new();
            image.set_source(pictures.last().map(|picture| picture.clone() as Rc<dyn IImage>));
            return placed(image, left, top, width, height);
        }
        let border = Border::new();
        border.set_background(brushes[random.below(brushes.len())].clone());
        border.set_clip_to_bounds(random.below(3) == 0);
        border.set_child(Canvas::new());
        placed(border, left, top, width, height)
    };

    let mut others = Vec::new();
    for seed in 1..=40 {
        let scope = Scope::new();
        let mut random = Dice(seed);
        let mut pictures = Vec::new();
        let content = Border::new();
        content.set_child(Canvas::new());
        // The elements in it inherit that.
        content.set_use_layout_rounding(!is_soft);
        let content = placed(content, 0.0, 0.0, f64::from(SIDE), f64::from(SIDE));
        let mut all = vec![content.clone()];
        for _ in 0..24 {
            let child = element(&mut random, &mut pictures);
            // Under one of the first of them, so that some have many children.
            let parent = (0..).find_map(|_| inside(&all[random.below(all.len().min(6))])).expect("the first is a border");
            parent.children().add(child.clone());
            all.push(child);
        }
        let shown = Shown::new(&scope, &content);
        scope.services.run_jobs();
        scope.assert_shows_what_a_new_window_shows(&shown, &content, &"the start");

        let mut away: Vec<Ref<Control>> = Vec::new();
        for step in 0..30 {
            let mut changes = Vec::new();
            for _ in 0..1 + random.below(4) {
                let changed = all[random.below(all.len())].clone();
                let parent = (0..).find_map(|_| inside(&all[random.below(6)])).expect("the first is a border");
                let children = parent.children();
                let count = children.count();
                let change = random.below(16);
                changes.push(change);
                match change {
                    0..=3 if count > 1 => children.move_item(random.below(count), random.below(count)),
                    4 if count > 2 => children.move_range(random.below(count - 1), 2, random.below(2) * (count - 1)),
                    5 if count > 0 && away.len() < 4 => {
                        let child = children.get(random.below(count));
                        children.remove(child.clone());
                        away.push(child);
                    }
                    6 if !away.is_empty() => {
                        let child = away.remove(random.below(away.len()));
                        // Not into itself, or into what went with it.
                        if parent.to_ref().upcast::<FerroObject>() != child.clone().upcast::<FerroObject>()
                            && !child.is_visual_ancestor_of(&parent)
                        {
                            children.insert(random.below(count + 1), child);
                        } else {
                            away.push(child);
                        }
                    }
                    7 => Canvas::set_left(&changed, random.length(90) - 10.0 + random.part(is_soft)),
                    8 => changed.set_height(6.0 + random.length(50) + random.part(is_soft)),
                    9 => changed.set_clip_to_bounds(!changed.clip_to_bounds()),
                    10 => changed.set_is_visible(!changed.is_visible() || changed == content),
                    11 => changed.set_opacity(if changed.opacity() == 1.0 { 0.5 } else { 1.0 }),
                    12 => changed.set_z_index(1 - changed.z_index()),
                    13 => {
                        if let Some(border) = changed.cast::<Border>() {
                            border.set_background(brushes[random.below(brushes.len())].clone());
                        }
                    }
                    14 if has_corners => {
                        if let Some(border) = changed.cast::<Border>() {
                            let is_round = border.corner_radius() != CornerRadius::default();
                            border.set_corner_radius(if is_round { CornerRadius::default() } else { CornerRadius::uniform(4.0) });
                        }
                    }
                    15 => {
                        for picture in &pictures {
                            paint(picture, [random.below(2) as u8 * 255, 0, random.below(2) as u8 * 255, 255]);
                        }
                        all.iter().filter_map(|element| element.to_ref().cast::<Image>()).for_each(|image| image.invalidate_visual());
                    }
                    _ => {}
                }
                if random.below(3) == 0 {
                    scope.commit(&shown);
                }
            }
            scope.draw();
            if let Some(other) = scope.other_than_a_new_window(&shown, &content) {
                others.push(format!("seed {seed}, step {step}, changes {changes:?}: {other}"));
                break;
            }
        }
    }
    assert!(others.is_empty(), "{} of 40 seeds:\n{}", others.len(), others.join("\n"));
}
