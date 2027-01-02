//! Comparing with another version of the presentation, and taking over what it has changed.

use super::{Editor, Selection};
use crate::model::{Difference, DifferenceKind, Presentation, SheetRef};

impl Editor {
    /// What another version of the presentation has changed.
    pub fn differences(&self, other: &Presentation) -> Vec<Difference> {
        self.document().differences(other)
    }

    /// Changes the presentation in the way the other version did, in one step. Returns whether
    /// something was taken over.
    pub fn take_differences(&mut self, other: &Presentation, differences: &[Difference]) -> bool {
        let mut differences: Vec<&Difference> = differences.iter().collect();
        // Animations are about shapes that have to be there.
        differences.sort_by_key(|difference| match difference.kind {
            DifferenceKind::Design | DifferenceKind::SlideOrder => 0,
            DifferenceKind::Animations => 2,
            _ => 1,
        });
        self.leave_text();
        let id_of = |editor: &Self| editor.slide().and_then(|slide| editor.document().slide_id(slide));
        let shown = differences.last().and_then(|last| last.slide).or(id_of(self));
        self.run("Accept Change", None, |editor| {
            let mut document = editor.document().clone();
            let mut is_changed = false;
            for difference in &differences {
                is_changed |= document.take_difference(other, difference);
            }
            if !is_changed {
                return false;
            }
            let mut slides: Vec<u32> = differences.iter().filter_map(|difference| difference.slide).collect();
            slides.dedup();
            for slide in slides.into_iter().filter_map(|id| document.index_of(id)).collect::<Vec<_>>() {
                document.change_slide(slide, super::shapes::clean_up);
            }
            let slide = shown.and_then(|id| document.index_of(id));
            let slide =
                slide.unwrap_or_else(|| editor.slide().unwrap_or(0).min(document.slide_count().saturating_sub(1)));
            editor.state.document = document;
            editor.state.view = SheetRef::Slide(slide);
            editor.state.slides = vec![slide];
            editor.state.selection = Selection::default();
            editor.touch();
            editor.keep_selection();
            if let [difference] = differences[..] {
                let is_there = |id: &u32| editor.sheet().shape(*id).is_some();
                if let Some(shape) = difference.shape.filter(is_there) {
                    editor.state.selection = Selection::shape(shape);
                }
            }
            true
        })
    }

    /// Shows what a difference is about: its slide, with its shape selected.
    pub fn show_difference(&mut self, difference: &Difference) {
        let Some(slide) = difference.slide.and_then(|id| self.document().index_of(id)) else { return };
        self.select_slides(&[slide], slide);
        if let Some(shape) = difference.shape.filter(|id| self.sheet().shape(*id).is_some()) {
            self.select(Selection::shape(shape));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::tests::{check, editor, picture};
    use crate::edit::TextPlace;
    use crate::model::{Background, Shape};
    use crate::show::LinkAction;
    use crate::timing::{EffectClass, Preset};
    use crate::transition::TransitionKind;
    use ferroui_drawingml::color::DrawingColor;
    use ferroui_drawingml::properties::Geometry;
    use ferroui_drawingml::transform::EmuRect;
    use DifferenceKind as K;

    fn add(editor: &mut Editor, name: &str) -> u32 {
        let shape = Shape::drawn(Geometry::rectangle(), EmuRect::new(900_000, 900_000, 900_000, 900_000));
        let id = editor.insert_shape("Shape", shape, name).unwrap();
        editor.insert_text(name);
        editor.leave_text();
        id
    }

    /// Four slides with a shape each, and the same opened again, as another person has it.
    fn two_versions() -> (Editor, Editor, Vec<u32>) {
        let mut own = editor();
        let mut shapes = vec![add(&mut own, "One")];
        for name in ["Two", "Three", "Four"] {
            own.new_slide(None);
            shapes.push(add(&mut own, name));
        }
        let copy = Presentation::open(own.document().save().unwrap()).unwrap();
        let own = Presentation::open(own.document().save().unwrap()).unwrap();
        let of = |document| Editor::new(std::rc::Rc::clone(editor().renderer()), document);
        (of(own), of(copy), shapes)
    }

    fn kinds(own: &Editor, other: &Editor) -> Vec<K> {
        own.differences(other.document()).iter().map(|difference| difference.kind).collect()
    }

    #[test]
    fn versions_are_compared_shape_by_shape() {
        let (mut own, mut other, shapes) = two_versions();
        assert_eq!(kinds(&own, &other), []);
        other.select_slides(&[1], 1);
        other.select(Selection::shape(shapes[1]));
        other.move_shapes(90_000, 0);
        other.edit_shape(TextPlace { shape: shapes[1], cell: None }, false);
        other.insert_text("More ");
        other.leave_text();
        let new = add(&mut other, "New");
        other.set_link(Some(&LinkAction::Slide(3)), None, false);
        other.insert_picture(&picture(), "Picture", None).unwrap();
        other.select_slides(&[0], 0);
        other.select(Selection::shape(shapes[0]));
        other.delete();
        let found = own.differences(other.document());
        let labels: Vec<String> = found.iter().map(Difference::label).collect();
        assert_eq!(labels, ["Deleted", "Text and place", "Inserted", "Inserted"]);
        assert_eq!((found[1].shape, found[2].name.as_str()), (Some(shapes[1]), "New 2"));

        assert!(own.take_differences(other.document(), &found[1..2]));
        assert_eq!((own.slide(), &own.selection().shapes[..]), (Some(1), &[shapes[1]][..]));
        assert_eq!(kinds(&own, &other), [K::ShapeDeleted, K::ShapeAdded, K::ShapeAdded]);
        assert!(own.take_differences(other.document(), &found[2..]));
        let back = check(&own);
        assert!(back.slide(1).shape(new).unwrap().click.is_some());
        assert_eq!(back.differences(other.document()).len(), 1);
        assert!(own.take_differences(other.document(), &found[..1]));
        assert_eq!(kinds(&own, &other), []);
        check(&own);
        (0..3).for_each(|_| assert!(own.undo()));
        assert_eq!(own.differences(other.document()), found);
    }

    #[test]
    fn versions_are_compared_slide_by_slide() {
        let (mut own, mut other, shapes) = two_versions();
        other.select_slides(&[3], 3);
        other.move_slides(0);
        other.select_slides(&[1], 1);
        other.new_slide(None);
        other.select_slides(&[4], 4);
        other.delete_slides();
        // Now: Four, One, a new one, Two.
        other.select_slides(&[3], 3);
        other.select(Selection::shape(shapes[1]));
        let fade = Preset::all().iter().find(|it| it.class == EffectClass::Entrance && it.name == "Fade").unwrap();
        other.animate(Some(fade), None, false);
        other.change_transition(false, |transition| transition.kind = TransitionKind::all()[1][0]);
        other.set_background(Some(&Background::solid(DrawingColor::rgb(0x00_80_40))), false);
        other.toggle_slides_hidden();
        other.change_document("Notes", |document| {
            document.set_notes(3, &ferroui_drawingml::text::TextBody::new("Slowly"));
            true
        });
        let of_slide = [K::Background, K::Transition, K::Animations, K::Notes, K::Visibility];
        let mut expected = vec![K::SlideOrder, K::SlideAdded];
        expected.extend(of_slide);
        expected.push(K::SlideDeleted);
        assert_eq!(kinds(&own, &other), expected);

        let all = own.differences(other.document());
        for index in 0..all.len() {
            let mut own = Editor::new(std::rc::Rc::clone(own.renderer()), own.document().clone());
            assert!(own.take_differences(other.document(), &all[index..=index]), "{:?}", all[index]);
            let mut expected = expected.clone();
            expected.remove(index);
            assert_eq!(kinds(&own, &other), expected);
            check(&own);
        }
        assert!(own.take_differences(other.document(), &all));
        assert_eq!(kinds(&own, &other), []);
        let back = check(&own);
        let ids = |document: &Presentation| (0..4).map(|slide| document.slide_id(slide)).collect::<Vec<_>>();
        assert_eq!(ids(&back), ids(other.document()));
        assert!(own.undo() && !own.undo());
    }

    #[test]
    fn comments_of_versions_are_compared() {
        for is_threaded in [false, true] {
            let (mut own, mut other, _) = two_versions();
            for editor in [&mut own, &mut other] {
                editor.select_slides(&[1], 1);
                assert!(editor.add_comment("Ann", "A", "Is this right?"));
            }
            // The versions have been at the same place until now.
            let first = other.comments()[0].clone();
            own.change_document("Comment", |document| {
                document.set_comments(1, std::slice::from_ref(&first));
                true
            });
            assert_eq!(kinds(&own, &other), []);
            if is_threaded {
                other.change_document("Form", |document| {
                    document.use_threaded_comments();
                    true
                });
            }
            let first = other.comments()[0].id.to_string();
            assert!(other.reply_to_comment(&first, "Ben", "B", "Yes."));
            assert!(other.add_comment("Ben", "B", "Another one"));
            let found = own.differences(other.document());
            assert_eq!(found.iter().map(Difference::label).collect::<Vec<_>>(), ["Comments"]);
            let before = own.comments()[0].id.clone();
            assert!(own.take_differences(other.document(), &found));
            assert_eq!(kinds(&own, &other), []);
            let now = own.comments();
            let texts: Vec<String> = now.iter().map(|comment| comment.text.text()).collect();
            assert_eq!(texts, ["Is this right?", "Another one"]);
            assert_eq!((now[0].replies.len(), now[0].id == before), (1, !is_threaded));
            let names: Vec<String> = own.document().comment_authors().into_iter().map(|author| author.name).collect();
            assert_eq!(names, ["Ann", "Ben"]);
            let back = check(&own);
            assert_eq!((back.comments(1).len(), back.has_threaded_comments()), (2, is_threaded));
            // Without any there, those here go too.
            let (without, ..) = two_versions();
            let found = own.differences(without.document());
            assert_eq!(found.len(), 1);
            assert!(own.take_differences(without.document(), &found) && own.comments().is_empty());
            assert!(own.undo() && own.comments().len() == 2);
        }
    }

    #[test]
    fn versions_with_another_design_are_compared() {
        let (mut own, mut other, _) = two_versions();
        let design = &crate::model::Design::all()[3];
        other.apply_design(&design.build_with_size(other.document().slide_size()), false);
        let found = own.differences(other.document());
        assert_eq!(found[0].kind, K::Design);
        assert!(own.take_differences(other.document(), &found[..1]));
        assert_eq!(own.document().theme(0).name(), other.document().theme(0).name());
        assert!(!kinds(&own, &other).contains(&K::Design));
        check(&own);
    }
}
