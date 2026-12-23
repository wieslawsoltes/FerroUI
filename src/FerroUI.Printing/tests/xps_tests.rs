//! The XPS writer and the Print Schema ticket: the package is read back.

use super::pdf_tests::{rich_page, typeface};
use crate::pdf::sfnt::FontTables;
use crate::print_schema::{dips_to_microns, media_keyword, media_of_keyword, microns_to_dips};
use crate::{
    to_print_schema, write_xps_document, Collation, Duplexing, OutputColor, PageMediaSize, PageMediaSizeName,
    PageOrientation, PrintTicket, XpsDocumentWriter, XpsOptions,
};
use ferroui_base::media::FontSimulations;
use std::collections::BTreeMap;
use std::io::Read;

/// The entries of a ZIP archive, read through its central directory.
pub(crate) fn unzip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let end = bytes.len() - 22;
    assert_eq!(0x0605_4b50, u32_at(end), "the end of the central directory");
    let count = u16_at(end + 10);
    let mut at = u32_at(end + 16);
    let mut entries = BTreeMap::new();
    for _ in 0..count {
        assert_eq!(0x0201_4b50, u32_at(at), "a central directory entry");
        let method = u16_at(at + 10);
        let crc = u32_at(at + 16) as u32;
        let compressed = u32_at(at + 20);
        let size = u32_at(at + 24);
        let name_length = u16_at(at + 28);
        let offset = u32_at(at + 42);
        let name = String::from_utf8(bytes[at + 46..at + 46 + name_length].to_vec()).unwrap();
        assert_eq!(0x0403_4b50, u32_at(offset), "the local header of {name}");
        let data_start = offset + 30 + u16_at(offset + 26) + u16_at(offset + 28);
        let data = &bytes[data_start..data_start + compressed];
        let content = match method {
            0 => data.to_vec(),
            8 => {
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(data).read_to_end(&mut out).unwrap();
                out
            }
            other => panic!("method {other}"),
        };
        assert_eq!(size, content.len(), "the size of {name}");
        let mut check = flate2::Crc::new();
        check.update(&content);
        assert_eq!(crc, check.sum(), "the CRC of {name}");
        entries.insert(name, content);
        at += 46 + name_length + u16_at(at + 30) + u16_at(at + 32);
    }
    entries
}

fn text(entries: &BTreeMap<String, Vec<u8>>, name: &str) -> String {
    String::from_utf8(entries.get(name).unwrap_or_else(|| panic!("the part {name}")).clone()).unwrap()
}

#[test]
fn an_xps_document_is_a_package_of_fixed_pages() {
    let typeface = typeface(FontSimulations::None);
    let ticket = PrintTicket::new().with_copy_count(2);
    let bytes = write_xps_document(&[rich_page(&typeface), rich_page(&typeface)], XpsOptions { ticket: Some(ticket) });
    let entries = unzip(&bytes);

    for part in [
        "[Content_Types].xml",
        "_rels/.rels",
        "FixedDocumentSequence.fdseq",
        "_rels/FixedDocumentSequence.fdseq.rels",
        "Metadata/Job_PT.xml",
        "Documents/1/FixedDocument.fdoc",
        "Documents/1/Pages/1.fpage",
        "Documents/1/Pages/2.fpage",
        "Documents/1/Pages/_rels/1.fpage.rels",
        "Resources/Fonts/0.ttf",
        "Resources/Images/0.png",
    ] {
        assert!(entries.contains_key(part), "{part} in {:?}", entries.keys().collect::<Vec<_>>());
    }
    assert!(text(&entries, "_rels/.rels").contains("Target=\"/FixedDocumentSequence.fdseq\""));
    assert!(text(&entries, "Documents/1/FixedDocument.fdoc").contains("<PageContent Source=\"Pages/2.fpage\" />"));

    let page = text(&entries, "Documents/1/Pages/1.fpage");
    assert!(page.starts_with("<FixedPage Width=\"400\" Height=\"300\""), "{page}");
    for markup in ["<Path Data=\"F1 M 10,10", "Fill=\"#800A141E\"", "StrokeDashArray=\"2 1\"", "<LinearGradientBrush MappingMode=\"Absolute\"", "<RadialGradientBrush", "<Canvas RenderTransform=\"1,0,0,1,0,150\"", "Opacity=\"0.5\"", "<ImageBrush ImageSource=\"/Resources/Images/0.png\"", "<Glyphs FontUri=\"/Resources/Fonts/0.ttf\""] {
        assert!(page.contains(markup), "{markup} in {page}");
    }
    assert_eq!(vec!["42".to_string(), "Print".to_string()], crate::xps::glyph_texts(&page));
    let rels = text(&entries, "Documents/1/Pages/_rels/1.fpage.rels");
    assert!(rels.contains("required-resource") && rels.contains("/Resources/Fonts/0.ttf") && rels.contains("/Resources/Images/0.png"));

    // The font is the subset; the image a PNG.
    let font = &FontTables::faces(&entries["Resources/Fonts/0.ttf"])[0];
    assert_eq!(Some(70), font.glyph_count());
    assert!(entries["Resources/Images/0.png"].starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(text(&entries, "Metadata/Job_PT.xml").contains("psk:JobCopiesAllDocuments"));

    // The same document gives the same bytes.
    assert_eq!(bytes, write_xps_document(&[rich_page(&typeface), rich_page(&typeface)], XpsOptions { ticket: Some(PrintTicket::new().with_copy_count(2)) }));
}

#[test]
fn simulated_styles_are_xps_simulations() {
    let typeface = typeface(FontSimulations::Bold | FontSimulations::Oblique);
    let mut writer = XpsDocumentWriter::new(XpsOptions::default());
    writer.add_page(&rich_page(&typeface));
    assert_eq!(1, writer.page_count());
    let entries = unzip(&writer.finish());
    assert!(text(&entries, "Documents/1/Pages/1.fpage").contains("StyleSimulations=\"BoldItalicSimulation\""));
    assert!(!entries.contains_key("Metadata/Job_PT.xml"), "no ticket without one");
}

#[test]
fn a_ticket_is_written_in_the_print_schema() {
    let mut ticket = PrintTicket::new()
        .with_page_media_size(PageMediaSizeName::NorthAmericaLetter)
        .with_page_orientation(PageOrientation::Landscape)
        .with_copy_count(3);
    ticket.collation = Collation::Uncollated;
    ticket.duplexing = Duplexing::TwoSidedLongEdge;
    ticket.output_color = OutputColor::Grayscale;
    let xml = to_print_schema(&ticket);
    for markup in [
        "<psf:PrintTicket xmlns:psf=\"http://schemas.microsoft.com/windows/2003/08/printing/printschemaframework\"",
        "<psf:Option name=\"psk:NorthAmericaLetter\">",
        "<psf:Value xsi:type=\"xsd:integer\">215900</psf:Value>",
        "<psf:Value xsi:type=\"xsd:integer\">279400</psf:Value>",
        "<psf:Option name=\"psk:Landscape\" />",
        "<psf:ParameterInit name=\"psk:JobCopiesAllDocuments\"><psf:Value xsi:type=\"xsd:integer\">3</psf:Value></psf:ParameterInit>",
        "<psf:Option name=\"psk:Uncollated\" />",
        "<psf:Option name=\"psk:TwoSidedLongEdge\" />",
        "<psf:Option name=\"psk:Grayscale\" />",
        "<psf:ScoredProperty name=\"psk:ResolutionX\"><psf:Value xsi:type=\"xsd:integer\">600</psf:Value>",
        "name=\"ferroui:PageMarginLeft\"",
    ] {
        assert!(xml.contains(markup), "{markup} in {xml}");
    }
    let custom = to_print_schema(&PrintTicket::new().with_page_media_size(PageMediaSize::from_millimeters(100.0, 150.0)));
    assert!(custom.contains("ferroui:CustomMediaSize") && custom.contains(">100000<") && custom.contains(">150000<"));
}

#[test]
fn media_keywords_and_microns_go_both_ways() {
    for &name in PageMediaSizeName::all() {
        if let Some(keyword) = media_keyword(name) {
            assert_eq!(Some(name), media_of_keyword(keyword), "{keyword}");
        }
    }
    assert_eq!(210_000, dips_to_microns(PageMediaSizeName::IsoA4.size().width));
    assert!((microns_to_dips(297_000) - PageMediaSizeName::IsoA4.size().height).abs() < 1e-6);
}
