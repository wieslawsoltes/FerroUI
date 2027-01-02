//! Editing a presentation: what is selected, the commands, and undo and redo.
//!
//! An [`Editor`] has no window. A control shows its [sheet](Editor::laid) and its
//! [`Selection`], and turns keys and the pointer into its commands. Every command is one step of the
//! undo history; the changes of a [gesture](Editor::begin_gesture) are one step together.

mod accessible;
mod album;
mod animate;
mod arrange;
mod automate;
#[cfg(test)]
mod automate_tests;
mod chart;
mod chart_part;
mod clipboard;
mod compare;
mod compress;
mod connector;
mod correct;
mod defaults;
mod diagram;
#[cfg(test)]
mod diagram_tests;
mod equation;
#[cfg(test)]
mod equation_tests;
mod find;
mod fit;
mod insert;
mod inspect;
mod lists;
mod media;
mod merge;
mod object;
mod outline;
mod points;
mod proof;
mod review;
mod selection;
mod shapes;
mod slides;
mod snap;
mod sound;
mod table;
#[cfg(test)]
pub(crate) mod tests;
mod text;
mod zoom;
#[cfg(test)]
mod zoom_tests;

pub use accessible::{contrast, AccessibilityIssue, IssueKind, IssueLevel};
pub use album::{Album, AlbumFrame, AlbumLayout};
pub use animate::{CopiedEffects, EffectBuild, EffectTrigger};
pub use arrange::{Alignment, Order};
pub use clipboard::{Clip, ClipKind, CopiedFormat};
pub use compress::CompressOptions;
pub use connector::{ConnectorEnd, ConnectorKind};
pub use correct::CorrectOptions;
pub use defaults::DefaultKind;
pub use diagram::DiagramFormat;
pub use equation::{EquationForm, EquationMarks, EquationSelection};
pub use ferroui_openxml_charts::{ChartTable, ChartWorkbook};
pub use find::{FindOptions, Statistics};
pub use insert::{image_type, MediaFile};
pub use inspect::Personal;
pub use lists::ListKind;
pub use media::{MediaPlayback, MediaStart};
pub use object::ObjectPicture;
pub use outline::OutlineText;
pub use proof::ProofText;
pub use selection::{Selection, TextPlace, TextSelection};
pub use shapes::{ResizeHandle, ResizeOptions};
pub use slides::{BackgroundTone, FooterDate, Footers, PaperFooters};
pub use snap::{Snap, SnapLine, SnapOptions, Snapper};
pub use sound::{sound_title, SoundChoice, SoundFile};
pub use text::{LetterCase, Motion, TextFormat, TextLook, TextView};

use crate::model::{Presentation, Sheet, SheetRef};
use crate::render::{FieldValues, LaidSheet, RenderOptions, SheetColors, SlideRenderer};
use ferroui_drawingml::text::CharacterProperties;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// Everything that undo brings back.
#[derive(Clone)]
struct State {
    document: Presentation,
    view: SheetRef,
    slides: Vec<usize>,
    selection: Selection,
    /// The number of this state of the document. Another one means that something was changed.
    version: u64,
}

struct Step {
    /// The state before the command.
    state: State,
    name: &'static str,
}

/// Commands that follow each other and are one step together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Merge {
    Typing,
    DeletingBack,
    DeletingForward,
    /// Moving with the arrow keys.
    Nudging,
    /// Writing outside of the sheet: the notes of a slide, or a shape in the outline.
    Notes(usize),
    Outline(usize, u32),
    /// Changing the cells of a chart.
    ChartData(u32),
    /// Writing in the text pane of SmartArt.
    Diagram(u32),
    /// Changing the file that is embedded in a shape.
    Object(u32),
}

/// A sheet that was laid out, with the state it is from.
struct Laid {
    view: SheetRef,
    colors: SheetColors,
    version: u64,
    sheet: Rc<LaidSheet>,
}

/// A presentation that is edited.
pub struct Editor {
    renderer: Rc<SlideRenderer>,
    state: State,
    /// What text that is typed next looks like, when it is not like the text around it.
    typed: Option<Arc<CharacterProperties>>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    merge: Option<Merge>,
    /// What the change of an object before has made.
    object_parts: Option<object::ObjectParts>,
    gesture: Option<State>,
    /// The state before the open step of a program, and the name of the step.
    step: Option<(State, &'static str)>,
    /// How many commands are running: one can call others.
    depth: u32,
    next_version: u64,
    saved: u64,
    laid: RefCell<Vec<Laid>>,
    now: Option<crate::render::SlideTime>,
    /// The shapes that were duplicated last, and the copies.
    duplicated: Option<(Vec<u32>, Vec<u32>)>,
    /// The pictures of slides that were made for zooms.
    drawn: Vec<zoom::Drawn>,
    /// The shapes of groups that were taken apart, and the sheets they are on.
    ungrouped: Vec<(Arc<str>, Vec<u32>)>,
    /// How often pictures of zooms were drawn again without a command.
    redrawn: u64,
}

/// How many steps can be undone.
const HISTORY: usize = 500;
/// How many sheets are kept laid out that nothing shows. Those that are shown, as in the list of
/// slides, are kept however many they are.
const LAID: usize = 24;

impl Editor {
    pub fn new(renderer: Rc<SlideRenderer>, document: Presentation) -> Self {
        let mut editor = Self {
            renderer,
            state: State {
                document,
                view: SheetRef::Slide(0),
                slides: vec![0],
                selection: Selection::default(),
                version: 0,
            },
            typed: None,
            undo: Vec::new(),
            redo: Vec::new(),
            merge: None,
            object_parts: None,
            gesture: None,
            step: None,
            depth: 0,
            next_version: 1,
            saved: 0,
            laid: RefCell::default(),
            now: None,
            duplicated: None,
            drawn: Vec::new(),
            ungrouped: Vec::new(),
            redrawn: 0,
        };
        editor.complete_diagrams();
        editor
    }

    pub fn document(&self) -> &Presentation {
        &self.state.document
    }

    pub fn renderer(&self) -> &Rc<SlideRenderer> {
        &self.renderer
    }

    /// A number that is another one after every change of the document, and the old one again after
    /// it is undone.
    pub fn version(&self) -> u64 {
        self.state.version
    }

    /// Whether there is something to save.
    pub fn is_modified(&self) -> bool {
        self.state.version != self.saved
    }

    /// Says that the file is not as the document any more, when something changed that is not in it.
    pub fn mark_changed(&mut self) {
        self.saved = u64::MAX;
    }

    /// Gives the presentation the macros that it is saved with. They are kept beside the history: undo
    /// takes none of them back.
    pub fn set_macros(&mut self, data: Option<std::sync::Arc<[u8]>>) {
        if self.state.document.macros() != data {
            self.state.document.set_macros(data);
        }
    }

    /// Says that the document was saved as it is now.
    pub fn mark_saved(&mut self) {
        self.saved = self.state.version;
    }

    /// The time for fields with the date.
    pub fn set_now(&mut self, now: Option<crate::render::SlideTime>) {
        if self.now != now {
            self.now = now;
            self.laid.get_mut().clear();
        }
    }

    /// The sheet that is edited.
    pub fn view(&self) -> SheetRef {
        self.state.view
    }

    /// Edits another sheet.
    pub fn set_view(&mut self, view: SheetRef) {
        match view {
            SheetRef::Notes(_) | SheetRef::NotesMaster => self.state.document.ensure_notes_master(),
            SheetRef::HandoutMaster => self.state.document.ensure_handout_master(),
            _ => {}
        }
        if self.state.view == view || self.state.document.sheet(view).is_none() {
            return;
        }
        self.state.view = view;
        self.complete_diagrams();
        self.update_zooms_on(view);
        if let SheetRef::Slide(index) | SheetRef::Notes(index) = view {
            if !self.state.slides.contains(&index) {
                self.state.slides = vec![index];
            }
        }
        self.select(Selection::default());
    }

    /// The slide that is edited, or the one whose notes are.
    pub fn slide(&self) -> Option<usize> {
        match self.state.view {
            SheetRef::Slide(index) | SheetRef::Notes(index) => Some(index),
            _ => None,
        }
    }

    /// The sheet that is edited, as it is in the document.
    pub fn sheet(&self) -> Arc<Sheet> {
        let sheet = self.state.document.sheet(self.state.view);
        sheet.unwrap_or_else(|| Arc::new(Sheet::new(crate::model::SheetKind::Slide, "")))
    }

    /// The sheet that is edited, laid out.
    pub fn laid(&self) -> Rc<LaidSheet> {
        let empty = || {
            let sheet = self.sheet();
            let context = self.state.document.context(&sheet);
            Rc::new(self.renderer.lay_out(context, self.state.document.slide_size(), RenderOptions::default(), None))
        };
        self.laid_at(self.state.view).unwrap_or_else(empty)
    }

    /// A sheet of the document, laid out. It is kept until something in it changes.
    pub fn laid_at(&self, view: SheetRef) -> Option<Rc<LaidSheet>> {
        self.laid_in(view, SheetColors::Own)
    }

    /// A sheet of the document, laid out to be drawn without its colors, or with them.
    pub fn laid_in(&self, view: SheetRef, colors: SheetColors) -> Option<Rc<LaidSheet>> {
        let version = self.state.version;
        let mut all = self.laid.borrow_mut();
        let place = all.iter().position(|laid| laid.view == view && laid.colors == colors);
        if let Some(laid) = place.map(|place| &all[place]).filter(|laid| laid.version == version) {
            return Some(Rc::clone(&laid.sheet));
        }
        let document = &self.state.document;
        let sheet = document.sheet(view)?;
        let number = match view {
            SheetRef::Slide(index) | SheetRef::Notes(index) => Some(document.first_number() + index as i32),
            _ => None,
        };
        let options = RenderOptions { fields: FieldValues { number, now: self.now }, shows_prompts: true, colors };
        let previous = place.map(|place| all.remove(place).sheet);
        let context = document.context(&sheet);
        if let Some(same) = previous.as_ref().filter(|old| old.is_of(&context, document.sheet_size(view), options)) {
            // The change was on another sheet.
            let sheet = Rc::clone(same);
            all.push(Laid { view, colors, version, sheet: Rc::clone(&sheet) });
            return Some(sheet);
        }
        let mut laid = self.renderer.lay_out(context, document.sheet_size(view), options, previous.as_deref());
        if let SheetRef::Notes(index) = view {
            let slide = document.slide(index);
            let options = RenderOptions { shows_prompts: false, ..options };
            let slide = self.renderer.lay_out(document.context(&slide), document.slide_size(), options, None);
            laid = self.renderer.with_slide_image(laid, &slide);
        }
        let laid = Rc::new(laid);
        let is_shown = |laid: &Laid| Rc::strong_count(&laid.sheet) > 1;
        if all.iter().filter(|laid| !is_shown(laid)).count() >= LAID {
            if let Some(oldest) = all.iter().position(|laid| !is_shown(laid)) {
                all.remove(oldest);
            }
        }
        all.push(Laid { view, colors, version, sheet: Rc::clone(&laid) });
        Some(laid)
    }

    /// What a page of a handout has from its master, with the number of the page; `None` when the
    /// document has no master for them.
    pub fn handout_page(&self, number: i32, colors: SheetColors) -> Option<LaidSheet> {
        let document = &self.state.document;
        let mut sheet = Sheet::clone(&*document.handout_master()?);
        let hidden = |kind| sheet.shows_in_corner(kind) == Some(false);
        let hidden: Vec<_> = crate::model::CORNERS.into_iter().filter(|kind| hidden(*kind)).collect();
        sheet.shapes.retain(|shape| shape.placeholder.as_ref().is_none_or(|place| !hidden.contains(&place.kind)));
        let options =
            RenderOptions { fields: FieldValues { number: Some(number), now: self.now }, shows_prompts: false, colors };
        let context = document.context(&Arc::new(sheet));
        Some(self.renderer.lay_out(context, document.notes_size(), options, None))
    }

    pub fn selection(&self) -> &Selection {
        &self.state.selection
    }

    /// Selects something else. What is typed next is a step of its own.
    pub fn select(&mut self, selection: Selection) {
        if self.state.selection != selection {
            self.state.selection = selection;
            self.typed = None;
            self.merge = None;
        }
    }

    /// The slides that are selected in the list of slides, in their order.
    pub fn selected_slides(&self) -> &[usize] {
        &self.state.slides
    }

    /// Selects slides and shows one of them.
    pub fn select_slides(&mut self, slides: &[usize], current: usize) {
        let count = self.state.document.slide_count();
        let mut slides: Vec<usize> = slides.iter().copied().filter(|index| *index < count).collect();
        slides.sort_unstable();
        slides.dedup();
        if current >= count {
            return;
        }
        if !slides.contains(&current) {
            slides = vec![current];
        }
        self.state.slides = slides;
        let view = match self.state.view {
            SheetRef::Notes(_) => SheetRef::Notes(current),
            _ => SheetRef::Slide(current),
        };
        self.set_view(view);
    }

    /// Runs a command. `edit` says whether it changed something; when it did not, everything stays
    /// as it was.
    fn run(&mut self, name: &'static str, merge: Option<Merge>, edit: impl FnOnce(&mut Self) -> bool) -> bool {
        if self.depth > 0 {
            return edit(self);
        }
        let before = self.state.clone();
        self.depth += 1;
        let is_changed = edit(self);
        self.depth -= 1;
        if !is_changed {
            self.state = before;
            return false;
        }
        self.depth += 1;
        self.fold_diagrams(&before);
        self.depth -= 1;
        self.state.version = self.next_version;
        self.next_version += 1;
        if self.gesture.is_some() {
            return true;
        }
        self.redo.clear();
        if self.step.is_some() {
            (self.merge, self.typed) = (None, None);
            return true;
        }
        let is_merged = merge.is_some() && self.merge == merge && !self.undo.is_empty();
        if !is_merged {
            self.push_undo(Step { state: before, name });
        }
        self.merge = merge;
        if merge != Some(Merge::Typing) {
            self.typed = None;
        }
        true
    }

    fn push_undo(&mut self, step: Step) {
        if self.undo.len() >= HISTORY {
            self.undo.remove(0);
        }
        self.undo.push(step);
    }

    /// Says inside of a command that the document changed, before the sheet is laid out again in it.
    fn touch(&mut self) {
        self.state.version = self.next_version;
        self.next_version += 1;
    }

    /// Changes the sheet that is edited, inside of a command.
    fn change_sheet<T>(&mut self, change: impl FnOnce(&mut Sheet) -> T) -> Option<T> {
        let view = self.state.view;
        let result = self.state.document.change_sheet(view, change);
        self.touch();
        result
    }

    /// Begins a change that goes on while the pointer moves, such as dragging a shape.
    pub fn begin_gesture(&mut self) {
        if self.gesture.is_none() {
            self.gesture = Some(self.state.clone());
        }
    }

    pub fn is_in_gesture(&self) -> bool {
        self.gesture.is_some()
    }

    /// Replaces what the gesture did so far with what `edit` does.
    pub fn update_gesture(&mut self, edit: impl FnOnce(&mut Self)) {
        if let Some(start) = &self.gesture {
            self.state = start.clone();
        }
        edit(self);
    }

    /// Ends a gesture. All it did is one step of the history.
    pub fn end_gesture(&mut self, name: &'static str) {
        let Some(start) = self.gesture.take() else { return };
        if start.version != self.state.version {
            self.redo.clear();
            if self.step.is_none() {
                self.push_undo(Step { state: start, name });
            }
            self.merge = None;
        }
    }

    /// Takes back what the gesture did.
    pub fn cancel_gesture(&mut self) {
        if let Some(start) = self.gesture.take() {
            self.state = start;
        }
    }

    /// The name of the command that undo takes back.
    pub fn undo_name(&self) -> Option<&'static str> {
        self.undo.last().map(|step| step.name)
    }

    pub fn redo_name(&self) -> Option<&'static str> {
        self.redo.last().map(|step| step.name)
    }

    pub fn undo(&mut self) -> bool {
        self.cancel_gesture();
        self.end_step();
        let Some(step) = self.undo.pop() else { return false };
        let state = std::mem::replace(&mut self.state, step.state);
        self.redo.push(Step { state, name: step.name });
        self.after_history();
        true
    }

    pub fn redo(&mut self) -> bool {
        self.cancel_gesture();
        self.end_step();
        let Some(step) = self.redo.pop() else { return false };
        let state = std::mem::replace(&mut self.state, step.state);
        self.undo.push(Step { state, name: step.name });
        self.after_history();
        true
    }

    fn after_history(&mut self) {
        self.merge = None;
        self.typed = None;
    }
}
