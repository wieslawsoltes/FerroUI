//! The window with the code of a module.

use super::commands::CODE_MENU;
use super::files::{CodeFile, Mark, OpenProject};
use super::paint::{Flaw, MarkMargin, Paint, Palette};
use super::projects::fill_menu;
use super::{CodeOptions, VisualBasicEditor};
use crate::style::{themed, Role};
use ferroui_base::input::{InputElement, Key};
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::media::FontFamily;
use ferroui_base::reactive::Subscription;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{AnyValue, IntoRef, ObjectType, Ref, Thickness, Upcast};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{ComboBox, ContextMenu, Control, Dock, DockPanel, Grid};
use ferroui_edit::core::folding::NewFolding;
use ferroui_edit::{CompletionWindow, InsightWindow, TextArea, TextEditor};
use ferroui_visualbasic_compiler::{EventSource, Problem};
use ferroui_visualbasic_syntax::{arrange_line, tokens, Keyword, ProcedureKind, Span, TokenKind};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::{Rc, Weak};

/// The names of the first entries of the lists above the code.
const GENERAL: &str = "(General)";
const DECLARATIONS: &str = "(Declarations)";

/// A procedure of the module, for the lists above the code.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    name: Rc<str>,
    kind: ProcedureKind,
    span: Span,
}

/// The code of a module with the lists of its objects and procedures.
pub(super) struct CodeWindow {
    own: Weak<CodeWindow>,
    pub owner: Weak<VisualBasicEditor>,
    pub project: Weak<OpenProject>,
    pub file: Rc<CodeFile>,
    view: Ref<DockPanel>,
    pub editor: Ref<TextEditor>,
    objects: Ref<ComboBox>,
    procedures: Ref<ComboBox>,
    margin: RefCell<Option<Ref<MarkMargin>>>,
    pub paint: Rc<Paint>,
    /// The line with the caret, from 1.
    line: Cell<usize>,
    /// The line with the caret was changed since the caret came to it.
    is_edited: Cell<bool>,
    /// What the lists show.
    entries: RefCell<Vec<Entry>>,
    sources: RefCell<Vec<EventSource>>,
    /// The revisions of the text and of the project that the lists and the mistakes are from.
    seen: Cell<Option<(u64, u64)>>,
    /// The lists are filled, and do not say what the user wants.
    is_filling: Cell<bool>,
    pub(super) completion: RefCell<Option<Ref<CompletionWindow>>>,
    pub(super) insight: RefCell<Option<Ref<InsightWindow>>>,
    /// The mistake that the program had at a place, while the user looks at it.
    subscriptions: RefCell<Vec<Subscription>>,
}

fn list_of(name: &str) -> Ref<ComboBox> {
    let list = ComboBox::new();
    list.set_horizontal_alignment(HorizontalAlignment::Stretch);
    list.set_padding(Thickness::new(8.0, 2.0, 4.0, 2.0));
    list.set_min_height(26.0);
    AutomationProperties::set_name(&list, Some(name));
    list
}

impl CodeWindow {
    pub fn new(owner: &Rc<VisualBasicEditor>, project: &Rc<OpenProject>, file: &Rc<CodeFile>) -> Rc<Self> {
        let this = Rc::new_cyclic(|own| Self {
            own: own.clone(),
            owner: Rc::downgrade(owner),
            project: Rc::downgrade(project),
            file: file.clone(),
            view: DockPanel::new(),
            editor: TextEditor::new(),
            objects: list_of("Object"),
            procedures: list_of("Procedure"),
            margin: RefCell::default(),
            paint: Paint::new(file),
            line: Cell::new(1),
            is_edited: Cell::new(false),
            entries: RefCell::default(),
            sources: RefCell::default(),
            seen: Cell::new(None),
            is_filling: Cell::new(false),
            completion: RefCell::default(),
            insight: RefCell::default(),
            subscriptions: RefCell::default(),
        });
        this.build(owner);
        this
    }

    fn build(self: &Rc<Self>, owner: &Rc<VisualBasicEditor>) {
        let lists = Grid::new();
        lists.set_column_definitions("* *".parse().unwrap_or_default());
        lists.set_column_spacing(4.0);
        lists.set_margin(Thickness::new(4.0, 4.0, 4.0, 4.0));
        Grid::set_column(&self.procedures, 1);
        lists.children().add(self.objects.clone());
        lists.children().add(self.procedures.clone());
        DockPanel::set_dock(&lists, Dock::Top);
        self.view.children().add(lists);
        self.view.children().add(self.editor.clone());

        self.editor.set_document(self.file.document.clone());
        self.editor.set_padding(Thickness::new(4.0, 2.0, 0.0, 2.0));
        AutomationProperties::set_name(&self.editor, Some(&format!("Code of {}", self.file.name())));
        self.paint.attach(&self.editor);
        let own = self.own.clone();
        let margin = MarkMargin::attach(&self.editor, &self.paint, move |line| {
            if let Some(this) = own.upgrade() {
                this.toggle_breakpoint(line);
            }
        });
        *self.margin.borrow_mut() = Some(margin);
        self.editor.install_folding();
        self.area().set_right_click_moves_caret(true);
        let menu = ContextMenu::new();
        let (own, shown) = (self.owner.clone(), menu.downgrade());
        menu.opening(move |_| {
            if let (Some(editor), Some(menu)) = (own.upgrade(), shown.upgrade()) {
                fill_menu(&editor, &menu, CODE_MENU);
            }
        })
        .detach();
        self.editor.set_context_menu(Some(menu));
        self.take_options(&owner.options());
        let own = self.own.clone();
        themed(&self.editor, move |editor| {
            editor.set_background(Some(Role::Background.of(editor)));
            editor.set_foreground(Some(Role::Text.of(editor)));
            editor.set_line_numbers_foreground(Some(Role::Muted.of(editor)));
            if let Some(this) = own.upgrade() {
                let is_dark = editor.actual_theme_variant().is_some_and(|theme| theme == ThemeVariant::dark());
                *this.paint.palette.borrow_mut() = Palette::new(is_dark);
                editor.text_area().redraw();
            }
        });

        let own = self.own.clone();
        let moved = self.editor.caret_position_changed(move || {
            if let Some(this) = own.upgrade() {
                this.caret_moved();
            }
        });
        self.subscriptions.borrow_mut().push(moved);
        let own = self.own.clone();
        let changed = self.file.document.text_changed(move || {
            if let Some(this) = own.upgrade() {
                this.is_edited.set(true);
                if let Some(owner) = this.owner.upgrade() {
                    owner.text_changed(&this);
                }
            }
        });
        // Document subscriptions end when they are dropped, so the editor control keeps this one.
        let kept = RefCell::new(Some(changed));
        self.editor.detached_from_logical_tree(move |_| _ = &kept).detach();

        let on = |run: fn(&Rc<Self>)| {
            let own = self.own.clone();
            move || {
                if let Some(this) = own.upgrade().filter(|this| !this.is_filling.get()) {
                    run(&this);
                }
            }
        };
        self.objects.selection_changed({
            let run = on(Self::choose_object);
            move |_, _| run()
        });
        self.procedures.selection_changed({
            let run = on(Self::choose_procedure);
            move |_, _| run()
        });
        self.attach_help();
        self.refresh();
    }

    /// The control.
    pub fn control(&self) -> Ref<Control> {
        (&self.view).into_ref()
    }

    pub fn area(&self) -> Ref<TextArea> {
        self.editor.text_area()
    }

    pub fn take_options(&self, options: &CodeOptions) {
        self.editor.set_font_family(FontFamily::new(&options.font));
        self.editor.set_font_size(options.font_size);
        self.editor.set_show_line_numbers(options.shows_line_numbers);
        let mut own = self.editor.options();
        own.indentation_size = options.tab_width;
        own.convert_tabs_to_spaces = true;
        "\n".clone_into(&mut own.newline);
        own.enable_hyperlinks = false;
        own.enable_email_hyperlinks = false;
        own.auto_indent_on_paste = false;
        self.editor.set_options(own);
        self.fill_separators();
        self.area().redraw();
    }

    /// The caret in units of the editor, and in bytes.
    pub fn caret(&self) -> (usize, u32) {
        let caret = self.editor.caret_offset();
        (caret, self.file.text().byte_of(caret) as u32)
    }

    /// The line with the caret, from 1.
    pub fn line(&self) -> usize {
        self.line_at(self.editor.caret_offset())
    }

    fn line_at(&self, offset: usize) -> usize {
        self.file.document.get_line_by_offset(offset).map_or(1, |line| line.line_number)
    }

    pub fn focus(&self) {
        focus(&self.area());
    }

    /// Selects a piece of the code, in units of the editor, and shows it.
    pub fn select(&self, place: Range<usize>) {
        let most = self.file.document.text_length();
        let (start, end) = (place.start.min(most), place.end.min(most));
        _ = self.editor.select(start, end - start);
        self.show_caret();
    }

    /// Puts the caret at a place and shows it.
    pub fn go_to(&self, offset: usize) {
        _ = self.editor.set_caret_offset(offset.min(self.file.document.text_length()));
        self.show_caret();
    }

    fn show_caret(&self) {
        self.area().bring_caret_into_view();
        // A window that was just opened has its size later.
        let area = self.area().downgrade();
        Dispatcher::ui_thread().post_local(
            move || {
                if let Some(area) = area.upgrade() {
                    area.bring_caret_into_view();
                }
            },
            DispatcherPriority::LOADED,
        );
    }

    /// Shows a piece of the source, in bytes.
    pub fn show_span(&self, span: Span) {
        self.select(self.file.text().range_of(span));
    }

    // ----- The caret and the lines -----

    fn caret_moved(self: &Rc<Self>) {
        let line = self.line();
        let last = self.line.replace(line);
        if last != line {
            self.paint.own_line.set(line);
            let was_edited = self.is_edited.replace(false);
            if !self.paint.flaws.borrow().is_empty() {
                self.area().redraw();
            }
            if was_edited {
                self.later(move |this| this.leave(last));
            }
        }
        self.show_place();
        self.follow_signature();
        if let Some(owner) = self.owner.upgrade() {
            owner.caret_moved(self);
        }
    }

    /// Does something after what the user does now.
    pub fn later(&self, work: impl FnOnce(&Rc<Self>) + 'static) {
        let own = self.own.clone();
        let run = move || {
            if let Some(this) = own.upgrade() {
                work(&this);
            }
        };
        Dispatcher::ui_thread().post_local(run, DispatcherPriority::NORMAL);
    }

    fn text_of_line(&self, line: usize) -> Option<(usize, String)> {
        let line = self.file.document.get_line_by_number(line).ok()?;
        Some((line.offset, self.file.document.get_text(line.offset, line.length).ok()?))
    }

    /// Writes a line that the user is done with in the usual way, and ends a procedure that was
    /// begun.
    fn leave(self: &Rc<Self>, line: usize) {
        if self.editor.is_read_only() {
            return;
        }
        let Some(project) = self.project.upgrade() else { return };
        let Some((offset, text)) = self.text_of_line(line) else { return };
        let compilation = project.compilation();
        let index = self.file.index();
        let source = self.file.text();
        let place = source.byte_of(offset) as u32;
        let end = place + text.len() as u32;
        let is_own =
            |problem: &&Problem| Some(problem.module) == index && problem.span.start >= place && problem.span.start <= end;
        let is_right = !compilation.problems.iter().filter(is_own).any(is_syntax);
        // The caret keeps its place, which is in another line.
        let caret = self.file.document.get_location(self.editor.caret_offset()).ok().filter(|own| own.line != line);
        let update = self.file.document.begin_continued_update();
        if is_right {
            let new = arrange_line(&text, &|name| compilation.spelling(name));
            if new != text && !is_in_continuation(&source.text, place as usize) {
                let old = text.encode_utf16().count();
                _ = self.file.document.replace(offset, old, &new);
            }
        }
        if let Some(close) = self.end_of_procedure(line) {
            let next = self.file.document.get_line_by_number(line + 1).ok();
            match next {
                Some(next) if self.line() == line + 1 => {
                    _ = self.file.document.insert(next.end_offset(), &format!("\n{close}"));
                }
                _ => {}
            }
        }
        drop(update);
        // A line that is added at the caret pushes it.
        let caret = caret.and_then(|own| self.file.document.get_offset_at(own.line, own.column).ok());
        if let Some(caret) = caret.filter(|own| *own != self.editor.caret_offset()) {
            _ = self.editor.set_caret_offset(caret);
        }
        self.is_edited.set(false);
        let has_option = self.owner.upgrade().is_some_and(|owner| owner.options().checks_syntax);
        if has_option && !is_right {
            if let (Some(owner), Some(problem)) = (self.owner.upgrade(), compilation.problems.iter().find(is_own)) {
                owner.tell(&format!("Compile error:\n\n{}", problem.message));
            }
        }
    }

    /// The line that ends the procedure whose first line this is, when there is none yet. The
    /// parentheses of a procedure without parameters are added as well.
    fn end_of_procedure(&self, line: usize) -> Option<String> {
        let (offset, text) = self.text_of_line(line)?;
        let header = header_of(&text)?;
        let count = self.file.document.line_count();
        for next in line + 1..=count {
            let (_, text) = self.text_of_line(next)?;
            if ends_procedure(&text) {
                return None;
            }
            if header_of(&text).is_some() {
                break;
            }
        }
        if !text.contains('(') && !text.trim_end().ends_with('_') {
            let end = text.trim_end().encode_utf16().count();
            _ = self.file.document.insert(offset + end, "()");
        }
        Some(format!("End {}", header.text()))
    }

    // ----- What the compiler knows -----

    /// Takes the mistakes, the lists and the folds from the code as it is now.
    pub fn refresh(self: &Rc<Self>) {
        let Some(project) = self.project.upgrade() else { return };
        let Some(index) = self.file.index() else { return };
        let compilation = project.compilation();
        let text = self.file.text();
        let flaw = |problem: &Problem| Flaw {
            place: text.range_of(problem.span),
            text: problem.message.clone(),
            is_warning: problem.is_warning,
            is_syntax: is_syntax(problem),
        };
        let flaws: Vec<Flaw> = compilation.problems.iter().filter(|own| own.module == index).map(flaw).collect();
        let is_same = *self.paint.flaws.borrow() == flaws;
        *self.paint.flaws.borrow_mut() = flaws;
        if !is_same {
            self.area().redraw();
        }
        let now = Some((self.file.revision(), self.file.macros.revision()));
        if self.seen.replace(now) != now {
            let entry = |(name, kind, span)| Entry { name, kind, span };
            *self.entries.borrow_mut() = compilation.procedures_of(index).into_iter().map(entry).collect();
            *self.sources.borrow_mut() = compilation.event_sources(index);
            self.fill_separators();
            self.fill_foldings();
            self.show_place();
        }
    }

    /// The lines where a procedure begins, with the comments right above it.
    fn fill_separators(&self) {
        let has_lines = self.owner.upgrade().is_some_and(|owner| owner.options().separates_procedures);
        let mut lines = Vec::new();
        if has_lines {
            let text = self.file.text();
            for entry in self.entries.borrow().iter() {
                let mut line = text.line_at(entry.span.start as usize);
                while line > 1 && text.text[text.line(line - 1)].trim_start().starts_with('\'') {
                    line -= 1;
                }
                if line > 1 {
                    lines.push(line);
                }
            }
        }
        *self.paint.separators.borrow_mut() = lines;
        self.area().invalidate_layer(ferroui_edit::KnownLayer::Background);
    }

    fn fill_foldings(&self) {
        let Some(manager) = self.editor.folding_manager() else { return };
        let text = self.file.text();
        let fold = |entry: &Entry| {
            let (start, end) = (entry.span.start as usize, (entry.span.end as usize).min(text.text.len()));
            let first = text.line(text.line_at(start));
            let source = text.text.get(first.end..end)?;
            let end = first.end + source.trim_end().len();
            (source.trim_end().contains('\n')).then(|| {
                let mut fold = NewFolding::new(text.offset_of(first.end), text.offset_of(end));
                fold.name = Some(" …".into());
                fold
            })
        };
        let folds: Vec<NewFolding> = self.entries.borrow().iter().filter_map(fold).collect();
        _ = manager.update_foldings(&folds, None);
    }

    /// The procedure at a place in bytes.
    fn entry_at(&self, place: u32) -> Option<Entry> {
        let entries = self.entries.borrow();
        entries.iter().find(|entry| entry.span.start <= place && place <= entry.span.end).cloned()
    }

    /// The name of the procedure with the caret.
    pub fn procedure(&self) -> Option<Rc<str>> {
        self.entry_at(self.caret().1).map(|entry| entry.name)
    }

    /// The place of a procedure in units of the editor.
    pub fn place_of(&self, name: &str) -> Option<Range<usize>> {
        let entries = self.entries.borrow();
        let entry = entries.iter().find(|entry| entry.name.eq_ignore_ascii_case(name))?;
        Some(self.file.text().range_of(entry.span))
    }

    /// The object that a procedure belongs to as the list shows it, with its event.
    fn handler_of(&self, name: &str) -> Option<(usize, usize)> {
        let sources = self.sources.borrow();
        sources.iter().enumerate().find_map(|(at, source)| {
            let event = name.get(source.name.len()..)?.strip_prefix('_')?;
            let is_own = name[..source.name.len()].eq_ignore_ascii_case(&source.name);
            let handler = source.handlers.iter().position(|own| own.name.eq_ignore_ascii_case(event))?;
            is_own.then_some((at, handler))
        })
    }

    /// Shows the object and the procedure with the caret in the lists.
    fn show_place(&self) {
        let entry = self.entry_at(self.caret().1);
        let handler = entry.as_ref().and_then(|entry| self.handler_of(&entry.name));
        let object = handler.map_or(0, |(at, _)| at + 1);
        let was_filling = self.is_filling.replace(true);
        let mut objects = vec![GENERAL.to_owned()];
        objects.extend(self.sources.borrow().iter().map(|source| source.name.to_string()));
        fill(&self.objects, &objects, object);
        let (names, at) = self.procedures_of(object, entry.as_ref().map(|entry| &*entry.name));
        fill(&self.procedures, &names, at);
        self.is_filling.set(was_filling);
    }

    /// The names in the second list for an object of the first one, and the place of one of them.
    fn procedures_of(&self, object: usize, current: Option<&str>) -> (Vec<String>, usize) {
        let sources = self.sources.borrow();
        if let Some(source) = object.checked_sub(1).and_then(|at| sources.get(at)) {
            let names = source.handlers.iter().map(|own| own.name.to_string()).collect();
            let event = current.and_then(|name| name.get(source.name.len() + 1..));
            let at = event.and_then(|event| source.handlers.iter().position(|own| own.name.eq_ignore_ascii_case(event)));
            return (names, at.unwrap_or(usize::MAX));
        }
        let entries = self.entries.borrow();
        let mut names: Vec<String> = entries
            .iter()
            .filter(|entry| self.handler_of_source(&sources, &entry.name).is_none())
            .map(|entry| shown_name(entry, &entries))
            .collect();
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup();
        names.insert(0, DECLARATIONS.to_owned());
        let current =
            current.and_then(|name| entries.iter().find(|entry| &*entry.name == name)).map(|entry| shown_name(entry, &entries));
        let at = current.map_or(0, |current| names.iter().position(|name| *name == current).unwrap_or(0));
        (names, at)
    }

    fn handler_of_source(&self, sources: &[EventSource], name: &str) -> Option<()> {
        sources.iter().find_map(|source| {
            let event = name.get(source.name.len()..)?.strip_prefix('_')?;
            let is_own = name[..source.name.len()].eq_ignore_ascii_case(&source.name);
            (is_own && source.handlers.iter().any(|own| own.name.eq_ignore_ascii_case(event))).then_some(())
        })
    }

    /// The user chose an object: its usual event is shown, which is made where there is none.
    fn choose_object(self: &Rc<Self>) {
        let object = usize::try_from(self.objects.selected_index()).unwrap_or(0);
        if object == 0 {
            self.go_to(0);
            return self.focus();
        }
        let usual = {
            let sources = self.sources.borrow();
            let Some(source) = sources.get(object - 1) else { return };
            let there = source.handlers.iter().position(|handler| handler.place.is_some());
            there.unwrap_or_else(|| usual_event(source))
        };
        self.show_handler(object - 1, usual);
    }

    /// Shows the procedure for an event of an object, or for the usual one if it has no such event.
    pub fn show_event(self: &Rc<Self>, object: &str, event: &str) {
        let found = {
            let sources = self.sources.borrow();
            sources.iter().position(|own| own.name.eq_ignore_ascii_case(object)).map(|at| {
                let handler = sources[at].handlers.iter().position(|own| own.name.eq_ignore_ascii_case(event));
                (at, handler.unwrap_or_else(|| usual_event(&sources[at])))
            })
        };
        if let Some((source, handler)) = found {
            self.show_handler(source, handler);
        }
    }

    fn choose_procedure(self: &Rc<Self>) {
        let object = usize::try_from(self.objects.selected_index()).unwrap_or(0);
        let Ok(at) = usize::try_from(self.procedures.selected_index()) else { return };
        if object > 0 {
            return self.show_handler(object - 1, at);
        }
        let name = self.procedures_of(0, None).0.get(at).cloned().unwrap_or_default();
        let place = {
            let entries = self.entries.borrow();
            entries.iter().find(|entry| shown_name(entry, &entries) == name).map(|entry| entry.span)
        };
        match place {
            Some(span) => self.show_procedure(span),
            None => self.go_to(0),
        }
        self.focus();
    }

    /// Puts the caret into the first statement of a procedure.
    pub fn show_procedure(&self, span: Span) {
        let text = self.file.text();
        let first = text.line(text.line_at(span.start as usize));
        let next = (first.end + 1).min(text.text.len());
        let blank = text.text[next..].len() - text.text[next..].trim_start_matches([' ', '\t']).len();
        self.go_to(text.offset_of(next + blank));
    }

    /// Shows the procedure for an event, and writes one when there is none.
    fn show_handler(self: &Rc<Self>, source: usize, handler: usize) {
        let handler = self.sources.borrow().get(source).and_then(|source| source.handlers.get(handler).cloned());
        let Some(handler) = handler else { return };
        match handler.place {
            Some(span) => self.show_procedure(span),
            None if self.editor.is_read_only() => {}
            None => {
                let text = self.file.text();
                let has_room = text.text.is_empty() || text.text.ends_with("\n\n");
                let room = match (has_room, text.text.ends_with('\n')) {
                    (true, _) => "",
                    (_, true) => "\n",
                    _ => "\n\n",
                };
                let at = self.file.document.text_length();
                if self.file.document.insert(at, &format!("{room}{}", handler.text)).is_ok() {
                    self.refresh();
                    let start = at + room.len();
                    let first = self.file.document.get_line_by_offset(start).map_or(start, |line| line.end_offset() + 1);
                    self.go_to(first);
                }
            }
        }
        self.focus();
    }

    // ----- Marks -----

    /// Sets a breakpoint at a line, or takes it away.
    pub fn toggle_breakpoint(self: &Rc<Self>, line: usize) {
        let Some(owner) = self.owner.upgrade() else { return };
        let is_set = self.file.has_mark(Mark::Breakpoint, line);
        if !is_set && self.statement_on(line).is_none() {
            return owner.tell("A breakpoint can only be at a line with a statement that runs.");
        }
        self.file.set_mark(Mark::Breakpoint, line, !is_set);
        owner.breakpoints_changed(&self.file.macros);
        self.redraw_marks();
    }

    pub fn toggle_bookmark(&self) {
        let line = self.line();
        self.file.set_mark(Mark::Bookmark, line, !self.file.has_mark(Mark::Bookmark, line));
        self.redraw_marks();
    }

    /// Draws the marks again.
    pub fn redraw_marks(&self) {
        if let Some(margin) = &*self.margin.borrow() {
            margin.invalidate_visual();
        }
        self.area().invalidate_layer(ferroui_edit::KnownLayer::Background);
    }

    /// The first statement that begins in a line, as the program has it: its procedure and its
    /// place in the source.
    pub fn statement_on(&self, line: usize) -> Option<(u16, u32)> {
        let compilation = self.project.upgrade()?.compilation();
        let index = self.file.index()?;
        statement_on(&compilation.program, index, &self.file.text().line_span(line))
    }

    // ----- Edits -----

    /// Writes an apostrophe before the selected lines, or takes it away.
    pub fn comment(&self, is_comment: bool) {
        let selection = self.editor.selection().primary();
        let (first, last) = (self.line_at(selection.start_offset()), self.line_at(selection.end_offset()));
        // A selection up to the start of a line does not have the line.
        let ends_before =
            last > first && self.file.document.get_line_by_number(last).is_ok_and(|line| line.offset == selection.end_offset());
        let last = if ends_before { last - 1 } else { last };
        let Ok(update) = self.file.document.begin_update() else { return };
        for line in first..=last {
            let Some((offset, text)) = self.text_of_line(line) else { continue };
            let blank = text.len() - text.trim_start().len();
            if is_comment {
                _ = self.file.document.insert(offset, "'");
            } else if text[blank..].starts_with('\'') {
                _ = self.file.document.remove(offset + blank, 1);
            }
        }
        drop(update);
    }

    pub fn indent(&self, is_out: bool) {
        _ = self.editor.session().indent_selection(is_out);
    }

    /// Removes the selection, or the character behind the caret.
    pub fn delete(&self) {
        _ = self.editor.session().delete(false, false);
    }

    /// Writes a text at the caret.
    pub fn insert(&self, text: &str) {
        _ = self.editor.replace_selection_with_text(text);
    }

    /// Whether a key goes to a list that is open.
    pub fn takes_key(&self, key: Key) -> bool {
        let has_list = self.completion.borrow().as_ref().is_some_and(|window| !window.is_closed());
        has_list && matches!(key, Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Enter | Key::Tab | Key::Escape)
    }
}

/// Whether the mistake is one of the syntax, for which the line is red.
pub(super) fn is_syntax(problem: &Problem) -> bool {
    !problem.is_warning && (problem.message.starts_with("Expected") || problem.message.starts_with("Syntax"))
}

/// The first statement of a program in a piece of the source of a module.
pub(super) fn statement_on(program: &ferroui_visualbasic_runtime::Program, module: usize, line: &Span) -> Option<(u16, u32)> {
    let of_module = program.procedures.iter().enumerate().filter(|(_, own)| usize::from(own.module) == module);
    let places = of_module.flat_map(|(at, procedure)| {
        let real = procedure.statements.iter().filter(|own| own.start < own.end);
        real.map(move |statement| (at as u16, statement.start))
    });
    places.filter(|(_, start)| (line.start..=line.end).contains(start)).min_by_key(|(_, start)| *start)
}

/// The keyword that ends a procedure which begins in a line.
fn header_of(line: &str) -> Option<Keyword> {
    for token in tokens(line) {
        match token.keyword() {
            Some(Keyword::Public | Keyword::Private | Keyword::Friend | Keyword::Static) => {}
            Some(word @ (Keyword::Sub | Keyword::Function | Keyword::Property)) => {
                return line[token.span.end as usize..].chars().any(char::is_alphanumeric).then_some(word);
            }
            _ => return None,
        }
    }
    None
}

fn ends_procedure(line: &str) -> bool {
    let words: Vec<_> = tokens(line).into_iter().take(2).filter(|token| matches!(token.kind, TokenKind::Word(_))).collect();
    let is_end = words.first().and_then(|token| token.keyword()) == Some(Keyword::End);
    is_end && matches!(words.get(1).and_then(|token| token.keyword()), Some(Keyword::Sub | Keyword::Function | Keyword::Property))
}

/// Whether the line at a place is the rest of the one above it, which keeps the blanks that the
/// user gave it.
fn is_in_continuation(source: &str, place: usize) -> bool {
    source[..place].strip_suffix('\n').is_some_and(|before| before.trim_end().ends_with(" _"))
}

/// The name of a procedure in the list. The parts of a property are told apart.
fn shown_name(entry: &Entry, all: &[Entry]) -> String {
    let part = match entry.kind {
        ProcedureKind::PropertyGet => "PropertyGet",
        ProcedureKind::PropertyLet => "PropertyLet",
        ProcedureKind::PropertySet => "PropertySet",
        _ => return entry.name.to_string(),
    };
    if all.iter().filter(|own| own.name.eq_ignore_ascii_case(&entry.name)).count() > 1 {
        format!("{} [{part}]", entry.name)
    } else {
        entry.name.to_string()
    }
}

/// The event that is made first for an object.
fn usual_event(source: &EventSource) -> usize {
    let usual = match &*source.name {
        "Workbook" | "Document" => "Open",
        "Worksheet" => "SelectionChange",
        "Chart" => "Activate",
        "Class" => "Initialize",
        _ => "Click",
    };
    source.handlers.iter().position(|handler| &*handler.name == usual).unwrap_or(0)
}

/// Gives a control the focus, also where its window was just opened.
pub(super) fn focus<T: ObjectType + Upcast<InputElement>>(control: &Ref<T>) {
    let area: Ref<InputElement> = control.clone().upcast();
    if area.focus() {
        return;
    }
    let area = area.downgrade();
    let again = move || {
        if let Some(area) = area.upgrade() {
            area.focus();
        }
    };
    Dispatcher::ui_thread().post_local(again, DispatcherPriority::LOADED);
}

/// Fills a list where it has other entries, and selects one.
fn fill(list: &Ref<ComboBox>, names: &[String], selected: usize) {
    let items = list.items();
    let is_same = items.view().count() == names.len()
        && (0..names.len()).all(|at| {
            let value = items.view().get_at(at);
            value.as_deref().and_then(|value| value.as_any().downcast_ref::<String>()).is_some_and(|own| *own == names[at])
        });
    if !is_same {
        items.clear();
        for name in names {
            items.add(Some(Rc::new(name.clone()) as Rc<dyn AnyValue>));
        }
    }
    list.set_selected_index(if selected < names.len() { selected as i32 } else { -1 });
}
