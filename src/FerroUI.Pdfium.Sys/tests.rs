//! The declarations against the library they link: a one-page document made here, its objects
//! read back through the public API and the patch. Without PDFium the stubs are checked instead.

use super::*;
use std::ptr;

/// A one-page document of `width` x `height` points whose page draws `content`.
fn one_page_pdf(width: u32, height: u32, content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Contents 4 0 R /Resources << >> >>"),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len() + 1),
    ];
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", index + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes(),
    );
    pdf
}

#[test]
fn the_document_builder_writes_a_cross_reference_table_that_points_at_the_objects() {
    let pdf = one_page_pdf(100, 50, "0 0 1 rg 10 10 30 20 re f");
    let text = String::from_utf8(pdf.clone()).unwrap();
    let xref = text.find("xref\n").unwrap();
    let first = text[xref..].lines().nth(3).unwrap();
    let offset: usize = first[..10].parse().unwrap();
    assert!(text[offset..].starts_with("1 0 obj"));
}

#[test]
#[cfg(not(ferroui_pdfium_linked))]
fn without_pdfium_the_functions_return_nothing() {
    assert!(!is_linked());
    let pdf = one_page_pdf(100, 50, "");
    unsafe {
        assert!(FPDF_LoadMemDocument64(pdf.as_ptr().cast(), pdf.len(), ptr::null()).is_null());
        assert_eq!(0, FPDF_GetPageCount(ptr::null_mut()));
        assert_eq!(0, FPDFFerroUI_GetVersion());
        assert!(FPDFBookmark_GetFirstChild(ptr::null_mut(), ptr::null_mut()).is_null());
        assert_eq!(0, FPDF_GetMetaText(ptr::null_mut(), c"Title".as_ptr(), ptr::null_mut(), 0));
        assert_eq!(0, FPDF_GetPageLabel(ptr::null_mut(), 0, ptr::null_mut(), 0));
        assert!(FPDFText_LoadPage(ptr::null_mut()).is_null());
        assert_eq!(0, FPDFText_CountChars(ptr::null_mut()));
        assert!(FPDFText_FindStart(ptr::null_mut(), ptr::null(), 0, 0).is_null());
        FPDF_CloseDocument(ptr::null_mut());
    }
}

#[test]
#[cfg(ferroui_pdfium_linked)]
fn a_path_is_read_back_with_its_colour_and_blend_mode() {
    assert!(is_linked());
    let pdf = one_page_pdf(100, 50, "q 0 0 1 rg 10 10 30 20 re f Q");
    unsafe {
        FPDF_InitLibraryWithConfig(&FPDF_LIBRARY_CONFIG::default());
        assert_eq!(FPDF_FERROUI_VERSION, FPDFFerroUI_GetVersion());
        let document = FPDF_LoadMemDocument64(pdf.as_ptr().cast(), pdf.len(), ptr::null());
        assert!(!document.is_null(), "error {}", FPDF_GetLastError());
        assert_eq!(1, FPDF_GetPageCount(document));
        let page = FPDF_LoadPage(document, 0);
        assert_eq!(100.0, FPDF_GetPageWidthF(page));
        assert_eq!(1, FPDFPage_CountObjects(page));
        let object = FPDFPage_GetObject(page, 0);
        assert_eq!(FPDF_PAGEOBJ_PATH, FPDFPageObj_GetType(object));
        let (mut r, mut g, mut b, mut a) = (0, 0, 0, 0);
        assert_ne!(0, FPDFPageObj_GetFillColor(object, &mut r, &mut g, &mut b, &mut a));
        assert_eq!((0, 0, 255, 255), (r, g, b, a));
        assert_eq!(FPDF_FERROUI_BLEND_NORMAL, FPDFFerroUI_PageObj_GetBlendMode(object));
        assert!(FPDFFerroUI_PageObj_OpenSoftMask(page, object).is_null());
        assert!(FPDFFerroUI_PageObj_GetShading(object, FPDF_FERROUI_SHADING_FILL).is_null());
        // A rectangle: a move, three lines and a closing line.
        assert_eq!(5, FPDFPath_CountSegments(object));
        // Text, outline and metadata APIs are linked and safe on an empty-text page.
        let text_page = FPDFText_LoadPage(page);
        assert!(!text_page.is_null());
        assert_eq!(0, FPDFText_CountChars(text_page));
        FPDFText_ClosePage(text_page);
        assert!(FPDFBookmark_GetFirstChild(document, ptr::null_mut()).is_null());
        assert_eq!(0, FPDF_GetMetaText(document, c"Title".as_ptr(), ptr::null_mut(), 0));
        FPDF_ClosePage(page);
        FPDF_CloseDocument(document);
    }
}
