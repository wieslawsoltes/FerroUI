//! What a PDF document says of itself beside its pages: the description in XMP (ISO 16684-1), and for a document that is
//! kept for a long time (PDF/A-2, ISO 19005-2) the colors its numbers stand for and its identifier.

use super::{Objects, PdfOptions};
use std::fmt::Write as _;

/// The program that wrote the document.
pub(super) const PRODUCER: &str = "FerroUI";

/// The name of the colors of the documents.
const COLORS: &str = "sRGB IEC61966-2.1";

/// Text in XML, without the characters that XML does not have.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\t' | '\n' | '\r' => out.push(' '),
            c if c < ' ' || matches!(c, '\u{FFFE}' | '\u{FFFF}') => {}
            c => out.push(c),
        }
    }
    out
}

/// The description of a document. `conformance` is the level of PDF/A-2, without one the document is not of that kind.
fn xmp(options: &PdfOptions, conformance: Option<char>) -> String {
    let mut out = String::from(concat!(
        "<?xpacket begin=\"\u{FEFF}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n",
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n",
        "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n",
        "<rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" ",
        "xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\" xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\">\n",
        "<dc:format>application/pdf</dc:format>\n",
    ));
    let parts = [
        (&options.title, "dc:title", "Alt", " xml:lang=\"x-default\""),
        (&options.author, "dc:creator", "Seq", ""),
        (&options.subject, "dc:description", "Alt", " xml:lang=\"x-default\""),
    ];
    for (text, name, list, language) in parts {
        if let Some(text) = text {
            let text = escaped(text);
            let _ = writeln!(out, "<{name}><rdf:{list}><rdf:li{language}>{text}</rdf:li></rdf:{list}></{name}>");
        }
    }
    if let Some(keywords) = &options.keywords {
        let _ = writeln!(out, "<pdf:Keywords>{}</pdf:Keywords>", escaped(keywords));
    }
    let _ = writeln!(out, "<pdf:Producer>{PRODUCER}</pdf:Producer>");
    if let Some(conformance) = conformance {
        let _ = writeln!(
            out,
            "<pdfaid:part>2</pdfaid:part>\n<pdfaid:conformance>{conformance}</pdfaid:conformance>"
        );
    }
    out.push_str("</rdf:Description>\n</rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>");
    out
}

/// Writes the description of a document and returns the entry of the catalog for it.
pub(super) fn write_description(objects: &mut Objects, options: &PdfOptions, conformance: Option<char>) -> String {
    let id = objects.reserve();
    // Programs that do not know PDF find it in the file, so it is not compressed.
    objects.write_stream(id, "/Type /Metadata /Subtype /XML", xmp(options, conformance).as_bytes(), false);
    format!(" /Metadata {id} 0 R")
}

/// Writes which colors the numbers of a document stand for, and returns the entry of the catalog for it.
pub(super) fn write_colors(objects: &mut Objects, compress: bool) -> String {
    let id = objects.reserve();
    objects.write_stream(id, "/N 3", &color_profile(), compress);
    format!(
        " /OutputIntents [<< /Type /OutputIntent /S /GTS_PDFA1 /OutputConditionIdentifier ({COLORS}) /Info ({COLORS}) /DestOutputProfile {id} 0 R >>]"
    )
}

/// Numbers of a color profile have 16 bits behind the point.
fn fixed(value: f64) -> [u8; 4] {
    ((value * 65_536.0).round() as i32).to_be_bytes()
}

fn place(x: f64, y: f64, z: f64) -> Vec<u8> {
    let mut out = b"XYZ \0\0\0\0".to_vec();
    for value in [x, y, z] {
        out.extend_from_slice(&fixed(value));
    }
    out
}

/// How much light the numbers of a color give (IEC 61966-2-1).
fn curve() -> Vec<u8> {
    const STEPS: u32 = 1024;
    let mut out = b"curv\0\0\0\0".to_vec();
    out.extend_from_slice(&STEPS.to_be_bytes());
    for step in 0..STEPS {
        let value = f64::from(step) / f64::from(STEPS - 1);
        let light = if value <= 0.040_45 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) };
        out.extend_from_slice(&((light * 65_535.0).round() as u16).to_be_bytes());
    }
    out
}

/// The profile of sRGB (ICC.1:2001-04): where its three colors and its white are, for the light D50, and its curve.
fn color_profile() -> Vec<u8> {
    let mut name = b"desc\0\0\0\0".to_vec();
    name.extend_from_slice(&(COLORS.len() as u32 + 1).to_be_bytes());
    name.extend_from_slice(COLORS.as_bytes());
    // The end of the name, and no names for other systems.
    name.extend_from_slice(&[0; 1 + 4 + 4 + 2 + 1 + 67]);
    let mut rights = b"text\0\0\0\0".to_vec();
    rights.extend_from_slice(b"No rights reserved\0");
    let curve = curve();
    let parts: [(&[u8; 4], Vec<u8>); 7] = [
        (b"desc", name),
        (b"cprt", rights),
        (b"wtpt", place(0.9642, 1.0, 0.8249)),
        (b"rXYZ", place(0.436_074_7, 0.222_504_5, 0.013_932_2)),
        (b"gXYZ", place(0.385_064_9, 0.716_878_6, 0.097_104_5)),
        (b"bXYZ", place(0.143_080_4, 0.060_616_9, 0.714_173_3)),
        (b"rTRC", curve),
    ];
    // The three curves are the same one.
    let count = parts.len() as u32 + 2;
    let mut table = count.to_be_bytes().to_vec();
    let mut data = Vec::new();
    let first = 128 + 4 + 12 * count;
    for (name, part) in parts {
        let names: &[&[u8; 4]] = if name == b"rTRC" { &[b"rTRC", b"gTRC", b"bTRC"] } else { &[name] };
        for name in names {
            table.extend_from_slice(*name);
            table.extend_from_slice(&(first + data.len() as u32).to_be_bytes());
            table.extend_from_slice(&(part.len() as u32).to_be_bytes());
        }
        data.extend_from_slice(&part);
        data.resize(data.len().next_multiple_of(4), 0);
    }
    let mut out = (first + data.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(b"\0\0\0\0\x02\x10\0\0mntrRGB XYZ ");
    // The first day of the year 2000, so that the same document gives the same bytes.
    out.extend_from_slice(&[7, 208, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0]);
    out.extend_from_slice(b"acsp");
    out.resize(68, 0);
    out.extend_from_slice(&place(0.9642, 1.0, 0.8249)[8..]);
    out.resize(128, 0);
    out.extend_from_slice(&table);
    out.extend_from_slice(&data);
    out
}

/// A number for the bytes of a document, as the entry of the trailer for its identifier.
pub(super) fn identifier(bytes: &[u8]) -> String {
    // FNV-1a from two starts.
    let hash = |start: u64| {
        bytes.iter().fold(start, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3))
    };
    let id = format!("<{:016X}{:016X}>", hash(0xcbf2_9ce4_8422_2325), hash(0x6c62_272e_07bb_0142));
    format!(" /ID [{id} {id}]")
}
