//! Page objects to drawing commands (`scene.rs`).
//!
//! Every page object is read through PDFium's public API and FerroUI's read-only getters and
//! becomes geometry, brushes, pens, bitmaps and groups:
//!
//! | PDF | Scene |
//! |-----|-------|
//! | path (`f`, `f*`, `S`, `B`) | a geometry with its fill rule, a brush and a pen (width, caps, joins, dashes) |
//! | text | the glyph outlines PDFium positions, as one geometry per text object, filled and/or stroked by the render mode |
//! | image | a bitmap, with its soft mask as alpha; a stencil mask is the fill colour with the mask as alpha |
//! | axial and radial shadings, shading patterns | linear and radial gradient brushes from the sampled shading functions |
//! | form XObject | a group with the form's matrix |
//! | clip paths (`W`, `W*`, text clips) | geometry clips |
//! | blend modes, constant alpha of groups | compositing layers |
//! | soft masks (alpha and luminosity) | an isolated layer masked with `DestinationIn` (and luminance to alpha) |
//! | annotations | their normal appearance streams, as groups |
//!
//! What is not represented yet is drawn in a simpler way and listed in `PageScene::approximations`:
//! function-based and mesh shadings (filled with their background or average colour), tiling
//! patterns (their first colour), the transfer function of a soft mask, and pattern strokes.

use crate::image_cache::{ImageCache, ImageKeyBuilder};
use crate::scene::{Group, Layer, Node, PageScene, SoftMask};
use ferroui_base::media::immutable::{
    ImmutableDashStyle, ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutablePen, ImmutableRadialGradientBrush,
    ImmutableSolidColorBrush,
};
use ferroui_base::media::imaging::{Bitmap, BitmapBlendingMode};
use ferroui_base::media::{
    Color, FillRule, Geometry, GradientSpreadMethod, IBrush, IImmutableBrush, IPen, PathCommand, PenLineCap, PenLineJoin,
    StreamGeometry,
};
use ferroui_base::platform::{AlphaFormat, PixelFormat};
use ferroui_base::{Matrix, PixelSize, Point, Rect, Ref, RelativePoint, RelativeScalar, RelativeUnit, Size, Vector};
use ferroui_pdfium_sys as sys;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The images of a document, shared by the scenes of its pages (`image_cache.rs`).
pub(crate) type DocumentImages = Rc<RefCell<ImageCache<Rc<Bitmap>>>>;

/// How many colours an axial or radial shading is sampled at for its gradient stops.
const GRADIENT_SAMPLES: usize = 64;
/// How deep form XObjects may nest before the rest is left out (a guard against cycles that
/// PDFium already breaks, and against pathological documents).
const MAX_DEPTH: usize = 32;

/// The matrix from a page's PDF coordinates (y up, from the crop box) to points from its top left
/// corner with its rotation applied, and the page's size in points.
pub(crate) fn page_transform(page: sys::FPDF_PAGE) -> (Matrix, Size) {
    let mut bounds = sys::FS_RECTF::default();
    // SAFETY: valid page; `bounds` is written.
    let (left, top, width, height) = if unsafe { sys::FPDF_GetPageBoundingBox(page, &mut bounds) } != 0 {
        let left = bounds.left.min(bounds.right) as f64;
        let top = bounds.top.max(bounds.bottom) as f64;
        (left, top, (bounds.right - bounds.left).abs() as f64, (bounds.top - bounds.bottom).abs() as f64)
    } else {
        // SAFETY: valid page.
        let (w, h) = unsafe { (sys::FPDF_GetPageWidthF(page) as f64, sys::FPDF_GetPageHeightF(page) as f64) };
        (0.0, h, w, h)
    };
    let flip = Matrix::new(1.0, 0.0, 0.0, -1.0, -left, top);
    // SAFETY: valid page.
    let rotation = unsafe { sys::FPDFPage_GetRotation(page) }.rem_euclid(4);
    // Clockwise quarter turns in the y-down space of the unrotated page.
    let (rotate, size) = match rotation {
        1 => (Matrix::new(0.0, 1.0, -1.0, 0.0, height, 0.0), Size::new(height, width)),
        2 => (Matrix::new(-1.0, 0.0, 0.0, -1.0, width, height), Size::new(width, height)),
        3 => (Matrix::new(0.0, -1.0, 1.0, 0.0, 0.0, width), Size::new(height, width)),
        _ => (Matrix::IDENTITY, Size::new(width, height)),
    };
    (flip * rotate, size)
}

/// Builds the scene of a loaded page; its images come from, and go to, the images of the document.
pub(crate) fn build_scene(page: sys::FPDF_PAGE, images: &DocumentImages) -> PageScene {
    let (to_top_left, size) = page_transform(page);
    let mut converter = PageConverter { page, glyphs: HashMap::new(), images: images.clone(), approximations: Vec::new() };

    // SAFETY: valid page; objects are read by index while the page is loaded.
    let objects: Vec<sys::FPDF_PAGEOBJECT> =
        unsafe { (0..sys::FPDFPage_CountObjects(page)).map(|index| sys::FPDFPage_GetObject(page, index)).collect() };
    let mut children = converter.convert_list(&objects, to_top_left, 0);
    children.extend(converter.annotations());

    let mut approximations = converter.approximations;
    approximations.sort_unstable();
    approximations.dedup();
    let root = Group { transform: Some(to_top_left), children, ..Group::default() }.into_node();
    PageScene { root: vec![root], size, approximations }
}

struct PageConverter {
    page: sys::FPDF_PAGE,
    /// Glyph outlines in em units, by PDFium's glyph path (stable while the document is open).
    glyphs: HashMap<usize, Rc<[Segment]>>,
    /// One bitmap per decoded image, for every page of the document.
    images: DocumentImages,
    approximations: Vec<&'static str>,
}

/// A segment of a PDFium path, in its own coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Segment {
    kind: i32,
    point: Point,
    close: bool,
}

impl PageConverter {
    /// Converts a list of objects in one coordinate space; `ctm` maps that space to the page's
    /// top-left points (for hairlines). Consecutive objects with the same clip share one group.
    fn convert_list(&mut self, objects: &[sys::FPDF_PAGEOBJECT], ctm: Matrix, depth: usize) -> Vec<Node> {
        let mut nodes = Vec::new();
        let mut current: Option<(Vec<ClipPath>, Vec<Node>)> = None;
        for &object in objects {
            if object.is_null() {
                continue;
            }
            let clip = self.clip_of(object);
            let Some(node) = self.convert_object(object, ctm, depth) else { continue };
            match &mut current {
                Some((key, group)) if *key == clip => group.push(node),
                _ => {
                    if let Some((key, group)) = current.take() {
                        nodes.push(self.clipped(key, group));
                    }
                    current = Some((clip, vec![node]));
                }
            }
        }
        if let Some((key, group)) = current {
            nodes.push(self.clipped(key, group));
        }
        nodes
    }

    fn clipped(&mut self, clip: Vec<ClipPath>, children: Vec<Node>) -> Node {
        if clip.is_empty() {
            return Group { children, ..Group::default() }.into_node();
        }
        let clips = clip.iter().filter_map(|path| path.geometry()).collect();
        Group { clips, children, ..Group::default() }.into_node()
    }

    fn convert_object(&mut self, object: sys::FPDF_PAGEOBJECT, ctm: Matrix, depth: usize) -> Option<Node> {
        // SAFETY: `object` is a valid page object of the loaded page (or of one of its forms, soft
        // masks or appearances, which live as long as the converter needs them).
        let kind = unsafe { sys::FPDFPageObj_GetType(object) };
        let matrix = object_matrix(object);
        let node = match kind {
            sys::FPDF_PAGEOBJ_PATH => self.path(object, matrix, ctm),
            sys::FPDF_PAGEOBJ_TEXT => self.text(object, matrix, ctm),
            sys::FPDF_PAGEOBJ_IMAGE => self.image(object, matrix),
            sys::FPDF_PAGEOBJ_SHADING => self.shading_object(object),
            sys::FPDF_PAGEOBJ_FORM if depth < MAX_DEPTH => {
                // SAFETY: a form object; its objects live as long as it does.
                let objects: Vec<_> = unsafe {
                    (0..sys::FPDFFormObj_CountObjects(object))
                        .map(|index| sys::FPDFFormObj_GetObject(object, index as std::ffi::c_ulong))
                        .collect()
                };
                let children = self.convert_list(&objects, matrix * ctm, depth + 1);
                Some(Group { transform: Some(matrix), children, ..Group::default() }.into_node())
            }
            _ => None,
        }?;
        Some(self.composited(object, kind, node, depth))
    }

    /// Wraps a node in the compositing its graphics state asks for: a blend mode, the constant
    /// alpha of a form XObject (a group), and a soft mask.
    fn composited(&mut self, object: sys::FPDF_PAGEOBJECT, kind: i32, node: Node, depth: usize) -> Node {
        // SAFETY: valid object.
        let blend = unsafe { sys::FPDFFerroUI_PageObj_GetBlendMode(object) };
        let mut fill_alpha = 1.0f32;
        // SAFETY: valid object; the stroke alpha is not wanted.
        unsafe { sys::FPDFFerroUI_PageObj_GetAlpha(object, &mut fill_alpha, std::ptr::null_mut()) };
        let group_alpha = if kind == sys::FPDF_PAGEOBJ_FORM { fill_alpha as f64 } else { 1.0 };
        let bounds = object_bounds(object);
        // SAFETY: valid page and object; the mask is closed below.
        let mask = unsafe { sys::FPDFFerroUI_PageObj_OpenSoftMask(self.page, object) };
        let blend = blend_mode(blend);
        if blend.is_none() && group_alpha >= 1.0 && mask.is_null() {
            return node;
        }
        let mut group = Group { children: vec![node], ..Group::default() };
        if blend.is_some() || group_alpha < 1.0 {
            group.layer = Some(Layer {
                blend: blend.unwrap_or(BitmapBlendingMode::SourceOver),
                opacity: group_alpha.clamp(0.0, 1.0),
                bounds,
            });
        }
        if !mask.is_null() {
            group.mask = Some(self.soft_mask(mask, bounds, depth));
            // SAFETY: opened above, not used after this.
            unsafe { sys::FPDFFerroUI_SoftMask_Close(mask) };
        }
        group.into_node()
    }

    fn soft_mask(&mut self, mask: sys::FPDF_FERROUI_SOFTMASK, bounds: Rect, depth: usize) -> SoftMask {
        // SAFETY: an open mask; its objects live until it is closed, after this returns.
        unsafe {
            let luminosity = sys::FPDFFerroUI_SoftMask_GetSubtype(mask) == sys::FPDF_FERROUI_SOFTMASK_LUMINOSITY;
            let mut matrix = sys::FS_MATRIX::IDENTITY;
            sys::FPDFFerroUI_SoftMask_GetMatrix(mask, &mut matrix);
            let mut rgb = [0.0f32; 3];
            let backdrop =
                if sys::FPDFFerroUI_SoftMask_GetBackdrop(mask, rgb.as_mut_ptr()) != 0 { argb(1.0, rgb) } else { 0xFF000000 };
            let mut table = [0u8; 256];
            if sys::FPDFFerroUI_SoftMask_GetTransfer(mask, table.as_mut_ptr()) != 0 {
                self.approximations.push("soft mask transfer function (identity used)");
            }
            let objects: Vec<_> = (0..sys::FPDFFerroUI_SoftMask_CountObjects(mask))
                .map(|index| sys::FPDFFerroUI_SoftMask_GetObject(mask, index))
                .collect();
            let matrix = to_matrix(matrix);
            let children = self.convert_list(&objects, matrix, depth + 1);
            SoftMask {
                luminosity,
                backdrop,
                nodes: vec![Group { transform: Some(matrix), children, ..Group::default() }.into_node()],
                bounds,
            }
        }
    }

    fn path(&mut self, object: sys::FPDF_PAGEOBJECT, matrix: Matrix, ctm: Matrix) -> Option<Node> {
        let segments = path_segments(object);
        if segments.is_empty() {
            return None;
        }
        let (mut fill_mode, mut stroke) = (0, 0);
        // SAFETY: a path object.
        unsafe { sys::FPDFPath_GetDrawMode(object, &mut fill_mode, &mut stroke) };
        let fill_rule = if fill_mode == sys::FPDF_FILLMODE_ALTERNATE { FillRule::EvenOdd } else { FillRule::NonZero };
        let geometry = geometry(&segments, fill_rule, Matrix::IDENTITY)?;
        let fill = (fill_mode != sys::FPDF_FILLMODE_NONE).then(|| self.paint(object, sys::FPDF_FERROUI_SHADING_FILL));
        let pen = (stroke != 0).then(|| self.pen(object, matrix * ctm));
        Some(self.painted(geometry, fill, pen, matrix))
    }

    /// A geometry in object space under `matrix`, filled with a solid colour or a shading and
    /// stroked.
    fn painted(&mut self, geometry: Ref<Geometry>, fill: Option<Paint>, pen: Option<Rc<dyn IPen>>, matrix: Matrix) -> Node {
        match fill {
            Some(Paint::Shading { shading, to_parent, alpha }) => {
                // The shading fills the geometry: clip to it, then fill the clip's bounds in the
                // shading's space. The shading's matrix maps to the parent space, so the object's
                // matrix is undone first.
                let inverse = matrix.try_invert().unwrap_or(Matrix::IDENTITY);
                let area = geometry_bounds(&geometry);
                let shaded = self.shading(shading, to_parent * inverse, area, alpha, false);
                let mut children = vec![Group { children: shaded.into_iter().collect(), ..Group::default() }.into_node()];
                if pen.is_some() {
                    children.push(Node::Path { geometry: geometry.clone(), fill: None, stroke: pen });
                }
                Group { transform: Some(matrix), clips: vec![geometry], children, ..Group::default() }.into_node()
            }
            fill => {
                let fill = match fill {
                    Some(Paint::Solid(brush)) => Some(brush),
                    _ => None,
                };
                let path = Node::Path { geometry, fill, stroke: pen };
                Group { transform: Some(matrix), children: vec![path], ..Group::default() }.into_node()
            }
        }
    }

    /// The fill (or stroke) paint of an object: a shading pattern, or its colour.
    fn paint(&mut self, object: sys::FPDF_PAGEOBJECT, which: i32) -> Paint {
        // SAFETY: valid object; the shading is borrowed from it.
        let shading = unsafe { sys::FPDFFerroUI_PageObj_GetShading(object, which) };
        let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 255u32);
        // SAFETY: valid object.
        let has_color = unsafe {
            if which == sys::FPDF_FERROUI_SHADING_STROKE {
                sys::FPDFPageObj_GetStrokeColor(object, &mut r, &mut g, &mut b, &mut a)
            } else {
                sys::FPDFPageObj_GetFillColor(object, &mut r, &mut g, &mut b, &mut a)
            }
        } != 0;
        if !shading.is_null() {
            let mut matrix = sys::FS_MATRIX::IDENTITY;
            // SAFETY: valid object.
            unsafe { sys::FPDFFerroUI_PageObj_GetShadingMatrix(object, which, &mut matrix) };
            let mut fill_alpha = 1.0f32;
            let mut stroke_alpha = 1.0f32;
            // SAFETY: valid object.
            unsafe { sys::FPDFFerroUI_PageObj_GetAlpha(object, &mut fill_alpha, &mut stroke_alpha) };
            let alpha = if which == sys::FPDF_FERROUI_SHADING_STROKE { stroke_alpha } else { fill_alpha };
            return Paint::Shading { shading, to_parent: to_matrix(matrix), alpha: alpha as f64 };
        }
        if !has_color {
            // A tiling pattern, or a colour PDFium could not convert.
            self.approximations.push("tiling pattern (drawn in its first colour)");
        }
        Paint::Solid(solid(Color::from_argb(a as u8, r as u8, g as u8, b as u8)))
    }

    fn pen(&mut self, object: sys::FPDF_PAGEOBJECT, to_page: Matrix) -> Rc<dyn IPen> {
        let brush = match self.paint(object, sys::FPDF_FERROUI_SHADING_STROKE) {
            Paint::Solid(brush) => brush,
            Paint::Shading { shading, alpha, .. } => {
                self.approximations.push("pattern stroke (drawn in the shading's first colour)");
                solid(shading_first_color(shading, alpha))
            }
        };
        let mut width = 0.0f32;
        // SAFETY: valid object.
        unsafe { sys::FPDFPageObj_GetStrokeWidth(object, &mut width) };
        let mut width = width as f64;
        if width <= 0.0 {
            // A zero width is the thinnest line the device can show: about one pixel at 100 %.
            let scale = to_page.get_determinant().abs().sqrt();
            width = if scale > 0.0 { 0.75 / scale } else { 0.75 };
        }
        // SAFETY: valid object.
        let (cap, join) = unsafe { (sys::FPDFPageObj_GetLineCap(object), sys::FPDFPageObj_GetLineJoin(object)) };
        let cap = match cap {
            sys::FPDF_LINECAP_ROUND => PenLineCap::Round,
            sys::FPDF_LINECAP_PROJECTING_SQUARE => PenLineCap::Square,
            _ => PenLineCap::Flat,
        };
        let join = match join {
            sys::FPDF_LINEJOIN_ROUND => PenLineJoin::Round,
            sys::FPDF_LINEJOIN_BEVEL => PenLineJoin::Bevel,
            _ => PenLineJoin::Miter,
        };
        // SAFETY: valid object; the array has the length PDFium reported.
        let dashes = unsafe {
            let count = sys::FPDFPageObj_GetDashCount(object).max(0) as usize;
            let mut dashes = vec![0.0f32; count];
            if count > 0 && sys::FPDFPageObj_GetDashArray(object, dashes.as_mut_ptr(), count) == 0 {
                dashes.clear();
            }
            let mut phase = 0.0f32;
            sys::FPDFPageObj_GetDashPhase(object, &mut phase);
            (dashes, phase)
        };
        // A pen's dashes are in multiples of its width; PDF's are in user space units.
        let dash_style = (!dashes.0.is_empty() && dashes.0.iter().any(|dash| *dash > 0.0)).then(|| {
            let scaled: Vec<f64> = dashes.0.iter().map(|dash| *dash as f64 / width).collect();
            Rc::new(ImmutableDashStyle::new(Some(&scaled), dashes.1 as f64 / width))
        });
        let brush = brush_as_immutable(brush);
        // PDFium's public API has no getter for the miter limit; 10 is PDF's default.
        Rc::new(ImmutablePen::new(brush, width, dash_style, cap, join, 10.0))
    }

    fn text(&mut self, object: sys::FPDF_PAGEOBJECT, matrix: Matrix, ctm: Matrix) -> Option<Node> {
        // SAFETY: a text object.
        let mode = unsafe { sys::FPDFTextObj_GetTextRenderMode(object) };
        let fills = matches!(
            mode,
            sys::FPDF_TEXTRENDERMODE_FILL | sys::FPDF_TEXTRENDERMODE_FILL_STROKE | sys::FPDF_TEXTRENDERMODE_FILL_CLIP
                | sys::FPDF_TEXTRENDERMODE_FILL_STROKE_CLIP
        );
        let strokes = matches!(
            mode,
            sys::FPDF_TEXTRENDERMODE_STROKE | sys::FPDF_TEXTRENDERMODE_FILL_STROKE | sys::FPDF_TEXTRENDERMODE_STROKE_CLIP
                | sys::FPDF_TEXTRENDERMODE_FILL_STROKE_CLIP
        );
        if !fills && !strokes {
            return None;
        }
        let geometry = self.text_geometry(object)?;
        let fill = fills.then(|| self.paint(object, sys::FPDF_FERROUI_SHADING_FILL));
        let pen = strokes.then(|| self.pen(object, matrix * ctm));
        Some(self.painted(geometry, fill, pen, matrix))
    }

    /// The glyph outlines of a text object as one geometry in the text object's space.
    fn text_geometry(&mut self, object: sys::FPDF_PAGEOBJECT) -> Option<Ref<Geometry>> {
        let mut builder = PathBuilder::new(FillRule::NonZero);
        // SAFETY: a text object; the glyphs are closed below.
        unsafe {
            let glyphs = sys::FPDFFerroUI_TextObj_OpenGlyphs(object);
            if glyphs.is_null() {
                return None;
            }
            for index in 0..sys::FPDFFerroUI_Glyphs_Count(glyphs) {
                let mut matrix = sys::FS_MATRIX::IDENTITY;
                if sys::FPDFFerroUI_Glyphs_Get(glyphs, index, &mut matrix, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
                    == 0
                {
                    continue;
                }
                let path = sys::FPDFFerroUI_Glyphs_GetPath(glyphs, index);
                if path.is_null() {
                    continue;
                }
                let outline = self
                    .glyphs
                    .entry(path as usize)
                    .or_insert_with(|| glyph_segments(path).into())
                    .clone();
                builder.append(&outline, to_matrix(matrix));
            }
            sys::FPDFFerroUI_Glyphs_Close(glyphs);
        }
        builder.finish()
    }

    fn image(&mut self, object: sys::FPDF_PAGEOBJECT, matrix: Matrix) -> Option<Node> {
        // SAFETY: an image object; the bitmaps are destroyed below.
        let (pixels, mask, stencil) = unsafe {
            let bitmap = sys::FPDFImageObj_GetBitmap(object);
            if bitmap.is_null() {
                return None;
            }
            let pixels = read_bitmap(bitmap);
            sys::FPDFBitmap_Destroy(bitmap);
            let mask_bitmap = sys::FPDFFerroUI_ImageObj_GetMaskBitmap(object);
            let mask = (!mask_bitmap.is_null()).then(|| {
                let mask = read_bitmap(mask_bitmap);
                sys::FPDFBitmap_Destroy(mask_bitmap);
                mask
            });
            (pixels, mask.flatten(), sys::FPDFFerroUI_ImageObj_IsStencilMask(object) != 0)
        };
        let pixels = pixels?;
        let stencil_color = stencil.then(|| match self.paint(object, sys::FPDF_FERROUI_SHADING_FILL) {
            Paint::Solid(brush) => solid_color(&brush),
            Paint::Shading { shading, alpha, .. } => {
                self.approximations.push("shading through a stencil mask (drawn in its first colour)");
                shading_first_color(shading, alpha)
            }
        });
        // One bitmap, and so one upload, per decoded image: the same image placed again on this
        // page or on another, or met again after its page's scene was dropped, is drawn from it.
        let key = image_key(&pixels, mask.as_ref(), stencil_color);
        let bitmap = self.images.borrow_mut().get_or_create(key, || {
            let premultiplied = match stencil_color {
                Some(color) => stencil_pixels(&pixels, color),
                None => image_pixels(&pixels, mask.as_ref()),
            };
            Rc::new(Bitmap::from_pixels(
                PixelFormat::BGRA8888,
                AlphaFormat::Premul,
                &premultiplied,
                PixelSize::new(pixels.width as i32, pixels.height as i32),
                Vector::new(96.0, 96.0),
                (pixels.width * 4) as i32,
            ))
        });
        // Image space is the unit square with the first row at the top (y = 1 in PDF space).
        // 1-bit stencil masks and tiny pixel patterns use nearest-neighbor sampling to match PDF's
        // non-interpolated default and prevent sharp masks from blurring into grey edges.
        let nearest = stencil || (pixels.width <= 32 && pixels.height <= 32);
        let unit = Matrix::new(1.0, 0.0, 0.0, -1.0, 0.0, 1.0);
        Some(Node::Image { bitmap, transform: unit * matrix, nearest })
    }

    fn shading_object(&mut self, object: sys::FPDF_PAGEOBJECT) -> Option<Node> {
        // SAFETY: a shading object; the shading is borrowed from it.
        let shading = unsafe { sys::FPDFFerroUI_PageObj_GetShading(object, sys::FPDF_FERROUI_SHADING_OBJECT) };
        if shading.is_null() {
            return None;
        }
        let mut matrix = sys::FS_MATRIX::IDENTITY;
        let mut alpha = 1.0f32;
        // SAFETY: valid object.
        unsafe {
            sys::FPDFFerroUI_PageObj_GetShadingMatrix(object, sys::FPDF_FERROUI_SHADING_OBJECT, &mut matrix);
            sys::FPDFFerroUI_PageObj_GetAlpha(object, &mut alpha, std::ptr::null_mut());
        }
        // `sh` paints the current clip; the object's bounds are that area.
        self.shading(shading, to_matrix(matrix), object_bounds(object), alpha as f64, true)
    }

    /// A shading painting `area` (in the parent space): a group in the shading's space that fills
    /// the area with a gradient. `ignore_background` is set for `sh`, which ignores Background.
    fn shading(
        &mut self,
        shading: sys::FPDF_FERROUI_SHADING,
        to_parent: Matrix,
        area: Rect,
        alpha: f64,
        ignore_background: bool,
    ) -> Option<Node> {
        let inverse = to_parent.try_invert()?;
        let local = area.transform_to_aabb(inverse);
        // SAFETY: a valid shading borrowed from a live object.
        let kind = unsafe { sys::FPDFFerroUI_Shading_GetType(shading) };
        let mut children = Vec::new();
        let rect_geometry = |rect: Rect| rect_geometry(rect);
        match kind {
            2 | 3 => {
                let (stops, extend) = gradient_stops(shading, alpha)?;
                let mut coords = [0.0f32; 6];
                // SAFETY: the buffer holds six numbers.
                let count = unsafe { sys::FPDFFerroUI_Shading_GetCoords(shading, coords.as_mut_ptr(), 6) };
                if (kind == 2 && count < 4) || (kind == 3 && count < 6) {
                    return None;
                }
                let c: Vec<f64> = coords.iter().map(|value| *value as f64).collect();
                if kind == 2 {
                    let brush = linear_brush(&stops, Point::new(c[0], c[1]), Point::new(c[2], c[3]));
                    let band = axial_band(Point::new(c[0], c[1]), Point::new(c[2], c[3]), extend, local)?;
                    children.push(Node::Path { geometry: band, fill: Some(brush), stroke: None });
                } else {
                    let (brush, outer) = radial_brush(&stops, &c, extend);
                    let region = if extend.1 { rect_geometry(local)? } else { outer? };
                    children.push(Node::Path { geometry: region, fill: Some(brush), stroke: None });
                }
            }
            _ => {
                self.approximations.push("function-based or mesh shading (drawn in its background or first colour)");
                let mut rgb = [0.0f32; 3];
                // SAFETY: the buffer holds three numbers.
                let color = if !ignore_background && unsafe { sys::FPDFFerroUI_Shading_GetBackground(shading, rgb.as_mut_ptr()) } != 0 {
                    Color::from_uint32(argb(alpha as f32, rgb))
                } else {
                    shading_first_color(shading, alpha)
                };
                children.push(Node::Path { geometry: rect_geometry(local)?, fill: Some(solid(color)), stroke: None });
            }
        }
        Some(Group { transform: Some(to_parent), children, ..Group::default() }.into_node())
    }

    fn clip_of(&mut self, object: sys::FPDF_PAGEOBJECT) -> Vec<ClipPath> {
        let mut clip = Vec::new();
        // SAFETY: valid object; the clip path is owned by it.
        unsafe {
            let path = sys::FPDFPageObj_GetClipPath(object);
            if path.is_null() {
                return clip;
            }
            // Every object has a clip path handle, set or not; -1 paths means no clip. The text getters do not
            // check that themselves and must not be called on an unset clip.
            let paths = sys::FPDFClipPath_CountPaths(path);
            if paths < 0 {
                return clip;
            }
            for index in 0..paths {
                let count = sys::FPDFClipPath_CountPathSegments(path, index).max(0);
                let segments: Vec<Segment> =
                    (0..count).filter_map(|segment| read_segment(sys::FPDFClipPath_GetPathSegment(path, index, segment))).collect();
                let rule = if sys::FPDFFerroUI_ClipPath_GetFillMode(path, index) == sys::FPDF_FILLMODE_ALTERNATE {
                    FillRule::EvenOdd
                } else {
                    FillRule::NonZero
                };
                clip.push(ClipPath::Path { segments, rule });
            }
            let texts = sys::FPDFFerroUI_ClipPath_CountTexts(path).max(0);
            if texts > 0 {
                // The text clip is the union of the glyph outlines of all its text objects.
                let mut builder = PathBuilder::new(FillRule::NonZero);
                let mut key = Vec::new();
                for index in 0..texts {
                    let text = sys::FPDFFerroUI_ClipPath_GetText(path, index);
                    if text.is_null() {
                        continue;
                    }
                    if let Some(segments) = self.text_segments(text) {
                        key.extend_from_slice(&segments);
                        builder.append(&segments, Matrix::IDENTITY);
                    }
                }
                clip.push(ClipPath::Text { key, geometry: builder.finish() });
            }
        }
        clip
    }

    /// The glyph outlines of a text object in its parent's space.
    fn text_segments(&mut self, object: sys::FPDF_PAGEOBJECT) -> Option<Vec<Segment>> {
        let text_matrix = object_matrix(object);
        let mut segments = Vec::new();
        // SAFETY: a text object; the glyphs are closed below.
        unsafe {
            let glyphs = sys::FPDFFerroUI_TextObj_OpenGlyphs(object);
            if glyphs.is_null() {
                return None;
            }
            for index in 0..sys::FPDFFerroUI_Glyphs_Count(glyphs) {
                let mut matrix = sys::FS_MATRIX::IDENTITY;
                if sys::FPDFFerroUI_Glyphs_Get(glyphs, index, &mut matrix, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
                    == 0
                {
                    continue;
                }
                let path = sys::FPDFFerroUI_Glyphs_GetPath(glyphs, index);
                if path.is_null() {
                    continue;
                }
                let outline = self.glyphs.entry(path as usize).or_insert_with(|| glyph_segments(path).into()).clone();
                let to_parent = to_matrix(matrix) * text_matrix;
                segments.extend(outline.iter().map(|segment| Segment { point: to_parent.transform(segment.point), ..*segment }));
            }
            sys::FPDFFerroUI_Glyphs_Close(glyphs);
        }
        Some(segments)
    }

    /// The annotations' normal appearances, in page space; hidden ones and pop-ups are left out.
    fn annotations(&mut self) -> Vec<Node> {
        let mut nodes = Vec::new();
        // SAFETY: valid page; each annotation and appearance is closed after use.
        unsafe {
            for index in 0..sys::FPDFPage_GetAnnotCount(self.page) {
                let annot = sys::FPDFPage_GetAnnot(self.page, index);
                if annot.is_null() {
                    continue;
                }
                let flags = sys::FPDFAnnot_GetFlags(annot);
                let hidden = flags & (sys::FPDF_ANNOT_FLAG_HIDDEN | sys::FPDF_ANNOT_FLAG_NOVIEW) != 0;
                if !hidden && sys::FPDFAnnot_GetSubtype(annot) != sys::FPDF_ANNOT_POPUP {
                    let appearance =
                        sys::FPDFFerroUI_Annot_OpenAppearance(self.page, annot, sys::FPDF_ANNOT_APPEARANCEMODE_NORMAL);
                    if !appearance.is_null() {
                        let mut matrix = sys::FS_MATRIX::IDENTITY;
                        sys::FPDFFerroUI_Appearance_GetMatrix(appearance, &mut matrix);
                        let objects: Vec<_> = (0..sys::FPDFFerroUI_Appearance_CountObjects(appearance))
                            .map(|object| sys::FPDFFerroUI_Appearance_GetObject(appearance, object))
                            .collect();
                        let matrix = to_matrix(matrix);
                        let children = self.convert_list(&objects, matrix, 1);
                        nodes.push(Group { transform: Some(matrix), children, ..Group::default() }.into_node());
                        sys::FPDFFerroUI_Appearance_Close(appearance);
                    }
                }
                sys::FPDFPage_CloseAnnot(annot);
            }
        }
        nodes
    }
}

/// A path paint: a colour, or a shading with the matrix from its space to the parent space.
enum Paint {
    Solid(Rc<dyn IBrush>),
    Shading { shading: sys::FPDF_FERROUI_SHADING, to_parent: Matrix, alpha: f64 },
}

/// A clip of an object, compared by value so that consecutive objects share their clip group.
#[derive(PartialEq)]
enum ClipPath {
    Path { segments: Vec<Segment>, rule: FillRule },
    Text { key: Vec<Segment>, geometry: Option<Ref<Geometry>> },
}

impl ClipPath {
    fn geometry(&self) -> Option<Ref<Geometry>> {
        match self {
            Self::Path { segments, rule } => geometry(segments, *rule, Matrix::IDENTITY),
            Self::Text { geometry, .. } => geometry.clone(),
        }
    }
}

fn object_matrix(object: sys::FPDF_PAGEOBJECT) -> Matrix {
    let mut matrix = sys::FS_MATRIX::IDENTITY;
    // SAFETY: valid object; a shading object has no matrix and keeps the identity.
    if unsafe { sys::FPDFPageObj_GetMatrix(object, &mut matrix) } == 0 {
        return Matrix::IDENTITY;
    }
    to_matrix(matrix)
}

fn object_bounds(object: sys::FPDF_PAGEOBJECT) -> Rect {
    let (mut left, mut bottom, mut right, mut top) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    // SAFETY: valid object.
    if unsafe { sys::FPDFPageObj_GetBounds(object, &mut left, &mut bottom, &mut right, &mut top) } == 0 {
        return Rect::default();
    }
    Rect::new(left.min(right) as f64, bottom.min(top) as f64, (right - left).abs() as f64, (top - bottom).abs() as f64)
}

pub(crate) fn to_matrix(matrix: sys::FS_MATRIX) -> Matrix {
    Matrix::new(matrix.a as f64, matrix.b as f64, matrix.c as f64, matrix.d as f64, matrix.e as f64, matrix.f as f64)
}

pub(crate) fn blend_mode(mode: i32) -> Option<BitmapBlendingMode> {
    Some(match mode {
        sys::FPDF_FERROUI_BLEND_MULTIPLY => BitmapBlendingMode::Multiply,
        sys::FPDF_FERROUI_BLEND_SCREEN => BitmapBlendingMode::Screen,
        sys::FPDF_FERROUI_BLEND_OVERLAY => BitmapBlendingMode::Overlay,
        sys::FPDF_FERROUI_BLEND_DARKEN => BitmapBlendingMode::Darken,
        sys::FPDF_FERROUI_BLEND_LIGHTEN => BitmapBlendingMode::Lighten,
        sys::FPDF_FERROUI_BLEND_COLORDODGE => BitmapBlendingMode::ColorDodge,
        sys::FPDF_FERROUI_BLEND_COLORBURN => BitmapBlendingMode::ColorBurn,
        sys::FPDF_FERROUI_BLEND_HARDLIGHT => BitmapBlendingMode::HardLight,
        sys::FPDF_FERROUI_BLEND_SOFTLIGHT => BitmapBlendingMode::SoftLight,
        sys::FPDF_FERROUI_BLEND_DIFFERENCE => BitmapBlendingMode::Difference,
        sys::FPDF_FERROUI_BLEND_EXCLUSION => BitmapBlendingMode::Exclusion,
        sys::FPDF_FERROUI_BLEND_HUE => BitmapBlendingMode::Hue,
        sys::FPDF_FERROUI_BLEND_SATURATION => BitmapBlendingMode::Saturation,
        sys::FPDF_FERROUI_BLEND_COLOR => BitmapBlendingMode::Color,
        sys::FPDF_FERROUI_BLEND_LUMINOSITY => BitmapBlendingMode::Luminosity,
        _ => return None,
    })
}

pub(crate) fn argb(alpha: f32, rgb: [f32; 3]) -> u32 {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    (channel(alpha) << 24) | (channel(rgb[0]) << 16) | (channel(rgb[1]) << 8) | channel(rgb[2])
}

fn solid(color: Color) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(color))
}

fn solid_color(brush: &Rc<dyn IBrush>) -> Color {
    brush.as_solid_color_brush().map_or(Color::from_argb(255, 0, 0, 0), |solid| solid.color())
}

fn brush_as_immutable(brush: Rc<dyn IBrush>) -> Option<Rc<dyn IImmutableBrush>> {
    Some(Rc::new(ImmutableSolidColorBrush::new(solid_color(&brush))))
}

fn shading_first_color(shading: sys::FPDF_FERROUI_SHADING, alpha: f64) -> Color {
    let mut rgb = [0.0f32; 6];
    // SAFETY: the buffer holds two samples.
    if unsafe { sys::FPDFFerroUI_Shading_SampleColors(shading, 2, rgb.as_mut_ptr()) } != 0 {
        Color::from_uint32(argb(alpha as f32, [rgb[0], rgb[1], rgb[2]]))
    } else {
        Color::from_argb((alpha.clamp(0.0, 1.0) * 255.0) as u8, 0, 0, 0)
    }
}

/// The sampled colours of an axial or radial shading as gradient stops, and its extension.
fn gradient_stops(shading: sys::FPDF_FERROUI_SHADING, alpha: f64) -> Option<(Vec<ImmutableGradientStop>, (bool, bool))> {
    let mut rgb = vec![0.0f32; GRADIENT_SAMPLES * 3];
    let (mut start, mut end) = (0, 0);
    // SAFETY: the buffer holds GRADIENT_SAMPLES samples.
    unsafe {
        if sys::FPDFFerroUI_Shading_SampleColors(shading, GRADIENT_SAMPLES as i32, rgb.as_mut_ptr()) == 0 {
            return None;
        }
        sys::FPDFFerroUI_Shading_GetExtend(shading, &mut start, &mut end);
    }
    let stops = rgb
        .chunks_exact(3)
        .enumerate()
        .map(|(index, color)| {
            let offset = index as f64 / (GRADIENT_SAMPLES - 1) as f64;
            ImmutableGradientStop::new(offset, Color::from_uint32(argb(alpha as f32, [color[0], color[1], color[2]])))
        })
        .collect();
    Some((stops, (start != 0, end != 0)))
}

fn absolute(point: Point) -> RelativePoint {
    RelativePoint::new(point.x, point.y, RelativeUnit::Absolute)
}

fn linear_brush(stops: &[ImmutableGradientStop], start: Point, end: Point) -> Rc<dyn IBrush> {
    Rc::new(ImmutableLinearGradientBrush::new(
        stops,
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(absolute(start)),
        Some(absolute(end)),
        None,
    ))
}

/// A radial shading as a radial gradient from the start circle's centre to the end circle, and
/// the end circle as the region it paints when it does not extend past it.
///
/// The brush has one focal point and one radius: a start circle of radius `r0` is approximated by
/// moving the stops outward by `r0 / r1`, which is exact for concentric circles.
fn radial_brush(stops: &[ImmutableGradientStop], c: &[f64], extend: (bool, bool)) -> (Rc<dyn IBrush>, Option<Ref<Geometry>>) {
    let (x0, y0, r0, x1, y1, r1) = (c[0], c[1], c[2].max(0.0), c[3], c[4], c[5].max(0.0));
    let inner = if r1 > 0.0 { (r0 / r1).clamp(0.0, 1.0) } else { 0.0 };
    let mut moved: Vec<ImmutableGradientStop> =
        stops.iter().map(|stop| ImmutableGradientStop::new(inner + stop.offset() * (1.0 - inner), stop.color())).collect();
    if inner > 0.0 {
        // Inside the start circle: its colour when the shading extends before it, else nothing.
        let first = stops.first().map(|stop| stop.color()).unwrap_or_default();
        let color = if extend.0 { first } else { Color::from_argb(0, 0, 0, 0) };
        moved.insert(0, ImmutableGradientStop::new(0.0, color));
        moved.insert(1, ImmutableGradientStop::new(inner, color));
    }
    let brush = Rc::new(ImmutableRadialGradientBrush::new(
        &moved,
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(absolute(Point::new(x1, y1))),
        Some(absolute(Point::new(x0, y0))),
        Some(RelativeScalar::new(r1, RelativeUnit::Absolute)),
        Some(RelativeScalar::new(r1, RelativeUnit::Absolute)),
        None,
    ));
    let outer = ellipse_geometry(Point::new(x1, y1), r1);
    (brush, outer)
}

/// The region an axial shading paints in `area`: the band between the perpendiculars at its ends,
/// open on a side it extends past.
fn axial_band(start: Point, end: Point, extend: (bool, bool), area: Rect) -> Option<Ref<Geometry>> {
    let axis = Vector::new(end.x - start.x, end.y - start.y);
    let length = (axis.x * axis.x + axis.y * axis.y).sqrt();
    if length <= f64::EPSILON {
        return rect_geometry(area);
    }
    let direction = Vector::new(axis.x / length, axis.y / length);
    let normal = Vector::new(-direction.y, direction.x);
    // Far enough to cover the area from any point of the axis.
    let reach = (area.width.abs() + area.height.abs()) * 2.0
        + ((area.x - start.x).abs() + (area.y - start.y).abs() + (area.x - end.x).abs() + (area.y - end.y).abs());
    let from = if extend.0 { start - direction * reach } else { start };
    let to = if extend.1 { end + direction * reach } else { end };
    let mut builder = PathBuilder::new(FillRule::NonZero);
    builder.move_to(from - normal * reach);
    builder.line_to(from + normal * reach);
    builder.line_to(to + normal * reach);
    builder.line_to(to - normal * reach);
    builder.close();
    builder.finish()
}

fn rect_geometry(rect: Rect) -> Option<Ref<Geometry>> {
    let mut builder = PathBuilder::new(FillRule::NonZero);
    builder.move_to(Point::new(rect.x, rect.y));
    builder.line_to(Point::new(rect.x + rect.width, rect.y));
    builder.line_to(Point::new(rect.x + rect.width, rect.y + rect.height));
    builder.line_to(Point::new(rect.x, rect.y + rect.height));
    builder.close();
    builder.finish()
}

fn ellipse_geometry(center: Point, radius: f64) -> Option<Ref<Geometry>> {
    if radius <= 0.0 {
        return None;
    }
    // Four cubic arcs.
    const K: f64 = 0.552_284_749_830_793_6;
    let (x, y, r, k) = (center.x, center.y, radius, radius * K);
    let mut builder = PathBuilder::new(FillRule::NonZero);
    builder.move_to(Point::new(x + r, y));
    builder.cubic_to(Point::new(x + r, y + k), Point::new(x + k, y + r), Point::new(x, y + r));
    builder.cubic_to(Point::new(x - k, y + r), Point::new(x - r, y + k), Point::new(x - r, y));
    builder.cubic_to(Point::new(x - r, y - k), Point::new(x - k, y - r), Point::new(x, y - r));
    builder.cubic_to(Point::new(x + k, y - r), Point::new(x + r, y - k), Point::new(x + r, y));
    builder.close();
    builder.finish()
}

fn geometry_bounds(geometry: &Ref<Geometry>) -> Rect {
    geometry.bounds()
}

/// Reads one segment.
fn read_segment(segment: sys::FPDF_PATHSEGMENT) -> Option<Segment> {
    if segment.is_null() {
        return None;
    }
    let (mut x, mut y) = (0.0f32, 0.0f32);
    // SAFETY: a valid segment.
    unsafe {
        if sys::FPDFPathSegment_GetPoint(segment, &mut x, &mut y) == 0 {
            return None;
        }
        Some(Segment {
            kind: sys::FPDFPathSegment_GetType(segment),
            point: Point::new(x as f64, y as f64),
            close: sys::FPDFPathSegment_GetClose(segment) != 0,
        })
    }
}

fn path_segments(object: sys::FPDF_PAGEOBJECT) -> Vec<Segment> {
    // SAFETY: a path object; segments are read by index.
    unsafe { (0..sys::FPDFPath_CountSegments(object)).filter_map(|index| read_segment(sys::FPDFPath_GetPathSegment(object, index))).collect() }
}

fn glyph_segments(path: sys::FPDF_GLYPHPATH) -> Vec<Segment> {
    // SAFETY: a glyph path of PDFium's cache; segments are read by index.
    unsafe {
        (0..sys::FPDFGlyphPath_CountGlyphSegments(path))
            .filter_map(|index| read_segment(sys::FPDFGlyphPath_GetGlyphPathSegment(path, index)))
            .collect()
    }
}

fn geometry(segments: &[Segment], rule: FillRule, matrix: Matrix) -> Option<Ref<Geometry>> {
    let mut builder = PathBuilder::new(rule);
    builder.append(segments, matrix);
    builder.finish()
}

/// Builds a stream geometry from PDFium segments: a move starts a figure, three Bézier segments
/// are one cubic, a segment flagged closing closes its figure.
struct PathBuilder {
    commands: Vec<PathCommand>,
    open: bool,
    start: Point,
    pending: Vec<Point>,
}

impl PathBuilder {
    fn new(rule: FillRule) -> Self {
        Self { commands: vec![PathCommand::SetFillRule(rule)], open: false, start: Point::new(0.0, 0.0), pending: Vec::new() }
    }

    fn append(&mut self, segments: &[Segment], matrix: Matrix) {
        for segment in segments {
            let point = matrix.transform(segment.point);
            match segment.kind {
                sys::FPDF_SEGMENT_MOVETO => self.move_to(point),
                sys::FPDF_SEGMENT_LINETO => self.line_to(point),
                sys::FPDF_SEGMENT_BEZIERTO => {
                    self.pending.push(point);
                    if self.pending.len() == 3 {
                        let (c1, c2, end) = (self.pending[0], self.pending[1], self.pending[2]);
                        self.pending.clear();
                        self.cubic_to(c1, c2, end);
                    }
                }
                _ => continue,
            }
            if segment.close && self.pending.is_empty() {
                self.close();
            }
        }
        // A figure does not continue into the next object's segments.
        self.pending.clear();
        self.end_open_figure();
    }

    fn move_to(&mut self, point: Point) {
        self.end_open_figure();
        self.commands.push(PathCommand::BeginFigure(point, true));
        self.open = true;
        self.start = point;
    }

    fn ensure_figure(&mut self) {
        if !self.open {
            let start = self.start;
            self.commands.push(PathCommand::BeginFigure(start, true));
            self.open = true;
        }
    }

    fn line_to(&mut self, point: Point) {
        self.ensure_figure();
        self.commands.push(PathCommand::LineTo(point, true));
    }

    fn cubic_to(&mut self, c1: Point, c2: Point, end: Point) {
        self.ensure_figure();
        self.commands.push(PathCommand::CubicBezierTo(c1, c2, end, true));
    }

    fn close(&mut self) {
        if self.open {
            self.commands.push(PathCommand::EndFigure(true));
            self.open = false;
        }
    }

    fn end_open_figure(&mut self) {
        if self.open {
            self.commands.push(PathCommand::EndFigure(false));
            self.open = false;
        }
    }

    fn finish(mut self) -> Option<Ref<Geometry>> {
        self.end_open_figure();
        if self.commands.len() <= 1 {
            return None;
        }
        Some(StreamGeometry::from_commands(&self.commands).upcast())
    }
}

/// A decoded image or mask: its pixels in PDFium's format.
struct Pixels {
    width: usize,
    height: usize,
    format: i32,
    stride: usize,
    data: Vec<u8>,
}

impl Pixels {
    /// The pixel at `(x, y)` as (b, g, r, a), unpremultiplied.
    fn bgra(&self, x: usize, y: usize) -> [u8; 4] {
        let row = &self.data[y * self.stride..];
        match self.format {
            sys::FPDFBitmap_Gray => {
                let v = row[x];
                [v, v, v, 255]
            }
            sys::FPDFBitmap_BGR => [row[x * 3], row[x * 3 + 1], row[x * 3 + 2], 255],
            sys::FPDFBitmap_BGRx => [row[x * 4], row[x * 4 + 1], row[x * 4 + 2], 255],
            _ => [row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]],
        }
    }

    /// Hashes the size, the format and the pixels, row by row without the padding of the stride.
    fn hash_into(&self, key: &mut ImageKeyBuilder) {
        key.write_u64(self.width as u64);
        key.write_u64(self.height as u64);
        key.write_u64(self.format as u64);
        let row_bytes = match self.format {
            sys::FPDFBitmap_Gray => self.width,
            sys::FPDFBitmap_BGR => self.width * 3,
            _ => self.width * 4,
        };
        for y in 0..self.height {
            let start = y * self.stride;
            let row = &self.data[start..(start + row_bytes).min(self.data.len())];
            key.write_bytes(row);
        }
    }

    /// The coverage at the place of `(x, y)` of an image of `width` x `height` pixels: masks may
    /// have another size than their image, and are sampled at the nearest pixel.
    fn coverage(&self, x: usize, y: usize, width: usize, height: usize) -> u8 {
        let mx = (x * self.width / width.max(1)).min(self.width.saturating_sub(1));
        let my = (y * self.height / height.max(1)).min(self.height.saturating_sub(1));
        self.bgra(mx, my)[0]
    }
}

/// Copies a PDFium bitmap.
///
/// # Safety
/// `bitmap` is a valid bitmap.
unsafe fn read_bitmap(bitmap: sys::FPDF_BITMAP) -> Option<Pixels> {
    // SAFETY: valid bitmap; its buffer has `stride * height` bytes.
    unsafe {
        let width = sys::FPDFBitmap_GetWidth(bitmap).max(0) as usize;
        let height = sys::FPDFBitmap_GetHeight(bitmap).max(0) as usize;
        let stride = sys::FPDFBitmap_GetStride(bitmap).max(0) as usize;
        let format = sys::FPDFBitmap_GetFormat(bitmap);
        let buffer = sys::FPDFBitmap_GetBuffer(bitmap) as *const u8;
        if width == 0 || height == 0 || buffer.is_null() || format == sys::FPDFBitmap_Unknown {
            return None;
        }
        let data = std::slice::from_raw_parts(buffer, stride * height).to_vec();
        Some(Pixels { width, height, format, stride, data })
    }
}

/// The key of a decoded image in the images of its document: everything that changes the pixels
/// drawn (the image, its soft mask, the fill colour of a stencil mask).
fn image_key(pixels: &Pixels, mask: Option<&Pixels>, stencil_color: Option<Color>) -> crate::image_cache::ImageKey {
    let mut key = ImageKeyBuilder::new(pixels.width as u32, pixels.height as u32);
    pixels.hash_into(&mut key);
    match mask {
        Some(mask) => {
            key.write_u64(1);
            mask.hash_into(&mut key);
        }
        None => key.write_u64(0),
    }
    match stencil_color {
        Some(color) => key.write_u64(0x1_0000_0000 | u64::from(color.to_uint32())),
        None => key.write_u64(0),
    }
    key.finish()
}

/// An image as premultiplied BGRA, with its soft mask as alpha.
fn image_pixels(pixels: &Pixels, mask: Option<&Pixels>) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.width * pixels.height * 4);
    for y in 0..pixels.height {
        for x in 0..pixels.width {
            let [b, g, r, a] = pixels.bgra(x, y);
            let coverage = mask.map_or(255, |mask| mask.coverage(x, y, pixels.width, pixels.height));
            let alpha = (a as u32 * coverage as u32 + 127) / 255;
            let premultiply = |channel: u8| ((channel as u32 * alpha + 127) / 255) as u8;
            out.extend_from_slice(&[premultiply(b), premultiply(g), premultiply(r), alpha as u8]);
        }
    }
    out
}

/// A stencil mask as premultiplied BGRA: `color` where the mask paints.
fn stencil_pixels(mask: &Pixels, color: Color) -> Vec<u8> {
    let mut out = Vec::with_capacity(mask.width * mask.height * 4);
    for y in 0..mask.height {
        for x in 0..mask.width {
            let alpha = (mask.bgra(x, y)[0] as u32 * color.a as u32 + 127) / 255;
            let premultiply = |channel: u8| ((channel as u32 * alpha + 127) / 255) as u8;
            out.extend_from_slice(&[premultiply(color.b), premultiply(color.g), premultiply(color.r), alpha as u8]);
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod test_support {
    //! The pure parts of the conversion, for the tests that run without PDFium.
    pub(crate) use super::{argb, blend_mode};
}
