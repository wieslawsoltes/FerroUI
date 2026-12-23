//! The control's pages on the render backends of the backend harness: Skia (its render target
//! path) and every built mode of Vello (CPU, hybrid, GPU).

use crate::{bound, pixel_size, reference_raster, PageComparison, Pixels};
use ferroui_base::media::{BoxShadows, DrawingContext, PlatformDrawingContext};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, IBrush};
use ferroui_base::platform::IPlatformRenderInterface;
use ferroui_base::{FerroLocator, Matrix, PixelSize, Rect};
use ferroui_controls_pdf::{scene_access, PdfDocument};
use ferroui_render_backends_comparison::{render, Backend};
use std::rc::Rc;

/// Every backend under comparison.
pub fn backends() -> Vec<Backend> {
    let mut backends = vec![Backend::skia()];
    backends.extend(Backend::vello_modes().into_iter().map(Backend::vello));
    backends
}

/// Draws a page with the control's scene on a backend, on white, at `scale` pixels a point; also
/// returns what the conversion approximated.
pub fn render_page(backend: &Backend, pdf: &[u8], index: usize, scale: f64) -> Option<(Pixels, Vec<&'static str>)> {
    // The scene's geometries and bitmaps are made by the render interface of the backend.
    let scope = FerroLocator::enter_scope();
    FerroLocator::current_mutable().bind::<dyn IPlatformRenderInterface>().to_constant(backend.interface.clone());
    let result = (|| {
        let document = PdfDocument::load_from_bytes(pdf.to_vec(), None).ok()?;
        let size = document.page_size(index)?;
        let (width, height) = pixel_size((size.width, size.height), scale);
        let approximations = std::cell::RefCell::new(Vec::new());
        let pixels = render(backend, PixelSize::new(width as i32, height as i32), &|_, context| {
            let mut core = PlatformDrawingContext::borrowed(context);
            let mut context = DrawingContext::new(&mut core);
            let white: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(255, 255, 255)));
            context.draw_rectangle(
                Some(&white),
                None,
                Rect::new(0.0, 0.0, width as f64, height as f64),
                0.0,
                0.0,
                &BoxShadows::default(),
            );
            let state = context.push_transform(Matrix::new(scale, 0.0, 0.0, scale, 0.0, 0.0));
            if let Some((_, found)) = scene_access::draw_page(&document, index, &mut context) {
                *approximations.borrow_mut() = found;
            }
            context.pop(state);
        });
        Some((pixels, approximations.into_inner()))
    })();
    scope.dispose();
    result.map(|(pixels, approximations)| {
        (Pixels { width: pixels.width, height: pixels.height, rgba: pixels.rgba }, approximations)
    })
}

/// Compares every page of `documents` on every backend with PDFium's raster at `scale` pixels a
/// point; writes the images and the report to `FERROUI_PDF_COMPARISON_OUT` when it is set.
pub fn compare_all(documents: &[(String, Vec<u8>)], scale: f64) -> Vec<PageComparison> {
    let out = std::env::var_os("FERROUI_PDF_COMPARISON_OUT").map(std::path::PathBuf::from);
    if let Some(out) = &out {
        let _ = std::fs::create_dir_all(out);
    }
    let mut rows = Vec::new();
    for (name, pdf) in documents {
        let Ok(document) = PdfDocument::load_from_bytes(pdf.clone(), None) else {
            continue;
        };
        for index in 0..document.page_count() {
            let Some(reference) = reference_raster(pdf, index, scale) else { continue };
            let file = name.replace('/', "_");
            if let Some(out) = &out {
                let _ = crate::write_ppm(&out.join(format!("{file}-{}-pdfium.ppm", index + 1)), &reference);
            }
            for backend in backends() {
                let Some((pixels, approximations)) = render_page(&backend, pdf, index, scale) else { continue };
                if let Some(out) = &out {
                    let backend_name = backend.name.replace(' ', "-").to_lowercase();
                    let _ = crate::write_ppm(&out.join(format!("{file}-{}-{backend_name}.ppm", index + 1)), &pixels);
                }
                rows.push(PageComparison {
                    document: name.clone(),
                    page: index,
                    backend: backend.name,
                    difference: crate::compare(&reference, &pixels),
                    bound: bound(name),
                    approximations,
                });
            }
        }
    }
    if let Some(out) = &out {
        let _ = std::fs::write(out.join("report.md"), crate::report(&rows));
    }
    rows
}
