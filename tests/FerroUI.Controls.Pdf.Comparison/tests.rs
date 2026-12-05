//! The comparison as tests. Without PDFium they check the harness itself and return.

use crate::{bound, compare, corpus, external_corpus, pixel_size, reference_raster, report, Pixels, DEFAULT_BOUND};

/// Pixels a point: 200 points are 300 pixels.
const SCALE: f64 = 1.5;

fn solid(width: usize, height: usize, rgba: [u8; 4]) -> Pixels {
    Pixels { width, height, rgba: rgba.repeat(width * height) }
}

#[test]
fn identical_renderings_do_not_differ() {
    let a = solid(10, 10, [255, 255, 255, 255]);
    let difference = compare(&a, &a);
    assert_eq!(0.0, difference.share);
    assert_eq!(0, difference.largest);
}

#[test]
fn a_missing_shape_is_beyond_the_tolerance_and_an_edge_shade_is_not() {
    let white = solid(10, 10, [255, 255, 255, 255]);
    let mut shape = white.clone();
    for pixel in shape.rgba.chunks_exact_mut(4).take(10) {
        pixel.copy_from_slice(&[0, 0, 0, 255]);
    }
    assert_eq!(10.0, compare(&white, &shape).share);
    let mut edge = white.clone();
    edge.rgba[0] = 255 - crate::TOLERANCE;
    assert_eq!(0.0, compare(&white, &edge).share);
}

#[test]
fn every_raised_bound_has_a_reason_and_names_a_generated_document() {
    let names: Vec<&str> = ferroui_controls_pdf::testing::corpus().into_iter().map(|(name, _)| name).collect();
    for (name, value, reason) in crate::BOUNDS {
        assert!(names.contains(name), "{name} is not a generated document");
        assert!(*value > DEFAULT_BOUND && !reason.is_empty(), "{name}");
    }
    assert_eq!(DEFAULT_BOUND, bound("paths"));
}

#[test]
fn the_pixel_size_rounds_the_page_size() {
    assert_eq!((300, 300), pixel_size((200.0, 200.0), SCALE));
    assert_eq!((1, 1), pixel_size((0.1, 0.1), 1.0));
}

#[test]
fn the_report_has_a_row_a_comparison() {
    let row = crate::PageComparison {
        document: "paths".to_owned(),
        page: 0,
        backend: "Skia raster",
        difference: compare(&solid(1, 1, [0, 0, 0, 255]), &solid(1, 1, [0, 0, 0, 255])),
        bound: DEFAULT_BOUND,
        approximations: vec![],
    };
    assert!(row.passes());
    assert_eq!(3, report(&[row]).lines().count());
}

#[test]
fn an_external_corpus_is_read_from_a_folder() {
    let folder = std::env::temp_dir().join(format!("ferroui-pdf-corpus-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("nested")).unwrap();
    std::fs::write(folder.join("nested").join("b.pdf"), b"%PDF").unwrap();
    std::fs::write(folder.join("a.PDF"), b"%PDF").unwrap();
    std::fs::write(folder.join("notes.txt"), b"no").unwrap();
    let names: Vec<String> = external_corpus(&folder).into_iter().map(|(name, _)| name).collect();
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(vec!["a.PDF".to_owned(), "nested/b.pdf".to_owned()], names);
}

#[test]
fn pdfium_rasterizes_every_generated_page() {
    if !ferroui_pdfium_sys::is_linked() {
        eprintln!("PDFium is not linked: the reference rasters are not made (docs/pdf.md, section 9)");
        return;
    }
    // PDFium is not thread-safe and the harness runs tests in parallel.
    let _pdfium = ferroui_controls_pdf::testing::pdfium_lock();
    for (name, pdf) in corpus() {
        let pages = ferroui_controls_pdf::PdfDocument::load_from_bytes(pdf.clone(), None).unwrap().page_count();
        for index in 0..pages {
            let raster = reference_raster(&pdf, index, SCALE).unwrap_or_else(|| panic!("{name}: page {index}"));
            // Something is drawn: not every pixel is the white of the page.
            assert!(raster.rgba.chunks_exact(4).any(|pixel| pixel != [255, 255, 255, 255]), "{name}: page {index} is blank");
        }
    }
}

#[cfg(feature = "backends")]
#[test]
fn every_page_matches_pdfium_on_every_backend() {
    if !ferroui_pdfium_sys::is_linked() {
        eprintln!("PDFium is not linked: nothing is compared (docs/pdf.md, section 9)");
        return;
    }
    // PDFium is not thread-safe and the harness runs tests in parallel.
    let _pdfium = ferroui_controls_pdf::testing::pdfium_lock();
    let rows = crate::backends::compare_all(&corpus(), SCALE);
    println!("{}", report(&rows));
    // The generated documents must stay within their bounds; the external corpus is reported.
    let generated: Vec<&str> = ferroui_controls_pdf::testing::corpus().into_iter().map(|(name, _)| name).collect();
    let failures: Vec<String> = rows
        .iter()
        .filter(|row| generated.contains(&row.document.as_str()) && !row.passes())
        .map(|row| format!("{} page {} on {}: {:.2} % > {:.1} %", row.document, row.page + 1, row.backend, row.difference.share, row.bound))
        .collect();
    assert!(failures.is_empty(), "pages beyond their bound:\n{}", failures.join("\n"));
}
