//! The kinds of files that a document can be read from and written to.

use crate::docx::{DocumentKind, SaveOptions};
use crate::edit::Fragment;
use crate::resolve::{ListCounters, Resolver};
use crate::{docx, html, rtf, Block, Document, ParagraphProps};
use ferroui_openxml::Result;
use std::path::{Component, Path};
use std::sync::Arc;

/// What text files of this system have at the ends of lines.
const LINE_END: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// A kind of files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileFormat {
    /// A Word file in the form that the document has.
    Word(DocumentKind),
    /// A Word document in the Strict form of ISO/IEC 29500.
    Strict,
    /// A Word file as one XML text.
    FlatXml,
    Rtf,
    Html,
    /// A page in one file with its pictures.
    WebArchive,
    /// The text alone.
    Text,
}

impl Default for FileFormat {
    fn default() -> Self {
        Self::Word(DocumentKind::Document)
    }
}

impl FileFormat {
    pub const ALL: [Self; 10] = [
        Self::Word(DocumentKind::Document),
        Self::Word(DocumentKind::MacroDocument),
        Self::Word(DocumentKind::Template),
        Self::Word(DocumentKind::MacroTemplate),
        Self::Rtf,
        Self::Html,
        Self::WebArchive,
        Self::Text,
        Self::Strict,
        Self::FlatXml,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Word(DocumentKind::Document) => "Word Document",
            Self::Word(DocumentKind::MacroDocument) => "Word Macro-Enabled Document",
            Self::Word(DocumentKind::Template) => "Word Template",
            Self::Word(DocumentKind::MacroTemplate) => "Word Macro-Enabled Template",
            Self::Strict => "Strict Open XML Document",
            Self::FlatXml => "Word XML Document",
            Self::Rtf => "Rich Text Format",
            Self::Html => "Web Page",
            Self::WebArchive => "Single File Web Page",
            Self::Text => "Plain Text",
        }
    }

    /// What the names of these files end with, the usual one first.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Word(DocumentKind::Document) | Self::Strict => &["docx"],
            Self::Word(DocumentKind::MacroDocument) => &["docm"],
            Self::Word(DocumentKind::Template) => &["dotx"],
            Self::Word(DocumentKind::MacroTemplate) => &["dotm"],
            Self::FlatXml => &["xml"],
            Self::Rtf => &["rtf"],
            Self::Html => &["html", "htm"],
            Self::WebArchive => &["mht", "mhtml"],
            Self::Text => &["txt"],
        }
    }

    pub fn media_type(self) -> &'static str {
        match self {
            Self::Word(DocumentKind::Document) | Self::Strict => {
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            }
            Self::Word(DocumentKind::MacroDocument) => {
                "application/vnd.ms-word.document.macroEnabled.12"
            }
            Self::Word(DocumentKind::Template) => {
                "application/vnd.openxmlformats-officedocument.wordprocessingml.template"
            }
            Self::Word(DocumentKind::MacroTemplate) => {
                "application/vnd.ms-word.template.macroEnabled.12"
            }
            Self::FlatXml => "application/xml",
            Self::Rtf => "application/rtf",
            Self::Html => "text/html",
            Self::WebArchive => "multipart/related",
            Self::Text => "text/plain",
        }
    }

    /// The kind that the name of a file stands for.
    pub fn of_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?;
        let has = |format: &Self| {
            let mut known = format.extensions().iter();
            known.any(|known| known.eq_ignore_ascii_case(extension))
        };
        Self::ALL.into_iter().find(has)
    }

    /// Whether a document is the same after it was written and read again. The other kinds have no
    /// place for some of it.
    pub fn keeps_all(self) -> bool {
        matches!(self, Self::Word(_) | Self::Strict | Self::FlatXml)
    }

    /// Writes a document as such a file.
    ///
    /// # Errors
    ///
    /// Only a document whose own parts are damaged cannot be written.
    pub fn write(self, document: &Document) -> Result<Vec<u8>> {
        let as_kind = |kind| SaveOptions {
            kind: Some(kind),
            ..SaveOptions::default()
        };
        match self {
            Self::Word(kind) => docx::write_bytes(document, as_kind(kind)),
            Self::Strict => {
                let mut options = as_kind(DocumentKind::Document);
                options.strict = Some(true);
                docx::write_bytes(document, options)
            }
            Self::FlatXml => {
                let mut options = as_kind(DocumentKind::Document);
                options.strict = Some(false);
                ferroui_openxml::flat::write(&docx::write(document, options)?)
            }
            Self::Rtf => Ok(rtf::write(document)),
            Self::Html => Ok(html::write(document, &html::Options::default()).into_bytes()),
            Self::WebArchive => Ok(html::write_archive(document).into_bytes()),
            Self::Text => Ok(text(document).into_bytes()),
        }
    }
}

/// Reads a file of any kind. What is in it says which one it is; where that leaves a doubt, its
/// name does. Pages take the pictures from the folder of the file and those in it.
///
/// # Errors
///
/// Word files that are damaged or encrypted, and RTF that is none.
pub fn read(data: &[u8], path: Option<&Path>) -> Result<Document> {
    let named = path.and_then(FileFormat::of_path);
    let is_text = !data.iter().take(1_000).any(|byte| *byte == 0);
    if data.starts_with(b"{\\rtf") {
        return rtf::read(data);
    }
    if ferroui_openxml::flat::is_flat(data) {
        return docx::read_bytes(data);
    }
    if named == Some(FileFormat::WebArchive) || (is_text && html::is_archive(data)) {
        if let Some(document) = html::read_archive(data) {
            return Ok(document);
        }
    }
    let is_page = match named {
        Some(FileFormat::Html) => true,
        Some(FileFormat::Text) => {
            return Ok(Fragment::from_text(&html::text_of_file(data)).to_document())
        }
        _ => is_text && begins_as_page(&html::text_of_file(&data[..data.len().min(1_000)])),
    };
    if !is_page {
        return docx::read_bytes(data);
    }
    let folder = path.and_then(Path::parent);
    let picture = |address: &str| {
        let data = std::fs::read(beside(folder?, address)?).ok()?;
        Some((data, String::new()))
    };
    Ok(html::read(&html::text_of_file(data), Some(&picture)))
}

fn begins_as_page(text: &str) -> bool {
    let text = text.trim_start_matches(['\u{FEFF}', ' ', '\t', '\r', '\n']);
    let starts = |with: &str| {
        text.get(..with.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(with))
    };
    starts("<!doctype html") || starts("<html") || starts("<!--")
}

/// The file that an address in a page means, when it is in the folder of the page. A page that
/// came from elsewhere gets nothing else of this computer.
fn beside(folder: &Path, address: &str) -> Option<std::path::PathBuf> {
    let address = percent_decoded(address.split(['?', '#']).next()?)?;
    let path = Path::new(&address);
    let is_inside = path
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    (is_inside && !address.contains([':', '\\'])).then(|| folder.join(path))
}

fn percent_decoded(address: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(address.len());
    let mut rest = address.as_bytes();
    while let [first, tail @ ..] = rest {
        let digits = (*first == b'%').then(|| tail.get(..2)).flatten();
        let digits = digits.and_then(|digits| std::str::from_utf8(digits).ok());
        match digits.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
            Some(byte) => {
                bytes.push(byte);
                rest = &tail[2..];
            }
            None => {
                bytes.push(*first);
                rest = tail;
            }
        }
    }
    String::from_utf8(bytes).ok()
}

/// The text of a document with the numbers of its lists, as in a text file.
pub fn text(document: &Document) -> String {
    let mut writer = PlainText {
        resolver: Resolver::new(document),
        counters: ListCounters::default(),
        text: String::new(),
    };
    writer.blocks(&document.body().blocks);
    match LINE_END {
        "\n" => writer.text,
        end => writer.text.replace('\n', end),
    }
}

struct PlainText {
    resolver: Resolver,
    counters: ListCounters,
    text: String,
}

impl PlainText {
    fn blocks(&mut self, blocks: &[Arc<Block>]) {
        for block in blocks {
            match &**block {
                Block::Paragraph(paragraph) => {
                    self.number(&paragraph.props);
                    self.text.push_str(&paragraph.plain_text());
                    self.text.push('\n');
                }
                Block::Table(table) => {
                    for row in &table.rows {
                        for (index, cell) in row.cells.iter().enumerate() {
                            if index > 0 {
                                self.text.push('\t');
                            }
                            self.blocks(&cell.blocks);
                            if self.text.ends_with('\n') {
                                self.text.pop();
                            }
                        }
                        self.text.push('\n');
                    }
                }
                Block::Other(_) => {}
            }
        }
    }

    fn number(&mut self, props: &Arc<ParagraphProps>) {
        let format = self.resolver.paragraph(props, None);
        let Some((list, level)) = format.list else {
            return;
        };
        let Some(label) = self.counters.label(&self.resolver, list, level) else {
            return;
        };
        // The bullets of symbol fonts have no meaning without their font.
        let is_symbol = |char: char| ('\u{F000}'..='\u{F0FF}').contains(&char);
        let label = label.replace(is_symbol, "\u{2022}");
        if !label.is_empty() {
            self.text.push_str(&label);
            self.text.push('\t');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use ferroui_openxml::{ct, rel, Package};

    fn written(text: &str) -> Document {
        let mut editor = Editor::new(Document::blank());
        editor.insert_text(text);
        editor.document().clone()
    }

    #[test]
    fn every_kind_of_file_is_read_by_its_content() {
        let document = written("One\nTwo");
        for format in FileFormat::ALL {
            let data = format.write(&document).unwrap();
            let name = format!("file.{}", format.extensions()[0].to_uppercase());
            // The name does not say which form a Word file has.
            let named = match format {
                FileFormat::Strict => FileFormat::default(),
                format => format,
            };
            assert_eq!(FileFormat::of_path(Path::new(&name)), Some(named));
            // A wrong name does no harm where the content says what it is.
            let name = match format {
                FileFormat::Text => name.as_str(),
                _ => "file.docx",
            };
            let text = read(&data, Some(Path::new(name)))
                .unwrap()
                .body()
                .plain_text();
            assert_eq!(text.trim_end(), "One\nTwo", "{format:?}");
        }
        assert!(read(b"some text", None).is_err());
        assert!(read(b"{\\rtf1 a}", None).is_ok());
    }

    #[test]
    fn a_strict_document_stays_strict_until_it_is_told_otherwise() {
        let usual = FileFormat::default();
        let is_strict = |data: Vec<u8>| {
            let package = Package::open(data).unwrap();
            let main = package.part("/word/document.xml").unwrap();
            let text = String::from_utf8(main.data().unwrap().to_vec()).unwrap();
            let strict = text.contains("http://purl.oclc.org/ooxml/wordprocessingml/main");
            let old = text.contains("http://schemas.openxmlformats.org/wordprocessingml");
            assert!(strict != old && strict == package.is_strict());
            strict
        };
        let document = written("A");
        assert!(!is_strict(usual.write(&document).unwrap()));
        let strict = FileFormat::Strict.write(&document).unwrap();
        assert!(is_strict(strict.clone()));

        let mut editor = Editor::new(read(&strict, None).unwrap());
        assert!(editor.document().strict);
        editor.insert_text("B");
        assert!(is_strict(usual.write(editor.document()).unwrap()));
        editor.set_strict(false);
        let data = usual.write(editor.document()).unwrap();
        assert!(!is_strict(data.clone()));
        assert_eq!(
            read(&data, None).unwrap().body().plain_text().trim_end(),
            "BA"
        );
    }

    #[test]
    fn a_document_has_macros_only_where_its_name_says_so() {
        let data = FileFormat::Word(DocumentKind::MacroDocument).write(&written("A"));
        let mut package = Package::open(data.unwrap()).unwrap();
        let (main, part) = ("/word/document.xml", "/word/vbaProject.bin");
        package.add_related(main, rel::VBA_PROJECT, part, ct::VBA_PROJECT, vec![1, 2, 3]);
        let document = docx::read(package).unwrap();
        let of = |kind: Option<DocumentKind>| {
            let options = SaveOptions {
                kind,
                ..SaveOptions::default()
            };
            let package = docx::write(&document, options).unwrap();
            let content_type = package.part(main).unwrap().content_type().to_owned();
            (content_type, package.part(part).is_some())
        };
        let has_macros = (ct::WORD_MACRO_DOCUMENT.to_owned(), true);
        assert_eq!(of(None), has_macros);
        assert_eq!(of(Some(DocumentKind::MacroDocument)), has_macros);
        assert_eq!(
            of(Some(DocumentKind::Document)),
            (ct::WORD_DOCUMENT.to_owned(), false)
        );
        assert_eq!(
            of(Some(DocumentKind::Template)),
            (ct::WORD_TEMPLATE.to_owned(), false)
        );
    }

    #[test]
    fn a_text_file_has_the_numbers_of_lists() {
        let page = "<ol><li>One<li>Two</ol><table><tr><td>a<td>b</table>";
        let text = text(&html::read(page, None)).replace("\r\n", "\n");
        assert!(text.starts_with("1.\tOne\n2.\tTwo\na\tb\n"), "{text:?}");
    }

    #[test]
    fn a_page_gets_only_what_is_beside_it() {
        let folder = Path::new("pages");
        let inside = |address: &str| beside(folder, address);
        assert_eq!(inside("a%20b/c.png?x#y"), Some(folder.join("a b/c.png")));
        assert_eq!(inside("./a.png"), Some(folder.join("./a.png")));
        for other in [
            "../a.png",
            "a/../../b",
            "/etc/a.png",
            "http://a/b.png",
            "%2E%2E/a",
            "c:a",
            "a\\b",
        ] {
            assert_eq!(inside(other), None, "{other}");
        }
    }
}
