//! What programs need that change a presentation, such as its macros: many commands that are one step
//! of the history, and commands for other slides and shapes than the ones the user has selected.

use super::{Editor, Selection, TextPlace};
use crate::model::{Presentation, SheetRef};
use ferroui_drawingml::text::TextBody;

impl Editor {
    /// Begins a step of the history that all commands belong to until [`end_step`](Self::end_step).
    /// Nothing happens when one is open.
    pub fn begin_step(&mut self, name: &'static str) {
        self.cancel_gesture();
        if self.step.is_none() {
            self.step = Some((self.state.clone(), name));
            self.merge = None;
        }
    }

    /// Ends the open step. It is in the history when something was changed.
    pub fn end_step(&mut self) {
        let Some((state, name)) = self.step.take() else { return };
        if state.version != self.state.version {
            self.push_undo(super::Step { state, name });
            self.merge = None;
        }
    }

    pub fn is_in_step(&self) -> bool {
        self.step.is_some()
    }

    /// Does something on a sheet with this selection. The user sees and has selected the same as before
    /// then, where that is still there.
    pub fn on_sheet<T>(&mut self, view: SheetRef, selection: Selection, work: impl FnOnce(&mut Self) -> T) -> T {
        self.aside(view, selection, None, work)
    }

    /// Does something with these slides as the selected ones, and leaves the user what was selected.
    pub fn on_slides<T>(&mut self, slides: &[usize], work: impl FnOnce(&mut Self) -> T) -> T {
        let view = slides.first().map_or(self.view(), |slide| SheetRef::Slide(*slide));
        self.aside(view, Selection::default(), Some(slides), work)
    }

    fn aside<T>(
        &mut self,
        view: SheetRef,
        selection: Selection,
        slides: Option<&[usize]>,
        work: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let ids = |document: &Presentation, slides: &[usize]| -> Vec<u32> {
            slides.iter().filter_map(|index| document.slide_id(*index)).collect()
        };
        // Slides can move, so their numbers say which were selected.
        let document = &self.state.document;
        let (chosen, shown) =
            (ids(document, &self.state.slides), self.slide().and_then(|slide| document.slide_id(slide)));
        let (old_view, old) = (self.state.view, std::mem::take(&mut self.state.selection));
        let (typed, merge) = (self.typed.take(), self.merge.take());
        self.set_view(view);
        if let Some(slides) = slides {
            self.state.slides = slides.to_vec();
        }
        self.state.selection = selection;

        let result = work(self);

        let document = &self.state.document;
        let find = |id: u32| document.index_of(id);
        let chosen: Vec<usize> = chosen.into_iter().filter_map(find).collect();
        let old_view = match (old_view, shown.and_then(find)) {
            (SheetRef::Slide(_), Some(index)) => Some(SheetRef::Slide(index)),
            (SheetRef::Notes(_), Some(index)) => Some(SheetRef::Notes(index)),
            (SheetRef::Slide(_) | SheetRef::Notes(_), None) => None,
            (view, _) => Some(view),
        };
        let old_view = old_view.filter(|view| self.state.document.sheet(*view).is_some());
        if let Some(view) = old_view {
            self.set_view(view);
            self.state.selection = old;
        } else {
            // What the user saw is gone: the commands chose what is shown in its place.
            self.state.selection = Selection::default();
        }
        if !chosen.is_empty() {
            self.state.slides = chosen;
        }
        self.keep_selection();
        (self.typed, self.merge) = (typed, merge);
        result
    }

    /// Changes a text of the sheet, and the shape with it when it is as high as its text.
    pub fn change_text_of(&mut self, place: TextPlace, change: &mut dyn FnMut(&mut TextBody)) -> bool {
        self.run("Edit Text", None, |editor| editor.change_body(place, |body| change(body)).is_some())
    }

    /// Takes the selected shapes off the sheet, also placeholders with content.
    pub fn delete_shapes(&mut self) -> bool {
        let shapes = self.state.selection.shapes.clone();
        self.delete_shapes_named("Delete", &shapes)
    }
}
