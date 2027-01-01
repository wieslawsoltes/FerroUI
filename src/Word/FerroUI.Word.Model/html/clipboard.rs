//! The form in which Windows keeps HTML on the clipboard: a page behind a header that says where
//! the page and the copied part of it are, in bytes from the start of all.

use super::charset;
use std::borrow::Cow;
use std::fmt::Write;

const START: &str = "<!--StartFragment-->";
const END: &str = "<!--EndFragment-->";

/// The position of a text of which the case does not matter.
fn find(text: &str, wanted: &str) -> Option<usize> {
    let wanted = wanted.as_bytes();
    text.as_bytes()
        .windows(wanted.len())
        .position(|part| part.eq_ignore_ascii_case(wanted))
}

/// Where the content of the `body` of a page starts and ends.
fn body(page: &str) -> (usize, usize) {
    let start = find(page, "<body").map_or(0, |from| {
        let mut quote = None;
        for (at, byte) in page.bytes().enumerate().skip(from) {
            match (byte, quote) {
                (b'"' | b'\'', None) => quote = Some(byte),
                (b'>', None) => return at + 1,
                _ if quote == Some(byte) => quote = None,
                _ => {}
            }
        }
        page.len()
    });
    let end = page.as_bytes()[start..]
        .windows(6)
        .rposition(|part| part.eq_ignore_ascii_case(b"</body"))
        .map_or(page.len(), |at| start + at);
    (start, end)
}

/// Puts the header in front of a page. Where the page does not say with the comments
/// `StartFragment` and `EndFragment` which part of it was copied, it is all in the `body`; text
/// without a `body` gets one.
pub fn to_clipboard(page: &str) -> Vec<u8> {
    let marked = page
        .find(START)
        .map(|start| start + START.len())
        .and_then(|start| Some((start, start + page[start..].find(END)?)));
    let (page, (start, end)) = match marked {
        Some(range) => (Cow::Borrowed(page), range),
        None => {
            let has_body = find(page, "<body").is_some();
            let (start, end) = body(page);
            let (before, behind) = if has_body {
                (&page[..start], &page[end..])
            } else {
                (
                    "<!DOCTYPE html>\r\n<html>\r\n<body>\r\n",
                    "\r\n</body>\r\n</html>",
                )
            };
            let content = &page[start..end];
            let start = before.len() + START.len();
            let text = [before, START, content, END, behind].concat();
            (Cow::Owned(text), (start, start + content.len()))
        }
    };
    let mut header = String::new();
    let mut from = 0;
    // The numbers have a fixed width, so the length of the header is known after one turn.
    for _ in 0..2 {
        header.clear();
        header.push_str("Version:0.9\r\n");
        for (name, at) in [
            ("StartHTML", 0),
            ("EndHTML", page.len()),
            ("StartFragment", start),
            ("EndFragment", end),
        ] {
            let _ = write!(header, "{name}:{:010}\r\n", from + at);
        }
        from = header.len();
    }
    let mut data = header.into_bytes();
    data.extend_from_slice(page.as_bytes());
    data
}

/// The page of the content of a clipboard, in which the comments `StartFragment` and
/// `EndFragment` are around the copied part. Data without the header is taken as the page itself.
pub fn from_clipboard(data: &[u8]) -> Cow<'_, str> {
    let data = match data.iter().rposition(|byte| *byte != 0) {
        // Text in two bytes each can end with a zero.
        Some(last) if !data.starts_with(&[0xFF, 0xFE]) && data.get(1) != Some(&0) => &data[..=last],
        Some(_) => data,
        None => return Cow::Borrowed(""),
    };
    let Some(header) = Header::read(data) else {
        return charset::text(data);
    };
    let (start, end) = header.page;
    let page = &data[start..end];
    let has_marks = |page: &[u8]| {
        let has = |mark: &str| page.windows(mark.len()).any(|part| part == mark.as_bytes());
        has(START) || has(END)
    };
    match header.fragment {
        Some((from, to)) if !has_marks(page) => {
            let mut text = String::with_capacity(page.len() + START.len() + END.len());
            text.push_str(&String::from_utf8_lossy(&data[start..from]));
            text.push_str(START);
            text.push_str(&String::from_utf8_lossy(&data[from..to]));
            text.push_str(END);
            text.push_str(&String::from_utf8_lossy(&data[to..end]));
            Cow::Owned(text)
        }
        _ => String::from_utf8_lossy(page),
    }
}

struct Header {
    page: (usize, usize),
    fragment: Option<(usize, usize)>,
}

impl Header {
    fn read(data: &[u8]) -> Option<Self> {
        let is_header = data
            .get(..8)
            .is_some_and(|start| start.eq_ignore_ascii_case(b"Version:"));
        if !is_header {
            return None;
        }
        let (mut places, mut at) = ([None; 4], 0);
        let names = ["StartHTML", "EndHTML", "StartFragment", "EndFragment"];
        // The header ends where a line is no name with a value.
        while at < data.len() {
            let rest = &data[at..];
            let length = rest
                .iter()
                .position(|byte| matches!(byte, b'\r' | b'\n'))
                .unwrap_or(rest.len());
            let line = &rest[..length];
            let first = line.iter().find(|byte| !byte.is_ascii_whitespace());
            if first.is_some_and(|byte| *byte == b'<') {
                break;
            }
            if let Some((name, value)) = std::str::from_utf8(line)
                .ok()
                .and_then(|line| line.split_once(':'))
            {
                let index = names
                    .iter()
                    .position(|known| known.eq_ignore_ascii_case(name.trim()));
                if let Some(index) = index {
                    places[index] = value.trim().parse::<usize>().ok();
                }
            } else if !line.is_empty() {
                break;
            }
            at += length + 1;
        }
        let at = at.min(data.len());
        let [start, end, from, to] = places;
        // A start in the header is wrong, and so is an end before the start.
        let start = start
            .filter(|start| (at..=data.len()).contains(start))
            .unwrap_or(at);
        let end = end
            .filter(|end| (start..=data.len()).contains(end))
            .unwrap_or(data.len());
        let fragment = from
            .zip(to)
            .filter(|(from, to)| start <= *from && from <= to && *to <= end);
        Some(Self {
            page: (start, end),
            fragment,
        })
    }
}
