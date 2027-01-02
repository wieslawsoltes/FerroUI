//! Files of the binary format that are made here, record by record.

use super::key::LegacyKey;
use super::record::kind;
use crate::model::{PlaceholderKind, Presentation, Shape, SheetRef};
use crate::show::LinkAction;
use crate::timing::{AfterAnimation, EffectClass, Target, Timing, Trigger};
use crate::transition::{Transition, TransitionSound};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::text::Bullet;
use ferroui_openxml::schema;
use ferroui_openxml_encryption::compound::CompoundWriter;
use ferroui_openxml_encryption::EncryptionError;
use std::sync::Arc;

/// A record with an instance. `inner` is its data or the records in it.
fn record(kind: u16, instance: u16, is_container: bool, inner: &[u8]) -> Vec<u8> {
    let head = instance << 4 | if is_container { 0xF } else { 0 };
    let mut bytes = [head.to_le_bytes(), kind.to_le_bytes()].concat();
    bytes.extend_from_slice(&(inner.len() as u32).to_le_bytes());
    bytes.extend_from_slice(inner);
    bytes
}

fn atom(kind: u16, instance: u16, data: &[u8]) -> Vec<u8> {
    record(kind, instance, false, data)
}

fn container(kind: u16, instance: u16, records: &[Vec<u8>]) -> Vec<u8> {
    record(kind, instance, true, &records.concat())
}

fn longs(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn shorts(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// A shape: its form, its identifier, its place in 576ths of an inch, its properties, and what the
/// application and the text say.
fn shape(form: u16, id: u32, place: [u16; 4], look: &[(u16, u32)], data: &[Vec<u8>], text: &[Vec<u8>]) -> Vec<u8> {
    let [left, top, right, bottom] = place;
    let properties: Vec<u8> =
        look.iter().flat_map(|(id, value)| [&id.to_le_bytes()[..], &value.to_le_bytes()[..]].concat()).collect();
    let mut records = vec![
        atom(kind::ART_SHAPE_ATOM, form, &longs(&[id, 0xA00])),
        atom(kind::ART_PROPERTIES, look.len() as u16, &properties),
        atom(kind::ART_ANCHOR, 0, &shorts(&[top, left, right, bottom])),
    ];
    if !data.is_empty() {
        records.push(container(kind::ART_CLIENT_DATA, 0, data));
    }
    if !text.is_empty() {
        records.push(container(kind::ART_TEXT, 0, text));
    }
    container(kind::ART_SHAPE, 0, &records)
}

fn place_holder(kind_of: u8) -> Vec<u8> {
    atom(kind::PLACEHOLDER, 0, &[0, 0, 0, 0, kind_of, 0, 0, 0])
}

fn drawing(shapes: &[Vec<u8>]) -> Vec<u8> {
    let group = container(
        kind::ART_SHAPE,
        0,
        &[atom(kind::ART_GROUP_BOUNDS, 0, &[0; 16]), atom(kind::ART_SHAPE_ATOM, 0, &longs(&[1_024, 5]))],
    );
    let shapes = container(kind::ART_SHAPES, 0, &[vec![group], shapes.to_vec()].concat());
    container(kind::DRAWING, 0, &[container(kind::ART_DRAWING, 0, &[shapes])])
}

fn sheet_atom(arrangement: u32, master: u32) -> Vec<u8> {
    let mut data = longs(&[arrangement, 0, 0, master, 0]);
    // It has the shapes, the colors and the background of its master.
    data.extend_from_slice(&shorts(&[7, 0]));
    atom(kind::SLIDE_ATOM, 0, &data)
}

fn colors() -> Vec<u8> {
    let colors = [0xFF_FFFF, 0, 0x80_8080, 0x00_00FF, 0x00_FF00, 0xFF_0000, 0xCC_6600, 0x33_3333];
    atom(kind::COLOR_SCHEME, 1, &longs(&colors))
}

const MASTER: u32 = 0x8000_0000;

fn master() -> Vec<u8> {
    let size = 1 << 17;
    // The alignment is the middle.
    let title = [shorts(&[1]), longs(&[1 << 11]), shorts(&[1]), longs(&[size]), shorts(&[44])].concat();
    let level = |bullet: u16, points: u16| {
        [longs(&[1 | 1 << 7]), shorts(&[1, bullet]), longs(&[size]), shorts(&[points])].concat()
    };
    let body = [shorts(&[2]), level(0x2022, 32), level(0x2013, 28)].concat();
    let other = [shorts(&[1]), longs(&[0, size]), shorts(&[18])].concat();
    let shapes = [
        shape(1, 1_026, [288, 240, 5_472, 960], &[], &[place_holder(1)], &[atom(kind::TEXT_HEADER, 0, &longs(&[0]))]),
        shape(
            1,
            1_027,
            [288, 1_200, 5_472, 3_900],
            &[],
            &[place_holder(2)],
            &[atom(kind::TEXT_HEADER, 0, &longs(&[1]))],
        ),
    ];
    container(
        kind::MAIN_MASTER,
        0,
        &[
            sheet_atom(1, 0),
            atom(kind::MASTER_STYLE, 0, &title),
            atom(kind::MASTER_STYLE, 1, &body),
            atom(kind::MASTER_STYLE, 4, &other),
            drawing(&shapes),
            colors(),
        ],
    )
}

/// An effect of PowerPoint 97: flying in from the left after the one before, then gray.
fn animation(order: u16) -> Vec<u8> {
    let mut data = longs(&[0xFE80_8080, 3 << 2, 0, 1_500]);
    data.extend_from_slice(&shorts(&[order, 1]));
    data.extend_from_slice(&[1, 12, 0, 1, 2, 0, 0, 0]);
    container(kind::ANIMATION, 0, &[atom(kind::ANIMATION_ATOM, 1, &data)])
}

fn slide() -> Vec<u8> {
    let outline = |index: u32| vec![atom(kind::OUTLINE_REFERENCE, 0, &longs(&[index]))];
    let words = [atom(kind::TEXT_HEADER, 0, &longs(&[4])), atom(kind::TEXT_CHARACTERS, 0, &wide("Löwe"))];
    // Red, as the scheme has it at the fourth place.
    let look = [(385, 0x0800_0003), (447, 0x10_0010), (459, 25_400), (511, 0x8_0008)];
    let shapes = [
        shape(1, 2_050, [288, 240, 5_472, 960], &[], &[place_holder(13)], &outline(0)),
        shape(1, 2_051, [288, 1_200, 5_472, 3_900], &[], &[place_holder(14)], &outline(1)),
        shape(3, 2_052, [576, 576, 1_152, 1_728], &look, &[animation(1)], &words),
    ];
    let comment = container(
        kind::COMMENT,
        0,
        &[
            atom(kind::STRING, 0, &wide("Ann Author")),
            atom(kind::STRING, 1, &wide("Is this right?")),
            atom(kind::STRING, 2, &wide("AA")),
            atom(
                kind::COMMENT_ATOM,
                0,
                &[longs(&[1]), shorts(&[2003, 5, 1, 12, 9, 30, 15, 0]), longs(&[576, 288])].concat(),
            ),
        ],
    );
    let tag = container(
        kind::BINARY_TAG,
        0,
        &[atom(kind::STRING, 0, &wide("___PPT10")), atom(kind::BINARY_TAG_DATA, 0, &comment)],
    );
    // A wipe from the right after five seconds.
    let show = [longs(&[5_000, 0]), vec![0, 10], shorts(&[1 << 10]), vec![1, 0, 0, 0]].concat();
    container(
        kind::SLIDE,
        0,
        &[
            sheet_atom(1, MASTER),
            atom(kind::SHOW_SLIDE_INFO, 0, &show),
            drawing(&shapes),
            colors(),
            container(kind::TAGS, 0, &[tag]),
        ],
    )
}

fn document() -> Vec<u8> {
    document_with("www.example.com", 8)
}

/// The document with the name of its link and the number of what the link goes to.
fn document_with(link: &str, to: u8) -> Vec<u8> {
    let size = [5_760, 4_320, 4_320, 5_760, 1, 2, 0, 0].map(|value: u32| value);
    let head = [longs(&size), shorts(&[1, 0]), vec![0; 4]].concat();
    let mut font = wide("Arial");
    font.resize(64, 0);
    font.extend_from_slice(&[0, 0, 4, 0x22]);
    let link = container(
        kind::HYPERLINK,
        0,
        &[atom(kind::HYPERLINK_ATOM, 0, &longs(&[7])), atom(kind::STRING, 0, &wide(link))],
    );
    let persist = |part: u32, id: u32| atom(kind::SLIDE_PERSIST, 0, &longs(&[part, 4, 2, id, 0]));
    // Two paragraphs, the second one a level deeper and bold.
    let styles = [longs(&[6]), shorts(&[0]), longs(&[0, 7]), shorts(&[1]), longs(&[0, 6, 0, 7, 1]), shorts(&[1])];
    let interaction = [longs(&[0, 7]), vec![4, 0, 0, 0, to, 0, 0, 0]].concat();
    let slides = [
        persist(3, 256),
        atom(kind::TEXT_HEADER, 0, &longs(&[0])),
        atom(kind::TEXT_BYTES, 0, b"Old title"),
        atom(kind::TEXT_HEADER, 1, &longs(&[1])),
        atom(kind::TEXT_BYTES, 0, b"First\rSecond"),
        atom(kind::TEXT_STYLES, 0, &styles.concat()),
        container(kind::INTERACTION, 0, &[atom(kind::INTERACTION_ATOM, 0, &interaction)]),
        atom(kind::TEXT_INTERACTION, 0, &longs(&[0, 5])),
    ];
    container(
        kind::DOCUMENT,
        0,
        &[
            atom(kind::DOCUMENT_ATOM, 1, &head),
            container(kind::OBJECT_LIST, 0, &[link]),
            container(kind::ENVIRONMENT, 0, &[container(kind::FONTS, 0, &[atom(kind::FONT, 0, &font)])]),
            container(kind::SLIDE_LIST, 1, &[persist(2, MASTER)]),
            container(kind::SLIDE_LIST, 0, &slides),
        ],
    )
}

/// A file with parts, the first of which is the document.
fn file(parts: &[Vec<u8>], password: Option<&str>) -> Vec<u8> {
    let (mut stream, mut places) = (Vec::new(), Vec::new());
    let key = password.map(LegacyKey::protect);
    for (index, part) in parts.iter().enumerate() {
        places.push(stream.len() as u32);
        match &key {
            Some((key, _)) => stream.extend_from_slice(&key.decrypt(index as u32 + 1, part)),
            None => stream.extend_from_slice(part),
        }
    }
    let mut session = 0;
    if let Some((_, description)) = &key {
        places.push(stream.len() as u32);
        session = places.len() as u32;
        stream.extend_from_slice(&atom(kind::CRYPT_SESSION, 0, description));
    }
    let directory = stream.len() as u32;
    let list = [&longs(&[(places.len() as u32) << 20 | 1])[..], &longs(&places)].concat();
    stream.extend_from_slice(&atom(kind::PERSIST_DIRECTORY, 0, &list));
    let edit = stream.len() as u32;
    stream.extend_from_slice(&atom(kind::USER_EDIT, 0, &longs(&[256, 0, 0, directory, 1, 9, 0, session])));
    let mut compound = CompoundWriter::new();
    compound.add("PowerPoint Document", stream);
    compound.add("Current User", atom(0x0FF6, 0, &longs(&[20, 0xE391_C05F, edit, 0, 0])));
    compound.finish().unwrap()
}

fn sample() -> Vec<u8> {
    file(&[document(), master(), slide()], None)
}

fn shape_with(presentation: &Presentation, id: u32) -> Arc<Shape> {
    Arc::clone(presentation.slide(0).shape(id).unwrap())
}

#[test]
fn an_old_file_becomes_a_presentation_of_today() {
    let bytes = sample();
    assert!(Presentation::is_old_file(&bytes) && !Presentation::needs_password(&bytes));
    let old = Presentation::open(bytes).unwrap();
    // It is the same when it is saved and opened again, and everything in it is valid.
    let saved = old.save().unwrap();
    assert!(!Presentation::is_old_file(&saved));
    let new = Presentation::open(saved).unwrap();
    for part in new.package().parts().iter().filter(|part| part.content_type().ends_with("+xml")) {
        if part.uri().starts_with("/docProps/") {
            continue;
        }
        let element = part.element().unwrap();
        let issues = schema::validate(&element, 10);
        assert!(issues.is_empty(), "{}: {issues:?}\n{}", part.uri(), element.to_xml());
    }
    for presentation in [old, new] {
        assert_eq!((presentation.slide_count(), presentation.slide_size()), (1, (9_144_000, 6_858_000)));
        let title = shape_with(&presentation, 2_050);
        assert_eq!(title.placeholder.as_ref().map(|place| place.kind), Some(PlaceholderKind::Title));
        assert_eq!(title.text.as_ref().unwrap().text(), "Old title");

        let body = shape_with(&presentation, 2_051);
        let text = body.text.as_ref().unwrap();
        assert_eq!(text.text(), "First\nSecond");
        assert_eq!([0, 1].map(|index| text.paragraphs[index].properties.level()), [0, 1]);
        let run = |paragraph: usize| text.paragraphs[paragraph].runs[0].properties.clone();
        assert_eq!((run(0).bold, run(1).bold), (None, Some(true)));
        let link = run(0).click.clone().unwrap();
        let slide = presentation.sheet(SheetRef::Slide(0)).unwrap();
        let action = LinkAction::of(&link, &slide, &presentation);
        assert_eq!(action, LinkAction::Open("http://www.example.com".to_owned()));

        // Sizes and bullets are those of the master.
        let context = presentation.context(&slide);
        let styles = context.text_styles(&body);
        let level = |index: usize| styles.levels[index].clone().unwrap();
        assert_eq!(level(0).characters.as_ref().unwrap().size, Some(3_200));
        assert_eq!(level(1).characters.as_ref().unwrap().size, Some(2_800));
        assert!(matches!(&level(1).bullet, Some(Bullet::Character(bullet)) if bullet == "–"));

        let ellipse = shape_with(&presentation, 2_052);
        assert_eq!(ellipse.text.as_ref().unwrap().text(), "Löwe");
        let bounds = ellipse.transform().unwrap().bounds;
        assert_eq!([bounds.x, bounds.y, bounds.width, bounds.height], [914_400, 914_400, 914_400, 1_828_800]);
        assert!(matches!(ellipse.properties.fill, Some(Fill::Solid(_))));
        assert_eq!(ellipse.properties.line.as_ref().unwrap().width, Some(25_400));
    }
}

#[test]
fn a_link_that_only_has_the_name_of_a_slide_goes_there() {
    let action = |name: &str| {
        let presentation = Presentation::open(file(&[document_with(name, 7), master(), slide()], None)).unwrap();
        let text = shape_with(&presentation, 2_051).text.clone().unwrap();
        let sheet = presentation.sheet(SheetRef::Slide(0)).unwrap();
        text.paragraphs[0].runs[0].properties.click.as_ref().map(|link| LinkAction::of(link, &sheet, &presentation))
    };
    assert_eq!(action("Slide 1"), Some(LinkAction::Slide(0)));
    assert_eq!(action("Slide 2"), None);
    assert_eq!(action("Overview"), None);
}

#[test]
fn what_moves_and_what_was_said_is_there_too() {
    let presentation = Presentation::open(sample()).unwrap();
    let slide = presentation.sheet(SheetRef::Slide(0)).unwrap();
    let transition = Transition::of_sheet(&slide);
    assert_eq!((transition.kind.name(), transition.after), ("Wipe", Some(5_000.0)));
    assert_ne!(transition.sound, Some(TransitionSound::Stop));

    let timing = Timing::read(slide.timing.as_ref().unwrap());
    let [effect] = &timing.effects[..] else { panic!("{:?}", timing.effects) };
    assert_eq!((effect.class, effect.name()), (EffectClass::Entrance, "Fly In"));
    assert_eq!((&effect.target, effect.trigger, effect.delay), (&Target::Shape(2_052), Trigger::After, 1_500.0));
    assert!(effect.iterate.is_some_and(|iterate| iterate.by_letter));
    assert_eq!(effect.after_animation(), AfterAnimation::Color(DrawingColor::rgb(0x80_8080)));

    let [comment] = &presentation.comments(0)[..] else { panic!("no comment") };
    assert_eq!((comment.text.text().as_str(), &*comment.created), ("Is this right?", "2003-05-12T09:30:15.000"));
    assert_eq!(comment.position, Some((914_400, 457_200)));
    assert_eq!(presentation.comment_authors()[0].name, "Ann Author");
}

#[test]
fn a_file_with_a_password_is_opened_with_it() {
    let bytes = file(&[document(), master(), slide()], Some("secret"));
    assert!(Presentation::is_old_file(&bytes) && Presentation::needs_password(&bytes));
    assert!(Presentation::open(bytes.clone()).is_err());
    assert!(matches!(Presentation::open_with_password(&bytes, "other"), Err(EncryptionError::WrongPassword)));
    let presentation = Presentation::open_with_password(&bytes, "secret").unwrap();
    assert_eq!(presentation.slide(0).title().as_deref(), Some("Old title"));
    // It keeps the password, with the encryption of today.
    let saved = presentation.save().unwrap();
    assert!(Presentation::needs_password(&saved) && !Presentation::is_old_file(&saved));
    assert!(Presentation::open_with_password(&saved, "secret").is_ok());
}

#[test]
fn the_macros_come_along() {
    let mut project = CompoundWriter::new();
    project.add("PROJECT", b"Name=\"VBAProject\"".to_vec());
    let project = project.finish().unwrap();
    let mut packed = (project.len() as u32).to_le_bytes().to_vec();
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoder, &project).unwrap();
    packed.extend(encoder.finish().unwrap());

    let with = |has_macros: u32| {
        let info = container(kind::MACROS, 1, &[atom(kind::MACROS_ATOM, 0, &longs(&[4, has_macros, 2]))]);
        let document = document();
        let inner = [&document[8..], &container(kind::LIST, 0, &[info])].concat();
        let document = record(kind::DOCUMENT, 0, true, &inner);
        let parts = [document, master(), slide(), atom(kind::OLE_STORAGE, 1, &packed)];
        Presentation::open(file(&parts, None)).unwrap()
    };
    let presentation = with(1);
    assert_eq!(presentation.macros().as_deref(), Some(&*project));
    let saved = Presentation::open(presentation.save().unwrap()).unwrap();
    assert!(saved.has_macros() && saved.file_kind() == crate::model::FileKind::Presentation);
    assert!(!with(0).has_macros());
}

#[test]
fn damaged_files_are_errors_and_never_more() {
    let whole = sample();
    // The streams are in the last part of the file, which is cut and changed at many places.
    for index in 0..whole.len() / 97 {
        let mut damaged = whole.clone();
        damaged[index * 97] ^= 0xFF;
        damaged[whole.len() - 1 - index * 61 % whole.len()] = index as u8;
        let _ = Presentation::open(damaged);
    }
    for part in 0..3 {
        let parts = [document(), master(), slide()];
        for cut in (0..parts[part].len()).step_by(7) {
            let mut parts = parts.clone();
            parts[part].truncate(cut);
            if let Ok(presentation) = Presentation::open(file(&parts, None)) {
                presentation.save().unwrap();
            }
        }
    }
    assert!(Presentation::open(Arc::<[u8]>::from(&whole[..whole.len() / 2])).is_err());
}

/// Opens every file of a folder: `OLD_PRESENTATIONS=folder cargo test --release -- --ignored old_files`.
#[test]
#[ignore = "it needs a folder with files"]
fn old_files_of_a_folder_are_converted() {
    let folder = std::env::var("OLD_PRESENTATIONS").expect("a folder");
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        if !Presentation::is_old_file(&bytes) {
            continue;
        }
        match Presentation::open(bytes) {
            Ok(presentation) => {
                let saved = Presentation::open(presentation.save().unwrap()).unwrap();
                assert_eq!(saved.slide_count(), presentation.slide_count(), "{}", path.display());
            }
            Err(error) => println!("{}: {error}", path.display()),
        }
    }
}
