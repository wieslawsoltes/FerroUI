use super::*;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::table::Table;
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::password::HashAlgorithm;
use ferroui_openxml::{ct, rel, schema, Element, Ns, Package};
use ferroui_openxml_encryption::{is_encrypted, EncryptionError};
use std::sync::Arc;

const SHAPES: &str = r#"<p:spTree xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
    xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
    xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"
    xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main">
  <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>
  <p:sp useBgFill="1"><p:nvSpPr><p:cNvPr id="2" name="Title 1" descr="alt" hidden="1">
      <a:hlinkClick r:id="rId2" tooltip="tip"/></p:cNvPr>
    <p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
    <p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>Hello</a:t></a:r></a:p></p:txBody>
  </p:sp>
  <p:grpSp><p:nvGrpSpPr><p:cNvPr id="3" name="Group 2"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
    <p:grpSpPr><a:xfrm><a:off x="10" y="20"/><a:ext cx="30" cy="40"/><a:chOff x="0" y="0"/><a:chExt cx="60" cy="80"/></a:xfrm></p:grpSpPr>
    <p:pic><p:nvPicPr><p:cNvPr id="4" name="Movie"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr>
      <p:nvPr><a:videoFile r:link="rId3"/><p:extLst><p:ext uri="{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}">
        <p14:media r:embed="rId4"><p14:trim st="1000" end="250.5"/></p14:media></p:ext></p:extLst></p:nvPr></p:nvPicPr>
      <p:blipFill><a:blip r:embed="rId5"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>
      <p:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>
    <p:cxnSp><p:nvCxnSpPr><p:cNvPr id="5" name="Line"/><p:cNvCxnSpPr><a:stCxn id="2" idx="1"/></p:cNvCxnSpPr><p:nvPr/></p:nvCxnSpPr>
      <p:spPr/></p:cxnSp>
  </p:grpSp>
  <p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="6" name="Chart"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>
    <p:xfrm><a:off x="1" y="2"/><a:ext cx="3" cy="4"/></p:xfrm>
    <a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">
      <c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rId6"/></a:graphicData></a:graphic>
  </p:graphicFrame>
  <mc:AlternateContent><mc:Choice Requires="p14">
      <p:contentPart p14:bwMode="auto" r:id="rId7"><p14:nvContentPartPr><p14:cNvPr id="7" name="Ink"/><p14:cNvContentPartPr/><p14:nvPr/></p14:nvContentPartPr>
        <p14:xfrm><a:off x="5" y="6"/><a:ext cx="7" cy="8"/></p14:xfrm></p:contentPart></mc:Choice>
    <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id="7" name="Ink"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>
      <p:blipFill><a:blip r:embed="rId8"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>
      <p:spPr><a:xfrm><a:off x="5" y="6"/><a:ext cx="7" cy="8"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic></mc:Fallback>
  </mc:AlternateContent>
</p:spTree>"#;

/// The markup without the white space between elements.
fn normal(element: &Element) -> String {
    let xml = element.to_xml();
    let mut result = String::new();
    for part in xml.split_inclusive('>') {
        result.push_str(if part.trim_start().starts_with('<') { part.trim_start() } else { part });
    }
    result
}

fn shapes() -> Vec<Arc<Shape>> {
    Shape::read_all(&Element::parse(SHAPES).unwrap())
}

#[test]
fn shapes_are_read_and_written_as_they_were() {
    let source = Element::parse(SHAPES).unwrap();
    let shapes = shapes();
    assert_eq!(shapes.len(), 4);
    for (shape, element) in shapes.iter().zip(source.elements().skip(2)) {
        assert_eq!(normal(&shape.write()), normal(element));
    }
    let title = &shapes[0];
    assert!(title.is_hidden && title.uses_background && title.is_locked(ShapeLock::Group));
    assert_eq!(title.placeholder.as_ref().unwrap().kind, PlaceholderKind::Title);
    assert_eq!(title.text.as_ref().unwrap().text(), "Hello");
    let children = shapes[1].children();
    assert_eq!(
        children[0].media(),
        Some(Media {
            is_video: true,
            link: Some("rId3".into()),
            embedded: Some("rId4".into()),
            cut: MediaCut { start: 1000.0, end: 250.5, ..MediaCut::default() },
            bookmarks: Vec::new(),
        })
    );
    assert_eq!(children[1].connections(), [Some(Connection { shape: 2, site: 1 }), None]);
    assert!(matches!(&shapes[2].content, ShapeContent::Chart { relationship, .. } if relationship == "rId6"));
    assert_eq!(shapes[2].transform().unwrap().bounds, EmuRect::new(1, 2, 3, 4));
}

#[test]
fn a_shape_with_two_forms_moves_in_both() {
    let mut ink = Shape::clone(&shapes()[3]);
    assert!(matches!(ink.content, ShapeContent::Picture(_)), "the fallback is shown");
    let mut transform = ink.transform().unwrap();
    transform.bounds = EmuRect::new(50, 60, 70, 80);
    ink.set_transform(Some(transform));
    ink.id = 9;
    let written = ink.write().to_xml();
    assert_eq!(written.matches(r#"x="50" y="60""#).count(), 2, "{written}");
    assert_eq!(written.matches(r#" id="9""#).count(), 2, "{written}");
    assert!(written.contains("contentPart"));
}

#[test]
fn locks_and_connections_can_be_changed() {
    let mut line = Shape::clone(&shapes()[1].children()[1]);
    line.set_lock(ShapeLock::Move, true);
    line.set_connections([None, Some(Connection { shape: 8, site: 3 })]);
    let again = Shape::read(&line.write()).unwrap();
    assert!(again.is_locked(ShapeLock::Move));
    assert_eq!(again.connections(), [None, Some(Connection { shape: 8, site: 3 })]);
    line.set_lock(ShapeLock::Move, false);
    assert!(!line.write().to_xml().contains("Locks"));
}

#[test]
fn relationships_of_a_shape_are_renamed() {
    let mut group = Shape::clone(&shapes()[1]);
    assert!(group.has_relationships());
    group.map_relationships(&mut |id| Some(format!("{id}0").into()));
    let media = group.children()[0].media().unwrap();
    assert_eq!((media.link.as_deref(), media.embedded.as_deref()), (Some("rId30"), Some("rId40")));
}

/// Every part of a presentation follows its schema.
fn assert_is_valid(package: &Package) {
    for part in package.parts() {
        // The core properties belong to the package format, which has a schema of its own.
        if !part.content_type().ends_with("+xml") || part.content_type() == ct::CORE_FILE_PROPERTIES {
            continue;
        }
        let issues = schema::validate(&part.element().unwrap(), 5);
        assert!(issues.is_empty(), "{}: {issues:?}", part.uri());
        for relationship in package.rels(part.uri()).iter().filter(|relationship| !relationship.external) {
            let target = package.resolve(part.uri(), &relationship.id).unwrap();
            assert!(package.part(&target).is_some(), "{} leads to {target}, which is missing", part.uri());
        }
    }
}

fn reopened(presentation: &Presentation) -> Presentation {
    let package = presentation.to_package();
    assert_is_valid(&package);
    Presentation::open(package.save().unwrap()).unwrap()
}

fn with_slides(count: usize) -> Presentation {
    let mut presentation = Presentation::new();
    for index in 1..count {
        assert!(presentation.insert_slide(index, 0, 1));
    }
    for index in 0..count {
        set_title(&mut presentation, index, &format!("Slide {}", index + 1));
    }
    presentation
}

fn set_title(presentation: &mut Presentation, index: usize, title: &str) {
    presentation.change_slide(index, |sheet| {
        let id = sheet.title_shape().unwrap().id;
        sheet.change_shape(id, |shape| *shape.text_mut() = TextBody::new(title));
    });
}

fn titles(presentation: &Presentation) -> Vec<String> {
    presentation.slides().map(|slide| slide.title().unwrap_or_default()).collect()
}

#[test]
fn a_new_presentation_is_valid() {
    let presentation = reopened(&Presentation::new());
    assert_eq!((presentation.slide_count(), presentation.master_count()), (1, 1));
    assert_eq!(presentation.slide_size(), Presentation::WIDE);
    assert_eq!(presentation.layout_count(0), 11);
    let names: Vec<String> = (0..11).map(|index| presentation.layout(0, index).unwrap().name.clone()).collect();
    assert_eq!(names[1], "Title and Content");
    let slide = presentation.slide(0);
    assert_eq!(presentation.layout_of(&slide), Some((0, 0)));
    assert_eq!(slide.shapes.len(), 2, "the title and the subtitle, without the footers");
}

#[test]
fn placeholders_get_their_place_and_their_text_from_the_layout_and_the_master() {
    let presentation = with_slides(2);
    let slide = presentation.slide(1);
    let context = presentation.context(&slide);
    let title = slide.title_shape().unwrap();
    // The layout says nothing about the title, so it is the one of the master.
    assert_eq!(title.transform(), None);
    assert_eq!(context.transform(title).unwrap().bounds, EmuRect::new(838_200, 365_125, 10_515_600, 1_325_563));
    let size = |styles: &ferroui_drawingml::text::ListStyle, level: usize| {
        styles.levels[level].as_ref().unwrap().characters.as_ref().unwrap().size
    };
    assert_eq!(size(&context.text_styles(title), 0), Some(4_400));
    let body = &slide.shapes[1];
    assert_eq!(size(&context.text_styles(body), 1), Some(2_400));
    // The title slide has a larger title of its own layout.
    let first = presentation.slide(0);
    let context = presentation.context(&first);
    assert_eq!(size(&context.text_styles(first.title_shape().unwrap()), 0), Some(6_000));
    assert!(context.background().is_some());
}

#[test]
fn a_placeholder_that_says_nothing_is_the_title_of_its_layout() {
    let mut presentation = with_slides(2);
    presentation.change_slide(1, |sheet| {
        let id = sheet.title_shape().unwrap().id;
        sheet.change_shape(id, |shape| shape.placeholder = Some(Placeholder::new(PlaceholderKind::Object, 0)));
    });
    let slide = presentation.slide(1);
    let context = presentation.context(&slide);
    let shape = &slide.shapes[0];
    assert_eq!(context.transform(shape).unwrap().bounds, EmuRect::new(838_200, 365_125, 10_515_600, 1_325_563));
    let styles = context.text_styles(shape);
    assert_eq!(styles.levels[0].as_ref().unwrap().characters.as_ref().unwrap().size, Some(4_400));
}

#[test]
fn slides_are_read_when_they_are_needed_and_kept_when_they_are_not() {
    let mut presentation = reopened(&with_slides(4));
    let before = presentation.clone();
    set_title(&mut presentation, 2, "Changed");
    assert!(!presentation.is_same_slide(2, &before, 2));
    assert!(presentation.is_same_slide(1, &before, 1));
    assert_eq!(titles(&before)[2], "Slide 3", "the earlier state is not touched");
    let package = presentation.to_package();
    let data = |package: &Package, index: usize| package.part(&presentation.slide(index).uri).unwrap().data().unwrap();
    assert_eq!(data(&package, 1), data(before.package(), 1));
    assert_ne!(data(&package, 2), data(before.package(), 2));
    assert_eq!(titles(&reopened(&presentation)), ["Slide 1", "Slide 2", "Changed", "Slide 4"]);
}

#[test]
fn saving_without_a_change_changes_nothing() {
    let presentation = reopened(&with_slides(3));
    let package = presentation.to_package();
    for (part, saved) in presentation.package().parts().iter().zip(package.parts()) {
        assert_eq!(part.uri(), saved.uri());
        assert!(part.data().unwrap() == saved.data().unwrap(), "{} was changed", part.uri());
    }
}

#[test]
fn slides_are_moved_copied_and_deleted() {
    let mut presentation = with_slides(5);
    assert_eq!(presentation.move_slides(&[0, 2], 4), 2..4);
    assert_eq!(titles(&presentation), ["Slide 2", "Slide 4", "Slide 1", "Slide 3", "Slide 5"]);
    assert_eq!(presentation.duplicate_slide(1), Some(2));
    set_title(&mut presentation, 2, "Copy");
    presentation.delete_slides(&[0, 4]);
    let presentation = reopened(&presentation);
    assert_eq!(titles(&presentation), ["Slide 4", "Copy", "Slide 1", "Slide 5"]);
    let slides = presentation.package().parts().iter().filter(|part| part.content_type() == ct::SLIDE).count();
    assert_eq!(slides, 4, "the parts of deleted slides are not in the file");
}

#[test]
fn identifiers_of_slides_are_not_used_twice() {
    let mut presentation = with_slides(3);
    let last = presentation.slide_id(2).unwrap();
    presentation.move_slides(&[2], 0);
    presentation.insert_slide(1, 0, 1);
    assert!(presentation.slide_id(1).unwrap() > last);
    assert_eq!(presentation.index_of(last), Some(0));
}

#[test]
fn notes_are_written_with_their_master() {
    let mut presentation = with_slides(2);
    assert_eq!(presentation.notes(0), None);
    presentation.set_notes(0, &TextBody::new("First\nSecond"));
    presentation.set_notes(0, &TextBody::new("Other"));
    presentation.duplicate_slide(0);
    presentation.set_notes(1, &TextBody::new("Of the copy"));
    let presentation = reopened(&presentation);
    assert_eq!(presentation.notes(0).unwrap().text(), "Other");
    assert_eq!(presentation.notes(1).unwrap().text(), "Of the copy");
    assert_eq!(presentation.notes(2), None);
    assert!(presentation.notes_master().is_some());
    let notes = presentation.notes_sheet(0).unwrap();
    let context = presentation.context(&notes);
    assert!(notes.shapes.iter().all(|shape| context.transform(shape).is_some()));
}

#[test]
fn sections_follow_the_slides() {
    let mut presentation = with_slides(4);
    let ids: Vec<u32> = (0..4).map(|index| presentation.slide_id(index).unwrap()).collect();
    let section = |name: &str, guid: &str, slides: &[u32]| Section {
        name: name.into(),
        id: guid.into(),
        slides: slides.to_vec(),
    };
    presentation.set_sections(&[
        section("One", "{11111111-1111-1111-1111-111111111111}", &ids[..2]),
        section("Two", "{22222222-2222-2222-2222-222222222222}", &ids[2..]),
    ]);
    presentation.move_slides(&[0], 4);
    assert_eq!(presentation.section_of(3), Some(1));
    presentation.delete_slides(&[0]);
    let copy = presentation.duplicate_slide(0).unwrap();
    assert_eq!(presentation.section_of(copy), Some(1));
    let sections = reopened(&presentation).sections();
    assert_eq!(sections.iter().map(|section| section.slides.len()).collect::<Vec<_>>(), [0, 4]);
    presentation.set_sections(&[]);
    assert!(reopened(&presentation).sections().is_empty());
}

#[test]
fn custom_shows_keep_their_slides() {
    let mut presentation = with_slides(3);
    let uri = |index: usize| Arc::clone(&presentation.slide(index).uri);
    let show = CustomShow { name: "Short".into(), id: 0, slides: vec![uri(2), uri(0), uri(2)] };
    presentation.set_custom_shows(std::slice::from_ref(&show));
    presentation.delete_slides(&[0]);
    let shows = reopened(&presentation).custom_shows();
    assert_eq!(shows.len(), 1);
    assert_eq!(shows[0].slides, [Arc::clone(&show.slides[0]), Arc::clone(&show.slides[2])]);
}

#[test]
fn a_password_to_open_encrypts_the_file() {
    let mut presentation = with_slides(2);
    presentation.set_password(Some("Żółw 1"));
    assert!(!format!("{presentation:?}").contains("Żółw"), "no log has it");
    for file in [presentation.save().unwrap(), presentation.save_as(FileKind::Show, false).unwrap()] {
        assert!(is_encrypted(&file));
        assert!(Presentation::open(file.clone()).is_err());
        assert_eq!(Presentation::open_with_password(&file, "żółw 1").unwrap_err(), EncryptionError::WrongPassword);
        let mut opened = Presentation::open_with_password(&file, "Żółw 1").unwrap();
        assert_eq!((opened.slide_count(), opened.password()), (2, Some("Żółw 1")));
        opened.set_password(None);
        assert_eq!(reopened(&opened).slide_count(), 2);
    }
}

#[test]
fn a_password_to_modify_is_kept() {
    let mut presentation = with_slides(1);
    assert!(!presentation.has_write_password() && presentation.accepts_write_password("any"));
    presentation.set_write_password(Some("Żółw 1"));
    let mut presentation = reopened(&presentation);
    assert!(presentation.has_write_password());
    assert!(presentation.accepts_write_password("Żółw 1"));
    assert!(!presentation.accepts_write_password("żółw 1") && !presentation.accepts_write_password(""));
    presentation.set_write_password(None);
    assert!(!reopened(&presentation).has_write_password());
}

#[test]
fn passwords_of_both_kinds_of_attributes_are_read() {
    // The same hash in the attributes of Office and in the ones of ISO/IEC 29500.
    let salt = ferroui_openxml::password::to_base64(b"0123456789abcdef");
    let hash = ferroui_openxml::password::hash(HashAlgorithm::Sha256, "a", b"0123456789abcdef", 10);
    let hash = ferroui_openxml::password::to_base64(&hash);
    let older = [("cryptAlgorithmSid", "12"), ("spinCount", "10"), ("saltData", &salt), ("hashData", &hash)];
    let newer = [("algorithmName", "SHA-256"), ("spinValue", "10"), ("saltValue", &salt), ("hashValue", &hash)];
    for attributes in [older, newer] {
        let mut presentation = with_slides(1);
        let element = Element::new(Ns::P, "modifyVerifier");
        let element = attributes.into_iter().fold(element, |element, (name, value)| element.with_attr(name, value));
        presentation.set_root_child("modifyVerifier", Some(element));
        assert!(presentation.accepts_write_password("a") && !presentation.accepts_write_password("b"));
    }
}

#[test]
fn a_final_presentation_stays_final() {
    let mut presentation = with_slides(1);
    assert!(!presentation.is_final());
    presentation.set_final(true);
    let mut presentation = reopened(&presentation);
    assert!(presentation.is_final());
    assert_eq!(presentation.properties.content_status.as_deref(), Some("Final"));
    presentation.set_final(false);
    let presentation = reopened(&presentation);
    assert!(!presentation.is_final() && presentation.properties.content_status.is_none());
}

#[test]
fn another_layout_takes_the_placeholders() {
    let mut presentation = with_slides(2);
    presentation.change_slide(1, |sheet| {
        let id = sheet.shapes[1].id;
        sheet.change_shape(id, |shape| *shape.text_mut() = TextBody::new("Content"));
    });
    // Two contents: the first one gets the text, and the second one is new.
    presentation.set_layout(1, 0, 3);
    let slide = presentation.slide(1);
    let texts: Vec<String> = slide.shapes.iter().map(|shape| shape.text.as_ref().unwrap().text()).collect();
    assert_eq!(texts, ["Slide 2", "Content", ""]);
    // A blank slide: the empty place goes, and what has text stays.
    presentation.set_layout(1, 0, 6);
    let slide = presentation.slide(1);
    assert_eq!(slide.shapes.len(), 2);
    assert_eq!(presentation.layout_of(&slide), Some((0, 6)));
    assert_eq!(slide.relationships.iter().filter(|item| &*item.rel_type == rel::SLIDE_LAYOUT).count(), 1);
    reopened(&presentation);
}

#[test]
fn masters_layouts_and_themes_are_changed() {
    let mut presentation = with_slides(2);
    presentation.change_master(0, |master| master.shapes.truncate(2));
    presentation.change_layout(0, 1, |layout| layout.name = "Renamed".into());
    presentation.change_theme(0, |theme| {
        let mut fonts = theme.fonts.clone();
        fonts.major.latin = "Georgia".into();
        theme.set_fonts(fonts);
    });
    let copy = presentation.duplicate_layout(0, 1).unwrap();
    assert!(!presentation.delete_layout(0, 1), "a slide uses it");
    assert!(presentation.delete_layout(0, 10));
    let presentation = reopened(&presentation);
    assert_eq!(presentation.master(0).unwrap().shapes.len(), 2);
    assert_eq!(presentation.layout_count(0), 11);
    assert_eq!(presentation.layout(0, 1).unwrap().name, "Renamed");
    assert_eq!(presentation.layout(0, copy).unwrap().name, "1_Renamed");
    assert_eq!(&*presentation.theme(0).fonts.major.latin, "Georgia");
}

#[test]
fn every_kind_of_shape_is_valid_on_a_slide() {
    let mut presentation = Presentation::new();
    let bounds = EmuRect::new(1_000_000, 1_000_000, 3_000_000, 2_000_000);
    let png = [0x89, b'P', b'N', b'G'];
    let uri = presentation.add_media(png, "png", ct::PNG);
    assert_eq!(presentation.add_media(png, "png", ct::PNG), uri, "the same file is there once");
    presentation.change_slide(0, |sheet| {
        let id = sheet.relate(rel::IMAGE, &uri);
        let blip = ferroui_drawingml::picture::Blip::embedded(id);
        sheet.add_shape(Shape::text_box(TextBody::new("Text"), bounds), "TextBox");
        sheet.add_shape(Shape::new(Geometry::rectangle(), bounds), "Rectangle");
        sheet.add_shape(Shape::picture(blip, bounds), "Picture");
        let line = ferroui_drawingml::transform::Transform2D::new(bounds);
        sheet.add_shape(Shape::connector(Geometry::rectangle(), line), "Connector");
        let table = Table::new(2, 3, 6_000_000, ferroui_drawingml::table::BuiltInStyle::DEFAULT);
        sheet.add_shape(Shape::table(table, 0, 0), "Table");
        let mut inner = Shape::new(Geometry::rectangle(), bounds);
        inner.id = 50;
        sheet.add_shape(Shape::group(vec![Arc::new(inner)], bounds), "Group");
    });
    let presentation = reopened(&presentation);
    let slide = presentation.slide(0);
    assert_eq!(slide.shapes.len(), 8);
    assert_eq!(slide.shapes[7].id, 7 + 2);
    assert!(slide.shape(50).is_some());
    assert_eq!(slide.path(50).len(), 2);
    assert!(slide.shapes[2].is_text_box());
}

#[test]
fn other_files_are_refused() {
    let mut package = Package::new();
    let data = Element::new(Ns::W, "document").to_part();
    package.add_related("/", rel::OFFICE_DOCUMENT, "/word/document.xml", ct::WORD_DOCUMENT, data);
    assert!(Presentation::from_package(package).is_err());
    assert!(Presentation::open(&b"no archive"[..]).is_err());
}

#[test]
fn the_style_of_a_placeholder_comes_before_what_it_inherits() {
    use ferroui_drawingml::color::{DrawingColor, SchemeColor, SchemeSlot};
    use ferroui_drawingml::fill::{Fill, GradientFill};
    use ferroui_drawingml::properties::{FontIndex, ShapeStyle, StyleReference};
    let mut presentation = with_slides(1);
    let red = DrawingColor::rgb(0xFF_0000);
    presentation.change_slide(0, |sheet| {
        let id = sheet.title_shape().unwrap().id;
        sheet.change_shape(id, |shape| {
            let reference = |index| StyleReference { index, color: Some(DrawingColor::rgb(0xFF_0000)) };
            let font_color = Some(DrawingColor::scheme(SchemeColor::Slot(SchemeSlot::Light1)));
            let (line, fill, effect) = (reference(1), reference(1), reference(0));
            shape.style = Some(Arc::new(ShapeStyle { line, fill, effect, font: FontIndex::Minor, font_color }));
        });
    });
    for (layout, index) in [(Some(0), 0), (None, 0)] {
        let at = layout.map_or(SheetRef::Master(0), |layout| SheetRef::Layout(0, layout));
        presentation.change_sheet(at, |sheet| {
            let id = sheet.shapes[index].id;
            sheet.change_shape(id, |shape| {
                let properties = shape.properties_mut();
                properties.fill = Some(Fill::None);
                properties.line =
                    Some(Arc::new(ferroui_drawingml::line::Line { fill: Some(Fill::None), ..Default::default() }));
            });
        });
    }
    let slide = presentation.slide(0);
    let (context, title) = (presentation.context(&slide), slide.title_shape().unwrap());
    let look = context.appearance(title, None);
    let (fill, line) = (look.fill.unwrap(), look.line.unwrap());
    assert!(matches!(fill.value, Fill::Solid(_)), "{fill:?}");
    assert_eq!(fill.placeholder, Some(context.theme_context().resolve(&red)));
    assert!(line.value.fill.is_some_and(|fill| fill != Fill::None));
    let styles = context.text_styles(title);
    let first = styles.levels[0].as_ref().unwrap().characters.as_ref().unwrap();
    assert!(matches!(&first.fill, Some(Fill::Solid(color)) if *color != red));
    assert_eq!(first.latin.as_ref().unwrap().typeface, "+mj-lt", "the font of titles stays");
    assert_eq!(first.size, Some(6_000));

    // A gradient without colors says nothing.
    let id = title.id;
    presentation.change_slide(0, |sheet| {
        sheet.change_shape(id, |shape| {
            shape.properties_mut().fill = Some(Fill::Gradient(Box::new(GradientFill::linear(0.0, []))));
        });
    });
    let slide = presentation.slide(0);
    let look = presentation.context(&slide).appearance(slide.title_shape().unwrap(), None);
    assert!(matches!(look.fill.unwrap().value, Fill::Solid(_)));
}

#[test]
fn objects_and_controls_get_the_pictures_of_their_old_drawing() {
    const OBJECT: &str = r#"<p:oleObj xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" spid="_x0000_s1026" name="Sheet" imgW="100" imgH="50" progId="Excel.Sheet.8"><p:embed/></p:oleObj>"#;
    const DRAWING: &str = r##"<xml xmlns:v="urn:schemas-microsoft-com:vml"><v:shape id="_x0000_s1026" style='left:0;width:1in;height:1in'>
        <![if gte mso 9]><v:imagedata o:relid="rId1" o:title=""/><![endif]></v:shape>
        <v:shape id="Player" o:spid="_x0000_s2053" style='position:absolute;left:72pt;top:36pt;width:144pt;height:1in'><v:imagedata o:relid="rId1"/></v:shape></xml>"##;
    let bounds = EmuRect::new(100, 200, 3_000, 4_000);
    let mut presentation = with_slides(1);
    let media = presentation.add_media(Arc::<[u8]>::from(b"picture".as_slice()), "wmf", ct::WMF);
    let mut related = ferroui_openxml::Relationships::default();
    related.add(rel::IMAGE, &media, false);
    presentation.add_part("/ppt/drawings/vmlDrawing1.vml", ct::VML_DRAWING, DRAWING.as_bytes().to_vec(), Some(related));
    presentation.change_slide(0, |sheet| {
        sheet.relate(rel::VML_DRAWING, "/ppt/drawings/vmlDrawing1.vml");
        let mut frame = Shape::table(Table::new(1, 1, 10, ""), 0, 0);
        frame.content = ShapeContent::Object { element: Arc::new(Element::parse(OBJECT).unwrap()), picture: None };
        frame.set_transform(Some(ferroui_drawingml::transform::Transform2D::new(bounds)));
        sheet.add_shape(frame, "Object");
    });
    let mut package = presentation.to_package();
    let uri = presentation.slide(0).uri.to_string();
    let part = package.part(&uri).unwrap();
    let content_type = part.content_type().to_owned();
    let controls = r#"<p:controls><p:control spid="2053" name="Player" imgW="1" imgH="1"/></p:controls></p:cSld>"#;
    let text = String::from_utf8(part.data().unwrap().to_vec()).unwrap().replace("</p:cSld>", controls);
    package.add_part(&uri, &content_type, text.into_bytes());
    let presentation = Presentation::open(package.save().unwrap()).unwrap();
    let slide = presentation.slide(0);
    let object = slide.shapes.last().unwrap();
    let fill = object.picture_fill().expect("the picture of the object");
    let image = slide.relationships.get(fill.blip.embed.as_deref().unwrap()).unwrap();
    assert!(image.target.ends_with(".wmf"));
    let ShapeContent::Object { element, picture } = &object.content else { panic!() };
    assert!(element.attr("spid").is_none() && element.child_local("pic").is_some(), "saved with the object");
    assert_eq!(picture.as_ref().unwrap().properties.transform.unwrap().bounds, bounds);
    let [control] = &slide.controls[..] else { panic!("{} controls", slide.controls.len()) };
    assert_eq!(control.transform().unwrap().bounds, EmuRect::new(914_400, 457_200, 1_828_800, 914_400));
    assert!(control.picture_fill().is_some());
    assert!(normal(&slide.write()).contains("<p:controls>"), "the control itself is kept");
}

/// Opens every presentation of a folder, writes all of its sheets again, and compares them with what
/// was read: `FERROUI_PRESENTATIONS=FOLDER cargo test -p ferroui-presentation --lib -- --ignored folder`.
/// Compares a version whose slides have no shapes with the whole one, and takes all shapes over.
fn take_everything_of_an_empty_version(whole: &Presentation, path: &std::path::Path) {
    let mut own = whole.clone();
    for index in 0..own.slide_count() {
        own.change_slide(index, |slide| {
            slide.shapes.clear();
            slide.timing = None;
            slide.transition = None;
            slide.background = None;
        });
    }
    for difference in own.differences(whole) {
        assert!(own.take_difference(whole, &difference), "{difference:?} of {}", path.display());
    }
    let own = Presentation::open(own.to_package().save().unwrap()).unwrap();
    let left = own.differences(whole);
    assert!(left.is_empty(), "{}: {left:?}", path.display());
}

#[test]
#[ignore = "needs a folder with presentations"]
fn the_presentations_of_a_folder_stay_as_they_are() {
    let folder = std::env::var("FERROUI_PRESENTATIONS").expect("the folder");
    let mut files: Vec<_> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    files.sort();
    let mut opened = 0;
    for path in files {
        let mut presentation = match Presentation::open(std::fs::read(&path).unwrap()) {
            Ok(presentation) => presentation,
            Err(error) => {
                println!("{}: {error}", path.display());
                continue;
            }
        };
        let before = presentation.clone();
        for index in 0..presentation.slide_count() {
            presentation.change_slide(index, |_| ());
        }
        for master in 0..presentation.master_count() {
            presentation.change_sheet(SheetRef::Master(master), |_| ());
            for layout in 0..presentation.layout_count(master) {
                presentation.change_sheet(SheetRef::Layout(master, layout), |_| ());
            }
        }
        let after = Presentation::open(presentation.to_package().save().unwrap()).unwrap();
        assert_eq!(after.slide_count(), before.slide_count(), "{}", path.display());
        for index in 0..before.slide_count() {
            assert!(after.slide(index) == before.slide(index), "slide {} of {}", index + 1, path.display());
        }
        for master in 0..before.master_count() {
            assert!(after.master(master) == before.master(master), "master {master} of {}", path.display());
            for layout in 0..before.layout_count(master) {
                let same = after.layout(master, layout) == before.layout(master, layout);
                assert!(same, "layout {layout} of master {master} of {}", path.display());
            }
        }
        let none: Vec<crate::model::Difference> = Vec::new();
        assert_eq!(before.differences(&after), none, "{}", path.display());
        // Each theme goes into a file of its own, with its layouts.
        for master in 0..before.master_count() {
            let theme = before.save_theme(master).expect("a theme");
            let Ok(ThemeFile::Design(theme)) = ThemeFile::open(theme) else { panic!("{}", path.display()) };
            assert_eq!(theme.master_count(), 1, "{}", path.display());
            assert_eq!(theme.layout_names(0), before.layout_names(master), "{}", path.display());
            assert_eq!(theme.theme(0), before.theme(master), "{}", path.display());
        }
        take_everything_of_an_empty_version(&after, &path);
        opened += 1;
    }
    println!("{opened} presentations are as they were");
    assert!(opened > 0);
}

/// Saves every presentation of a folder in the Strict form, and compares what is opened then:
/// `FERROUI_PRESENTATIONS=FOLDER cargo test -p ferroui-presentation --lib -- --ignored strict`. The files go
/// into `FERROUI_OUT` when it is set.
#[test]
#[ignore = "needs a folder with presentations"]
fn the_presentations_of_a_folder_have_a_strict_form() {
    let folder = std::env::var("FERROUI_PRESENTATIONS").expect("the folder");
    let out = std::env::var_os("FERROUI_OUT").map(std::path::PathBuf::from);
    let mut files: Vec<_> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    files.sort();
    let mut count = 0;
    for path in files {
        let Ok(mut before) = Presentation::open(std::fs::read(&path).unwrap()) else { continue };
        before.set_strict(true);
        let file = match before.save() {
            Ok(file) => file,
            Err(error) => {
                println!("{}: {error}", path.display());
                continue;
            }
        };
        if let Some(out) = &out {
            std::fs::write(out.join(path.file_stem().unwrap()).with_extension("pptx"), &file).unwrap();
        }
        let after = Presentation::open(file).unwrap();
        assert!(after.is_strict());
        assert_eq!(after.slide_count(), before.slide_count(), "{}", path.display());
        for index in 0..before.slide_count() {
            if after.slide(index) != before.slide(index) {
                println!("slide {} of {} is another one", index + 1, path.display());
            }
        }
        count += 1;
    }
    println!("{count} presentations have a strict form");
}
