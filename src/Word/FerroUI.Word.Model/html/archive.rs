//! Pages in one file with their pictures (MHTML, RFC 2557): the parts of a mail, of which the first
//! page is the document.

use super::charset;
use super::data::{decoded, from_base64, join, to_base64};
use super::Options;
use crate::Document;
use std::borrow::Cow;
use std::cell::RefCell;
use std::fmt::Write;

/// Parts in parts.
const MAX_DEPTH: usize = 8;

/// No line of a part can begin with it, as an equals sign is never followed by a line there.
const BOUNDARY: &str = "----=_NextPart_000_0000";

/// What is in front of a part, or of the file.
#[derive(Default)]
struct Head(Vec<(String, String)>);

impl Head {
    /// Reads the lines up to an empty one, and gives what is behind it.
    fn read(data: &[u8]) -> (Self, &[u8]) {
        let mut fields: Vec<(String, String)> = Vec::new();
        let mut rest = data;
        while !rest.is_empty() {
            let end = rest.iter().position(|byte| *byte == b'\n');
            let (line, next) = end.map_or((rest, &[][..]), |end| (&rest[..end], &rest[end + 1..]));
            rest = next;
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if line.is_empty() {
                break;
            }
            let line = String::from_utf8_lossy(line);
            if line.starts_with([' ', '\t']) {
                // The line before goes on.
                if let Some((_, value)) = fields.last_mut() {
                    value.push(' ');
                    value.push_str(line.trim());
                }
            } else if let Some((name, value)) = line.split_once(':') {
                let value = value.trim().to_owned();
                fields.push((name.trim().to_ascii_lowercase(), value));
            }
        }
        (Self(fields), rest)
    }

    fn get(&self, name: &str) -> &str {
        let field = self.0.iter().find(|(known, _)| known == name);
        field.map_or("", |(_, value)| value)
    }

    /// The kind of the content, without what is said about it.
    fn kind(&self) -> String {
        let kind = self.get("content-type").split(';').next();
        kind.unwrap_or_default().trim().to_ascii_lowercase()
    }

    /// What is said about the content, such as its `charset`.
    fn about(&self, name: &str) -> Option<&str> {
        let mut all = self.get("content-type").split(';').skip(1);
        all.find_map(|one| {
            let (known, value) = one.split_once('=')?;
            let is_it = known.trim().eq_ignore_ascii_case(name);
            is_it.then(|| value.trim().trim_matches('"'))
        })
    }
}

struct Part {
    kind: String,
    charset: Option<String>,
    location: String,
    id: String,
    data: Vec<u8>,
}

/// The data of a part in the printable form, where `=` and two digits stand for a byte.
fn from_printable(text: &[u8]) -> Vec<u8> {
    let digit = |byte: u8| char::from(byte).to_digit(16).map(|digit| digit as u8);
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text;
    while let [first, tail @ ..] = rest {
        rest = tail;
        if *first != b'=' {
            out.push(*first);
            continue;
        }
        match tail {
            [b'\r', b'\n', after @ ..] | [b'\n', after @ ..] => rest = after,
            [high, low, after @ ..] => match digit(*high).zip(digit(*low)) {
                Some((high, low)) => {
                    out.push(high << 4 | low);
                    rest = after;
                }
                None => out.push(b'='),
            },
            _ => out.push(b'='),
        }
    }
    out
}

/// Writes text in the printable form, in lines that mail programs take.
fn to_printable(text: &str, out: &mut String) {
    let mut length = 0;
    let bytes = text.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' {
            out.push_str("\r\n");
            length = 0;
            continue;
        }
        if *byte == b'\r' {
            continue;
        }
        let ends_line = matches!(bytes.get(index + 1), None | Some(b'\r' | b'\n'));
        let is_plain = matches!(byte, b'!'..=b'<' | b'>'..=b'~')
            || (matches!(byte, b' ' | b'\t') && !ends_line);
        if length + if is_plain { 1 } else { 3 } > 75 {
            out.push_str("=\r\n");
            length = 0;
        }
        if is_plain {
            out.push(char::from(*byte));
            length += 1;
        } else {
            let _ = write!(out, "={byte:02X}");
            length += 3;
        }
    }
}

/// Splits the content of several parts at the lines between them.
fn between<'d>(data: &'d [u8], boundary: &str) -> Vec<&'d [u8]> {
    let mark = format!("--{boundary}");
    let mut parts = Vec::new();
    let (mut start, mut at) = (None, 0);
    while at < data.len() {
        let end = data[at..].iter().position(|byte| *byte == b'\n');
        let next = end.map_or(data.len(), |end| at + end + 1);
        if data[at..next].starts_with(mark.as_bytes()) {
            if let Some(start) = start {
                let part: &[u8] = &data[start..at];
                // The end of the line belongs to the mark.
                let part = part.strip_suffix(b"\n").unwrap_or(part);
                parts.push(part.strip_suffix(b"\r").unwrap_or(part));
            }
            if data[at + mark.len()..next].starts_with(b"--") {
                return parts;
            }
            start = Some(next);
        }
        at = next;
    }
    parts.extend(start.map(|start| &data[start..]));
    parts
}

fn parts(data: &[u8], depth: usize, out: &mut Vec<Part>) {
    let (head, body) = Head::read(data);
    let kind = head.kind();
    if kind.starts_with("multipart/") {
        if let Some(boundary) = head.about("boundary").filter(|_| depth < MAX_DEPTH) {
            for part in between(body, boundary) {
                parts(part, depth + 1, out);
            }
        }
        return;
    }
    let coding = head.get("content-transfer-encoding").to_ascii_lowercase();
    let data = match coding.trim() {
        "base64" => from_base64(&String::from_utf8_lossy(body)),
        "quoted-printable" => from_printable(body),
        _ => body.to_vec(),
    };
    let id = head.get("content-id").trim_matches(['<', '>']);
    out.push(Part {
        kind,
        charset: head.about("charset").map(str::to_owned),
        location: head.get("content-location").to_owned(),
        id: id.to_owned(),
        data,
    });
}

impl Part {
    fn is_page(&self) -> bool {
        matches!(&*self.kind, "text/html" | "application/xhtml+xml")
    }

    fn text(&self) -> Cow<'_, str> {
        charset::text_in(&self.data, self.charset.as_deref())
    }
}

/// The part that an address in a page means.
fn part_of<'p>(all: &'p [Part], page: &str, address: &str) -> Option<&'p Part> {
    let address = address.trim();
    if let Some(id) = address
        .get(..4)
        .filter(|start| start.eq_ignore_ascii_case("cid:"))
    {
        let id = decoded(&address[id.len()..]);
        return all.iter().find(|part| part.id == id);
    }
    let whole = join(page, address);
    let same = |one: &str, two: &str| decoded(one).eq_ignore_ascii_case(&decoded(two));
    let mut known = all.iter().filter(|part| !part.location.is_empty());
    known.find(|part| same(&part.location, address) || same(&join(page, &part.location), &whole))
}

/// Puts the styles that a page has in other parts into it.
fn with_styles(page: &str, location: &str, all: &[Part]) -> String {
    let small = page.to_ascii_lowercase();
    let mut out = String::with_capacity(page.len());
    let mut from = 0;
    while let Some(start) = small[from..].find("<link").map(|at| from + at) {
        let end = small[start..]
            .find('>')
            .map_or(page.len(), |end| start + end + 1);
        out.push_str(&page[from..start]);
        from = end;
        let address = small[start..end].find("href=").and_then(|at| {
            let value = &page[start + at + 5..end];
            let quote = value.chars().next().filter(|one| matches!(one, '"' | '\''));
            match quote {
                Some(quote) => value[1..].split(quote).next(),
                None => value.split([' ', '>', '\t', '\r', '\n']).next(),
            }
        });
        let style = address
            .filter(|_| small[start..end].contains("stylesheet"))
            .and_then(|address| part_of(all, location, address));
        match style {
            // A style sheet cannot end the element that it is in.
            Some(style) => {
                let text = style.text().replace("</", "<\\/");
                let _ = write!(out, "<style>{text}</style>");
            }
            None => out.push_str(&page[start..end]),
        }
    }
    out.push_str(&page[from..]);
    out
}

/// Whether a file is a page with its pictures, or a mail.
pub(crate) fn is_archive(data: &[u8]) -> bool {
    let (head, _) = Head::read(&data[..data.len().min(8_000)]);
    let kind = head.kind();
    !head.get("mime-version").is_empty() || kind.starts_with("multipart/")
}

/// Reads a page that is in one file with its pictures. `None` where there is no text in the file.
pub fn read_archive(data: &[u8]) -> Option<Document> {
    let mut all = Vec::new();
    parts(data, 0, &mut all);
    if let Some(page) = all.iter().find(|part| part.is_page()) {
        let text = page.text();
        let text = match all.iter().any(|part| part.kind == "text/css") {
            true => Cow::Owned(with_styles(&text, &page.location, &all)),
            false => text,
        };
        let picture = |address: &str| {
            let part = part_of(&all, &page.location, address)?;
            Some((part.data.clone(), part.kind.clone()))
        };
        return Some(super::read(&text, Some(&picture)));
    }
    let text = all
        .iter()
        .find(|part| matches!(&*part.kind, "text/plain" | ""))?;
    Some(crate::edit::Fragment::from_text(&text.text()).to_document())
}

/// Writes a page in one file with its pictures, as Word and browsers do.
pub fn write_archive(document: &Document) -> String {
    let pictures = RefCell::new(Vec::new());
    let name = |_: u32, kind: &str, data: &[u8]| {
        let mut pictures = pictures.borrow_mut();
        let extension = kind.rsplit('/').next().unwrap_or_default();
        let extension = extension.trim_start_matches("x-").split('+').next();
        let address = format!(
            "document_files/image{:03}.{}",
            pictures.len() + 1,
            extension.unwrap_or_default()
        );
        pictures.push((address.clone(), kind.to_owned(), data.to_vec()));
        address
    };
    let options = Options {
        pictures: Some(&name),
        ..Options::default()
    };
    let page = super::write(document, &options);
    let mut out = format!(
        "MIME-Version: 1.0\r\nContent-Type: multipart/related; type=\"text/html\";\r\n\
         \tboundary=\"{BOUNDARY}\"\r\n\r\n"
    );
    let _ = write!(
        out,
        "--{BOUNDARY}\r\nContent-Location: file:///C:/document.htm\r\n\
         Content-Transfer-Encoding: quoted-printable\r\n\
         Content-Type: text/html; charset=\"utf-8\"\r\n\r\n"
    );
    to_printable(&page, &mut out);
    for (address, kind, data) in pictures.into_inner() {
        let _ = write!(
            out,
            "\r\n--{BOUNDARY}\r\nContent-Location: file:///C:/{address}\r\n\
             Content-Transfer-Encoding: base64\r\nContent-Type: {kind}\r\n\r\n"
        );
        let mut text = String::new();
        to_base64(&data, &mut text);
        let mut rest = &*text;
        while !rest.is_empty() {
            let (line, next) = rest.split_at(rest.len().min(76));
            out.push_str(line);
            out.push_str("\r\n");
            rest = next;
        }
    }
    let _ = write!(out, "\r\n--{BOUNDARY}--\r\n");
    out
}
