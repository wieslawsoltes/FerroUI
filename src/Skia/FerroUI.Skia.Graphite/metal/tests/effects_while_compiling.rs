//! The effects of an application (programs in SkSL) that come to a context while its pipelines compile
//! (`graphite/pipeline_gate.rs`): the code of an effect is added to the context only when nothing reads it.

use super::custom_effect_validation::{draw_registered, image, registered};
use super::*;
use crate::graphite::pipeline_gate::{effect_waits, Gate};
use crate::graphite::GraphiteGrContext;
use ferroui_base::platform::MemoryTrimLevel;
use ferroui_base::Matrix;
use ferroui_skia_core::{ISkiaApiLease, ISkiaApiLeaseFeature};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A colour filter that adds `level` to the red.
fn filter(level: impl std::fmt::Display) -> skia_safe::RuntimeEffect {
    let program = format!("half4 main(half4 color) {{ return color + half4({level}.0 / 255.0, 0, 0, 0); }}");
    skia_safe::RuntimeEffect::make_for_color_filter(program, None).expect("a colour filter")
}

/// Has another thread compile for the context of `gate` until `until` is over, while `call` runs on this one.
fn while_a_pipeline_compiles<R>(gate: &'static Gate, until: impl FnOnce() + Send, call: impl FnOnce() -> R) -> R {
    std::thread::scope(|threads| {
        let (begins, begun) = mpsc::channel();
        threads.spawn(move || {
            gate.compiling(|| {
                begins.send(()).unwrap();
                until();
            });
        });
        begun.recv().unwrap();
        call()
    })
}

/// An effect that is new to a context waits for the pipelines that compile, and one the context has does not, nor
/// does the same program compiled again.
#[test]
fn a_new_effect_waits_for_the_pipelines_that_compile_and_a_known_one_does_not() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let gr_context = super::super::SkiaMetalGpu::new(device.clone(), None, None).gr_context();
    let compile_ended = std::sync::atomic::AtomicBool::new(false);
    let ended = || compile_ended.load(std::sync::atomic::Ordering::SeqCst);

    let gate = gr_context.gate();
    let effect = filter(1);
    while_a_pipeline_compiles(
        gate,
        || {
            let end = Instant::now() + Duration::from_secs(20);
            while gate.waiting() == 0 && Instant::now() < end {
                std::thread::yield_now();
            }
            compile_ended.store(true, std::sync::atomic::Ordering::SeqCst);
        },
        || {
            gr_context.effect_comes(&effect);
            assert!(ended(), "the effect came while a pipeline compiled");
        },
    );
    assert_eq!(1, gr_context.known_effects());

    let (release, released) = mpsc::channel::<()>();
    let came = while_a_pipeline_compiles(
        gate,
        move || {
            let _ = released.recv_timeout(Duration::from_secs(20));
        },
        || {
            let begun = Instant::now();
            gr_context.effect_comes(&effect);
            gr_context.effect_comes(&filter(1));
            let took = begun.elapsed();
            let _ = release.send(());
            took
        },
    );
    assert!(came < Duration::from_secs(20), "a known effect waited");
    // The program that was compiled again is another object with the same code.
    assert_eq!(2, gr_context.known_effects());
}

/// The prewarm of a render target is put off while pipelines compile, draws nothing then, and draws when nothing
/// does.
#[test]
fn a_prewarm_is_put_off_while_pipelines_compile() {
    let Some(window) = Window::new() else { return };
    let mut painted = 0;
    let mut prewarm = || window.target.prewarm(&window.prewarm_scene(), &mut |_| painted += 1);

    let (release, released) = mpsc::channel::<()>();
    while_a_pipeline_compiles(
        window.gr_context.gate(),
        move || {
            let _ = released.recv_timeout(Duration::from_secs(20));
        },
        || {
            assert!(!prewarm());
            assert!(window.target.is_prewarm_put_off());
            let _ = release.send(());
        },
    );
    assert_eq!(0, painted);
    assert!(prewarm_when_nothing_compiles(&*window.target, &window.prewarm_scene(), &mut |_| painted += 1));
    assert_eq!(1, painted);
}

/// Everything FerroUI draws with a program in SkSL tells the context of it first: what the prewarm of the backend
/// and the custom effects of the library draw is known to the context.
#[test]
fn the_effects_of_the_backend_and_of_the_library_are_known_to_the_context() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::with_side(&device, 256, 2.0);
    let stand_in = image(|x, y| [(x * 4) as u8, 128, (y * 4) as u8, 255]);
    let stand_in = stand_in.bitmap().expect("the image of the stand-in");
    target.draw(|context| draw_registered(context, &registered(), &*stand_in, 2.0));
    // Ten shaders of the library, and the blender of those that are masked by what they are drawn over.
    assert_eq!(11, target.gr_context.known_effects());

    target.draw(|context| {
        let skia = context.as_any_mut().downcast_mut::<DrawingContextImpl>().expect("the drawing context of Skia");
        assert_eq!(7, skia.prewarm_runtime_effects());
    });
    assert_eq!(18, target.gr_context.known_effects(), "and the seven of the compositor");
}

/// New effects are added on the surface that is made with the context, whenever they come. A trim of the memory lets go
/// of it, and the effects that are new after that share another one.
#[test]
fn new_effects_come_on_the_surface_of_the_context() {
    let Some(window) = Window::new() else { return };
    let stand_in = image(|x, y| [(x * 4) as u8, 128, (y * 4) as u8, 255]);
    let stand_in = stand_in.bitmap().expect("the image of the stand-in");
    let registered = registered();
    let draws = &mut |context: &mut dyn IDrawingContextImpl| {
        draw_registered(context, &registered, &*stand_in, Window::SCALING);
    };
    assert!(prewarm_when_nothing_compiles(&*window.target, &window.prewarm_scene(), draws));
    let known = || (window.gr_context.known_effects(), window.gr_context.surfaces_for_effects());
    assert_eq!((11, 0), known());

    for (frame, expected) in [(14, 0), (17, 1), (20, 1)].into_iter().enumerate() {
        if frame == 1 {
            window.gr_context.trim_memory(MemoryTrimLevel::Idle);
        }
        for _ in 0..8 {
            window.gr_context.flush();
        }
        for level in 1..4 {
            window.gr_context.effect_comes(&filter(10 * frame as u8 + level));
        }
        assert_eq!(expected, known());
    }
}

/// What new effects are drawn on is there as long as the context, one for all its frames, and goes when the memory is
/// trimmed or the context ends, whichever way that is. It goes as if nothing had been drawn there: Skia would make a
/// pass of the draws of a surface that ends, with buffers for their uniforms.
#[test]
fn what_new_effects_are_drawn_on_goes_with_a_trim_or_the_context_and_makes_nothing() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    type End = fn(Rc<GraphiteGrContext>) -> Option<Rc<GraphiteGrContext>>;
    let living = GraphiteGrContext::living_surfaces_for_effects;
    let made = |effects: u8, end: End| {
        let gr_context = super::super::SkiaMetalGpu::new(device.clone(), None, None).gr_context();
        for level in 1..=effects {
            gr_context.effect_comes(&filter(level));
            (0..20).for_each(|_| gr_context.flush());
            assert_eq!(1, living());
        }
        assert_eq!(usize::from(effects), gr_context.known_effects());
        let mut rest = None;
        let work = device_work::count(&device, || rest = end(gr_context));
        assert_eq!(0, living());
        drop(rest);
        (work.textures, work.buffers)
    };
    let trimmed: [(&str, End); 3] = [
        ("trimmed at rest", |gr_context| {
            gr_context.trim_memory(MemoryTrimLevel::Idle);
            Some(gr_context)
        }),
        ("trimmed in the background", |gr_context| {
            gr_context.trim_memory(MemoryTrimLevel::Background);
            Some(gr_context)
        }),
        ("trimmed as far as it goes", |gr_context| {
            gr_context.trim_memory(MemoryTrimLevel::Critical);
            Some(gr_context)
        }),
    ];
    let ended: [(&str, End); 2] = [
        ("disposed of", |gr_context| {
            gr_context.dispose();
            Some(gr_context)
        }),
        ("dropped", |_| None),
    ];
    for (name, end) in trimmed.into_iter().chain(ended) {
        assert_eq!(made(0, end), made(3, end), "{name}");
    }
}

/// More different effects than the list of a context has room for, again and again: each round draws them again, and
/// what they are drawn on is made anew each time the list is full. Its recorder is never snapped and keeps its draws,
/// so one that stayed would grow for as long as the program draws them.
#[test]
fn effects_that_come_again_and_again_do_not_add_up_on_one_surface() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let gr_context = super::super::SkiaMetalGpu::new(device.clone(), None, None).gr_context();
    let state = || {
        (
            gr_context.known_effects(),
            gr_context.surfaces_for_effects(),
            GraphiteGrContext::living_surfaces_for_effects(),
        )
    };
    let effects: Vec<_> = (0..513).map(filter).collect();
    // The last one finds the list full. It is drawn on the surface of the context, which goes with the list.
    effects.iter().for_each(|effect| gr_context.effect_comes(effect));
    assert_eq!((1, 0, 0), state());
    // The second round makes a surface. The last effect but one finds the list full, and the last one makes another.
    effects.iter().for_each(|effect| gr_context.effect_comes(effect));
    assert_eq!((2, 2, 1), state());
}

/// Effects that come first in the 200th frame, and while a pipeline compiles: they wait for it, and draw what they draw
/// in a first frame.
#[test]
fn an_effect_that_comes_first_in_frame_200_draws_what_it_draws_in_the_first() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let stand_in = image(|x, y| [(x * 4) as u8, 128, (y * 4) as u8, 255]);
    let stand_in = stand_in.bitmap().expect("the image of the stand-in");
    let effects = |target: &GraphiteTarget| {
        target.draw(|context| {
            context.clear(Colors::WHITE);
            draw_registered(context, &registered(), &*stand_in, 2.0);
        });
        target.gr_context.flush();
    };
    let [first, late] = [(); 2].map(|()| GraphiteTarget::with_side(&device, 256, 2.0));
    effects(&first);

    for _ in 1..200 {
        late.draw(|context| context.clear(Colors::WHITE));
        late.gr_context.flush();
    }
    let gate = late.gr_context.gate();
    let has_ended = std::sync::atomic::AtomicBool::new(false);
    while_a_pipeline_compiles(
        gate,
        || {
            let end = Instant::now() + Duration::from_secs(20);
            while gate.waiting() == 0 && Instant::now() < end {
                std::thread::yield_now();
            }
            has_ended.store(true, std::sync::atomic::Ordering::SeqCst);
        },
        || {
            effects(&late);
            assert!(has_ended.load(std::sync::atomic::Ordering::SeqCst), "an effect came while a pipeline compiled");
        },
    );
    assert_eq!((11, 0), (late.gr_context.known_effects(), late.gr_context.surfaces_for_effects()));

    let [first, late] = [&first, &late].map(GraphiteTarget::snapshot);
    let [first, late] = [&first, &late].map(|drawn| drawn.as_any().downcast_ref::<ImmutableBitmap>().unwrap());
    let mut colours = std::collections::HashSet::new();
    for (x, y) in (0..256).step_by(5).flat_map(|y| (0..256).step_by(5).map(move |x| (x, y))) {
        assert_eq!(pixel(first, x, y), pixel(late, x, y), "at {x}, {y}");
        colours.insert(pixel(first, x, y));
    }
    assert!(colours.len() > 1, "nothing is drawn");
}

/// A window on a texture.
struct Window {
    texture: Id,
    target: Rc<dyn IRenderTarget>,
    context: ferroui_skia_core::SkiaContext,
    gr_context: Rc<GraphiteGrContext>,
    scene: RenderTargetSceneInfo,
    _surface: std::sync::Arc<dyn IPlatformRenderSurface>,
}

impl Window {
    const SIDE: i32 = 128;
    const SCALING: f64 = 2.0;

    fn new() -> Option<Self> {
        let Some(device) = TestMetalDevice::try_new() else {
            eprintln!("skipped: no Metal device available");
            return None;
        };
        let size = PixelSize::new(Self::SIDE, Self::SIDE);
        // SAFETY: the device handle is valid for the lifetime of `device`.
        let texture = unsafe { create_texture(device.device, Self::SIDE as usize, Self::SIDE as usize) };
        assert!(!texture.is_null());
        let surface: std::sync::Arc<dyn IPlatformRenderSurface> = std::sync::Arc::new(TextureSurface {
            texture: texture as usize,
            size,
            presented: Default::default(),
            waits: Waits::default(),
        });
        let gpu = super::super::SkiaMetalGpu::new(device, None, None);
        let gr_context = gpu.gr_context();
        let context = ferroui_skia_core::SkiaContext::new(Some(gpu));
        let target = context.create_render_target(std::slice::from_ref(&surface));
        let scene = RenderTargetSceneInfo::new(size, Self::SCALING, CompositionTransparencyLevel::None);
        Some(Self { texture, target, context, gr_context, scene, _surface: surface })
    }

    fn prewarm_scene(&self) -> RenderTargetSceneInfo {
        RenderTargetSceneInfo::new(PixelSize::new(256, 256), Self::SCALING, CompositionTransparencyLevel::None)
    }

    /// Draws a frame: a rounded clip that is turned (an effect of the compositor), and `more`.
    fn frame(&self, more: impl FnOnce(&mut dyn IDrawingContextImpl)) {
        let (mut frame, _) = self.target.create_drawing_context(&self.scene);
        frame.clear(Colors::WHITE);
        frame.set_transform(Matrix::create_rotation(0.2) * Matrix::create_scale(Self::SCALING, Self::SCALING));
        frame.push_clip_rounded(RoundedRect::from_radius(Rect::new(4.0, 4.0, 40.0, 40.0), 8.0));
        frame.draw_rectangle(
            Some(&red()),
            None,
            RoundedRect::from_rect(Rect::new(0.0, 0.0, 32.0, 32.0)),
            &BoxShadows::default(),
        );
        frame.pop_clip();
        more(&mut *frame);
        frame.dispose();
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.target.dispose();
        self.context.dispose();
        // SAFETY: balances the +1 of `newTextureWithDescriptor:`; Skia no longer references the texture.
        unsafe { send(self.texture, sel(b"release\0")) };
    }
}

/// Windows that begin at the same time on many threads, each on a context of its own: the second frame draws the
/// effects of the compositor ahead, then those of the library are, 18 in all, while the pipelines of all of them
/// compile. The place of the code moves with the 9th and with the 18th effect of a context, and whoever compiled at
/// that moment read what was no longer there: about one run of all tests in five ended so before the gate.
///
/// `FERROUI_WINDOWS_WITH_EFFECTS` says how many windows; without it there are few.
#[test]
fn windows_that_begin_at_the_same_time_draw_their_effects_while_pipelines_compile() {
    let windows = std::env::var("FERROUI_WINDOWS_WITH_EFFECTS").ok().and_then(|count| count.parse().ok()).unwrap_or(16);
    let begun = Instant::now();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|threads| {
        for _ in 0..8 {
            threads.spawn(|| {
                let stand_in = image(|x, y| [(x * 4) as u8, 128, (y * 4) as u8, 255]);
                let stand_in = stand_in.bitmap().expect("the image of the stand-in");
                let registered = registered();
                while next.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < windows {
                    let pool = crate::graphite::AutoReleasePool::new();
                    let Some(window) = Window::new() else { return };
                    window.frame(|_| {});
                    window.frame(|_| {});
                    let draws = &mut |context: &mut dyn IDrawingContextImpl| {
                        draw_registered(context, &registered, &*stand_in, Window::SCALING);
                    };
                    // A frame between two tries, as the compositor asks.
                    let mut tries = 0;
                    while !window.target.prewarm(&window.prewarm_scene(), draws) {
                        assert!(window.target.is_prewarm_put_off());
                        tries += 1;
                        if tries == 8 {
                            // A frame that draws the effects itself does not wait for the prewarm.
                            break;
                        }
                        window.frame(|_| {});
                    }
                    window.frame(|context| draw_registered(context, &registered, &*stand_in, 1.0));
                    drop(window);
                    pool.dispose();
                }
            });
        }
    });
    let (waits, all, longest) = effect_waits();
    eprintln!(
        "{windows} windows in {:.1?}; effects waited {waits} times for pipelines of this process, {all:.1?} in all, at most {longest:.1?}",
        begun.elapsed()
    );
}

/// The lease of the native API of a drawing context.
fn lease(context: &mut dyn IDrawingContextImpl) -> Rc<dyn ISkiaApiLease> {
    let feature = context
        .get_feature(TypeId::of::<dyn ISkiaApiLeaseFeature>())
        .and_then(|feature| feature.downcast_ref::<Rc<dyn ISkiaApiLeaseFeature>>().cloned());
    feature.expect("the drawing context leases the API of Skia").lease()
}

/// Draws a square of the red `level` with an effect of the client's own.
fn draw_own_effect(lease: &dyn ISkiaApiLease, level: u8) {
    let program = format!("half4 main(float2 at) {{ return half4({level}.0 / 255.0, 0, 0, 1); }}");
    let effect = skia_safe::RuntimeEffect::make_for_shader(program, None).expect("a shader");
    let mut paint = skia_safe::Paint::default();
    paint.set_shader(effect.make_shader(skia_safe::Data::new_empty(), &[], None));
    lease.with_sk_canvas(&mut |canvas| {
        canvas.draw_rect(skia_safe::Rect::from_wh(20.0, 20.0), &paint);
    });
}

/// Whether nobody is alone at the gate now. The threads of the pool may compile what was drawn.
fn is_free(gate: &'static Gate) -> bool {
    !gate.is_alone()
}

/// Runs `call` on a thread of its own, which has to end: one that waits for itself does not.
fn ends(call: impl FnOnce() + Send + 'static) {
    let (done, is_done) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        call();
        let _ = done.send(());
    });
    if is_done.recv_timeout(Duration::from_secs(60)) == Err(mpsc::RecvTimeoutError::Timeout) {
        panic!("the thread waits for ever");
    }
    thread.join().unwrap();
}

/// The client of a lease is alone at the gate of the context: its own effects come while nothing compiles. What it
/// does meanwhile waits for nobody: a flush compiles its pipelines and submits them, another drawing context of the
/// same GPU draws effects of FerroUI and has a lease of its own, and the pixels are read back.
#[test]
fn the_client_of_a_lease_does_not_wait_for_itself() {
    ends(|| {
        let Some(device) = TestMetalDevice::try_new() else {
            eprintln!("skipped: no Metal device available");
            return;
        };
        let gpu = super::super::SkiaMetalGpu::new(device.clone(), None, None);
        let (outer, inner) = (GraphiteTarget::of(gpu.clone(), 64, 1.0), GraphiteTarget::of(gpu, 64, 1.0));
        let gate = outer.gr_context.gate();
        outer.draw(|context| {
            let lease = lease(context);
            assert!(!is_free(gate), "the client is alone");
            draw_own_effect(&*lease, 3);
            outer.gr_context.flush();
            assert!(!is_free(gate), "and is after a flush");

            inner.draw(|context| {
                context.clear(Colors::WHITE);
                let skia = context.as_any_mut().downcast_mut::<DrawingContextImpl>().expect("the context of Skia");
                assert_eq!(7, skia.prewarm_runtime_effects(), "effects FerroUI adds");
                let inside = self::lease(context);
                draw_own_effect(&*inside, 4);
                inside.dispose();
                assert!(!is_free(gate), "the outer lease is not over");
            });
            assert_eq!((4, 0, 0, 255), inner.pixel(8, 8));
            assert!(!is_free(gate));
            lease.dispose();
            assert!(is_free(gate), "the lease is over");
        });
        assert_eq!((3, 0, 0, 255), outer.pixel(8, 8));
        inner.layer.dispose();
        outer.dispose();
    });
}

/// A lease that is kept beyond its frame, against its rules, holds nothing up after the frame.
#[test]
fn a_lease_that_is_kept_beyond_its_frame_leaves_the_gate() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let target = GraphiteTarget::new(&device);
    let gate = target.gr_context.gate();
    let mut context = target.layer.create_drawing_context();
    let kept = lease(&mut *context);
    assert!(!is_free(gate));
    // The end of a drawing context that is leased is an error, and the drawing context goes with it.
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let mut context = context;
        context.dispose();
    }));
    assert!(ended.is_err());
    assert!(is_free(gate), "the frame is over");
    kept.dispose();
    assert!(is_free(gate));
}

/// A context that ends while a client has a lease waits for its compiles, which the lease does not hold up.
#[test]
fn a_context_ends_beside_a_lease() {
    ends(|| {
        let Some(device) = TestMetalDevice::try_new() else {
            eprintln!("skipped: no Metal device available");
            return;
        };
        let target = GraphiteTarget::new(&device);
        let gate = target.gr_context.gate();
        let mut context = target.layer.create_drawing_context();
        let lease = lease(&mut *context);
        draw_own_effect(&*lease, 5);
        target.gr_context.dispose();
        assert!(is_free(gate));
        lease.dispose();
        drop(context);
        target.dispose();
    });
}

/// How long the frames of a window took that began, showed the effects of the library and went.
fn frames_of_a_new_window(is_over: &std::sync::atomic::AtomicBool) -> Option<(Duration, Duration, usize)> {
    let pool = crate::graphite::AutoReleasePool::new();
    let stand_in = image(|x, y| [(x * 4) as u8, 128, (y * 4) as u8, 255]);
    let stand_in = stand_in.bitmap().expect("the image of the stand-in");
    let registered = registered();
    let window = Window::new()?;
    let (mut first, mut longest, mut meanwhile) = (Duration::ZERO, Duration::ZERO, 0);
    for frame in 0..6 {
        let begun = Instant::now();
        window.frame(|context| {
            if frame >= 3 {
                draw_registered(context, &registered, &*stand_in, 1.0);
            }
        });
        let took = begun.elapsed();
        if frame == 0 {
            first = took;
        }
        longest = longest.max(took);
        meanwhile += usize::from(!is_over.load(std::sync::atomic::Ordering::SeqCst));
    }
    drop(window);
    pool.dispose();
    Some((first, longest, meanwhile))
}

/// A lease that is kept open for long in one window, beside another window that begins on a thread of its own and
/// compiles its pipelines: the other one draws all its frames meanwhile.
///
/// With `FERROUI_LEASE_MS` the lease lasts that long, and the times of the other window are printed, with the lease and
/// without it, in turns.
#[test]
fn a_lease_of_one_window_does_not_hold_up_the_frames_of_another_one() {
    let Some(leasing) = Window::new() else { return };
    let measured: Option<u64> = std::env::var("FERROUI_LEASE_MS").ok().and_then(|value| value.parse().ok());
    let turns = if measured.is_some() { 20 } else { 1 };
    let mut times = [Vec::new(), Vec::new()];
    for turn in 0..turns * 2 {
        // With, without, without, with: neither has the better place.
        let has_lease = matches!(turn % 4, 0 | 3);
        let is_over = std::sync::atomic::AtomicBool::new(false);
        // Pipelines of the leasing window that the threads of the pool have or are about to have.
        let _ = leasing.target.prewarm(&leasing.prewarm_scene(), &mut |_| {});
        std::thread::scope(|threads| {
            let mut other = None;
            leasing.frame(|context| {
                let lease = has_lease.then(|| lease(context));
                let begun = Instant::now();
                let thread = threads.spawn(|| frames_of_a_new_window(&is_over));
                match measured {
                    Some(lasts) => std::thread::sleep(Duration::from_millis(lasts).saturating_sub(begun.elapsed())),
                    None => {
                        let end = Instant::now() + Duration::from_secs(60);
                        while !thread.is_finished() && Instant::now() < end {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                    }
                }
                is_over.store(true, std::sync::atomic::Ordering::SeqCst);
                if let Some(lease) = lease {
                    draw_own_effect(&*lease, 6);
                    lease.dispose();
                }
                other = Some(thread);
            });
            let (first, longest, meanwhile) = other.unwrap().join().unwrap().expect("a Metal device");
            if measured.is_none() {
                assert_eq!(6, meanwhile, "the frames of the other window");
            }
            times[usize::from(!has_lease)].push((first, longest));
        });
    }
    if let Some(lasts) = measured {
        for (name, mut times) in [format!("beside a lease of {lasts} ms"), "without one".into()].into_iter().zip(times) {
            let middle = times.len() / 2;
            times.sort_by_key(|(first, _)| *first);
            let first = (times[middle].0, times[times.len() - 1].0);
            times.sort_by_key(|(_, longest)| *longest);
            let longest = (times[middle].1, times[times.len() - 1].1);
            eprintln!(
                "another window {name}: first frame {:.1?} (at most {:.1?}), longest frame {:.1?} (at most {:.1?})",
                first.0, first.1, longest.0, longest.1
            );
        }
    }
}
