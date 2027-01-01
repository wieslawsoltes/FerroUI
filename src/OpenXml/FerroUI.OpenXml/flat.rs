//! Flat packages: a whole package as one XML document (`pkg:package`), the form of "Word XML
//! Document" files and of markup that one program inserts into another.

use crate::xml::{decode, Node, Reader, Writer};
use crate::{ct, Element, Ns, Package, Result, SmallStr};

/// Whether `text` is a flat package, from its beginning.
pub fn is_flat(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    memchr::memmem::find(head, b"http://schemas.microsoft.com/office/2006/xmlPackage").is_some()
}

pub fn read(bytes: &[u8]) -> Result<Package> {
    let text = decode(bytes)?;
    let mut reader = Reader::new(&text);
    reader.root()?;
    let mut flat = Package::new();
    while let Some(part) = reader.next_child()? {
        let name = reader.attr("name").unwrap_or_default().into_owned();
        let kind = reader.attr("contentType").unwrap_or_default().into_owned();
        if !part.is(Ns::PKG, "part") || name.is_empty() {
            reader.skip_element()?;
            continue;
        }
        let mut data = Vec::new();
        while let Some(content) = reader.next_child()? {
            match content.local {
                "xmlData" => {
                    let element = reader.read_element()?;
                    let root = element.elements().next();
                    data = root.map(Element::to_part).unwrap_or_default();
                }
                "binaryData" => data = from_base64(&reader.text_content()?),
                _ => reader.skip_element()?,
            }
        }
        flat.add_part(&name, &kind, data);
    }
    // The relationships are parts here; writing and opening the package sorts them out.
    let mut archive = crate::zip::ZipWriter::new(Vec::new());
    let mut types = Writer::part();
    types.start_with(Ns::TYPES, "Types", &[(SmallStr::EMPTY, Ns::TYPES)]);
    for part in flat.parts() {
        types.start(Ns::TYPES, "Override");
        types
            .attr("PartName", part.uri())
            .attr("ContentType", part.content_type())
            .end();
    }
    archive.add("[Content_Types].xml", &types.finish())?;
    for part in flat.parts() {
        archive.add(part.uri().trim_start_matches('/'), &part.data()?)?;
    }
    Package::open(archive.finish()?)
}

pub fn write(package: &Package) -> Result<Vec<u8>> {
    let mut writer = Writer::part();
    writer.start_with(Ns::PKG, "package", &[("pkg".into(), Ns::PKG)]);
    let mut add = |name: &str, kind: &str, data: &[u8]| -> Result<()> {
        writer
            .start(Ns::PKG, "part")
            .attr_ns(Ns::PKG, "name", name)
            .attr_ns(Ns::PKG, "contentType", kind);
        if kind.ends_with("xml") {
            let mut content = Element::new(Ns::PKG, "xmlData");
            content
                .children
                .push(Node::Element(Element::parse_bytes(data)?));
            writer.element(&content);
        } else {
            writer.attr_ns(Ns::PKG, "compression", "store");
            writer
                .start(Ns::PKG, "binaryData")
                .text(&to_base64(data))
                .end();
        }
        writer.end();
        Ok(())
    };
    // The archive form has the relationships as entries.
    let archive = crate::zip::Archive::open(package.save()?.into())?;
    for entry in archive
        .entries()
        .iter()
        .filter(|entry| entry.name != "[Content_Types].xml")
    {
        let name = format!("/{}", entry.name);
        let kind = package
            .part(&name)
            .map_or(ct::RELATIONSHIPS, |part| part.content_type());
        add(&name, kind, &archive.read(entry, u64::MAX - 1)?)?;
    }
    Ok(writer.finish())
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 with padding and without line breaks.
pub fn to_base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let bits = chunk.iter().enumerate().fold(0u32, |bits, (index, &byte)| {
            bits | u32::from(byte) << (16 - 8 * index)
        });
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(char::from(
                    ALPHABET[(bits >> (18 - 6 * index) & 63) as usize],
                ));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The bytes of base64 text. Characters outside of the alphabet are skipped.
pub fn from_base64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rel;

    #[test]
    fn base64_round_trips() {
        for (data, text) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (&[0xFF, 0xFE, 0], "//4A"),
        ] {
            assert_eq!(to_base64(data), text);
            assert_eq!(from_base64(text), data);
        }
    }

    #[test]
    fn a_flat_package_is_the_same_package() {
        let mut package = Package::new();
        package.add_related(
            "/",
            rel::OFFICE_DOCUMENT,
            "/word/document.xml",
            ct::WORD_DOCUMENT,
            *b"<a><b>x</b></a>",
        );
        package.add_related(
            "/word/document.xml",
            rel::IMAGE,
            "/word/media/image1.png",
            ct::PNG,
            *b"\x89PNG1",
        );
        let flat = write(&package).unwrap();
        assert!(is_flat(&flat));
        let read = read(&flat).unwrap();
        assert_eq!(read.main_document().unwrap(), "/word/document.xml");
        assert_eq!(
            read.part("/word/document.xml")
                .unwrap()
                .element()
                .unwrap()
                .text(),
            "x"
        );
        assert_eq!(
            read.resolve("/word/document.xml", "rId1").unwrap(),
            "/word/media/image1.png"
        );
        assert_eq!(
            &*read.required("/word/media/image1.png").unwrap(),
            b"\x89PNG1"
        );
    }
}
