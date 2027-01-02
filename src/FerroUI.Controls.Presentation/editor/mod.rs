//! The whole editor: the slides at the side, the slide, its notes, and a pane.

mod chart_data;
mod cleaning;
mod comments;
mod dialogs;
mod embedded;
mod files;
mod macros;
pub(crate) mod menus;
mod preview;
mod protection;
mod recovery;
mod reuse;
mod run;
mod status;
#[cfg(test)]
mod tests;

use crate::canvas::SlideCanvas;
use crate::commands::EditorCommand;
use crate::flyouts::EditorFlyout;
use crate::objects::ObjectEditorFactory;
use crate::outline::OutlineView;
use crate::panes::Pane;
use crate::print::PresentationPrintOptions;
use crate::search::PresentationSearchBar;
use crate::session::{PresentationSession, SessionChange};
use crate::show::{ShowHost, ShowMedia, ShowSession};
use crate::slide_editor::SlideEditor;
use crate::slide_list::{ListTarget, SlideList};
use chart_data::ChartData;
use embedded::Embedded;
use ferroui_base::input::{InputElementImpl, InputElementImplExt, Key, KeyEventArgs};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Point, Ref, StyledElementImpl, StyledProperty, VisualImpl,
};
use ferroui_controls::primitives::{
    TemplateAppliedEventArgs, TemplatedControl, TemplatedControlImpl, TemplatedControlImplExt,
};
use ferroui_controls::{Control, ControlImpl, Decorator, Grid, GridLength, GridUnitType, StackPanel, TextBox};
use ferroui_controls_office::PaletteColor;
use ferroui_presentation::model::SheetRef;
use ferroui_presentation::show::SoundDecoder;
use protection::Notice;
pub use protection::Protection;
pub(crate) use reuse::SlideSource;
pub use status::{ChartStatus, DiagramStatus, EditorStatus, EquationStatus, MediaStatus};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What the editor shows beside or in place of the slide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditorView {
    /// The slide, with small pictures of all slides beside it.
    #[default]
    Normal,
    /// The slide, with the texts of all slides beside it.
    Outline,
    /// All slides.
    Sorter,
}

/// A pane at the side of the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorPane {
    Format,
    Animation,
    Comments,
    Selection,
    /// The slides of another presentation.
    Reuse,
    /// The text of the selected SmartArt graphic.
    DiagramText,
    /// The wrong words, one after the other.
    Spelling,
    /// What is hard to use for someone.
    Accessibility,
    /// What another version of the presentation has changed.
    Compare,
}

/// A part of the [`EditorPane::Format`] pane, which is there when something that has it is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatSection {
    Background,
    Fill,
    Line,
    TextFill,
    Shadow,
    Picture,
    /// How a sound or a video plays.
    Playback,
    Rotation,
    Size,
    Font,
    Bullets,
    Paragraph,
    TextBox,
    AltText,
}

impl FormatSection {
    /// The text of its heading.
    pub fn title(self) -> &'static str {
        match self {
            Self::Background => "Background",
            Self::Fill => "Fill",
            Self::Line => "Line",
            Self::TextFill => "Text Fill and Outline",
            Self::Shadow => "Shadow",
            Self::Picture => "Picture",
            Self::Playback => "Playback",
            Self::Rotation => "3-D Rotation",
            Self::Size => "Size & Position",
            Self::Font => "Font",
            Self::Bullets => "Bullets and Numbering",
            Self::Paragraph => "Paragraph",
            Self::TextBox => "Text Box",
            Self::AltText => "Alt Text",
        }
    }
}

/// A command that the editor leaves to the application, such as one for a slide show.
pub struct EditorRequest {
    pub command: EditorCommand,
    is_handled: Cell<bool>,
}

impl EditorRequest {
    /// Says that the application did it, so the editor does not.
    pub fn handle(&self) {
        self.is_handled.set(true);
    }
}

#[derive(Default)]
struct Parts {
    grid: Option<Ref<Grid>>,
    center: Option<Ref<Grid>>,
    list: Option<Ref<Decorator>>,
    editor: Option<Ref<Decorator>>,
    search: Option<Ref<Decorator>>,
    pane: Option<Ref<Decorator>>,
    /// Where the notes are, or the cells of a chart, or the file of an object.
    notes: Option<Ref<Decorator>>,
    dialog: Option<Ref<Decorator>>,
    /// What is around the dialog, over the whole editor.
    dialog_host: Option<Ref<Control>>,
}

/// An editor of presentations: the slides at the left, the slide that is edited with its notes, and
/// a pane at the right. It has no ribbon and no menu of its own, only context menus: an application
/// runs the [`EditorCommand`]s from what it has, and shows their [`EditorStatus`].
#[repr(C)]
pub struct PresentationEditor {
    base: TemplatedControl,
    list: Ref<SlideList>,
    sorter: Ref<SlideList>,
    outline: Ref<OutlineView>,
    editor: Ref<SlideEditor>,
    notes: Ref<TextBox>,
    search: Ref<PresentationSearchBar>,
    session: RefCell<Option<Rc<PresentationSession>>>,
    changes: RefCell<Option<Subscription>>,
    parts: RefCell<Parts>,
    view: Cell<EditorView>,
    pane: RefCell<Option<(EditorPane, Rc<dyn Pane>)>>,
    shows_notes: Cell<bool>,
    aligns_to_slide: Cell<bool>,
    is_writing_notes: Cell<bool>,
    /// The width of the list, the height of the notes and the width of the pane, for when they are
    /// shown again.
    lengths: Cell<[f64; 5]>,
    /// Which of them the part under the slide has.
    below: Cell<usize>,
    /// The slide that was shown before the masters were.
    before_master: Cell<SheetRef>,
    status_handlers: Rc<HandlerList<dyn Fn()>>,
    is_status_posted: Cell<bool>,
    #[allow(clippy::type_complexity)]
    requests: Rc<HandlerList<dyn Fn(&EditorRequest)>>,
    print_options: RefCell<PresentationPrintOptions>,
    comment: RefCell<Option<String>>,
    written_comment: RefCell<Option<String>>,
    comment_handlers: Rc<HandlerList<dyn Fn()>>,
    source: RefCell<Option<Rc<SlideSource>>>,
    /// The version of the presentation that this one is compared with.
    compared: RefCell<Option<Rc<SlideSource>>>,
    /// The cells of a chart, in the place of the notes.
    chart_data: RefCell<Option<Rc<ChartData>>>,
    /// The file of an object, in the place of the notes too.
    embedded: RefCell<Option<Rc<Embedded>>>,
    /// The editors for files that the application added, each with the extensions.
    #[allow(clippy::type_complexity)]
    object_editors: RefCell<Vec<(Vec<String>, ObjectEditorFactory)>>,
    source_handlers: Rc<HandlerList<dyn Fn()>>,
    /// What the dialog is about, and what its button does.
    dialog: RefCell<Option<dialogs::Dialog>>,
    /// How many there were.
    dialogs: Cell<u32>,
    preview: RefCell<Option<preview::Preview>>,
    show: RefCell<Option<Rc<ShowHost>>>,
    #[allow(clippy::type_complexity)]
    show_handlers: Rc<HandlerList<dyn Fn(&Rc<ShowSession>)>>,
    show_media: RefCell<Option<Rc<dyn ShowMedia>>>,
    #[cfg(feature = "macros")]
    macros: RefCell<std::rc::Weak<crate::PresentationMacros>>,
    /// The copies for when the program stops.
    recovery: RefCell<Option<Rc<recovery::Recovery>>>,
    /// Reads the sounds of an exported video that are in no file this crate can read.
    sound_decoder: RefCell<Option<SoundDecoder>>,
    protection: Cell<Option<Protection>>,
    /// Whether the password to modify the presentation was given.
    is_unlocked: Cell<bool>,
    notice: RefCell<Option<Notice>>,
    /// The notice and the bar for finding, above the slide.
    bars: Ref<StackPanel>,
    /// The colors that were chosen last, by the flyout they are from.
    last_colors: RefCell<Vec<(EditorFlyout, PaletteColor)>>,
}

ferro_class!(PresentationEditor: TemplatedControl);
ferroui_base::ferro_class_info!(PresentationEditor {
    new: PresentationEditor::new,
    markup: {
        namespace: "FerroUI.Controls",
        attributes: [
            TemplatePart("PART_Grid", type(Ref<Grid>)),
            TemplatePart("PART_Center", type(Ref<Grid>)),
            TemplatePart("PART_List", type(Ref<Decorator>)),
            TemplatePart("PART_Editor", type(Ref<Decorator>)),
            TemplatePart("PART_Notes", type(Ref<Decorator>)),
            TemplatePart("PART_Search", type(Ref<Decorator>)),
            TemplatePart("PART_Pane", type(Ref<Decorator>)),
            TemplatePart("PART_Dialog", type(Ref<Decorator>)),
            TemplatePart("PART_DialogHost", type(Ref<Control>)),
        ],
    },
});
ferro_impl_classes!(PresentationEditor: StyledElementImpl, InteractiveImpl, LayoutableImpl, VisualImpl, ControlImpl);

ferro_properties! {
    impl PresentationEditor {
        /// Whether the presentation can be looked at and copied from, but not changed.
        pub fn is_read_only_property() -> StyledProperty<bool> {
            FerroProperty::register::<PresentationEditor, _>("IsReadOnly", false)
        }
    }
}

impl FerroObjectImpl for PresentationEditor {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        if change.property() == Self::is_read_only_property().as_property() {
            this.follow_lock();
        }
    }
}

impl TemplatedControlImpl for PresentationEditor {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        Self::parent_on_apply_template(this, e);
        {
            let old = this.parts.take();
            let decorators = [old.list, old.editor, old.search, old.pane, old.notes, old.dialog];
            decorators.into_iter().flatten().for_each(|part| part.set_child(None));
        }
        let scope = e.name_scope();
        let parts = Parts {
            grid: scope.find_as("PART_Grid"),
            center: scope.find_as("PART_Center"),
            list: scope.find_as("PART_List"),
            editor: scope.find_as("PART_Editor"),
            search: scope.find_as("PART_Search"),
            pane: scope.find_as("PART_Pane"),
            notes: scope.find_as("PART_Notes"),
            dialog: scope.find_as("PART_Dialog"),
            dialog_host: scope.find_as("PART_DialogHost"),
        };
        if let Some(search) = &parts.search {
            search.set_child(Some(this.bars.clone().upcast::<Control>()));
        }
        *this.parts.borrow_mut() = parts;
        this.show_dialog();
        this.arrange_parts();
    }
}

impl InputElementImpl for PresentationEditor {
    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);
        if e.handled() {
            return;
        }
        if e.key == Key::Escape && this.is_playing() {
            this.stop_preview();
            e.set_handled(true);
            return;
        }
        let Some(command) = EditorCommand::for_keys(e) else { return };
        // Keys in the notes and in the panes are for these. Those for the cells of a chart and the file of
        // an object do nothing to the slide, even where they have nothing to do there.
        let is_below = [this.object_control(), this.chart_data_control()];
        let is_below = is_below.iter().flatten().any(|control| control.is_keyboard_focus_within());
        let is_for_part = is_below && !command.is_global();
        if is_for_part || ((command.is_global() || this.has_slide_focus()) && this.execute(command)) {
            e.set_handled(true);
        }
    }
}

impl PresentationEditor {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: TemplatedControl::construct(),
            list: SlideList::new(),
            sorter: SlideList::new(),
            outline: OutlineView::new(),
            editor: SlideEditor::new(),
            notes: TextBox::new(),
            search: PresentationSearchBar::new(),
            session: RefCell::default(),
            changes: RefCell::default(),
            parts: RefCell::default(),
            view: Cell::default(),
            pane: RefCell::default(),
            shows_notes: Cell::new(true),
            aligns_to_slide: Cell::new(false),
            is_writing_notes: Cell::new(false),
            lengths: Cell::new([210.0, 90.0, 300.0, 240.0, 320.0]),
            below: Cell::new(1),
            before_master: Cell::new(SheetRef::Slide(0)),
            status_handlers: Rc::new(HandlerList::new()),
            is_status_posted: Cell::new(false),
            requests: Rc::new(HandlerList::new()),
            print_options: RefCell::default(),
            comment: RefCell::default(),
            written_comment: RefCell::default(),
            comment_handlers: Rc::new(HandlerList::new()),
            source: RefCell::default(),
            compared: RefCell::default(),
            chart_data: RefCell::default(),
            embedded: RefCell::default(),
            object_editors: RefCell::default(),
            source_handlers: Rc::new(HandlerList::new()),
            dialog: RefCell::default(),
            dialogs: Cell::default(),
            preview: RefCell::default(),
            show: RefCell::default(),
            show_handlers: Rc::new(HandlerList::new()),
            show_media: RefCell::default(),
            #[cfg(feature = "macros")]
            macros: RefCell::default(),
            recovery: RefCell::default(),
            sound_decoder: RefCell::default(),
            protection: Cell::default(),
            is_unlocked: Cell::default(),
            notice: RefCell::default(),
            bars: StackPanel::new(),
            last_colors: RefCell::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.sorter.set_is_sorter(true);
        this.search.set_is_visible(false);
        let weak = this.downgrade();
        let notice = Notice::new(move || {
            if let Some(this) = weak.upgrade() {
                this.execute(EditorCommand::EditAnyway);
            }
        });
        notice.add_to(&this.bars);
        *this.notice.borrow_mut() = Some(notice);
        this.bars.children().add(this.search.clone());
        this.notes.set_accepts_return(true);
        this.notes.set_text_wrapping(ferroui_base::media::TextWrapping::Wrap);
        this.notes.set_placeholder_text(Some("Click to add notes"));
        let weak = this.downgrade();
        this.detached_from_visual_tree(move |_| {
            if let Some(this) = weak.upgrade() {
                this.stop_preview();
                if let Some(show) = this.show() {
                    show.end();
                }
            }
        })
        .detach();
        let weak = this.downgrade();
        this.notes
            .property_changed(move |e| {
                if e.property() == TextBox::text_property().as_property() {
                    if let Some(this) = weak.upgrade() {
                        this.write_notes();
                    }
                }
            })
            .detach();
        let weak = this.downgrade();
        this.editor.canvas().set_menu_handler(Some(Rc::new(move |at| {
            if let Some(this) = weak.upgrade() {
                this.show_canvas_menu(at);
            }
        })));
        let weak = this.downgrade();
        this.editor.canvas().set_open_handler(Some(Rc::new(move |_| {
            if let Some(this) = weak.upgrade() {
                if this.ask_for_diagram_picture() || this.execute(EditorCommand::EditObject) {
                    return;
                }
                if !this.ask_for_chart_title() {
                    this.show_pane(Some(EditorPane::Format));
                }
            }
        })));
        let weak = this.downgrade();
        this.editor
            .canvas()
            .tool_changed(move || {
                if let Some(this) = weak.upgrade() {
                    this.post_status();
                }
            })
            .detach();
        let weak = this.downgrade();
        this.editor
            .property_changed(move |e| {
                let zoom = SlideEditor::zoom_factor_property();
                if e.property() == zoom.as_property() {
                    if let Some(this) = weak.upgrade() {
                        this.post_status();
                    }
                }
            })
            .detach();
        let weak = this.downgrade();
        this.editor.canvas().set_comment_handler(Some(Rc::new(move |comment: &str| {
            if let Some(this) = weak.upgrade() {
                this.show_comment(comment);
            }
        })));
        for list in [&this.list, &this.sorter] {
            let (weak, from) = (this.downgrade(), list.downgrade());
            list.set_menu_handler(Some(Rc::new(move |target: ListTarget, at: Point| {
                if let (Some(this), Some(list)) = (weak.upgrade(), from.upgrade()) {
                    this.show_list_menu(&list, target, at);
                }
            })));
            let weak = this.downgrade();
            list.set_open_handler(Some(Rc::new(move || {
                if let Some(this) = weak.upgrade().filter(|this| this.view() == EditorView::Sorter) {
                    this.set_view(EditorView::Normal);
                }
            })));
        }
        let weak = this.downgrade();
        this.search
            .closed(move || {
                if let Some(this) = weak.upgrade() {
                    this.editor.canvas().focus();
                }
            })
            .detach();
        this
    }

    pub fn is_read_only(&self) -> bool {
        self.get_value(Self::is_read_only_property())
    }

    pub fn set_is_read_only(&self, value: bool) {
        self.set_value(Self::is_read_only_property(), value);
    }

    pub fn session(&self) -> Option<Rc<PresentationSession>> {
        self.session.borrow().clone()
    }

    /// Edits the presentation of a session, or nothing.
    pub fn set_session(&self, session: Option<&Rc<PresentationSession>>) {
        self.close_object();
        self.close_chart_data();
        *self.changes.borrow_mut() = None;
        *self.session.borrow_mut() = session.cloned();
        self.list.set_session(session);
        self.sorter.set_session(session);
        self.outline.set_session(session);
        self.editor.set_session(session);
        self.search.set_session(session);
        if let Some((_, pane)) = &*self.pane.borrow() {
            pane.set_editor(session.map(|_| self));
        }
        if let Some(session) = session {
            let weak = self.to_ref().downgrade();
            *self.changes.borrow_mut() = Some(session.changed(move |change| {
                if let Some(this) = weak.upgrade() {
                    this.on_changed(change);
                }
            }));
        }
        self.is_unlocked.set(false);
        self.follow_protection();
        self.show_notes_text();
        self.follow_spelling();
        self.follow_macros();
        self.post_status();
    }

    /// The notes are checked as the slide is.
    fn follow_spelling(&self) {
        let checks = self.session().is_some_and(|session| session.view_options().checks_spelling);
        self.notes.set_is_spell_check_enabled(checks);
    }

    /// The part with the slide.
    pub fn slide_editor(&self) -> &Ref<SlideEditor> {
        &self.editor
    }

    pub(crate) fn canvas(&self) -> Ref<SlideCanvas> {
        self.editor.canvas().clone()
    }

    /// Gives the keys to the slide, as after a choice in a menu or a ribbon.
    pub fn focus_slide(&self) -> bool {
        self.canvas().focus()
    }

    pub(crate) fn last_colors(&self) -> &RefCell<Vec<(EditorFlyout, PaletteColor)>> {
        &self.last_colors
    }

    /// The small pictures of the slides.
    pub fn slide_list(&self) -> &Ref<SlideList> {
        &self.list
    }

    /// The slides of the sorter.
    pub fn slide_sorter(&self) -> &Ref<SlideList> {
        &self.sorter
    }

    /// The box with the notes of the slide.
    pub fn notes_box(&self) -> &Ref<TextBox> {
        &self.notes
    }

    /// The texts of the slides beside the slide.
    pub fn outline_view(&self) -> &Ref<OutlineView> {
        &self.outline
    }

    /// The bar for finding and replacing.
    pub fn search_bar(&self) -> &Ref<PresentationSearchBar> {
        &self.search
    }

    fn on_changed(&self, change: SessionChange) {
        if change.reset {
            self.before_master.set(SheetRef::Slide(0));
            self.close_dialog();
            (*self.comment.borrow_mut(), *self.written_comment.borrow_mut()) = (None, None);
            self.is_unlocked.set(false);
        }
        if change.document {
            self.follow_protection();
        }
        if change.reset && self.protection() == Some(Protection::Password) {
            self.ask_to_unlock();
        }
        if change.document || change.view {
            self.show_notes_text();
        }
        if change.options {
            self.follow_spelling();
        }
        if change.reset || change.options || change.document {
            self.follow_recovery(change.reset);
        }
        self.follow_chart_data();
        if let Some(session) = self.session() {
            self.follow_object(&session);
        }
        if change.view {
            self.arrange_parts();
        }
        self.post_status();
    }

    // Parts

    pub fn view(&self) -> EditorView {
        self.view.get()
    }

    pub fn set_view(&self, view: EditorView) {
        if let Some(session) = self.session() {
            let sheet = session.read(|editor| editor.view());
            if !matches!(sheet, SheetRef::Slide(_)) {
                session.edit(|editor| editor.set_view(SheetRef::Slide(editor.slide().unwrap_or(0))));
            }
        }
        if self.view.replace(view) != view {
            self.editor.canvas().set_tool(Default::default());
            self.arrange_parts();
            self.post_status();
            match view {
                EditorView::Sorter => self.sorter.panel().focus(),
                _ => self.editor.canvas().focus(),
            };
        }
    }

    pub fn shows_notes(&self) -> bool {
        self.shows_notes.get()
    }

    /// How wide the list of slides is, when it is not as wide as the user made it.
    pub(crate) fn set_list_width(&self, width: f64) {
        let mut lengths = self.lengths.get();
        lengths[0] = width;
        self.lengths.set(lengths);
    }

    /// Whether the notes are below the slide.
    pub fn set_shows_notes(&self, value: bool) {
        if self.shows_notes.replace(value) != value {
            self.arrange_parts();
            self.post_status();
        }
    }

    /// Whether shapes are lined up with the slide in place of with each other.
    pub fn aligns_to_slide(&self) -> bool {
        self.aligns_to_slide.get()
    }

    pub fn set_aligns_to_slide(&self, value: bool) {
        if self.aligns_to_slide.replace(value) != value {
            self.post_status();
        }
    }

    /// The pane that is open.
    pub fn pane(&self) -> Option<EditorPane> {
        self.pane.borrow().as_ref().map(|(kind, _)| *kind)
    }

    /// Opens a pane in place of the one that is open, or closes it.
    pub fn show_pane(&self, pane: Option<EditorPane>) {
        if self.pane() == pane {
            return;
        }
        if let Some((_, old)) = self.pane.borrow_mut().take() {
            old.set_editor(None);
        }
        if let Some(kind) = pane {
            let pane = crate::panes::create(kind);
            pane.set_editor(self.session().map(|_| self));
            *self.pane.borrow_mut() = Some((kind, pane));
        }
        self.arrange_parts();
        self.post_status();
    }

    /// Opens the pane with the look of what is selected, at one of its parts. Returns whether the
    /// selection has that part.
    pub fn show_format(&self, section: FormatSection) -> bool {
        self.show_pane(Some(EditorPane::Format));
        let pane = self.pane.borrow().as_ref().map(|(_, pane)| Rc::clone(pane));
        pane.is_some_and(|pane| pane.show_section(section.title()))
    }

    /// Puts the parts where they belong, and hides the ones that are not shown.
    fn arrange_parts(&self) {
        let parts = self.parts.borrow();
        let view = self.view.get();
        let is_slide = self.session().is_some_and(|session| session.read(|e| matches!(e.view(), SheetRef::Slide(_))));
        let side: Option<Ref<Control>> = match view {
            // The outline has slides only.
            EditorView::Outline if is_slide => Some(self.outline.clone().upcast()),
            EditorView::Sorter => None,
            _ => Some(self.list.clone().upcast()),
        };
        let center: Ref<Control> = match view {
            EditorView::Sorter => self.sorter.clone().upcast(),
            _ => self.editor.clone().upcast(),
        };
        let has_notes = self.shows_notes.get() && view != EditorView::Sorter && is_slide;
        let object = self.object_control();
        let has_object = object.is_some();
        let file = object.or_else(|| self.chart_data_control()).filter(|_| view != EditorView::Sorter);
        let has_file = file.is_some();
        // The notes, the cells of a chart and the file of an object have heights of their own.
        let below = match (has_file, has_object) {
            (false, _) => 1,
            (true, false) => 3,
            (true, true) => 4,
        };
        let has_below = has_notes || has_file;
        let pane = self.pane.borrow().as_ref().map(|(_, pane)| pane.control());
        let mut lengths = self.lengths.get();
        if let Some(grid) = &parts.grid {
            let columns = grid.column_definitions();
            for (column, line, length, is_shown) in [(0, 1, 0, side.is_some()), (4, 3, 2, pane.is_some())] {
                if columns.count() <= column {
                    continue;
                }
                let (column, line) = (columns.get(column), columns.get(line));
                let width = column.width();
                if width.value() > 0.0 {
                    lengths[length] = width.value();
                }
                column.set_min_width(if is_shown { 120.0 } else { 0.0 });
                column.set_width(pixels(if is_shown { lengths[length] } else { 0.0 }));
                line.set_width(pixels(if is_shown { SPLITTER } else { 0.0 }));
            }
        }
        if let Some(grid) = &parts.center {
            let rows = grid.row_definitions();
            if rows.count() > 3 {
                let (line, row) = (rows.get(2), rows.get(3));
                if row.height().value() > 0.0 {
                    lengths[self.below.get()] = row.height().value();
                }
                row.set_min_height(if has_below { 28.0 } else { 0.0 });
                row.set_height(pixels(if has_below { lengths[below] } else { 0.0 }));
                line.set_height(pixels(if has_below { SPLITTER } else { 0.0 }));
            }
        }
        self.lengths.set(lengths);
        self.below.set(below);
        self.notes.set_is_visible(has_notes && !has_file);
        let below = file.unwrap_or_else(|| self.notes.clone().upcast());
        let children =
            [(&parts.list, side), (&parts.editor, Some(center)), (&parts.pane, pane), (&parts.notes, Some(below))];
        for (part, child) in children {
            let Some(part) = part else { continue };
            if part.child() != child {
                part.set_child(child);
            }
        }
    }

    /// Whether the keys are for the slide or for the slides.
    fn has_slide_focus(&self) -> bool {
        self.editor.is_keyboard_focus_within()
            || self.list.is_keyboard_focus_within()
            || self.sorter.is_keyboard_focus_within()
            || self.is_focused()
    }

    // Notes

    fn show_notes_text(&self) {
        let text = self.session().and_then(|session| {
            session.read(|editor| editor.slide().map(|slide| editor.notes_text(slide).replace('\u{B}', "\u{2028}")))
        });
        let text = text.unwrap_or_default();
        if self.notes.text().unwrap_or_default() != text {
            self.is_writing_notes.set(true);
            self.notes.set_text(Some(&text));
            self.is_writing_notes.set(false);
        }
    }

    fn write_notes(&self) {
        if self.is_writing_notes.get() || self.is_locked() {
            return;
        }
        let Some(session) = self.session() else { return };
        let text = self.notes.text().unwrap_or_default().replace("\r\n", "\n").replace('\u{2028}', "\u{B}");
        session.edit(|editor| {
            if let Some(slide) = editor.slide() {
                editor.set_notes_text(slide, &text);
            }
        });
    }

    // Status

    /// What the commands can do now; `None` without a session.
    pub fn status(&self) -> Option<EditorStatus> {
        EditorStatus::new(self)
    }

    /// Calls a handler when the [`status`](Self::status) may be another one: once after all that
    /// happened together.
    pub fn status_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        crate::util::subscribe(&self.status_handlers, Rc::new(handler))
    }

    pub(crate) fn post_status(&self) {
        if self.is_status_posted.replace(true) {
            return;
        }
        let weak = self.to_ref().downgrade();
        Dispatcher::ui_thread().post_local(
            move || {
                let Some(this) = weak.upgrade() else { return };
                this.is_status_posted.set(false);
                for (_, handler) in this.status_handlers.snapshot().iter() {
                    handler();
                }
            },
            DispatcherPriority::INPUT,
        );
    }

    /// Calls a handler before the editor runs a command, which can do it in another way. Commands
    /// for a slide show, for printing and for exporting are only there when something handles them.
    pub fn command_requested(&self, handler: impl Fn(&EditorRequest) + 'static) -> Subscription {
        crate::util::subscribe(&self.requests, Rc::new(handler))
    }

    /// Runs a command when it has something to do. Says whether it did.
    pub fn execute(&self, command: EditorCommand) -> bool {
        self.write_object();
        if !self.status().is_some_and(|status| status.is_enabled(command)) {
            return false;
        }
        let request = EditorRequest { command, is_handled: Cell::new(false) };
        for (_, handler) in self.requests.snapshot().iter() {
            handler(&request);
        }
        request.is_handled.get() || self.run(command)
    }
}

fn pixels(length: f64) -> GridLength {
    GridLength::new(length, GridUnitType::Pixel)
}

/// The width of the line between two parts.
const SPLITTER: f64 = 5.0;
