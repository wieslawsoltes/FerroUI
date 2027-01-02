//! Takes HTML apart into tags, text and comments, with the same tolerance as browsers.

use super::data::to_base64;
use std::borrow::Cow;
use std::sync::LazyLock;

use rustc_hash::FxHashMap;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Token<'a> {
    /// Text with its entities.
    Text(&'a str),
    /// Text that has none, as in scripts.
    Raw(&'a str),
    Start {
        name: Cow<'a, str>,
        attributes: Vec<Attribute<'a>>,
        /// Ends with a slash.
        is_closed: bool,
    },
    End(Cow<'a, str>),
    Comment(&'a str),
}

/// A name in small letters and a value without entities.
pub(super) type Attribute<'a> = (Cow<'a, str>, Cow<'a, str>);

/// Attributes of a tag beyond these are dropped.
const MAX_ATTRIBUTES: usize = 200;

pub(super) struct Tokens<'a> {
    text: &'a str,
    at: usize,
    /// The name of the element whose end tag ends the raw text that comes.
    raw: Option<&'static str>,
    /// No end tag of the name comes any more.
    has_no_end: bool,
    /// A drawing in the page had no end. Others are not looked for, which would take long in a
    /// page with many of them.
    has_open_vector: bool,
}

/// Elements whose content is text, whatever it looks like.
const RAW: [&str; 9] = [
    "script",
    "style",
    "textarea",
    "title",
    "xmp",
    "iframe",
    "noembed",
    "noframes",
    "plaintext",
];

impl<'a> Tokens<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            text,
            at: 0,
            raw: None,
            has_no_end: false,
            has_open_vector: false,
        }
    }

    /// The text up to the end tag of an element like a script.
    fn raw_text(&mut self, name: &'static str) -> Option<Token<'a>> {
        let rest = &self.text[self.at..];
        let bytes = rest.as_bytes();
        let end = memchr(b'<', bytes).and_then(|first| {
            let mut from = first;
            loop {
                let tag = &bytes[from..];
                let is_end = tag.get(1) == Some(&b'/')
                    && tag
                        .get(2..2 + name.len())
                        .is_some_and(|own| own.eq_ignore_ascii_case(name.as_bytes()))
                    && !tag
                        .get(2 + name.len())
                        .is_some_and(u8::is_ascii_alphanumeric);
                if is_end {
                    return Some(from);
                }
                from += 1 + memchr(b'<', &bytes[from + 1..])?;
            }
        });
        let end = match end {
            Some(end) => end,
            // A style or a script without an end would take all of the text with it.
            None if matches!(name, "textarea" | "title" | "xmp") => 0,
            None => {
                self.has_no_end = true;
                rest.len()
            }
        };
        self.at += end;
        let is_raw = !matches!(name, "textarea" | "title");
        (end > 0).then(|| {
            if is_raw {
                Token::Raw(&rest[..end])
            } else {
                Token::Text(&rest[..end])
            }
        })
    }

    fn markup(&mut self) -> Option<Token<'a>> {
        let rest = &self.text[self.at..];
        let bytes = rest.as_bytes();
        match *bytes.get(1)? {
            b'!' => {
                if let Some(content) = rest.strip_prefix("<!--") {
                    // A comment of conditions ends with the next one.
                    if content.starts_with('>') {
                        self.at += 5;
                        return Some(Token::Comment(""));
                    }
                    let end = content.find("-->").or_else(|| content.find("--!>"));
                    let (length, text) = match end {
                        Some(end) => (4 + end + 3, &content[..end]),
                        None => (rest.len(), content),
                    };
                    self.at += length;
                    return Some(Token::Comment(text));
                }
                let end = memchr(b'>', bytes).unwrap_or(rest.len());
                let text = &rest[2..end];
                // A section of data, as in files that are XML.
                if let Some(text) = text.strip_prefix("[CDATA[") {
                    let start = self.at + 9;
                    let content = &self.text[start..];
                    let end = content.find("]]>");
                    let _ = text;
                    self.at = start + end.map_or(content.len(), |end| end + 3);
                    return Some(Token::Raw(&content[..end.unwrap_or(content.len())]));
                }
                self.at += (end + 1).min(rest.len());
                Some(Token::Comment(text))
            }
            b'?' => {
                let end = memchr(b'>', bytes).unwrap_or(rest.len());
                let text = &rest[1..end];
                self.at += (end + 1).min(rest.len());
                Some(Token::Comment(text))
            }
            b'/' if bytes.get(2).is_some_and(u8::is_ascii_alphabetic) => {
                let (name, length) = tag_name(&rest[2..]);
                let end = memchr(b'>', &bytes[2 + length..]);
                self.at += end.map_or(rest.len(), |end| 2 + length + end + 1);
                Some(Token::End(name))
            }
            b'a'..=b'z' | b'A'..=b'Z' => {
                let (name, length) = tag_name(&rest[1..]);
                let (mut attributes, is_closed, end) = attributes(&rest[1 + length..]);
                let start = 1 + length + end;
                let is_vector = name == "svg" && !is_closed && !self.has_open_vector;
                let end = is_vector.then(|| vector_end(rest, start)).flatten();
                self.has_open_vector |= is_vector && end.is_none();
                if let Some(end) = end {
                    self.at += end;
                    let label = attributes.iter().find(|(name, _)| name == "aria-label");
                    if let Some((_, label)) = label.cloned() {
                        attributes.push(("alt".into(), label));
                    }
                    attributes.retain(|(name, _)| name != "src");
                    attributes.push(("src".into(), vector(&rest[..end], start).into()));
                    return Some(Token::Start {
                        name: "img".into(),
                        attributes,
                        is_closed: true,
                    });
                }
                self.at += start;
                if !is_closed {
                    self.raw = RAW.into_iter().find(|raw| *raw == name);
                }
                Some(Token::Start {
                    name,
                    attributes,
                    is_closed,
                })
            }
            _ => None,
        }
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        if let Some(name) = self.raw.take() {
            if let Some(text) = self.raw_text(name) {
                return Some(text);
            }
        }
        if self.at >= self.text.len() {
            return None;
        }
        let bytes = self.text.as_bytes();
        if bytes[self.at] == b'<' {
            if let Some(token) = self.markup() {
                return Some(token);
            }
        }
        // A sign that starts no tag is text.
        let start = self.at;
        let mut from = start + 1;
        let end = loop {
            let Some(next) = memchr(b'<', bytes.get(from..).unwrap_or_default()) else {
                break bytes.len();
            };
            let at = from + next;
            let starts = bytes.get(at + 1).is_some_and(|byte| {
                byte.is_ascii_alphabetic() || matches!(byte, b'/' | b'!' | b'?')
            });
            if starts {
                break at;
            }
            from = at + 1;
        };
        self.at = end;
        Some(Token::Text(&self.text[start..end]))
    }
}

/// Where a drawing in the page ends whose first tag ends at `from`. It can have others in it.
fn vector_end(text: &str, from: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = from;
    let mut depth = 1;
    loop {
        at += memchr(b'<', &bytes[at..])? + 1;
        let is_end = bytes.get(at) == Some(&b'/');
        let name = at + usize::from(is_end);
        let is_vector = bytes
            .get(name..name + 3)
            .is_some_and(|name| name.eq_ignore_ascii_case(b"svg"))
            && !bytes.get(name + 3).is_some_and(u8::is_ascii_alphanumeric);
        if is_vector {
            let end = name + memchr(b'>', &bytes[name..])? + 1;
            match is_end {
                true => depth -= 1,
                false if bytes[end - 2] != b'/' => depth += 1,
                false => {}
            }
            if depth == 0 {
                return Some(end);
            }
            at = end;
        }
    }
}

/// The address of a drawing in the page as a file of its own. Its first tag ends at `start`.
fn vector(text: &str, start: usize) -> String {
    let (tag, content) = text.split_at(start);
    let mut file = String::with_capacity(text.len() + 100);
    file.push_str("<svg");
    // A page does not need to say what these names mean.
    for (name, address) in [
        ("xmlns", "http://www.w3.org/2000/svg"),
        ("xmlns:xlink", "http://www.w3.org/1999/xlink"),
    ] {
        if !tag.contains(&format!("{name}=")) {
            file.push_str(&format!(" {name}=\"{address}\""));
        }
    }
    file.push_str(&tag[4..]);
    file.push_str(&content.replace("&nbsp;", "&#160;"));
    let mut address = String::from("data:image/svg+xml;base64,");
    to_base64(file.as_bytes(), &mut address);
    address
}

fn memchr(byte: u8, bytes: &[u8]) -> Option<usize> {
    bytes.iter().position(|known| *known == byte)
}

/// The name of a tag in small letters, and its length.
fn tag_name(text: &str) -> (Cow<'_, str>, usize) {
    let end = text
        .bytes()
        .position(|byte| matches!(byte, b'>' | b'/') || byte.is_ascii_whitespace())
        .unwrap_or(text.len());
    (small(&text[..end]), end)
}

pub(super) fn small(text: &str) -> Cow<'_, str> {
    if text.bytes().any(|byte| byte.is_ascii_uppercase()) {
        Cow::Owned(text.to_ascii_lowercase())
    } else {
        Cow::Borrowed(text)
    }
}

/// The attributes of a tag, whether it is closed in itself, and where it ends.
fn attributes(text: &str) -> (Vec<Attribute<'_>>, bool, usize) {
    let bytes = text.as_bytes();
    let mut all: Vec<Attribute<'_>> = Vec::new();
    let mut at = 0;
    let mut is_closed = false;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'>' => return (all, is_closed, at + 1),
            b'/' => {
                is_closed = true;
                at += 1;
                continue;
            }
            byte if byte.is_ascii_whitespace() => {
                at += 1;
                continue;
            }
            _ => is_closed = false,
        }
        let start = at;
        at += 1;
        while bytes
            .get(at)
            .is_some_and(|byte| !matches!(byte, b'=' | b'>' | b'/') && !byte.is_ascii_whitespace())
        {
            at += 1;
        }
        let name = small(&text[start..at]);
        let skip_space = |mut at: usize| {
            while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                at += 1;
            }
            at
        };
        let equals = skip_space(at);
        let mut value = "";
        if bytes.get(equals) == Some(&b'=') {
            at = skip_space(equals + 1);
            let quote = bytes.get(at).copied();
            if let Some(quote @ (b'"' | b'\'')) = quote {
                let length = memchr(quote, &bytes[at + 1..]).unwrap_or(text.len() - at - 1);
                value = &text[at + 1..at + 1 + length];
                at = (at + length + 2).min(text.len());
            } else {
                let length = bytes[at..]
                    .iter()
                    .position(|byte| *byte == b'>' || byte.is_ascii_whitespace())
                    .unwrap_or(text.len() - at);
                value = &text[at..at + length];
                at += length;
            }
        }
        if all.len() < MAX_ATTRIBUTES && !all.iter().any(|(known, _)| *known == name) {
            all.push((name, unescape(value)));
        }
    }
    (all, is_closed, text.len())
}

/// Text with the characters that entities stand for.
pub(super) fn unescape(text: &str) -> Cow<'_, str> {
    let has_entities = text.contains('&');
    if !has_entities && !text.contains(['\r', '\0']) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(['&', '\r', '\0']) {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        if let Some(line) = rest.strip_prefix('\r') {
            out.push('\n');
            rest = line.strip_prefix('\n').unwrap_or(line);
            continue;
        }
        if let Some(behind) = rest.strip_prefix('\0') {
            rest = behind;
            continue;
        }
        let length = entity(rest, &mut out);
        if length == 0 {
            out.push('&');
        }
        rest = &rest[length.max(1)..];
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// Adds what the entity at the start of a text stands for. The result is its length, 0 for none.
fn entity(text: &str, out: &mut String) -> usize {
    let bytes = text.as_bytes();
    if bytes.get(1) == Some(&b'#') {
        let is_hex = matches!(bytes.get(2), Some(b'x' | b'X'));
        let start = if is_hex { 3 } else { 2 };
        let is_digit = |byte: &u8| {
            if is_hex {
                byte.is_ascii_hexdigit()
            } else {
                byte.is_ascii_digit()
            }
        };
        let count = bytes[start.min(bytes.len())..]
            .iter()
            .take_while(|byte| is_digit(byte))
            .count();
        if count == 0 {
            return 0;
        }
        let digits = text[start..start + count].trim_start_matches('0');
        let radix = if is_hex { 16 } else { 10 };
        let number = match digits {
            "" => 0,
            digits if digits.len() > 8 => u32::MAX,
            digits => u32::from_str_radix(digits, radix).unwrap_or(u32::MAX),
        };
        out.push(numbered(number));
        let end = start + count;
        return end + usize::from(bytes.get(end) == Some(&b';'));
    }
    let count = bytes[1..]
        .iter()
        .take(40)
        .take_while(|byte| byte.is_ascii_alphanumeric())
        .count();
    let name = &text[1..1 + count];
    let has_end = bytes.get(1 + count) == Some(&b';');
    if has_end {
        if let Some((value, _)) = ENTITIES.get(name) {
            value.add_to(out);
            return count + 2;
        }
    }
    // Some old names count without their end, also in front of other letters.
    for length in (2..=count.min(8)).rev() {
        if let Some((value, true)) = ENTITIES.get(&name[..length]) {
            // In addresses a name like `&copy=` is no sign.
            if bytes.get(1 + length) == Some(&b'=') {
                return 0;
            }
            value.add_to(out);
            return 1 + length;
        }
    }
    0
}

/// The character of a number. Numbers of control characters are meant in the code page of
/// Windows.
fn numbered(number: u32) -> char {
    let number = match number {
        0x80..0xA0 => u32::from(crate::rtf::western_unit(number as u8)),
        0xD | 0 => 0xFFFD,
        number => number,
    };
    char::from_u32(number).unwrap_or('\u{FFFD}')
}

/// The hexadecimal numbers of one or two characters.
struct Characters(&'static str);

impl Characters {
    fn add_to(&self, out: &mut String) {
        out.extend(
            self.0
                .split(' ')
                .filter_map(|number| char::from_u32(u32::from_str_radix(number, 16).ok()?)),
        );
    }
}

/// The names of characters, and whether they count without a semicolon.
static ENTITIES: LazyLock<FxHashMap<&'static str, (Characters, bool)>> = LazyLock::new(|| {
    include_str!("entities.txt")
        .lines()
        .filter_map(|line| {
            let (name, numbers) = line.split_once(' ')?;
            let bare = name.strip_prefix('*');
            Some((bare.unwrap_or(name), (Characters(numbers), bare.is_some())))
        })
        .collect()
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_are_replaced() {
        for (text, expected) in [
            ("a &amp; b &lt;&gt;", "a & b <>"),
            ("&eacute;&euro;&#233;&#xE9;&#x1F600;", "é€éé\u{1F600}"),
            ("&#150;&#8211;", "––"),
            ("&copy2024 &unknown; &", "©2024 &unknown; &"),
            ("?a=1&copy=2&b=3", "?a=1&copy=2&b=3"),
            ("&NotEqualTilde;", "\u{2242}\u{338}"),
            ("a\r\nb\rc", "a\nb\nc"),
            ("&#;&#x;&#99999999999;", "&#;&#x;\u{FFFD}"),
        ] {
            assert_eq!(unescape(text), expected, "{text}");
        }
    }

    #[test]
    fn tags_are_told_from_text() {
        let text = "a < b<P Class=x id='1' hidden>c</P ><br/><!-- d --><![if !mso]>e<script>if(a<b){}</script>f";
        let tokens: Vec<Token<'_>> = Tokens::new(text).collect();
        let start =
            |name: &'static str, attributes: &[(&'static str, &'static str)]| Token::Start {
                name: name.into(),
                attributes: attributes
                    .iter()
                    .map(|(name, value)| (Cow::Borrowed(*name), Cow::Borrowed(*value)))
                    .collect(),
                is_closed: name == "br",
            };
        assert_eq!(
            tokens,
            [
                Token::Text("a < b"),
                start("p", &[("class", "x"), ("id", "1"), ("hidden", "")]),
                Token::Text("c"),
                Token::End("p".into()),
                start("br", &[]),
                Token::Comment(" d "),
                Token::Comment("[if !mso]"),
                Token::Text("e"),
                start("script", &[]),
                Token::Raw("if(a<b){}"),
                Token::End("script".into()),
                Token::Text("f"),
            ]
        );
    }

    #[test]
    fn broken_tags_end_somewhere() {
        for text in [
            "<",
            "<a",
            "<a b",
            "<a b=",
            "<a b='",
            "</",
            "</a",
            "<!",
            "<!--",
            "<!-->",
            "<style>",
            "<title>",
            "<?",
            "<![CDATA[",
            "<a/",
            "&",
            "&#",
            "&#x",
            "<script></scrip",
            "é<é",
        ] {
            assert!(Tokens::new(text).count() <= 3, "{text}");
        }
    }
}
