//! ABI-aligned UI primitive structs and coalesced [`UiPrimitiveBatch`] submission (Modernization Track 4).
//!
//! Common affine UI visuals (rounded/solid rectangles, borders, outset box shadows, glyph runs,
//! and bitmap sprites) are flattened into GPU-ready `#[repr(C)]` POD records with explicit
//! 4-byte boolean/padding fields ([`PaddedBool32`]) so contiguous slices can be uploaded directly
//! to instanced GPU structured/storage buffers. Non-standard draws (arbitrary paths, gradients,
//! masks, effects, 3D scenes) remain in procedural command streams ([`CustomDrawSlice`]).

use crate::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use crate::media::{BoxShadow, BoxShadows, Color, IBrush, IPen};
use crate::platform::{IBitmapImpl, IDrawingContextImpl, IGlyphRunImpl, LtrbRect};
use crate::{Matrix, Rect, RoundedRect, Vector};

/// Explicit 4-byte GPU-aligned boolean preventing undefined Rust struct padding bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct PaddedBool32(pub u32);

impl PaddedBool32 {
    pub const FALSE: Self = Self(0);
    pub const TRUE: Self = Self(1);

    #[inline]
    pub const fn from_bool(value: bool) -> Self {
        if value { Self::TRUE } else { Self::FALSE }
    }

    #[inline]
    pub const fn as_bool(self) -> bool {
        self.0 != 0
    }
}

/// [`UiQuad`] flag bits.
pub const UI_QUAD_HAS_FILL: u32 = 1 << 0;
pub const UI_QUAD_HAS_BORDER: u32 = 1 << 1;
pub const UI_QUAD_HAS_CLIP: u32 = 1 << 2;
pub const UI_QUAD_IS_ROUNDED: u32 = 1 << 3;

/// [`UiShadow`], [`UiGlyphRunHeader`], and [`UiSpriteHeader`] shared clip flag bit.
pub const UI_PRIMITIVE_HAS_CLIP: u32 = 1 << 0;

/// GPU-aligned solid/rounded rectangle with optional uniform border.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct UiQuad {
    /// Local rectangle `[x, y, width, height]`.
    pub bounds: [f32; 4],
    /// Uniform corner radii `[top_left, top_right, bottom_right, bottom_left]`.
    pub corner_radii: [f32; 4],
    /// Straight RGBA fill color in `0.0..=1.0` (alpha pre-multiplied by brush opacity).
    pub fill_rgba: [f32; 4],
    /// Straight RGBA border color in `0.0..=1.0`.
    pub border_rgba: [f32; 4],
    /// Optional local clip rectangle `[x, y, width, height]` when `UI_QUAD_HAS_CLIP` is set.
    pub clip_bounds: [f32; 4],
    /// 2D affine transform `[m11, m12, m21, m22, m31, m32]`.
    pub transform: [f32; 6],
    /// Border stroke thickness.
    pub border_width: f32,
    /// Effective opacity multiplier.
    pub opacity: f32,
    /// Painter's z-order assigned by `BoundsOrderIndex`.
    pub draw_order: u32,
    /// Bitmask of `UI_QUAD_*` flags.
    pub flags: u32,
}

const _: () = assert!(std::mem::size_of::<UiQuad>() == 120);

impl UiQuad {
    /// Reinterprets a slice of [`UiQuad`]s as an ABI-aligned byte slice for GPU instance uploads.
    #[inline]
    pub fn slice_as_bytes(slice: &[Self]) -> &[u8] {
        // SAFETY: `UiQuad` is `#[repr(C)]` composed solely of `f32`/`u32` fields with no padding.
        unsafe { std::slice::from_raw_parts(slice.as_ptr() as *const u8, std::mem::size_of_val(slice)) }
    }

    #[inline]
    pub fn matrix(&self) -> Matrix {
        Matrix::new(
            self.transform[0] as f64,
            self.transform[1] as f64,
            self.transform[2] as f64,
            self.transform[3] as f64,
            self.transform[4] as f64,
            self.transform[5] as f64,
        )
    }

    #[inline]
    pub fn local_clip(&self) -> Option<Rect> {
        if self.flags & UI_QUAD_HAS_CLIP != 0 {
            Some(Rect::new(
                self.clip_bounds[0] as f64,
                self.clip_bounds[1] as f64,
                self.clip_bounds[2] as f64,
                self.clip_bounds[3] as f64,
            ))
        } else {
            None
        }
    }

    #[inline]
    pub fn rounded_rect(&self) -> RoundedRect {
        let rect = Rect::new(
            self.bounds[0] as f64,
            self.bounds[1] as f64,
            self.bounds[2] as f64,
            self.bounds[3] as f64,
        );
        if self.flags & UI_QUAD_IS_ROUNDED != 0 {
            RoundedRect::new(
                rect,
                Vector::new(self.corner_radii[0] as f64, self.corner_radii[0] as f64),
                Vector::new(self.corner_radii[1] as f64, self.corner_radii[1] as f64),
                Vector::new(self.corner_radii[2] as f64, self.corner_radii[2] as f64),
                Vector::new(self.corner_radii[3] as f64, self.corner_radii[3] as f64),
            )
        } else {
            RoundedRect::from_rect(rect)
        }
    }
}

/// GPU-aligned analytic SDF/erf box shadow primitive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct UiShadow {
    /// Local rectangle `[x, y, width, height]`.
    pub bounds: [f32; 4],
    /// Uniform corner radii `[top_left, top_right, bottom_right, bottom_left]`.
    pub corner_radii: [f32; 4],
    /// Straight RGBA shadow color in `0.0..=1.0`.
    pub color_rgba: [f32; 4],
    /// Optional local clip rectangle `[x, y, width, height]` when `UI_PRIMITIVE_HAS_CLIP` is set.
    pub clip_bounds: [f32; 4],
    /// 2D affine transform `[m11, m12, m21, m22, m31, m32]`.
    pub transform: [f32; 6],
    /// Shadow offset `[offset_x, offset_y]`.
    pub offset: [f32; 2],
    /// Gaussian blur radius.
    pub blur_radius: f32,
    /// Spread expansion.
    pub spread: f32,
    /// Painter's z-order assigned by `BoundsOrderIndex`.
    pub draw_order: u32,
    /// Explicit 4-byte boolean (`PaddedBool32::TRUE` for inset shadows).
    pub is_inset: PaddedBool32,
    /// Bitmask of `UI_PRIMITIVE_*` flags.
    pub flags: u32,
    /// Explicit 4-byte zero padding for 8-byte alignment.
    pub _pad: u32,
}

const _: () = assert!(std::mem::size_of::<UiShadow>() == 120);

impl UiShadow {
    /// Reinterprets a slice of [`UiShadow`]s as an ABI-aligned byte slice for GPU instance uploads.
    #[inline]
    pub fn slice_as_bytes(slice: &[Self]) -> &[u8] {
        // SAFETY: `UiShadow` is `#[repr(C)]` composed solely of `f32`/`u32`/`PaddedBool32` with explicit padding.
        unsafe { std::slice::from_raw_parts(slice.as_ptr() as *const u8, std::mem::size_of_val(slice)) }
    }

    #[inline]
    pub fn matrix(&self) -> Matrix {
        Matrix::new(
            self.transform[0] as f64,
            self.transform[1] as f64,
            self.transform[2] as f64,
            self.transform[3] as f64,
            self.transform[4] as f64,
            self.transform[5] as f64,
        )
    }

    #[inline]
    pub fn local_clip(&self) -> Option<Rect> {
        if self.flags & UI_PRIMITIVE_HAS_CLIP != 0 {
            Some(Rect::new(
                self.clip_bounds[0] as f64,
                self.clip_bounds[1] as f64,
                self.clip_bounds[2] as f64,
                self.clip_bounds[3] as f64,
            ))
        } else {
            None
        }
    }
}

/// GPU-aligned POD metadata header for a batched glyph run.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct UiGlyphRunHeader {
    /// Local glyph-run bounds `[x, y, width, height]`.
    pub bounds: [f32; 4],
    /// Straight RGBA foreground color in `0.0..=1.0`.
    pub color_rgba: [f32; 4],
    /// Optional local clip rectangle `[x, y, width, height]` when `UI_PRIMITIVE_HAS_CLIP` is set.
    pub clip_bounds: [f32; 4],
    /// 2D affine transform `[m11, m12, m21, m22, m31, m32]`.
    pub transform: [f32; 6],
    /// Font em size.
    pub font_size: f32,
    /// Painter's z-order assigned by `BoundsOrderIndex`.
    pub draw_order: u32,
    /// Bitmask of `UI_PRIMITIVE_*` flags.
    pub flags: u32,
    /// Explicit zero padding.
    pub _pad: u32,
}

const _: () = assert!(std::mem::size_of::<UiGlyphRunHeader>() == 88);

/// Borrowed glyph run entry inside [`UiPrimitiveBatch::GlyphRuns`].
pub struct UiGlyphRunItem<'a> {
    pub header: UiGlyphRunHeader,
    pub foreground: Option<&'a dyn IBrush>,
    pub glyph_run: &'a dyn IGlyphRunImpl,
    pub transform: Matrix,
    pub local_clip: Option<Rect>,
    pub font_key: u64,
}

/// GPU-aligned POD metadata header for a batched textured image sprite.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct UiSpriteHeader {
    /// Source sub-rectangle `[x, y, width, height]` in bitmap pixels.
    pub source_rect: [f32; 4],
    /// Destination rectangle `[x, y, width, height]` in local coordinates.
    pub dest_rect: [f32; 4],
    /// Optional local clip rectangle `[x, y, width, height]` when `UI_PRIMITIVE_HAS_CLIP` is set.
    pub clip_bounds: [f32; 4],
    /// 2D affine transform `[m11, m12, m21, m22, m31, m32]`.
    pub transform: [f32; 6],
    /// Sprite opacity in `0.0..=1.0`.
    pub opacity: f32,
    /// Painter's z-order assigned by `BoundsOrderIndex`.
    pub draw_order: u32,
    /// Bitmask of `UI_PRIMITIVE_*` flags.
    pub flags: u32,
    /// Explicit zero padding.
    pub _pad: u32,
}

const _: () = assert!(std::mem::size_of::<UiSpriteHeader>() == 88);

/// Borrowed bitmap sprite entry inside [`UiPrimitiveBatch::Sprites`].
pub struct UiSpriteItem<'a> {
    pub header: UiSpriteHeader,
    pub bitmap: &'a dyn IBitmapImpl,
    pub source_rect: Rect,
    pub dest_rect: Rect,
    pub opacity: f64,
    pub transform: Matrix,
    pub local_clip: Option<Rect>,
    pub texture_key: u64,
}

/// Reference to a procedural command slice (arbitrary paths, masks, effects, `DrawScene3D`, custom ops).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CustomDrawSlice {
    pub draw_order: u32,
    pub op_index: u32,
    pub bounds: LtrbRect,
}

/// Coalesced slice of homogeneous UI primitives sharing compatible painter's order.
pub enum UiPrimitiveBatch<'a> {
    Quads(&'a [UiQuad]),
    Shadows(&'a [UiShadow]),
    GlyphRuns { font_key: u64, items: &'a [UiGlyphRunItem<'a>] },
    Sprites { texture_key: u64, items: &'a [UiSpriteItem<'a>] },
}

/// Packs a [`Color`] and brush `opacity` into straight RGBA `f32` channels.
#[inline]
pub fn color_to_rgba_f32(color: Color, opacity: f64) -> [f32; 4] {
    let alpha = (color.a as f64 / 255.0) * opacity.clamp(0.0, 1.0);
    [
        color.r as f32 / 255.0,
        color.g as f32 / 255.0,
        color.b as f32 / 255.0,
        alpha as f32,
    ]
}

/// Converts straight RGBA `f32` channels back into an 8-bit [`Color`].
#[inline]
pub fn rgba_f32_to_color(rgba: [f32; 4]) -> Color {
    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::from_argb(to_u8(rgba[3]), to_u8(rgba[0]), to_u8(rgba[1]), to_u8(rgba[2]))
}

/// Converts a 2D affine [`Matrix`] into `[m11, m12, m21, m22, m31, m32]`.
#[inline]
pub fn matrix_to_affine_f32(m: Matrix) -> [f32; 6] {
    [m.m11 as f32, m.m12 as f32, m.m21 as f32, m.m22 as f32, m.m31 as f32, m.m32 as f32]
}

/// Default pixel-identical fallback for [`IDrawingContextImpl::draw_primitive_batches`].
pub fn replay_primitive_batches_default<C: IDrawingContextImpl + ?Sized>(
    canvas: &mut C,
    batches: &[UiPrimitiveBatch<'_>],
) {
    if batches.is_empty() {
        return;
    }
    let saved_transform = canvas.transform();
    let mut current_transform = saved_transform;
    let empty_shadows = BoxShadows::default();

    for batch in batches {
        match batch {
            UiPrimitiveBatch::Quads(quads) => {
                for quad in *quads {
                    let m = quad.matrix();
                    if m != current_transform {
                        canvas.set_transform(m);
                        current_transform = m;
                    }
                    let clip = quad.local_clip();
                    if let Some(clip_rect) = clip {
                        canvas.push_clip(clip_rect);
                    }
                    let fill_brush = (quad.flags & UI_QUAD_HAS_FILL != 0)
                        .then(|| ImmutableSolidColorBrush::new(rgba_f32_to_color(quad.fill_rgba)));
                    let border_pen = (quad.flags & UI_QUAD_HAS_BORDER != 0).then(|| {
                        ImmutablePen::from_uint32(
                            rgba_f32_to_color(quad.border_rgba).to_uint32(),
                            quad.border_width as f64,
                        )
                    });
                    let brush_ref: Option<&dyn IBrush> = fill_brush.as_ref().map(|b| b as &dyn IBrush);
                    let pen_ref: Option<&dyn IPen> = border_pen.as_ref().map(|p| p as &dyn IPen);
                    canvas.draw_rectangle(brush_ref, pen_ref, quad.rounded_rect(), &empty_shadows);
                    if clip.is_some() {
                        canvas.pop_clip();
                    }
                }
            }
            UiPrimitiveBatch::Shadows(shadows) => {
                for shadow in *shadows {
                    let m = shadow.matrix();
                    if m != current_transform {
                        canvas.set_transform(m);
                        current_transform = m;
                    }
                    let clip = shadow.local_clip();
                    if let Some(clip_rect) = clip {
                        canvas.push_clip(clip_rect);
                    }
                    let rect = Rect::new(
                        shadow.bounds[0] as f64,
                        shadow.bounds[1] as f64,
                        shadow.bounds[2] as f64,
                        shadow.bounds[3] as f64,
                    );
                    let rrect = if shadow.corner_radii.iter().any(|&r| r > 0.0) {
                        RoundedRect::new(
                            rect,
                            Vector::new(shadow.corner_radii[0] as f64, shadow.corner_radii[0] as f64),
                            Vector::new(shadow.corner_radii[1] as f64, shadow.corner_radii[1] as f64),
                            Vector::new(shadow.corner_radii[2] as f64, shadow.corner_radii[2] as f64),
                            Vector::new(shadow.corner_radii[3] as f64, shadow.corner_radii[3] as f64),
                        )
                    } else {
                        RoundedRect::from_rect(rect)
                    };
                    let box_shadow = BoxShadow {
                        offset_x: shadow.offset[0] as f64,
                        offset_y: shadow.offset[1] as f64,
                        blur: shadow.blur_radius as f64,
                        spread: shadow.spread as f64,
                        color: rgba_f32_to_color(shadow.color_rgba),
                        is_inset: shadow.is_inset.as_bool(),
                    };
                    let box_shadows = BoxShadows::new(box_shadow);
                    canvas.draw_rectangle(None, None, rrect, &box_shadows);
                    if clip.is_some() {
                        canvas.pop_clip();
                    }
                }
            }
            UiPrimitiveBatch::GlyphRuns { items, .. } => {
                for item in *items {
                    if item.transform != current_transform {
                        canvas.set_transform(item.transform);
                        current_transform = item.transform;
                    }
                    if let Some(clip_rect) = item.local_clip {
                        canvas.push_clip(clip_rect);
                    }
                    canvas.draw_glyph_run(item.foreground, item.glyph_run);
                    if item.local_clip.is_some() {
                        canvas.pop_clip();
                    }
                }
            }
            UiPrimitiveBatch::Sprites { items, .. } => {
                for item in *items {
                    if item.transform != current_transform {
                        canvas.set_transform(item.transform);
                        current_transform = item.transform;
                    }
                    if let Some(clip_rect) = item.local_clip {
                        canvas.push_clip(clip_rect);
                    }
                    canvas.draw_bitmap(item.bitmap, item.opacity, item.source_rect, item.dest_rect);
                    if item.local_clip.is_some() {
                        canvas.pop_clip();
                    }
                }
            }
        }
    }

    if current_transform != saved_transform {
        canvas.set_transform(saved_transform);
    }
}

/// Computes a stable font-grouping key for a glyph run (em size + concrete type identity).
#[inline]
pub fn glyph_run_font_key(glyph_run: &dyn IGlyphRunImpl) -> u64 {
    let em_bits = (glyph_run.font_rendering_em_size() as f32).to_bits() as u64;
    let type_tag = glyph_run.type_id_hash();
    (type_tag << 32) ^ em_bits
}

#[doc(hidden)]
trait IGlyphRunImplExt {
    fn type_id_hash(&self) -> u64;
}

impl IGlyphRunImplExt for dyn IGlyphRunImpl {
    #[inline]
    fn type_id_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = rustc_hash::FxHasher::default();
        self.as_any().type_id().hash(&mut h);
        h.finish()
    }
}
