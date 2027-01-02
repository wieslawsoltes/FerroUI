//! Pictures as scenes, drawn by the pure-Rust backend.

use crate::build::*;
use ferroui_drawingml::drawing::{Image, ImageCache, Scene};
use ferroui_platform_core::FerroLocator;
use ferroui_render::{Color, Renderer};
use ferroui_rendering_contracts::platform::{
    IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl,
};

const OPAQUE_RED: u32 = 0xFFFF_0000;
const PAPER: [u8; 3] = [255; 3];
const RED_DOT: [u8; 3] = [255, 0, 0];
const BLUE_DOT: [u8; 3] = [0, 0, 255];

fn renderer() -> Renderer {
    let renderer = Renderer::new().unwrap();
    FerroLocator::current_mutable()
        .bind::<dyn IFontManagerImpl>()
        .to_constant(renderer.font_manager().clone())
        .bind::<dyn ITextShaperImpl>()
        .to_constant(renderer.text_shaper().unwrap().clone())
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(renderer.render_interface().clone());
    renderer
}

struct Page {
    pixels: Vec<[u8; 3]>,
    width: usize,
}

impl Page {
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        self.pixels[y * self.width + x]
    }
}

fn draw_scene(renderer: &Renderer, scene: &Scene, width: u32, height: u32) -> Page {
    let target = renderer.create_offscreen(width, height);
    target.draw(|canvas| {
        canvas.clear(Color::from_rgb(255, 255, 255));
        scene.draw_to(canvas.raw_context());
    });
    let buffer = target.read_pixels();
    let swaps = buffer.format == ferroui_graphics_contracts::platform::PixelFormat::BGRA8888;
    let dot = |[a, b, c, _]: &[u8; 4]| if swaps { [*c, *b, *a] } else { [*a, *b, *c] };
    Page {
        pixels: buffer.pixels.as_chunks::<4>().0.iter().map(dot).collect(),
        width: width as usize,
    }
}

/// Draws a picture on white paper.
fn draw(data: &[u8]) -> Page {
    let renderer = renderer();
    let (scene, size) =
        ferroui_metafile::read(data, &**renderer.render_interface()).expect("a metafile");
    draw_scene(
        &renderer,
        &scene,
        size.width.round() as u32,
        size.height.round() as u32,
    )
}

#[test]
fn shapes_are_drawn_in_their_clips() {
    let file = Wmf::new(60, 40)
        .no_pen(0)
        .brush(0, RED, 0)
        .select(1)
        .record(0x0416, &[30, 50, 10, 10]);
    let page = draw(
        &file
            .record(0x0415, &[20, 20, 10, 10])
            .rectangle(0, 0, 60, 40)
            .build(),
    );
    assert_eq!(
        (page.at(25, 15), page.at(15, 25), page.at(45, 25)),
        (RED_DOT, RED_DOT, RED_DOT)
    );
    // The hole, and beside the clip.
    assert_eq!(
        (page.at(15, 15), page.at(5, 20), page.at(55, 20)),
        (PAPER, PAPER, PAPER)
    );
}

#[test]
fn nothing_goes_beyond_the_picture() {
    let data = Wmf::new(20, 20)
        .no_pen(0)
        .brush(0, RED, 0)
        .select(1)
        .rectangle(-50, -50, 90, 90)
        .build();
    let renderer = renderer();
    let (scene, _) = ferroui_metafile::read(&data, &**renderer.render_interface()).unwrap();
    let page = draw_scene(&renderer, &scene, 40, 40);
    assert_eq!(
        (page.at(10, 10), page.at(30, 10), page.at(10, 30)),
        (RED_DOT, PAPER, PAPER)
    );
}

#[test]
fn bands_of_color_have_no_gaps() {
    let mut file = Wmf::placed([0, 0, 100, 1000], 480)
        .no_pen(0)
        .brush(0, RED, 0)
        .select(1);
    for band in 0..143 {
        file = file.rectangle(0, band * 7, 100, band * 7 + 7);
    }
    let page = draw(&file.build());
    assert!((1..199).all(|y| page.at(10, y) == RED_DOT));
}

#[test]
fn colors_below_are_inverted() {
    let file = Wmf::new(40, 20)
        .no_pen(0)
        .brush(0, RED, 0)
        .select(1)
        .rectangle(0, 0, 20, 20);
    let page = draw(&file.pat_blt(DSTINVERT, [0, 0, 40, 20]).build());
    assert_eq!(
        (page.at(10, 10), page.at(30, 10)),
        ([0, 255, 255], [0, 0, 0])
    );
}

#[test]
fn a_masked_picture_shows_what_is_below() {
    let mask = Dib::new(2, 1, 24, 0, &[], &[0, 0, 0, 255, 255, 255, 0, 0]);
    let picture = Dib::new(2, 1, 24, 0, &[], &[0, 0, 255, 0, 0, 0, 0, 0]);
    let file = Wmf::new(40, 20)
        .no_pen(0)
        .brush(0, BLUE, 0)
        .select(1)
        .rectangle(0, 0, 40, 20);
    let file = file.stretch_dib(SRCAND, &mask, [0, 0, 2, 1], [0, 0, 40, 20]);
    let page = draw(
        &file
            .stretch_dib(SRCPAINT, &picture, [0, 0, 2, 1], [0, 0, 40, 20])
            .build(),
    );
    assert_eq!((page.at(3, 10), page.at(36, 10)), (RED_DOT, BLUE_DOT));
}

#[test]
fn bitmaps_are_turned_with_their_corners() {
    let image = [
        longs(&[1, 2, 2, 8, 0x26_200A, 0]),
        longs(&[OPAQUE_RED as i32, 0xFF00_00FF_u32 as i32, 0, 0]),
    ];
    let corners = [longs(&[0, 2]), floats(&[0.0, 0.0, 2.0, 2.0]), longs(&[3])];
    // The left side is at the top.
    let points = floats(&[80.0, 0.0, 80.0, 80.0, 0.0, 0.0]);
    let records = Plus::header(false).object(kind::IMAGE | 1, &image.concat());
    let records = records.record(0x401B, 1, &[corners.concat(), points].concat());
    let page = draw(&Emf::new(1, 1).plus(&records).build());
    assert_eq!(
        (page.at(70, 10), page.at(70, 70), page.at(10, 40)),
        (RED_DOT, BLUE_DOT, PAPER)
    );
}

#[test]
fn gradients_and_patterns_fill_their_shapes() {
    let blue = 0xFF00_00FF_u32 as i32;
    let linear = [
        longs(&[4, 0, 0]),
        floats(&[0.0, 0.0, 96.0, 96.0]),
        longs(&[OPAQUE_RED as i32, blue, 0, 0]),
    ];
    let fill = [longs(&[4, 1]), floats(&[0.0, 0.0, 96.0, 96.0])].concat();
    let records = Plus::header(false)
        .object(kind::BRUSH | 4, &linear.concat())
        .record(0x400A, 0, &fill);
    let page = draw(&Emf::new(1, 1).plus(&records).build());
    let (left, right) = (page.at(2, 50), page.at(93, 50));
    assert!(
        left[0] > 240 && left[2] < 15 && right[2] > 240 && right[0] < 15,
        "{left:?} {right:?}"
    );

    // Lines that go down, 8 pixels from each other.
    let file = Wmf::new(40, 40)
        .no_pen(0)
        .brush(2, RED, 1)
        .select(1)
        .rectangle(0, 0, 40, 40);
    let page = draw(&file.build());
    let red = (0..40).filter(|x| page.at(*x, 20)[1] < 128).count();
    assert_eq!(red, 5);
}

#[test]
fn text_is_drawn_and_clips() {
    let renderer = renderer();
    if renderer
        .font_manager()
        .get_installed_font_family_names(false)
        .is_empty()
    {
        return;
    }
    let count = |page: &Page, is_ink: fn(&[u8; 3]) -> bool| {
        page.pixels.iter().filter(|dot| is_ink(dot)).count()
    };
    let file = Wmf::new(100, 40)
        .transparent()
        .font(-30, 0, 0, "Arial")
        .select(0)
        .text_color(RED);
    let page = draw(&file.text(5, 2, b"HHH").build());
    assert!(count(&page, |dot| dot[1] < 64) > 100);
    // The letters as a clip.
    let letters = Emf::new(1, 1)
        .no_pen()
        .brush(1, BLUE)
        .font(2, -40, 0, "Arial")
        .record(18, &[1])
        .record(59, &[]);
    let letters = letters
        .text([5, 5], 0, [0; 4], &utf16("HH"), &[])
        .record(60, &[])
        .record(67, &[5]);
    let page = draw(&letters.rectangle(0, 0, 96, 96).build());
    let ink = count(&page, |dot| dot[0] < 64);
    assert!((100..3000).contains(&ink), "{ink}");
}

#[test]
fn the_cache_of_images_takes_the_reader() {
    let renderer = renderer();
    let render = &**renderer.render_interface();
    let reader = ferroui_metafile::vector_reader();
    let data: std::sync::Arc<[u8]> = Wmf::new(30, 20)
        .no_pen(0)
        .rectangle(0, 0, 9, 9)
        .build()
        .into();
    // The media type is a wrong one.
    let (scene, size) = reader(
        &Image {
            data,
            content_type: "image/x-emf".into(),
        },
        render,
    )
    .unwrap();
    assert_eq!((scene.count(), size.width, size.height), (1, 30.0, 20.0));
    assert!(reader(
        &Image {
            data: b"GIF89a".as_slice().into(),
            content_type: "image/gif".into()
        },
        render
    )
    .is_none());
    ImageCache::default().add_vector_reader(reader);
}
