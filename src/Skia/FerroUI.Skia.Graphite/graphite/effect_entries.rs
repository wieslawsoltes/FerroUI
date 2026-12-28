//! The effects of an application (programs in SkSL) a Graphite context has the code of.
//!
//! The first draw of an effect adds its code to the context, which nothing may read meanwhile
//! (`pipeline_gate.rs`). Where that draw is made is not where the frame draws it: a frame can be played by the
//! threads of the bands. So a frame that is about to draw an effect that is new to the context tells it
//! ([`EffectEntries::comes`]), and the effect is drawn here first, alone, on a recorder that is never snapped: its
//! code is added, and nothing is compiled or drawn. That recorder and its surface are made with the context
//! ([`Unseen`]) and stay with it, so a new effect costs a draw and not a texture, and no frame lets go of them. A trim
//! of the memory does, and so does a list that is full ([`MOST_KNOWN`]); the next new effect then makes them again.

use super::SharedContext;
use ferroui_skia_core::gpu::Undisturbed;
use skia_safe::gpu::graphite;
use skia_safe::gpu::Mipmapped;
use skia_safe::runtime_effect::{ChildPtr, ChildType};
use skia_safe::{
    color_filters, gradient, shaders, BlendMode, Blender, Color, Color4f, Data, ImageInfo, Paint, Point, RuntimeEffect,
    Shader, Surface, TileMode,
};
#[cfg(all(test, target_os = "macos", feature = "metal"))]
use std::cell::Cell;
use std::cell::RefCell;
use std::sync::{Arc, Weak};

/// A program is made anew when the memory of the process is trimmed, so the list is begun again at this many.
const MOST_KNOWN: usize = 512;

/// The effects a context has the code of. A context and its prewarms have one list.
pub(super) struct EffectEntries {
    context: Weak<SharedContext>,
    known: RefCell<Vec<RuntimeEffect>>,
    /// What new effects are drawn on.
    unseen: RefCell<Option<Unseen>>,
    #[cfg(all(test, target_os = "macos", feature = "metal"))]
    unseen_made: Cell<usize>,
}

/// A surface nobody sees, on a recorder that is never snapped. Both go while the context is there.
pub(super) struct Unseen {
    // Before the surface: one that goes while it has a recorder makes a pass of what was drawn on it, with buffers for
    // the uniforms. Nobody needs those draws.
    _recorder: graphite::Recorder,
    surface: Surface,
}

#[cfg(all(test, target_os = "macos", feature = "metal"))]
ferroui_rendering_contracts::ferro_thread_local! {
    static LIVING: Cell<usize> = const { Cell::new(0) };
}

#[cfg(all(test, target_os = "macos", feature = "metal"))]
impl Drop for Unseen {
    fn drop(&mut self) {
        LIVING.set(LIVING.get() - 1);
    }
}

/// The address of the program, which is that of the program alone as long as somebody holds it.
fn address(effect: &RuntimeEffect) -> usize {
    const _: () = assert!(std::mem::size_of::<RuntimeEffect>() == std::mem::size_of::<usize>());
    // SAFETY: a handle of the binding is transparent over the pointer to the native object.
    unsafe { *(effect as *const RuntimeEffect).cast::<usize>() }
}

impl EffectEntries {
    pub(super) fn of(context: &Arc<SharedContext>, unseen: Option<Unseen>) -> Self {
        Self {
            context: Arc::downgrade(context),
            known: RefCell::default(),
            unseen: RefCell::new(unseen),
            #[cfg(all(test, target_os = "macos", feature = "metal"))]
            unseen_made: Cell::default(),
        }
    }

    #[cfg(all(test, target_os = "macos", feature = "metal"))]
    pub(super) fn count(&self) -> usize {
        self.known.borrow().len()
    }

    /// Lets go of what new effects are drawn on: when the memory is trimmed, when the list is begun again, and before
    /// the context ends.
    #[cold]
    pub(super) fn rest(&self) {
        let unseen = self.unseen.borrow_mut().take();
        drop(unseen);
    }

    /// How many surfaces were made to draw new effects on, beside that of the context.
    #[cfg(all(test, target_os = "macos", feature = "metal"))]
    pub(super) fn unseen_made(&self) -> usize {
        self.unseen_made.get()
    }

    /// How many surfaces for new effects the contexts of this thread have.
    #[cfg(all(test, target_os = "macos", feature = "metal"))]
    pub(super) fn unseen_living() -> usize {
        LIVING.get()
    }

    /// A draw with `effect` comes next: adds its code where the context does not have it.
    #[inline]
    pub(super) fn comes(&self, effect: &RuntimeEffect) {
        let address_of_effect = address(effect);
        if !self.known.borrow().iter().any(|known| address(known) == address_of_effect) {
            self.add(effect);
        }
    }

    /// [`ISkiaGrContext::undisturbed`](ferroui_skia_core::gpu::ISkiaGrContext::undisturbed) for the context and its
    /// prewarms.
    pub(super) fn undisturbed(&self, waits: bool) -> Option<Undisturbed> {
        let Some(context) = self.context.upgrade() else { return Some(Undisturbed::default()) };
        let gate = context.gate();
        Some(Undisturbed::with(if waits { gate.alone() } else { gate.try_alone()? }))
    }

    #[cold]
    fn add(&self, effect: &RuntimeEffect) {
        // Skia finds the code by the text of the program.
        let has_text = self.known.borrow().iter().any(|known| known.source() == effect.source());
        if !has_text {
            let Some(context) = self.context.upgrade() else { return };
            let mut unseen = self.unseen.borrow_mut();
            if unseen.is_none() {
                let recorder = {
                    let mut context = context.lock();
                    if context.is_device_lost() { None } else { context.make_recorder(None) }
                };
                *unseen = recorder.and_then(Unseen::on);
                #[cfg(all(test, target_os = "macos", feature = "metal"))]
                self.unseen_made.set(self.unseen_made.get() + 1);
            }
            let Some(on) = unseen.as_mut() else { return };
            let _alone = context.gate().alone();
            on.draw(effect);
        }
        let mut known = self.known.borrow_mut();
        if known.len() == MOST_KNOWN {
            known.clear();
            // Effects that come again are drawn again, and a recorder that is never snapped keeps all its draws.
            self.rest();
        }
        known.push(effect.clone());
    }
}

impl Unseen {
    pub(super) fn on(mut recorder: graphite::Recorder) -> Option<Self> {
        let info = ImageInfo::new_n32_premul((1, 1), None);
        let surface = graphite::surfaces::render_target(&mut recorder, &info, Mipmapped::No, None, None)?;
        #[cfg(all(test, target_os = "macos", feature = "metal"))]
        LIVING.set(LIVING.get() + 1);
        Some(Self { _recorder: recorder, surface })
    }

    /// Draws `effect` once, with children that draw nothing of note.
    fn draw(&mut self, effect: &RuntimeEffect) {
        self.surface.canvas().draw_paint(&paint_with(effect));
    }
}

/// A paint that draws with `effect`.
fn paint_with(effect: &RuntimeEffect) -> Paint {
    // Colours that differ from pixel to pixel: a filter of one colour would be computed for the paint.
    let pixels = || -> Option<Shader> {
        let colors = [Color4f::from(Color::BLACK), Color4f::from(Color::WHITE)];
        let colors = gradient::Colors::new(&colors, None, TileMode::Clamp, None);
        let gradient = gradient::Gradient::new(colors, gradient::Interpolation::default());
        gradient::shaders::linear_gradient((Point::new(0.0, 0.0), Point::new(4.0, 4.0)), &gradient, None)
    };
    let children: Option<Vec<ChildPtr>> = effect
        .children()
        .iter()
        .map(|child| {
            Some(match child.ty() {
                ChildType::Shader => ChildPtr::Shader(shaders::color(Color::BLACK)),
                ChildType::ColorFilter => ChildPtr::ColorFilter(color_filters::srgb_to_linear_gamma()),
                ChildType::Blender => ChildPtr::Blender(Blender::mode(BlendMode::SrcOver)),
            })
        })
        .collect();
    let children = children.unwrap_or_default();
    let uniforms = Data::new_copy(&vec![0; effect.uniform_size()]);
    let mut paint = Paint::default();
    if effect.allow_shader() {
        paint.set_shader(effect.make_shader(uniforms, &children, None));
    } else if effect.allow_color_filter() {
        paint.set_shader(pixels());
        paint.set_color_filter(effect.make_color_filter(uniforms, Some(children.as_slice())));
    } else {
        paint.set_shader(pixels());
        paint.set_blender(effect.make_blender(uniforms, Some(children.as_slice())));
    }
    paint
}
