use super::tests::{check, editor, picture as any_picture};
use super::*;
use crate::model::{Presentation, Shape, ShapeContent, ShapeLock, ZoomTarget};
use crate::show::{LinkAction, ShowLook, ShowSettings, SlideShow};
use ferroui_geometry::Point;
use ferroui_openxml::{compatibility, Element, Ns};

/// A zoom as it is in a file: what `[MS-PPTX]` says about slide zooms, with the picture for readers
/// that do not know them.
fn saved(slide: u32, embed: &str, link: &str) -> String {
    format!(
        r#"<mc:AlternateContent xmlns:mc="{mc}"><mc:Choice xmlns:pslz="{zoom}" Requires="pslz"><p:graphicFrame xmlns:p="{p}" xmlns:a="{a}" xmlns:r="{r}"><p:nvGraphicFramePr><p:cNvPr id="4" name="Slide Zoom 3"/><p:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="914400" y="914400"/><a:ext cx="3048000" cy="1714500"/></p:xfrm><a:graphic><a:graphicData uri="{zoom}"><pslz:sldZm><pslz:sldZmObj sldId="{slide}" cId="77"><pslz:zmPr id="{{11111111-2222-4333-8444-555555555555}}" returnToParent="0" transitionDur="500ms"><p166:blipFill xmlns:p166="{main}"><a:blip r:embed="{embed}"/><a:stretch><a:fillRect/></a:stretch></p166:blipFill><p166:spPr xmlns:p166="{main}"><a:xfrm><a:off x="0" y="0"/><a:ext cx="3048000" cy="1714500"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:ln w="3175"><a:solidFill><a:prstClr val="ltGray"/></a:solidFill></a:ln></p166:spPr></pslz:zmPr></pslz:sldZmObj></pslz:sldZm></a:graphicData></a:graphic></p:graphicFrame></mc:Choice><mc:Fallback><p:pic xmlns:p="{p}" xmlns:a="{a}" xmlns:r="{r}"><p:nvPicPr><p:cNvPr id="4" name="Slide Zoom 3"><a:hlinkClick r:id="{link}" action="ppaction://hlinksldjump"/></p:cNvPr><p:cNvPicPr><a:picLocks noGrp="1" noRot="1" noChangeAspect="1" noMove="1" noResize="1" noEditPoints="1" noAdjustHandles="1" noChangeArrowheads="1" noChangeShapeType="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="{embed}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="914400" y="914400"/><a:ext cx="3048000" cy="1714500"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:ln w="3175"><a:solidFill><a:prstClr val="ltGray"/></a:solidFill></a:ln></p:spPr></p:pic></mc:Fallback></mc:AlternateContent>"#,
        mc = Ns::MC.uri(),
        p = Ns::P.uri(),
        a = Ns::A.uri(),
        r = Ns::R.uri(),
        zoom = "http://schemas.microsoft.com/office/powerpoint/2016/slidezoom",
        main = "http://schemas.microsoft.com/office/powerpoint/2016/6/main",
    )
}

/// An editor with some slides, each with its number as the title.
fn slides(count: usize) -> Editor {
    let mut editor = editor();
    for index in 0..count {
        if index > 0 {
            editor.select_slides(&[index - 1], index - 1);
            assert!(editor.new_slide(Some((0, 5))));
        } else {
            assert!(editor.set_layout(0, 5));
        }
        name(&mut editor, index, &format!("Slide {}", index + 1));
    }
    editor.select_slides(&[0], 0);
    editor
}

fn name(editor: &mut Editor, slide: usize, title: &str) {
    assert!(editor.change_document("Title", |document| {
        let id = document.slide(slide).title_shape().unwrap().id;
        let text = ferroui_drawingml::text::TextBody::new(title);
        document.change_slide(slide, |sheet| sheet.change_shape(id, |shape| shape.text = Some(Arc::new(text))));
        true
    }));
}

fn ids(editor: &Editor) -> Vec<u32> {
    (0..editor.document().slide_count()).filter_map(|index| editor.document().slide_id(index)).collect()
}

/// The part with the picture of a shape.
fn picture(document: &Presentation, slide: usize, id: u32) -> String {
    let sheet = document.slide(slide);
    let ShapeContent::Picture(fill) = &sheet.shape(id).unwrap().content else { panic!("no picture") };
    sheet.resolve(fill.blip.embed.as_deref().unwrap()).unwrap()
}

/// The element of a zoom in the form for readers that know it.
fn known_form(element: &Element) -> &Element {
    element.elements().find(|branch| branch.local == "Choice").unwrap()
}

fn find<'e>(element: &'e Element, name: &str) -> &'e Element {
    let mut found = None;
    element.visit(&mut |element| {
        if found.is_none() && element.local == *name {
            found = Some(element);
        }
    });
    found.unwrap_or_else(|| panic!("no {name} in {}", element.to_xml()))
}

#[test]
fn a_zoom_of_a_file_is_a_picture_that_knows_its_slide() {
    let element = Element::parse(&saved(257, "rId2", "rId3")).unwrap();
    let mut shape = Shape::read(&element).unwrap();
    let zoom = shape.zoom.clone().unwrap();
    assert_eq!((&zoom.target, zoom.returns), (&ZoomTarget::Slide(257), false));
    assert_eq!((zoom.duration, zoom.has_own_picture, zoom.shows_background), (Some(500.0), false, true));
    // The locks are for readers that only see a picture.
    assert!(!shape.is_locked(ShapeLock::Move) && shape.is_locked(ShapeLock::ChangeAspect));
    let written = shape.write();
    assert_eq!(find(&written, "sldZmObj").attr("cId"), Some("77"));
    assert_eq!(known_form(&written).descendant(Ns::A, "ln"), known_form(&element).descendant(Ns::A, "ln"));
    assert_eq!(compatibility::fallback(&written), compatibility::fallback(&element));

    // Both forms follow a change.
    let mut place = shape.transform().unwrap();
    (place.bounds.x, place.bounds.width, place.bounds.height) = (0, 6_096_000, 3_429_000);
    shape.set_transform(Some(place));
    shape.properties_mut().line = None;
    Arc::make_mut(shape.zoom.as_mut().unwrap()).returns = true;
    let written = shape.write();
    let form = known_form(&written);
    assert_eq!(find(find(form, "xfrm"), "ext").attr("cx"), Some("6096000"));
    let inner = find(form, "sldZmObj");
    assert_eq!(find(inner, "zmPr").attr("returnToParent"), None);
    assert_eq!(find(inner, "ext").attr("cx"), Some("6096000"));
    assert_eq!(find(inner, "off").attr("x"), Some("0"));
    assert!(inner.descendant(Ns::A, "ln").is_none());
    let back = Shape::read(&written).unwrap();
    assert_eq!((&back.zoom, &back.properties), (&shape.zoom, &shape.properties));
}

#[test]
fn slides_are_put_on_a_slide_as_zooms() {
    let mut editor = slides(4);
    let ids = ids(&editor);
    assert!(editor.insert_zooms(&[ZoomTarget::Slide(ids[1]), ZoomTarget::Slide(ids[2])]));
    let zooms = editor.selection().shapes.clone();
    assert_eq!(zooms.len(), 2);
    assert_eq!(editor.sheet().shape(zooms[1]).unwrap().description.as_deref(), Some("Slide 3"));
    let (one, two) = (picture(editor.document(), 0, zooms[0]), picture(editor.document(), 0, zooms[1]));
    assert_ne!(one, two);
    assert!(editor.change_zooms("Return to Zoom", |zoom| zoom.returns = true));

    // The pictures follow their slides, without a step of the history.
    name(&mut editor, 1, "Another title");
    let (version, steps) = (editor.version(), editor.undo_name());
    editor.select_slides(&[1], 1);
    editor.select_slides(&[0], 0);
    let other = picture(editor.document(), 0, zooms[0]);
    assert_ne!(other, one);
    assert_eq!(picture(editor.document(), 0, zooms[1]), two);
    assert_eq!((editor.version(), editor.undo_name()), (version, steps));
    assert!(editor.undo());
    editor.update_zooms();
    assert_eq!(picture(editor.document(), 0, zooms[0]), one);

    // A background is in the picture or is not.
    editor.select(Selection::shape(zooms[0]));
    assert!(editor.change_zooms("Zoom Background", |zoom| zoom.shows_background = false));
    assert_ne!(picture(editor.document(), 0, zooms[0]), one);
    let back = check(&editor);
    let zoom = back.slide(0).shape(zooms[0]).unwrap().zoom.clone().unwrap();
    assert_eq!(zoom.target, ZoomTarget::Slide(ids[1]));
    assert!(zoom.returns && !zoom.shows_background);

    // A slide that is gone leaves its picture.
    editor.select_slides(&[1], 1);
    assert!(editor.delete_slides());
    let sheet = editor.document().slide(0);
    assert!(sheet.shape(zooms[0]).unwrap().zoom.is_none() && sheet.shape(zooms[1]).unwrap().zoom.is_some());
    assert_eq!(sheet.shape(zooms[0]).unwrap().click.as_ref().unwrap().action(), Some("ppaction://noaction"));
    check(&editor);
}

#[test]
fn a_zoom_can_have_a_picture_of_the_author() {
    let mut editor = slides(2);
    let target = ZoomTarget::Slide(ids(&editor)[1]);
    assert!(editor.insert_zooms(&[target]));
    let id = editor.selection().shapes[0];
    let own = picture(editor.document(), 0, id);
    let height = editor.sheet().shape(id).unwrap().transform().unwrap().bounds.height;
    assert!(editor.replace_picture(&any_picture()));
    assert!(editor.zoom().unwrap().has_own_picture);
    assert_ne!(picture(editor.document(), 0, id), own);
    name(&mut editor, 1, "Another title");
    editor.update_zooms();
    assert_ne!(picture(editor.document(), 0, id), own);
    let back = check(&editor);
    assert!(back.slide(0).shape(id).unwrap().zoom.as_ref().unwrap().has_own_picture);
    assert!(editor.undo() && editor.reset_zoom_pictures());
    assert!(!editor.zoom().unwrap().has_own_picture);
    assert_eq!(picture(editor.document(), 0, id), own);
    assert_eq!(editor.sheet().shape(id).unwrap().transform().unwrap().bounds.height, height);
}

#[test]
fn a_summary_has_a_picture_for_each_section() {
    let mut editor = slides(5);
    assert!(editor.insert_summary(&[3, 1]));
    assert_eq!(editor.view(), SheetRef::Slide(1));
    let sections = editor.document().sections();
    let names: Vec<(&str, usize)> =
        sections.iter().map(|section| (section.name.as_str(), section.slides.len())).collect();
    assert_eq!(names, [("Default Section", 1), ("Summary Section", 1), ("Slide 2", 2), ("Slide 4", 2)]);
    let group = editor.selection().shapes[0];
    let shape = editor.sheet().shape(group).unwrap().clone();
    assert!(shape.is_summary() && shape.children().len() == 2);
    let written = shape.write();
    let form = known_form(&written);
    assert_eq!(form.attr("Requires"), Some("psuz"));
    let summary = find(form, "summaryZm");
    let names: Vec<&str> = summary.elements().map(|child| &*child.local).collect();
    assert_eq!(names, ["summaryZmObj", "summaryZmObj", "gridLayout"]);
    assert_eq!(summary.elements().next().unwrap().attr("sectionId"), Some(&*sections[2].id));
    let plain = compatibility::fallback(&written).unwrap().elements().next().unwrap();
    assert_eq!(plain.elements().filter(|child| child.local == "pic").count(), 2);
    let back = check(&editor);
    let shape = back.slide(1).shape(group).unwrap().clone();
    assert!(shape.is_summary());

    // The whole summary can be moved, and is one still.
    assert!(editor.nudge_shapes(190_500, 0));
    assert!(editor.sheet().shape(group).unwrap().is_summary());
    // A picture at another place would be laid out as before by other readers, so that each picture is
    // a zoom of its own then.
    let first = editor.sheet().shape(group).unwrap().children()[0].id;
    editor.select(Selection::shape(first));
    assert!(editor.nudge_shapes(0, 571_500));
    let shape = editor.sheet().shape(group).unwrap().clone();
    assert!(!shape.is_summary());
    let written = shape.write();
    assert_eq!(written.local, "grpSp");
    assert_eq!(find(&written, "sectionZmObj").attr("sectionId"), Some(&*sections[2].id));
    check(&editor);
    assert!(editor.undo() && editor.undo() && editor.undo());
    assert_eq!((editor.document().slide_count(), editor.document().sections().len()), (5, 0));
}

#[test]
fn zooms_stay_in_their_presentation() {
    let mut editor = slides(3);
    let target = ZoomTarget::Slide(ids(&editor)[2]);
    assert!(editor.insert_zooms(std::slice::from_ref(&target)));
    let clip = editor.copy().unwrap();
    editor.select_slides(&[1], 1);
    assert!(editor.paste(&clip, crate::model::PasteLook::Destination));
    let copy = editor.zoom().unwrap();
    assert_eq!(copy.target, target);
    let mut other = slides(2);
    assert!(other.paste(&clip, crate::model::PasteLook::Destination));
    let id = other.selection().shapes[0];
    assert!(other.zoom().is_none() && matches!(other.sheet().shape(id).unwrap().content, ShapeContent::Picture(_)));
    check(&other);
    let clip = editor.copy_slides().unwrap();
    assert!(other.paste_slides(&clip, 0, crate::model::PasteLook::Destination));
    let mut count = 0;
    other.document().slide(0).visit(&mut |shape| count += usize::from(shape.zoom.is_some()));
    assert_eq!(count, 0);
    check(&other);
}

#[test]
fn a_show_goes_into_a_zoom_and_comes_back() {
    let mut editor = slides(5);
    assert!(editor.insert_summary(&[1, 3]));
    editor.update_zooms();
    let laid = editor.laid();
    let group = laid.shape(editor.selection().shapes[0]).unwrap().clone();
    let center = |index: usize| {
        let child = &group.children[index];
        let [one, _, two, _] = child.corners();
        Point::new((one.x + two.x) / 2.0, (one.y + two.y) / 2.0)
    };
    let renderer = Rc::clone(editor.renderer());
    let mut show = SlideShow::new(Arc::new(editor.document().clone()), ShowSettings::default());
    show.start(&renderer, 1, 0.0);
    assert_eq!(show.link_at(&renderer, center(1)), Some(LinkAction::Slide(4)));
    show.click(&renderer, center(1));
    assert_eq!(show.slide(), Some(4));
    assert!(show.is_passing() && matches!(show.look(&renderer), ShowLook::Passing(_)));
    show.advance(&renderer, 500.0);
    let size = show.size();
    // In the middle of the way, the picture has grown but does not fill the screen yet.
    assert!(matches!(show.look(&renderer), ShowLook::Passing(_)));
    show.advance(&renderer, 1_000.0);
    assert!(!show.is_passing());
    show.next(&renderer);
    assert_eq!(show.slide(), Some(5));
    // Behind the last slide of the section there is the summary again.
    assert_eq!(show.next_slide(), Some(1));
    show.next(&renderer);
    assert_eq!(show.slide(), Some(1));
    assert!(show.is_passing());
    show.advance(&renderer, 2_500.0);
    assert!(!show.is_passing());
    // The way back can also be taken from the first slide.
    show.click(&renderer, center(0));
    show.advance(&renderer, 4_000.0);
    assert_eq!(show.slide(), Some(2));
    show.previous(&renderer);
    show.advance(&renderer, 6_000.0);
    assert_eq!(show.slide(), Some(1));
    // A click beside the pictures goes on in the presentation.
    show.click(&renderer, Point::new(2.0, size.height - 2.0));
    assert_eq!(show.slide(), Some(2));
    show.next(&renderer);
    show.next(&renderer);
    assert_eq!(show.slide(), Some(4));
}

#[test]
fn a_zoom_that_does_not_return_goes_on_behind_its_slide() {
    let mut editor = slides(5);
    let target = ZoomTarget::Slide(ids(&editor)[3]);
    assert!(editor.insert_zooms(&[target]));
    let id = editor.selection().shapes[0];
    let renderer = Rc::clone(editor.renderer());
    let start = |editor: &Editor| {
        let mut show = SlideShow::new(Arc::new(editor.document().clone()), ShowSettings::default());
        show.start(&renderer, 0, 0.0);
        show.activate(&renderer, id);
        show.advance(&renderer, 3_000.0);
        show.next(&renderer);
        show.slide()
    };
    assert_eq!(start(&editor), Some(4));
    assert!(editor.change_zooms("Return to Zoom", |zoom| zoom.returns = true));
    assert_eq!(start(&editor), Some(0));
    // Without a way of its own, the slide comes as it always does.
    assert!(editor.change_zooms("Zoom Transition", |zoom| zoom.duration = None));
    let mut show = SlideShow::new(Arc::new(editor.document().clone()), ShowSettings::default());
    show.start(&renderer, 0, 0.0);
    show.activate(&renderer, id);
    assert_eq!((show.slide(), show.is_passing()), (Some(3), false));
}
