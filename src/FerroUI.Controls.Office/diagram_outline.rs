//! The text pane of SmartArt: its nodes as the lines of an outline.

use crate::diagrams::change_node_text;
use crate::tiles::solid;
use ferroui_base::input::{InputElement, InputElementImpl, Key, KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::{InteractiveImpl, RoutingStrategies};
use ferroui_base::layout::{LayoutableImpl, VerticalAlignment};
use ferroui_base::media::{Color, TextWrapping};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElementImpl, Thickness, VisualImpl,
};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    Control, ControlImpl, Decorator, Dock, DockPanel, ScrollViewer, StackPanel, TextBlock, TextBox,
};
use ferroui_openxml_diagram::{Diagram, NodePlace, OutlineEntry};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How far the text of a level is from the one above it.
const LEVEL: f64 = 18.0;

/// The diagram that a text pane is for, in the document of an editor.
pub trait DiagramSource {
    /// `None` when there is none any more.
    fn outline(&self) -> Option<Vec<OutlineEntry>>;

    /// Changes the diagram when `change` says that it did something. Changes that are typed follow
    /// each other and can be one step to undo.
    fn change(&self, is_typed: bool, change: &mut dyn FnMut(&mut Diagram) -> bool) -> bool;

    /// The node with the caret is another one.
    fn select(&self, node: &str);

    /// The node that is selected in the document.
    fn selected(&self) -> Option<String>;
}

struct Line {
    panel: Ref<DockPanel>,
    bullet: Ref<TextBlock>,
    input: Ref<TextBox>,
}

/// The nodes of a diagram as lines. Enter makes a new one, the tab key makes one deeper, and a
/// deletion at the start or the end of a line joins two.
#[repr(C)]
pub struct DiagramOutline {
    base: Decorator,
    list: Ref<StackPanel>,
    source: RefCell<Option<Rc<dyn DiagramSource>>>,
    nodes: RefCell<Vec<OutlineEntry>>,
    lines: RefCell<Vec<Line>>,
    is_updating: Cell<bool>,
}

ferro_class!(DiagramOutline: Decorator);
ferroui_base::ferro_class_info!(DiagramOutline { new: DiagramOutline::new, markup: { namespace: "FerroUI.Controls" } });
ferro_impl_classes!(DiagramOutline: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);
ferro_impl_classes!(DiagramOutline: InputElementImpl, VisualImpl);

/// A line break in a box, which has a paragraph for each line, and in the text of a node.
const BREAKS: (char, char) = ('\u{2028}', '\u{B}');

impl DiagramOutline {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Decorator::construct(),
            list: StackPanel::new(),
            source: RefCell::default(),
            nodes: RefCell::default(),
            lines: RefCell::default(),
            is_updating: Cell::new(false),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        let viewer = ScrollViewer::new();
        viewer.set_content(Some(Rc::new(this.list.clone())));
        this.set_child(Some(viewer.upcast::<Control>()));
        this
    }

    /// Shows the nodes of a diagram, and writes into it what is typed.
    pub fn set_source(&self, source: Option<Rc<dyn DiagramSource>>) {
        *self.source.borrow_mut() = source;
        self.update();
    }

    /// The boxes of the nodes, in their order.
    pub fn inputs(&self) -> Vec<Ref<TextBox>> {
        self.lines.borrow().iter().map(|line| line.input.clone()).collect()
    }

    /// Shows what changed in the document.
    pub fn update(&self) {
        if self.is_updating.get() {
            return;
        }
        let source = self.source.borrow().clone();
        let nodes = source.as_ref().and_then(|source| source.outline()).unwrap_or_default();
        let selected = source.and_then(|source| source.selected());
        self.is_updating.set(true);
        let mut lines = self.lines.borrow_mut();
        while lines.len() > nodes.len() {
            lines.pop();
            self.list.children().remove_at(lines.len());
        }
        while lines.len() < nodes.len() {
            let line = self.new_line(lines.len());
            self.list.children().add(line.panel.clone());
            lines.push(line);
        }
        for (line, node) in lines.iter().zip(&nodes) {
            line.panel.set_margin(Thickness::new(4.0 + node.level as f64 * LEVEL, 0.0, 0.0, 0.0));
            line.bullet.set_text(Some(if node.is_assistant { "–" } else { "•" }));
            let text = node.text.replace(BREAKS.1, &BREAKS.0.to_string());
            if line.input.text().unwrap_or_default() != text {
                line.input.set_text(Some(&text));
            }
            let is_selected = selected.as_deref() == Some(&*node.id);
            let color = Color::from_argb(if is_selected { 0x30 } else { 0 }, 0x2B, 0x7C, 0xD3);
            line.panel.set_background(Some(solid(color)));
        }
        drop(lines);
        *self.nodes.borrow_mut() = nodes;
        self.is_updating.set(false);
    }

    fn new_line(&self, index: usize) -> Line {
        let (panel, bullet, input) = (DockPanel::new(), TextBlock::new(), TextBox::new());
        bullet.set_width(14.0);
        bullet.set_margin(Thickness::new(0.0, 6.0, 0.0, 0.0));
        bullet.set_vertical_alignment(VerticalAlignment::Top);
        DockPanel::set_dock(&bullet, Dock::Left);
        input.set_text_wrapping(TextWrapping::Wrap);
        input.set_accepts_return(true);
        input.set_border_thickness(Thickness::uniform(0.0));
        input.set_background(Some(solid(Color::from_argb(0, 0, 0, 0))));
        input.set_min_height(0.0);
        input.set_placeholder_text(Some("[Text]"));
        AutomationProperties::set_name(&input, Some(&format!("Shape {}", index + 1)));
        panel.children().add(bullet.clone());
        panel.children().add(input.clone());

        let weak = self.to_ref().downgrade();
        input.text_changed(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.typed(index);
            }
        });
        let weak = self.to_ref().downgrade();
        input.got_focus(move |_, _| {
            let Some(this) = weak.upgrade().filter(|this| !this.is_updating.get()) else { return };
            let (source, node) = (this.source.borrow().clone(), this.node(index));
            if let (Some(source), Some(node)) = (source, node) {
                if source.selected().as_deref() != Some(&*node.id) {
                    source.select(&node.id);
                }
            }
            this.update();
        });
        let weak = self.to_ref().downgrade();
        input.add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                if let Some(this) = weak.upgrade() {
                    if this.key(index, e.key, e.key_modifiers) {
                        e.set_handled(true);
                    }
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        );
        Line { panel, bullet, input }
    }

    fn node(&self, index: usize) -> Option<OutlineEntry> {
        self.nodes.borrow().get(index).cloned()
    }

    fn input(&self, index: usize) -> Option<Ref<TextBox>> {
        self.lines.borrow().get(index).map(|line| line.input.clone())
    }

    /// Changes the diagram and shows it. The caret goes to a place in a line.
    fn change(&self, caret: (usize, usize), mut change: impl FnMut(&mut Diagram) -> bool) -> bool {
        let Some(source) = self.source.borrow().clone() else { return false };
        // What the document says while it changes is shown when it is done.
        self.is_updating.set(true);
        let is_changed = source.change(false, &mut change);
        self.is_updating.set(false);
        if is_changed {
            self.update();
            self.go_to(caret.0, caret.1);
        }
        is_changed
    }

    /// Puts the caret at a character of a line.
    pub fn go_to(&self, line: usize, at: usize) {
        if let Some(input) = self.input(line) {
            input.focus();
            input.set_caret_index(at as i32);
            input.clear_selection();
        }
    }

    fn typed(&self, index: usize) {
        let source = self.source.borrow().clone().filter(|_| !self.is_updating.get());
        let (Some(source), Some(node), Some(input)) = (source, self.node(index), self.input(index)) else { return };
        let text = input.text().unwrap_or_default().replace("\r\n", "\n").replace(BREAKS.0, &BREAKS.1.to_string());
        self.is_updating.set(true);
        source.change(true, &mut |diagram| change_node_text(diagram, &node.id, &text));
        self.is_updating.set(false);
        if let Some(node) = self.nodes.borrow_mut().get_mut(index) {
            node.text = text;
        }
    }

    /// Does what a key does in a line. `false` when it is one for the box.
    fn key(&self, index: usize, key: Key, modifiers: KeyModifiers) -> bool {
        let (Some(node), Some(input)) = (self.node(index), self.input(index)) else { return false };
        let has_shift = modifiers.contains(KeyModifiers::SHIFT);
        if modifiers.contains(KeyModifiers::CONTROL) || modifiers.contains(KeyModifiers::ALT) {
            return false;
        }
        let text: Vec<char> = input.text().unwrap_or_default().chars().collect();
        // The boxes count in UTF-16 units.
        let length = |text: &[char]| text.iter().map(|letter| letter.len_utf16()).sum::<usize>();
        let caret = input.caret_index().max(0) as usize;
        let has_selection = input.selection_start() != input.selection_end();
        let at = (0..=text.len()).find(|&at| length(&text[..at]) >= caret).unwrap_or(text.len());
        let of = |part: &[char]| part.iter().collect::<String>().replace(BREAKS.0, &BREAKS.1.to_string());
        let id = node.id.clone();
        match key {
            Key::Enter if has_shift => {
                input.set_selected_text(Some(&BREAKS.0.to_string()));
                true
            }
            Key::Enter => {
                let (first, rest) = (of(&text[..at]), of(&text[at..]));
                self.change((index + 1, 0), |diagram| {
                    let Some(added) = diagram.add_node(Some(&id), NodePlace::After, "") else { return false };
                    if !rest.is_empty() {
                        // The end of the line goes along with its looks.
                        let whole = diagram.text(&id).cloned().unwrap_or_default();
                        diagram.set_text_body(&added, whole);
                        change_node_text(diagram, &added, &rest);
                        change_node_text(diagram, &id, &first);
                    }
                    true
                });
                // The children of the node are between it and the new one.
                let after = self.nodes.borrow().iter().skip(index + 1).position(|next| next.level <= node.level);
                self.go_to(index + 1 + after.unwrap_or(0), 0);
                true
            }
            Key::Tab => {
                self.change(
                    (index, caret),
                    |diagram| if has_shift { diagram.promote(&id) } else { diagram.demote(&id) },
                );
                true
            }
            Key::Back if caret == 0 && !has_selection => {
                let before = index.checked_sub(1).and_then(|before| Some((before, self.node(before)?)));
                match before {
                    Some((before, above)) => self.join(before, &above, &node),
                    None if text.is_empty() => self.change((0, 0), |diagram| diagram.delete_node(&id)),
                    None => return false,
                };
                true
            }
            Key::Delete if at == text.len() && !has_selection => {
                let Some(below) = self.node(index + 1) else { return false };
                self.join(index, &node, &below);
                true
            }
            Key::Up if index > 0 && input.get_line_count() <= 1 => {
                self.go_to(index - 1, caret);
                true
            }
            Key::Down if input.get_line_count() <= 1 && index + 1 < self.nodes.borrow().len() => {
                self.go_to(index + 1, caret);
                true
            }
            _ => false,
        }
    }

    /// Makes one node of two, with the text of both.
    fn join(&self, index: usize, one: &OutlineEntry, two: &OutlineEntry) -> bool {
        let caret = one.text.encode_utf16().count();
        self.change((index, caret), |diagram| {
            if !two.text.is_empty() {
                change_node_text(diagram, &one.id, &format!("{}{}", one.text, two.text));
            }
            diagram.delete_node(&two.id)
        })
    }
}
