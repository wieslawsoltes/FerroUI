//! The help while code is written: lists of names, the parameters of a call, and what a name is.

use super::code::CodeWindow;
use super::icons::{icon_of_kind, VisualBasicIcon};
use crate::style::label;
use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers, PointerEventArgs, TextInputEventArgs};
use ferroui_base::interactivity::{Interactive, RoutingStrategies};
use ferroui_base::layout::Orientation;
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_base::{BoxedValue, IntoRef, Ref, Thickness};
use ferroui_controls::documents::Run;
use ferroui_controls::templates::FuncDataTemplate;
use ferroui_controls::{Control, ListBoxItem, StackPanel, TextBlock};
use ferroui_edit::{CompletionDataRef, CompletionWindow, ICompletionData, InsightWindow, PointerHoverLogic, TextArea};
use ferroui_visualbasic_compiler::{Completion, SignatureHelp, SuggestionKind};
use std::ops::Range;
use std::rc::Rc;

/// A name in the list.
struct NameItem {
    name: String,
    kind: SuggestionKind,
    /// It stands before the others.
    is_expected: bool,
}

impl ICompletionData for NameItem {
    fn text(&self) -> &str {
        &self.name
    }

    fn priority(&self) -> f64 {
        if self.is_expected {
            1.0
        } else {
            0.0
        }
    }

    fn content(&self) -> Option<BoxedValue> {
        Some(Rc::new(format!("{}\n{}", icon_of_kind(self.kind), self.name)))
    }
}

/// The picture and the name of an entry of the list.
fn row_of(item: &CompletionDataRef) -> Ref<Control> {
    let content = item.0.content();
    let text = content.as_deref().and_then(|value| value.as_any().downcast_ref::<String>()).cloned().unwrap_or_default();
    let (icon, name) = text.split_once('\n').unwrap_or(("", &text));
    let row = StackPanel::new();
    row.set_orientation(Orientation::Horizontal);
    row.set_spacing(6.0);
    if let Some(icon) = VisualBasicIcon::of(icon) {
        row.children().add(icon);
    }
    let name = label(name);
    name.set_text_wrapping(TextWrapping::NoWrap);
    row.children().add(name);
    row.into_ref()
}

impl CodeWindow {
    /// Lets the code ask for help while it is written.
    pub(super) fn attach_help(self: &Rc<Self>) {
        let area = self.area();
        let own = Rc::downgrade(self);
        area.add_handler(TextArea::text_entering_event(), move |_, e: &TextInputEventArgs| {
            if let (Some(this), Some(text)) = (own.upgrade(), e.text.as_deref()) {
                if this.owner.upgrade().is_some_and(|owner| !owner.may_edit(&this.file.macros)) {
                    return e.set_handled(true);
                }
                this.finish_word(text);
            }
        });
        let own = Rc::downgrade(self);
        let writes = move |_: &Interactive, e: &KeyEventArgs| {
            let Some(this) = own.upgrade().filter(|this| !e.handled() && this.file.macros.is_running()) else { return };
            let has_command = e.key_modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::META);
            let is_writing = match e.key {
                Key::Back | Key::Delete | Key::Enter | Key::Tab => true,
                Key::X | Key::V | Key::Z | Key::Y => has_command,
                Key::Insert => e.key_modifiers == KeyModifiers::SHIFT,
                _ => false,
            };
            if is_writing && this.owner.upgrade().is_some_and(|owner| !owner.may_edit(&this.file.macros)) {
                e.set_handled(true);
            }
        };
        area.add_handler_with(InputElement::key_down_event(), writes, RoutingStrategies::TUNNEL, false);
        let own = Rc::downgrade(self);
        area.add_handler(TextArea::text_entered_event(), move |_, e: &TextInputEventArgs| {
            if let (Some(this), Some(text)) = (own.upgrade(), e.text.clone()) {
                // The caret is at its new place when the event is over.
                this.later(move |this| this.text_entered(&text));
            }
        });
        let (own, other) = (Rc::downgrade(self), Rc::downgrade(self));
        let hover = PointerHoverLogic::attach(
            &area,
            move |e| {
                if let Some(this) = own.upgrade() {
                    this.pointer_rests(e);
                }
            },
            move |_| {
                if let Some(this) = other.upgrade() {
                    this.hide_hint();
                }
            },
        );
        self.editor.detached_from_logical_tree(move |_| _ = &hover).detach();
    }

    /// A character that is no part of a name takes the selected name of the list.
    fn finish_word(&self, text: &str) {
        let window = self.completion.borrow().clone().filter(|window| !window.is_closed());
        let Some(window) = window else { return };
        let ends_name = text.chars().all(|sign| !sign.is_alphanumeric() && sign != '_');
        if ends_name && !window.segment().length == 0 && window.selected_item().is_some() {
            _ = window.request_insertion();
        } else if ends_name {
            window.close_window();
        }
    }

    fn text_entered(self: &Rc<Self>, text: &str) {
        let Some(owner) = self.owner.upgrade() else { return };
        let options = owner.options();
        let (lists, hints) = (options.lists_members, options.shows_parameters);
        drop(options);
        let Some(sign) = text.chars().last() else { return };
        if hints && matches!(sign, '(' | ',' | ' ') {
            self.show_signature();
        }
        let has_list = self.completion.borrow().as_ref().is_some_and(|window| !window.is_closed());
        if lists && !has_list && matches!(sign, '.' | '!' | ' ' | '=' | '(' | ',') {
            self.show_names(false, |completion| completion.shows_itself);
        }
    }

    fn complete(&self) -> Option<Completion> {
        let project = self.project.upgrade()?;
        let (index, text) = (self.file.index()?, self.file.text());
        Some(project.compilation().complete(index, &text.text, self.caret().1))
    }

    /// Shows the names that can come at the caret. One that fits alone is written at once.
    pub fn show_names(self: &Rc<Self>, takes_only: bool, is_wanted: impl Fn(&Completion) -> bool) {
        let Some(completion) = self.complete().filter(|own| !own.list.is_empty() && is_wanted(own)) else { return };
        let text = self.file.text();
        let place = text.range_of(completion.word);
        let caret = self.editor.caret_offset();
        let written = text.text.get(completion.word.start as usize..text.byte_of(caret)).unwrap_or_default();
        let fitting = completion.fitting(written);
        if takes_only && fitting.len() == 1 {
            let name = fitting[0].name.to_string();
            _ = self.editor.select(place.start, caret - place.start);
            return self.insert(&name);
        }
        self.close_lists();
        let item = |own: &ferroui_visualbasic_compiler::Suggestion| {
            let item = NameItem { name: own.name.to_string(), kind: own.kind, is_expected: own.is_expected };
            Rc::new(item) as Rc<dyn ICompletionData>
        };
        let window = CompletionWindow::new();
        let list = window.completion_list();
        let rows = list.list_box().container_prepared(|e| {
            e.container().set_min_height(0.0);
            if let Some(row) = e.container().cast::<ListBoxItem>() {
                row.set_padding(Thickness::new(6.0, 2.0, 12.0, 2.0));
            }
        });
        rows.detach();
        list.set_item_template(Some(FuncDataTemplate::for_type::<CompletionDataRef>(|item, _| Some(row_of(item)), false)));
        list.set_completion_data(completion.list.iter().map(item).collect());
        if window.attach_to_editor(&self.editor, place.start, caret.max(place.start)).is_ok() {
            if !written.is_empty() {
                list.select_item(written);
            }
            window.show();
            *self.completion.borrow_mut() = Some(window);
        }
    }

    /// Shows only the constants that fit.
    pub fn show_constants(self: &Rc<Self>) {
        self.show_names(false, |completion| completion.list.iter().any(|own| own.is_expected));
    }

    pub fn close_lists(&self) {
        if let Some(window) = self.completion.take() {
            window.close_window();
        }
    }

    fn signature(&self) -> Option<SignatureHelp> {
        let project = self.project.upgrade()?;
        let (index, text) = (self.file.index()?, self.file.text());
        project.compilation().signature(index, &text.text, self.caret().1)
    }

    /// Shows the parameters of the call around the caret.
    pub fn show_signature(self: &Rc<Self>) {
        let Some(help) = self.signature() else { return self.hide_insight() };
        let start = self.file.text().offset_of(help.start as usize);
        let content = content_of(&help.text, help.active.and_then(|at| help.parameters.get(at).cloned()));
        self.show_insight(start, content);
    }

    /// Follows the caret through the parameters, as long as they are shown.
    pub(super) fn follow_signature(self: &Rc<Self>) {
        if self.has_insight() && !self.is_hint() {
            self.later(Self::show_signature);
        }
    }

    pub fn has_insight(&self) -> bool {
        self.insight.borrow().as_ref().is_some_and(|window| !window.is_closed())
    }

    /// Whether the window tells what a name is, and not the parameters of a call.
    fn is_hint(&self) -> bool {
        self.insight.borrow().as_ref().is_some_and(|window| !window.close_automatically())
    }

    pub fn hide_insight(&self) {
        if let Some(window) = self.insight.take() {
            window.close_window();
        }
    }

    fn hide_hint(&self) {
        if self.is_hint() {
            self.hide_insight();
        }
    }

    fn show_insight(&self, start: usize, content: Ref<Control>) {
        let known = self.insight.borrow().clone().filter(|window| !window.is_closed() && window.start_offset() == start);
        if let Some(window) = known {
            return window.set_content(Some(Rc::new(content)));
        }
        self.hide_insight();
        let end = self.editor.caret_offset().max(start);
        *self.insight.borrow_mut() = InsightWindow::show_for(&self.editor, start, end, Some(Rc::new(content))).ok();
    }

    /// Tells what the name at a place is, and its value while the program stands still.
    pub fn show_hint(self: &Rc<Self>, place: u32) {
        let Some((project, owner)) = self.project.upgrade().zip(self.owner.upgrade()) else { return };
        let (Some(index), text) = (self.file.index(), self.file.text()) else { return };
        let expression = text.expression_at(place as usize);
        if expression.is_empty() {
            return;
        }
        let mut lines = Vec::new();
        let flaws = self.paint.flaws.borrow();
        let offset = text.offset_of(place as usize);
        lines.extend(
            flaws.iter().filter(|flaw| (flaw.place.start..=flaw.place.end).contains(&offset)).map(|flaw| flaw.text.clone()),
        );
        drop(flaws);
        match owner.value_of(&self.file.macros, &text.text[expression.clone()]) {
            Some(value) => lines.push(format!("{} = {value}", &text.text[expression.clone()])),
            None => lines.extend(project.compilation().describe(index, &text.text, place)),
        }
        if lines.is_empty() {
            return;
        }
        let start = text.offset_of(expression.start);
        self.hide_insight();
        self.show_insight(start, content_of(&lines.join("\n"), None));
        if let Some(window) = &*self.insight.borrow() {
            window.set_close_automatically(false);
        }
    }

    fn pointer_rests(self: &Rc<Self>, e: &PointerEventArgs) {
        let Some(owner) = self.owner.upgrade() else { return };
        if !owner.options().shows_hints || self.has_insight() {
            return;
        }
        let area = self.area();
        let point = e.get_position(Some(&*area));
        let offset = area.offset_at_point(point);
        // The place at the end of a line stands for all the room behind it.
        let is_near = area
            .rectangle_for_offset(offset)
            .is_some_and(|place| place.inflate_thickness(Thickness::new(12.0, 4.0, 12.0, 4.0)).contains(point));
        if is_near {
            let place = self.file.text().byte_of(offset) as u32;
            self.show_hint(place);
        }
    }
}

/// A text with one part in bold.
fn content_of(text: &str, bold: Option<Range<usize>>) -> Ref<Control> {
    let block = TextBlock::new();
    block.set_text_wrapping(TextWrapping::Wrap);
    block.set_max_width(640.0);
    block.set_margin(Thickness::new(8.0, 4.0, 8.0, 4.0));
    match bold.filter(|bold| text.get(bold.clone()).is_some()) {
        None => block.set_text(Some(text)),
        Some(bold) => {
            let parts = [(&text[..bold.start], false), (&text[bold.clone()], true), (&text[bold.end..], false)];
            if let Some(inlines) = block.inlines() {
                for (part, is_bold) in parts {
                    let run = Run::with_text(Some(part));
                    if is_bold {
                        run.set_font_weight(FontWeight::Bold);
                    }
                    inlines.add(run);
                }
            }
        }
    }
    block.into_ref()
}
