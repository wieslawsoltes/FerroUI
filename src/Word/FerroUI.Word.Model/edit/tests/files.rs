//! Files that are in a document.

use super::*;
use crate::docx::{read_bytes, write_bytes};
use ferroui_openxml::{ct, rel, Package};
use ferroui_openxml_encryption::embedded::EmbeddedFile;

const MAIN: &str = "/word/document.xml";

/// A file with a text in each `w:altChunk` of its body.
fn with_files(body: &str, files: &[(&str, &str, Vec<u8>)]) -> Vec<u8> {
    let whole = crate::tests::file(body, &[]);
    let mut package = Package::open(whole).unwrap();
    for (id, kind, data) in files {
        let uri = format!("/word/{id}.dat");
        package.add_part(&uri, kind, data.clone());
        package
            .rels_mut(MAIN)
            .insert(ferroui_openxml::Relationship {
                id: (*id).into(),
                rel_type: rel::ALTERNATIVE_FORMAT_IMPORT.into(),
                target: format!("{id}.dat").into(),
                external: false,
            });
    }
    package.save().unwrap()
}

fn lines(document: &Document) -> Vec<String> {
    let text = document.body().plain_text();
    text.lines().map(str::to_owned).collect()
}

const MAIL: &str =
    "MIME-Version: 1.0\r\nContent-Type: multipart/related;\r\n boundary=\"x\"\r\n\r\n\
    no part\r\n--x\r\nContent-Type: text/html; charset=\"iso-8859-2\"\r\n\
    Content-Transfer-Encoding: quoted-printable\r\n\r\n<p>p=B1=\r\nk\r\n--x--\r\n";

#[test]
fn the_text_of_files_takes_their_places() {
    let inside = with_files(
        "<w:p><w:r><w:t>inside</w:t></w:r></w:p><w:altChunk r:id=\"b\"/>",
        &[("b", "text/plain", b"one\r\ntwo".to_vec())],
    );
    let body = "<w:altChunk r:id=\"a\"/><w:p><w:r><w:t>between</w:t></w:r></w:p>\
         <w:tbl><w:tr><w:tc><w:altChunk r:id=\"c\"/><w:p/></w:tc></w:tr></w:tbl>\
         <w:altChunk r:id=\"d\"/><w:altChunk r:id=\"none\"/><w:sdt><w:sdtContent>\
         <w:altChunk r:id=\"e\"/></w:sdtContent></w:sdt>";
    let files = [
        ("a", ct::WORD_DOCUMENT, inside),
        ("c", "text/html", b"<h1>cell</h1>".to_vec()),
        ("d", "application/rtf", b"{\\rtf1 {\\b rich}\\par}".to_vec()),
        ("e", "message/rfc822", MAIL.as_bytes().to_vec()),
    ];
    let document = read_bytes(with_files(body, &files)).unwrap();
    let expected = [
        "inside", "one", "two", "", "between", "cell", "", "rich", "pąk", "",
    ];
    assert_eq!(lines(&document), expected);
    // What cannot be found stays for others.
    let others = document.body().blocks.iter();
    let others = others.filter(|block| matches!(&***block, Block::Other(_)));
    assert_eq!(others.count(), 1);
    let written = write_bytes(&document, Default::default()).unwrap();
    let package = Package::open(written.clone()).unwrap();
    assert!(package
        .parts()
        .iter()
        .all(|part| !part.uri().ends_with(".dat")));
    assert_eq!(lines(&read_bytes(written).unwrap()), expected);
}

#[test]
fn a_file_that_has_itself_inside_ends() {
    let mut data = b"end".to_vec();
    let mut kind = "text/plain";
    for _ in 0..12 {
        data = with_files("<w:altChunk r:id=\"a\"/>", &[("a", kind, data)]);
        kind = ct::WORD_DOCUMENT;
    }
    let document = read_bytes(data).unwrap();
    assert!(document.body().plain_text().trim().is_empty());
}

/// A picture for an object.
fn icon(editor: &mut Editor, name: &str) -> Picture {
    Picture {
        resource: editor.add_picture(ct::PNG, name.as_bytes()),
        svg: None,
        width: 914_400,
        height: 457_200,
        name: String::new(),
        description: name.to_owned(),
    }
}

#[test]
fn files_of_any_kind_are_embedded() {
    let mut editor = editor(&["one"]);
    let workbook = EmbeddedFile::new("Sums.xlsx", &b"PK sums"[..]);
    let text = EmbeddedFile::new("Zażółć.txt", &b"some text"[..]);
    for (index, file) in [&workbook, &text].into_iter().enumerate() {
        let picture = icon(&mut editor, &file.name);
        assert!(editor.embed_file(file, picture, index == 1));
        assert_eq!(editor.selected_file().as_ref(), Some(file));
        let info = editor.selected_embedding().unwrap();
        assert_eq!((info.is_icon, info.link), (index == 1, None));
        let end = editor.selection().range().end;
        editor.set_caret(end);
    }
    let written = write_bytes(editor.document(), Default::default()).unwrap();
    let package = Package::open(written.clone()).unwrap();
    let kind = |uri: &str| package.part(uri).map(|part| part.content_type());
    assert_eq!(
        kind("/word/embeddings/Microsoft_Excel_Worksheet1.xlsx"),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
    );
    assert_eq!(
        kind("/word/embeddings/oleObject1.bin"),
        Some(ct::OLE_OBJECT)
    );
    let again = read_bytes(written).unwrap();
    let objects: Vec<_> = again.drawings(StoryId::BODY);
    let of = |index: usize| match &*objects[index].1 {
        Object::Drawing(drawing) => drawing,
        _ => panic!("another object"),
    };
    assert_eq!(again.embedded_file(of(0)), Some(workbook));
    assert_eq!(&*of(0).embedded(&again).unwrap().program, "Excel.Sheet.12");
    assert_eq!(again.embedded_file(of(1)), Some(text));
    assert_eq!((of(0).width, of(0).height), (914_400, 457_200));
    assert_ne!(of(0).name, of(1).name);
    let issues =
        ferroui_openxml::schema::validate(&package.part(MAIN).unwrap().element().unwrap(), 10);
    assert!(issues.is_empty(), "{issues:?}");

    // Another file in an object that floats: it stays where it is.
    let at = objects[0].0.clone();
    editor.set_object_wrap(&at, Some((TextWrap::Square(WrapSide::Both), false)));
    let anchor = editor.document().drawing_at(&at).unwrap().anchor.clone();
    assert!(anchor.is_some());
    let show = EmbeddedFile::new("Talk.pptx", &b"PK show"[..]);
    let picture = Picture {
        height: 914_400,
        ..icon(&mut editor, &show.name)
    };
    assert!(editor.replace_file(&at, &show, picture, false));
    let drawing = editor.document().drawing_at(&at).unwrap();
    assert_eq!(editor.document().embedded_file(drawing), Some(show));
    assert_eq!((drawing.width, drawing.height), (914_400, 914_400));
    assert_eq!(drawing.anchor.clone().unwrap().wrap, anchor.unwrap().wrap);
    assert!(!editor.replace_file(&at.with_offset(2), &text_file(), icon_of(0), false));
    while editor.undo() {}
    assert!(editor.document().drawings(StoryId::BODY).is_empty());
}

fn text_file() -> EmbeddedFile {
    EmbeddedFile::new("a.txt", &b""[..])
}

fn icon_of(resource: u32) -> Picture {
    Picture {
        resource,
        svg: None,
        width: 1,
        height: 1,
        name: String::new(),
        description: String::new(),
    }
}

#[test]
fn signatures_go_with_a_change() {
    let body = "<w:p><w:r><w:t>agreed</w:t></w:r></w:p>";
    let mut package = Package::open(crate::tests::file(body, &[])).unwrap();
    let origin = "/_xmlsignatures/origin.sigs";
    package.add_related(
        "/",
        rel::DIGITAL_SIGNATURE_ORIGIN,
        origin,
        ct::DIGITAL_SIGNATURE_ORIGIN,
        Vec::new(),
    );
    package.add_related(
        origin,
        rel::XML_SIGNATURE,
        "/_xmlsignatures/sig1.xml",
        ct::XML_SIGNATURE,
        b"<Signature/>".to_vec(),
    );
    let signed = read_bytes(package.save().unwrap()).unwrap();
    assert!(signed.is_signed());
    let again = |document: &Document| {
        let data = write_bytes(document, Default::default()).unwrap();
        (
            read_bytes(data.clone()).unwrap(),
            Package::open(data).unwrap(),
        )
    };
    assert!(again(&signed).0.is_signed());
    let mut editor = Editor::new(signed);
    editor.insert_text("not ");
    let (changed, package) = again(editor.document());
    assert!(!changed.is_signed());
    let mut parts = package.parts().iter();
    assert!(parts.all(|part| !part.uri().starts_with("/_xml")));
}
