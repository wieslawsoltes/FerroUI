//! A small reader of the PDF files the writer makes, for the tests: the cross-reference table,
//! objects, streams, the page tree, fonts and their ToUnicode maps, and the text of a page.

use std::collections::BTreeMap;
use std::io::Read;

pub(crate) struct PdfFile {
    bytes: Vec<u8>,
    /// Each object: where its body starts and ends.
    objects: BTreeMap<u32, (usize, usize)>,
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack.get(from..)?.windows(needle.len()).position(|window| window == needle).map(|at| at + from)
}

fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).rposition(|window| window == needle)
}

/// The number after `key` in `text`, as in `/Count 3`.
pub(crate) fn number_after(text: &str, key: &str) -> Option<f64> {
    let rest = &text[text.find(key)? + key.len()..];
    rest.split_whitespace().next()?.trim_end_matches(['>', ']']).parse().ok()
}

/// The object a key refers to, as in `/Pages 1 0 R`.
pub(crate) fn reference_after(text: &str, key: &str) -> Option<u32> {
    let rest = &text[text.find(key)? + key.len()..];
    let mut words = rest.split_whitespace();
    let id = words.next()?.parse().ok()?;
    (words.next()? == "0" && words.next()?.starts_with('R')).then_some(id)
}

/// Every `N 0 R` in `text`.
pub(crate) fn references(text: &str) -> Vec<u32> {
    let words: Vec<&str> = text.split_whitespace().collect();
    words
        .windows(3)
        .filter(|w| w[1] == "0" && w[2].starts_with('R'))
        .filter_map(|w| w[0].trim_start_matches('[').parse().ok())
        .collect()
}

impl PdfFile {
    /// Reads a file and checks its cross-reference table: every entry points at its object.
    pub(crate) fn parse(bytes: Vec<u8>) -> Self {
        assert!(bytes.starts_with(b"%PDF-1.7\n"), "a PDF 1.7 header");
        assert!(bytes.ends_with(b"%%EOF\n"), "an end of file marker");
        let start = rfind(&bytes, b"startxref\n").expect("startxref");
        let xref: usize = String::from_utf8_lossy(&bytes[start + 10..])
            .lines()
            .next()
            .unwrap()
            .trim()
            .parse()
            .expect("the offset of the table");
        assert!(bytes[xref..].starts_with(b"xref\n0 "), "the table is where startxref says");
        let header_end = find(&bytes, b"\n", xref + 7).unwrap();
        let count: usize = String::from_utf8_lossy(&bytes[xref + 7..header_end]).trim().parse().unwrap();
        let mut objects = BTreeMap::new();
        for index in 0..count {
            let entry = &bytes[header_end + 1 + index * 20..header_end + 1 + (index + 1) * 20];
            assert_eq!(b" \n", &entry[18..20], "entries are 20 bytes");
            if entry[17] != b'n' {
                continue;
            }
            let offset: usize = String::from_utf8_lossy(&entry[..10]).parse().unwrap();
            let id = index as u32;
            let head = format!("{id} 0 obj\n");
            assert!(bytes[offset..].starts_with(head.as_bytes()), "object {id} is at {offset}");
            let body_start = offset + head.len();
            let end = find(&bytes, b"\nendobj\n", body_start).expect("endobj");
            objects.insert(id, (body_start, end));
        }
        Self { bytes, objects }
    }

    pub(crate) fn trailer(&self) -> String {
        let at = rfind(&self.bytes, b"trailer\n").expect("a trailer");
        String::from_utf8_lossy(&self.bytes[at..]).into_owned()
    }

    fn body(&self, id: u32) -> &[u8] {
        let (start, end) = self.objects[&id];
        &self.bytes[start..end]
    }

    /// The dictionary of an object: its text before a stream.
    pub(crate) fn dict(&self, id: u32) -> String {
        let body = self.body(id);
        let end = find(body, b"\nstream\n", 0).unwrap_or(body.len());
        String::from_utf8_lossy(&body[..end]).into_owned()
    }

    /// The data of a stream object, decompressed.
    pub(crate) fn stream(&self, id: u32) -> Vec<u8> {
        let body = self.body(id);
        let start = find(body, b"\nstream\n", 0).expect("a stream") + 8;
        let end = rfind(body, b"\nendstream").expect("endstream");
        let data = &body[start..end];
        let dict = self.dict(id);
        let length = number_after(&dict, "/Length ").expect("a length") as usize;
        assert_eq!(length, data.len(), "the length of stream {id}");
        if dict.contains("/FlateDecode") {
            let mut out = Vec::new();
            flate2::read::ZlibDecoder::new(data).read_to_end(&mut out).expect("a zlib stream");
            out
        } else {
            data.to_vec()
        }
    }

    pub(crate) fn root(&self) -> u32 {
        reference_after(&self.trailer(), "/Root ").expect("a root")
    }

    /// The page objects, in order.
    pub(crate) fn pages(&self) -> Vec<u32> {
        let catalog = self.dict(self.root());
        assert!(catalog.contains("/Type /Catalog"));
        let pages = self.dict(reference_after(&catalog, "/Pages ").unwrap());
        let kids = &pages[pages.find("/Kids [").unwrap()..];
        let kids = &kids[..kids.find(']').unwrap() + 1];
        let pages_found = references(kids);
        assert_eq!(number_after(&pages, "/Count ").unwrap() as usize, pages_found.len());
        pages_found
    }

    /// The fonts of the resources of a page, by resource name.
    pub(crate) fn fonts(&self, page: u32) -> BTreeMap<String, u32> {
        let resources = self.dict(reference_after(&self.dict(page), "/Resources ").unwrap());
        let mut fonts = BTreeMap::new();
        if let Some(at) = resources.find("/Font <<") {
            let rest = &resources[at + 8..];
            let rest = &rest[..rest.find(">>").unwrap()];
            let words: Vec<&str> = rest.split_whitespace().collect();
            for entry in words.chunks(4) {
                fonts.insert(entry[0].trim_start_matches('/').to_string(), entry[1].parse().unwrap());
            }
        }
        fonts
    }

    /// The ToUnicode map of a Type0 font: glyph id to text.
    pub(crate) fn to_unicode(&self, font: u32) -> BTreeMap<u16, String> {
        let cmap = String::from_utf8(self.stream(reference_after(&self.dict(font), "/ToUnicode ").unwrap())).unwrap();
        let mut map = BTreeMap::new();
        let mut in_block = false;
        for line in cmap.lines() {
            if line.ends_with("beginbfchar") {
                in_block = true;
            } else if line == "endbfchar" {
                in_block = false;
            } else if in_block {
                let parts: Vec<&str> = line.split_whitespace().collect();
                let glyph = u16::from_str_radix(parts[0].trim_matches(['<', '>']), 16).unwrap();
                let hex = parts[1].trim_matches(['<', '>']);
                let units: Vec<u16> =
                    (0..hex.len() / 4).map(|i| u16::from_str_radix(&hex[i * 4..i * 4 + 4], 16).unwrap()).collect();
                map.insert(glyph, String::from_utf16(&units).unwrap());
            }
        }
        map
    }

    /// The content stream of a page, as text.
    pub(crate) fn content(&self, page: u32) -> String {
        String::from_utf8(self.stream(reference_after(&self.dict(page), "/Contents ").unwrap())).unwrap()
    }

    /// The text of a page, as a reader extracts it: the glyphs shown with `Tj`, through the
    /// ToUnicode map of their font, in the page and the forms it draws.
    pub(crate) fn text(&self, page: u32) -> String {
        let fonts = self.fonts(page);
        let maps: BTreeMap<String, BTreeMap<u16, String>> =
            fonts.iter().map(|(name, id)| (name.clone(), self.to_unicode(*id))).collect();
        let resources = self.dict(reference_after(&self.dict(page), "/Resources ").unwrap());
        let mut text = String::new();
        self.text_of(&self.content(page), &maps, &resources, &mut text);
        text
    }

    fn text_of(&self, content: &str, maps: &BTreeMap<String, BTreeMap<u16, String>>, resources: &str, text: &mut String) {
        let words: Vec<&str> = content.split_whitespace().collect();
        let mut font = String::new();
        for (index, word) in words.iter().enumerate() {
            match *word {
                "Tf" => font = words[index - 2].trim_start_matches('/').to_string(),
                "Tj" => {
                    let hex = words[index - 1].trim_matches(['<', '>']);
                    for i in 0..hex.len() / 4 {
                        let glyph = u16::from_str_radix(&hex[i * 4..i * 4 + 4], 16).unwrap();
                        if let Some(characters) = maps.get(&font).and_then(|map| map.get(&glyph)) {
                            text.push_str(characters);
                        }
                    }
                }
                "Do" if words[index - 1].starts_with("/Fm") => {
                    let key = format!("{} ", words[index - 1]);
                    let form = reference_after(resources, &key).expect("the form of the resources");
                    let content = String::from_utf8(self.stream(form)).unwrap();
                    self.text_of(&content, maps, resources, text);
                }
                _ => {}
            }
        }
    }
}
