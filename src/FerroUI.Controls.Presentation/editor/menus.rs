//! The menus of the slide and of the list of slides.

use super::{EditorStatus, PresentationEditor};
use crate::commands::EditorCommand;
use crate::session::PresentationSession;
use crate::slide_list::{ListTarget, SlideList};
use crate::spelling::Misspelling;
use ferroui_base::{AnyValue, Point, Ref};
use ferroui_controls::{Control, MenuFlyout, MenuItem, MenuItemToggleType, Separator};
use ferroui_controls_office::OfficeIcon;
use ferroui_presentation::edit::DefaultKind;
use std::rc::Rc;

/// What an item of the menu of a wrong word does.
type ActOnWord = dyn Fn(&PresentationSession, &Misspelling) -> bool;

/// An item of a menu.
pub(crate) enum Entry {
    Command(EditorCommand),
    Menu(&'static str, Vec<Entry>),
    /// What a menu has beside the commands: a label, whether it is on, and what it does.
    Other(String, bool, Rc<dyn Fn(&PresentationEditor)>),
    Line,
}

impl From<EditorCommand> for Entry {
    fn from(command: EditorCommand) -> Self {
        Entry::Command(command)
    }
}

pub(crate) fn commands(commands: &[EditorCommand]) -> Vec<Entry> {
    commands.iter().copied().map(Entry::from).collect()
}

/// The ways to make one shape of several.
pub(crate) fn merge_menu() -> Vec<Entry> {
    use EditorCommand as C;
    commands(&[C::MergeUnion, C::MergeCombine, C::MergeFragment, C::MergeIntersect, C::MergeSubtract])
}

/// The ways to paste on a slide.
pub(crate) fn paste_menu() -> Vec<Entry> {
    use EditorCommand as C;
    commands(&[C::Paste, C::PasteSource, C::PastePicture, C::PasteText])
}

impl PresentationEditor {
    /// The items for some entries. A command that cannot be used now is grey.
    pub(crate) fn items(&self, entries: Vec<Entry>) -> Vec<Rc<dyn AnyValue>> {
        let Some(status) = self.status() else { return Vec::new() };
        let mut items: Vec<Rc<dyn AnyValue>> = Vec::new();
        for entry in entries {
            let item = MenuItem::new();
            match entry {
                Entry::Line => {
                    items.push(Rc::new(Separator::new()));
                    continue;
                }
                Entry::Command(command) => {
                    item.set_header(Some(Rc::new(command.label().to_owned())));
                    if let Some(icon) = command.icon().and_then(OfficeIcon::of) {
                        item.set_icon(Some(Rc::new(icon)));
                    }
                    item.set_is_enabled(status.is_enabled(command));
                    item.set_input_gesture(command.gestures().into_iter().next());
                    if EditorStatus::is_toggle(command) {
                        item.set_toggle_type(MenuItemToggleType::CheckBox);
                        item.set_is_checked(status.is_checked(command));
                    }
                    let weak = self.to_ref().downgrade();
                    item.click(move |_, _| {
                        if let Some(this) = weak.upgrade() {
                            this.execute(command);
                        }
                    });
                }
                Entry::Menu(name, entries) => {
                    item.set_header(Some(Rc::new(name.to_owned())));
                    for child in self.items(entries) {
                        item.items().add(Some(child));
                    }
                }
                Entry::Other(name, is_on, run) => {
                    item.set_header(Some(Rc::new(name)));
                    if is_on {
                        item.set_toggle_type(MenuItemToggleType::CheckBox);
                        item.set_is_checked(true);
                    }
                    let weak = self.to_ref().downgrade();
                    item.click(move |_, _| {
                        if let Some(this) = weak.upgrade() {
                            run(&this);
                        }
                    });
                }
            }
            items.push(Rc::new(item));
        }
        items
    }

    fn show_menu(&self, entries: Vec<Entry>, target: &Control) {
        let flyout = MenuFlyout::new();
        for item in self.items(entries) {
            flyout.items().add(Some(item));
        }
        flyout.show_at_with(target, true);
    }

    /// The entries for what is selected on the slide.
    pub(crate) fn canvas_menu(&self) -> Vec<Entry> {
        use EditorCommand as C;
        let Some(status) = self.status() else { return Vec::new() };
        if status.is_editing_points {
            return self.node_menu();
        }
        let mut menu = self.spelling_menu();
        menu.extend(commands(&[C::Cut, C::Copy]));
        menu.push(Entry::Menu("Paste Options", paste_menu()));
        menu.push(Entry::Line);
        if status.shapes.is_empty() {
            menu.push(Entry::Menu("Layout", self.layout_menu()));
            menu.extend(commands(&[C::NewSlide, C::ResetSlide]));
            menu.push(Entry::Line);
            let guides = vec![C::AddVerticalGuide.into(), C::AddHorizontalGuide.into(), Entry::Line];
            let guides = guides.into_iter().chain(commands(&[C::ShowGuides, C::SmartGuides]));
            menu.push(Entry::Menu("Guides", guides.collect()));
            menu.extend(commands(&[C::ShowGridlines, C::ShowRulers]));
            menu.push(Entry::Line);
            menu.extend(commands(&[C::NewComment, C::FormatPane]));
            return menu;
        }
        if status.table.is_some() {
            menu.push(Entry::Menu(
                "Insert",
                commands(&[C::InsertRowAbove, C::InsertRowBelow, C::InsertColumnLeft, C::InsertColumnRight]),
            ));
            menu.push(Entry::Menu("Delete", commands(&[C::DeleteRows, C::DeleteColumns, C::DeleteTable])));
            menu.push(Entry::Menu("Select", commands(&[C::SelectTable, C::SelectRow, C::SelectColumn])));
            menu.extend(commands(&[C::MergeCells, C::SplitCells, C::DistributeRows, C::DistributeColumns]));
            menu.push(Entry::Line);
        }
        if let Some(equation) = status.equation {
            menu.extend(commands(&[C::EquationProfessional, C::EquationLinear, C::EquationLatex]));
            menu.push(Entry::Line);
            menu.extend(commands(&[C::EquationText, C::EquationDisplay]));
            if equation.is_display {
                menu.push(Entry::Menu(
                    "Justification",
                    commands(&[C::AlignTextLeft, C::AlignTextCenter, C::AlignTextRight]),
                ));
            }
            if equation.is_in_grid {
                let rows = commands(&[C::EquationRowAbove, C::EquationRowBelow]).into_iter();
                let columns = commands(&[C::EquationColumnLeft, C::EquationColumnRight]);
                menu.push(Entry::Menu("Insert", rows.chain(columns).collect()));
                menu.push(Entry::Menu("Delete", commands(&[C::DeleteEquationRow, C::DeleteEquationColumn])));
            }
            menu.push(Entry::Line);
            menu.extend(commands(&[C::Bold, C::Italic, C::FormatPane]));
            return menu;
        }
        if status.chart.is_some() {
            menu.extend(crate::flyouts::chart_menu(self));
            menu.extend(commands(&[C::BringToFront, C::SendToBack, C::ExportSelection]));
            menu.push(Entry::Line);
            menu.extend(commands(&[C::NewComment, C::FormatPane]));
            return menu;
        }
        if status.diagram.is_some() {
            menu.extend(crate::flyouts::diagram_menu(self));
        }
        if status.is_in_text {
            let direction = commands(&[C::LeftToRight, C::RightToLeft]);
            menu.extend(commands(&[C::Bold, C::Italic, C::Underline]));
            menu.push(Entry::Menu(
                "Align",
                commands(&[C::AlignTextLeft, C::AlignTextCenter, C::AlignTextRight, C::JustifyText]),
            ));
            menu.extend(commands(&[C::Bullets, C::Numbering, C::IncreaseIndent, C::DecreaseIndent]));
            menu.extend(commands(&[C::FontOptions, C::ParagraphOptions]));
            menu.push(Entry::Menu("Text Direction", direction));
            menu.push(Entry::Line);
        } else {
            menu.push(Entry::Menu("Group", commands(&[C::Group, C::Ungroup, C::Regroup])));
            menu.push(Entry::Menu("Bring to Front", commands(&[C::BringToFront, C::BringForward])));
            menu.push(Entry::Menu("Send to Back", commands(&[C::SendToBack, C::SendBackward])));
            if status.shapes.len() > 1 {
                let mut align = commands(&[C::AlignLeft, C::AlignCenter, C::AlignRight]);
                align.push(Entry::Line);
                align.extend(commands(&[C::AlignTop, C::AlignMiddle, C::AlignBottom]));
                align.push(Entry::Line);
                align.extend(commands(&[C::DistributeHorizontally, C::DistributeVertically, C::AlignToSlide]));
                menu.push(Entry::Menu("Align", align));
            }
            if status.can_merge_shapes {
                menu.push(Entry::Menu("Merge Shapes", merge_menu()));
            }
            menu.push(Entry::Line);
            if status.can_edit_points && !status.has_pictures() {
                menu.extend([C::EditPoints.into(), Entry::Line]);
            }
            if status.can_reroute {
                menu.extend([C::RerouteConnectors.into(), Entry::Line]);
            }
            if status.has_pictures() {
                menu.extend(commands(&[C::Crop, C::ChangePicture, C::ResetPicture, C::ResetPictureSize]));
                menu.extend(commands(&[C::SetTransparentColor, C::CompressPictures]));
                menu.push(Entry::Line);
            }
            if status.slide_zoom.is_some() {
                menu.extend(commands(&[C::ReturnToZoom, C::ZoomTransition, C::ZoomBackground, C::ResetZoomPicture]));
                menu.push(Entry::Line);
            }
            if status.object.is_some() {
                if status.can_edit_object {
                    menu.push(C::EditObject.into());
                }
                menu.extend([C::SaveObject.into(), C::ReplaceObject.into(), Entry::Line]);
            }
            if status.media.is_some() {
                menu.extend([C::PlayMedia.into(), Entry::Menu("Start", crate::flyouts::media_starts(self))]);
                menu.extend([C::TrimMedia.into(), C::AddBookmark.into(), Entry::Line]);
            }
            menu.extend(commands(&[C::LockShape, C::HideShape, C::ExportSelection]));
            let default = status.default_kind.filter(|_| status.is_enabled(C::SetAsDefault)).map(|kind| match kind {
                DefaultKind::Shape => "Set as Default Shape",
                DefaultKind::Line => "Set as Default Line",
                DefaultKind::TextBox => "Set as Default Text Box",
            });
            if let Some(name) = default {
                let run: Rc<dyn Fn(&Self)> = Rc::new(|this: &Self| {
                    this.execute(C::SetAsDefault);
                });
                menu.push(Entry::Other(name.to_owned(), false, run));
            }
            menu.push(Entry::Line);
        }
        menu.push(C::InsertLink.into());
        if status.has_link {
            menu.extend(commands(&[C::OpenLink, C::RemoveLink]));
        }
        if !status.is_in_text {
            menu.extend(commands(&[C::HoverAction, C::AltText, C::SizeOptions]));
        }
        menu.extend(commands(&[C::NewComment, C::FormatPane]));
        menu
    }

    /// What can be done with a wrong word at the caret.
    fn spelling_menu(&self) -> Vec<Entry> {
        let found = self.session().filter(|_| !self.is_locked()).and_then(|session| {
            let found = session.misspelling_at_caret()?;
            Some((session, found))
        });
        let Some((session, found)) = found else { return Vec::new() };
        let entry = |name: &str, act: Rc<ActOnWord>| {
            let found = found.clone();
            let run: Rc<dyn Fn(&Self)> = Rc::new(move |this: &Self| {
                if let Some(session) = this.session() {
                    act(&session, &found);
                }
            });
            Entry::Other(name.to_owned(), false, run)
        };
        let mut menu = Vec::new();
        if found.is_repeated {
            menu.push(entry("Delete Repeated Word", Rc::new(|session, found| session.correct(found, None))));
        } else {
            for word in session.suggestions(&found).into_iter().take(5) {
                let with = word.clone();
                menu.push(entry(&word, Rc::new(move |session, found| session.correct(found, Some(&with)))));
            }
            if !menu.is_empty() {
                menu.push(Entry::Line);
            }
        }
        menu.push(entry("Ignore", Rc::new(|session, found| session.ignore_once(found))));
        if !found.is_repeated {
            menu.push(entry("Ignore All", Rc::new(|session, found| session.ignore_word(&found.word))));
            menu.push(entry("Add to Dictionary", Rc::new(|session, found| session.add_word(&found.word))));
        }
        menu.extend([EditorCommand::Spelling.into(), Entry::Line]);
        menu
    }

    /// What can be done with a point of a shape, or a line between two.
    fn node_menu(&self) -> Vec<Entry> {
        let commands = self.slide_editor().canvas().node_commands().into_iter();
        let entries = commands.map(|(command, is_on)| {
            let run: Rc<dyn Fn(&Self)> = Rc::new(move |this: &Self| {
                this.slide_editor().canvas().run_node_command(command);
            });
            Entry::Other(command.label().to_owned(), is_on, run)
        });
        entries.collect()
    }

    /// The layouts of the presentation, with the one of the slide on.
    fn layout_menu(&self) -> Vec<Entry> {
        let Some(session) = self.session() else { return Vec::new() };
        let current = self.status().and_then(|status| status.layout);
        session.read(|editor| {
            let document = editor.document();
            let mut entries = Vec::new();
            for number in 0..document.master_count() {
                if number > 0 {
                    entries.push(Entry::Line);
                }
                for layout in 0..document.layout_count(number) {
                    let Some(sheet) = document.layout(number, layout) else { continue };
                    let run: Rc<dyn Fn(&Self)> = Rc::new(move |this: &Self| {
                        if let Some(session) = this.session() {
                            session.edit(|editor| editor.set_layout(number, layout));
                        }
                    });
                    entries.push(Entry::Other(sheet.name.to_string(), current == Some((number, layout)), run));
                }
            }
            entries
        })
    }

    pub(super) fn show_canvas_menu(&self, _at: Point) {
        let canvas = self.canvas();
        self.show_menu(self.canvas_menu(), &canvas);
    }

    /// The entries for a place of the list of slides.
    pub(crate) fn list_menu(&self, target: &ListTarget) -> Vec<Entry> {
        use EditorCommand as C;
        match *target {
            ListTarget::Slides => {
                let mut menu = commands(&[C::CutSlide, C::CopySlide]);
                menu.push(Entry::Menu("Paste Options", commands(&[C::Paste, C::PasteSource])));
                menu.push(Entry::Line);
                menu.extend(commands(&[C::NewSlide, C::DuplicateSlide, C::DeleteSlide]));
                menu.push(C::AddSection.into());
                menu.push(Entry::Line);
                menu.push(Entry::Menu("Layout", self.layout_menu()));
                menu.extend(commands(&[C::ResetSlide, C::FormatPane]));
                menu.push(Entry::Line);
                menu.push(C::HideSlide.into());
                menu
            }
            ListTarget::Section(section) => {
                let rename: Rc<dyn Fn(&Self)> = Rc::new(move |this: &Self| {
                    this.ask_for_section(Some(section));
                });
                let mut menu = vec![Entry::Other("Rename Section…".to_owned(), false, rename), Entry::Line];
                menu.extend(commands(&[C::RemoveSection, C::RemoveSectionWithSlides, C::RemoveAllSections]));
                menu.push(Entry::Line);
                menu.extend(commands(&[C::MoveSectionUp, C::MoveSectionDown]));
                menu.push(Entry::Line);
                menu.extend(commands(&[C::CollapseSections, C::ExpandSections]));
                menu
            }
            ListTarget::Masters => {
                let mut menu = commands(&[C::InsertMaster, C::InsertLayout]);
                menu.push(Entry::Line);
                menu.extend(commands(&[C::DuplicateLayout, C::DeleteLayout, C::RenameLayout, C::PreserveMaster]));
                menu.push(Entry::Line);
                menu.extend(commands(&[C::HideBackgroundGraphics, C::FormatPane, C::CloseMaster]));
                menu
            }
        }
    }

    pub(super) fn show_list_menu(&self, list: &Ref<SlideList>, target: ListTarget, _at: Point) {
        self.show_menu(self.list_menu(&target), list);
    }
}
