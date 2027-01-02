//! Files of any kind that are embedded in documents, workbooks and presentations: what the part of an object
//! has in it, and the part for a file.

use crate::compound::{CompoundFile, CompoundWriter};
use ferroui_openxml::{ct, rel, Package};
use std::sync::Arc;

/// A file that is embedded in another one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbeddedFile {
    /// The name, without a folder.
    pub name: String,
    pub data: Arc<[u8]>,
}

/// A part for an embedded file.
#[derive(Clone, Debug)]
pub struct EmbeddedPart {
    /// The program and the kind of its files, such as `Excel.Sheet.12`; `Package` for a file of any kind.
    pub program: &'static str,
    /// The kind of the relationship that leads to the part.
    pub relationship: &'static str,
    pub content_type: &'static str,
    /// The start of the name of the part, without a number.
    pub stem: &'static str,
    pub extension: &'static str,
    pub data: Arc<[u8]>,
}

/// A kind of files that an object has as they are.
struct Program {
    extension: &'static str,
    name: &'static str,
    content_type: &'static str,
    /// The start of the names of its parts.
    stem: &'static str,
    /// An archive of Office Open XML, and not a file of the older formats.
    is_package: bool,
}

const fn program(
    extension: &'static str,
    name: &'static str,
    content_type: &'static str,
    stem: &'static str,
    is_package: bool,
) -> Program {
    Program { extension, name, content_type, stem, is_package }
}

const WORD: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const WORKBOOK: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const SHOW: &str = "application/vnd.openxmlformats-officedocument.presentationml.presentation";

const PROGRAMS: [Program; 11] = [
    program("docx", "Word.Document.12", WORD, "Microsoft_Word_Document", true),
    program(
        "docm",
        "Word.DocumentMacroEnabled.12",
        "application/vnd.ms-word.document.macroEnabled.12",
        "Microsoft_Word_Macro-Enabled_Document",
        true,
    ),
    program("xlsx", "Excel.Sheet.12", WORKBOOK, "Microsoft_Excel_Worksheet", true),
    program(
        "xlsm",
        "Excel.SheetMacroEnabled.12",
        "application/vnd.ms-excel.sheet.macroEnabled.12",
        "Microsoft_Excel_Macro-Enabled_Worksheet",
        true,
    ),
    program(
        "xlsb",
        "Excel.SheetBinaryMacroEnabled.12",
        "application/vnd.ms-excel.sheet.binary.macroEnabled.12",
        "Microsoft_Excel_Binary_Worksheet",
        true,
    ),
    program("pptx", "PowerPoint.Show.12", SHOW, "Microsoft_PowerPoint_Presentation", true),
    program(
        "pptm",
        "PowerPoint.ShowMacroEnabled.12",
        "application/vnd.ms-powerpoint.presentation.macroEnabled.12",
        "Microsoft_PowerPoint_Macro-Enabled_Presentation",
        true,
    ),
    program(
        "sldx",
        "PowerPoint.Slide.12",
        "application/vnd.openxmlformats-officedocument.presentationml.slide",
        "Microsoft_PowerPoint_Slide",
        true,
    ),
    program("doc", "Word.Document.8", "application/msword", "Microsoft_Word_97_-_2003_Document", false),
    program("xls", "Excel.Sheet.8", "application/vnd.ms-excel", "Microsoft_Excel_97-2003_Worksheet", false),
    program(
        "ppt",
        "PowerPoint.Show.8",
        "application/vnd.ms-powerpoint",
        "Microsoft_PowerPoint_97-2003_Presentation",
        false,
    ),
];

/// The streams that the older formats have, with their extensions.
const STREAMS: [(&str, &str); 4] =
    [("WordDocument", "doc"), ("Workbook", "xls"), ("Book", "xls"), ("PowerPoint Document", "ppt")];

/// The stream with a file of any kind.
const NATIVE: &str = "\u{1}Ole10Native";
/// The class of objects that are a file of any kind, as it is in a compound file:
/// {0003000C-0000-0000-C000-000000000046}.
const PACKAGE_CLASS: [u8; 16] = [0x0C, 0, 3, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];

/// A name that is no more than a name: what is before it in a path goes, and so do the characters
/// that names of files cannot have.
fn clean(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let is_good = |character: &char| !character.is_control() && !r#":*?"<>|"#.contains(*character);
    let name: String = name.chars().filter(is_good).collect();
    name.trim().trim_matches('.').to_owned()
}

fn extension_of(name: &str) -> String {
    name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default()
}

/// The extension for an archive of Office Open XML.
fn package_extension(data: &Arc<[u8]>) -> Option<&'static str> {
    let package = Package::open(Arc::clone(data)).ok()?;
    let content_type = package.part(&package.main_document()?)?.content_type().to_ascii_lowercase();
    let is_of = |word: &str| content_type.contains(word);
    let (plain, with_macros) = match () {
        () if is_of("word") => ("docx", "docm"),
        () if is_of("binary") => ("xlsb", "xlsb"),
        () if is_of("sheet") || is_of("excel") => ("xlsx", "xlsm"),
        () if is_of("presentation") || is_of("powerpoint") => ("pptx", "pptm"),
        () => return None,
    };
    Some(if is_of("macroenabled") { with_macros } else { plain })
}

/// The file in the stream for files of any kind: a name, some paths, and the file.
fn native_file(stream: &[u8]) -> Option<EmbeddedFile> {
    let mut rest = stream.get(4..)?;
    let mut take = |count: usize| {
        let (taken, left) = rest.split_at_checked(count)?;
        rest = left;
        Some(taken)
    };
    if take(2)? != [2, 0] {
        // Another program has its own data here.
        return None;
    }
    let mut text = || {
        let mut text = Vec::new();
        loop {
            match take(1)?[0] {
                0 => return Some(String::from_utf8_lossy(&text).into_owned()),
                byte => text.push(byte),
            }
        }
    };
    let (label, path) = (text()?, text()?);
    take(4)?;
    let mut number = || Some(u32::from_le_bytes(take(4)?.try_into().ok()?) as usize);
    let length = number()?;
    take(length)?;
    let length = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
    let data: Arc<[u8]> = take(length)?.into();
    // The names are there again with all of their characters.
    let mut wide = || {
        let length = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        let units = take(length.checked_mul(2)?)?;
        let units: Vec<u16> = units.as_chunks().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
        Some(String::from_utf16_lossy(&units))
    };
    let wide_label = wide().and_then(|_| wide());
    let names = [wide_label.unwrap_or_default(), label, path];
    let name = names.iter().map(|name| clean(name)).find(|name| !name.is_empty()).unwrap_or_default();
    Some(EmbeddedFile { name, data })
}

impl EmbeddedFile {
    pub fn new(name: &str, data: impl Into<Arc<[u8]>>) -> Self {
        let name = clean(name);
        Self { name: if name.is_empty() { "Object".into() } else { name }, data: data.into() }
    }

    /// The file in a part that an object refers to.
    pub fn of_part(uri: &str, data: Arc<[u8]>) -> Self {
        let stem = clean(uri);
        let stem = stem.rsplit_once('.').map_or(stem.as_str(), |(stem, _)| stem).replace('_', " ");
        let named = |extension: &str, data: Arc<[u8]>| Self::new(&format!("{stem}.{extension}"), data);
        if data.starts_with(b"PK") {
            let extension = package_extension(&data).map_or_else(|| extension_of(uri), str::to_owned);
            return named(&extension, data);
        }
        let Some(file) = CompoundFile::open(&data).ok().filter(|_| CompoundFile::is_compound(&data)) else {
            return named(&extension_of(uri), data);
        };
        if let Some(own) = file.stream(NATIVE).ok().and_then(|stream| native_file(&stream)) {
            return Self::new(&own.name, own.data);
        }
        if let Some(own) = file.stream("Package").ok().map(Arc::<[u8]>::from).filter(|own| own.starts_with(b"PK")) {
            let extension = package_extension(&own).unwrap_or("zip");
            return named(extension, own);
        }
        if let Some(own) = file.stream("CONTENTS").ok().filter(|own| own.starts_with(b"%PDF")) {
            return named("pdf", own.into());
        }
        let known = STREAMS.iter().find(|(stream, _)| file.has(stream)).map(|(_, extension)| *extension);
        let extension = known.map_or_else(|| extension_of(uri), str::to_owned);
        drop(file);
        named(&extension, data)
    }

    pub fn extension(&self) -> String {
        extension_of(&self.name)
    }

    /// The program whose files are embedded as they are.
    fn program(&self) -> Option<&'static Program> {
        let extension = self.extension();
        let program = PROGRAMS.iter().find(|program| program.extension == extension)?;
        let is_it =
            if program.is_package { self.data.starts_with(b"PK") } else { CompoundFile::is_compound(&self.data) };
        is_it.then_some(program)
    }

    /// The object that wraps a file of any kind.
    fn wrapped(&self) -> Option<Vec<u8>> {
        // The older readers have the characters of a code page only.
        let narrow: Vec<u8> =
            self.name.chars().map(|one| if one.is_ascii() { one as u8 } else { b'_' }).chain([0]).collect();
        let size = u32::try_from(self.data.len()).ok()?;
        let mut stream = vec![2, 0];
        stream.extend_from_slice(&narrow);
        stream.extend_from_slice(&narrow);
        stream.extend([0, 0, 3, 0]);
        stream.extend((narrow.len() as u32).to_le_bytes());
        stream.extend_from_slice(&narrow);
        stream.extend(size.to_le_bytes());
        stream.extend_from_slice(&self.data);
        let wide: Vec<u16> = self.name.encode_utf16().collect();
        for _ in 0..3 {
            stream.extend((wide.len() as u32).to_le_bytes());
            stream.extend(wide.iter().flat_map(|unit| unit.to_le_bytes()));
        }
        let mut native = u32::try_from(stream.len()).ok()?.to_le_bytes().to_vec();
        native.append(&mut stream);
        let mut writer = CompoundWriter::new();
        writer.add(NATIVE, native);
        // An object that is embedded, of the second version.
        writer.add("\u{1}Ole", [&[1, 0, 0, 2][..], &[0; 16]].concat());
        let mut file = writer.finish().ok()?;
        // The class is in the first entry of the directory, whose sector the header has.
        let sector = u32::from_le_bytes(file.get(48..52)?.try_into().ok()?) as usize;
        let class = (sector + 1) * 512 + 80;
        file.get_mut(class..class + 16)?.copy_from_slice(&PACKAGE_CLASS);
        Some(file)
    }

    /// The part for the file: as it is when its program embeds its files so, or in an object that wraps it.
    /// There is none for a file that is too large.
    pub fn part(&self) -> Option<EmbeddedPart> {
        Some(match self.program() {
            Some(program) => EmbeddedPart {
                program: program.name,
                relationship: if program.is_package { rel::EMBEDDED_PACKAGE } else { rel::EMBEDDED_OBJECT },
                content_type: program.content_type,
                stem: program.stem,
                extension: program.extension,
                data: Arc::clone(&self.data),
            },
            None => EmbeddedPart {
                program: "Package",
                relationship: rel::EMBEDDED_OBJECT,
                content_type: ct::OLE_OBJECT,
                stem: "oleObject",
                extension: "bin",
                data: self.wrapped()?.into(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_any_kind_is_wrapped_and_found_again() {
        for data in [Vec::new(), b"Some text".to_vec(), (0..20_000_u32).flat_map(u32::to_le_bytes).collect()] {
            let file = EmbeddedFile::new("C:\\Plans\\Zażółć.txt", data);
            assert_eq!(file.name, "Zażółć.txt");
            let wrapped = file.wrapped().unwrap();
            assert_eq!(EmbeddedFile::of_part("/word/embeddings/oleObject1.bin", wrapped.clone().into()), file);
            let sector = u32::from_le_bytes(wrapped[48..52].try_into().unwrap()) as usize;
            let root = &wrapped[(sector + 1) * 512..][..128];
            assert_eq!((&root[..4], &root[80..96]), (&[b'R', 0, b'o', 0][..], &PACKAGE_CLASS[..]));
        }
    }

    #[test]
    fn damaged_objects_are_kept_as_they_are() {
        let file = EmbeddedFile::new("a.txt", b"Some text".to_vec());
        let wrapped = file.wrapped().unwrap();
        for cut in (0..wrapped.len()).step_by(97) {
            let _ = EmbeddedFile::of_part("/word/embeddings/oleObject1.bin", wrapped[..cut].into());
        }
        let stream = CompoundFile::open(&wrapped).unwrap().stream(NATIVE).unwrap();
        for cut in 0..stream.len() {
            let _ = native_file(&stream[..cut]);
        }
        let other = EmbeddedFile::of_part("/word/embeddings/oleObject1.bin", Arc::from(&b"other"[..]));
        assert_eq!((other.name.as_str(), &*other.data), ("oleObject1.bin", &b"other"[..]));
    }

    #[test]
    fn names_have_no_folders() {
        for (name, clean) in
            [("../../etc/passwd", "passwd"), ("a\\..", "Object"), ("a:b\u{0}.exe", "ab.exe"), ("", "Object")]
        {
            assert_eq!(EmbeddedFile::new(name, Vec::new()).name, clean);
        }
    }

    #[test]
    fn only_files_of_their_kind_are_embedded_as_they_are() {
        let of = |name: &str, data: &[u8]| EmbeddedFile::new(name, data.to_vec()).program().map(|program| program.name);
        assert_eq!(of("A.DOCX", b"PK.."), Some("Word.Document.12"));
        assert_eq!(of("a.docx", &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]), None);
        assert_eq!(of("a.xls", &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]), Some("Excel.Sheet.8"));
        assert_eq!(of("a.pdf", b"%PDF"), None);
    }
}
