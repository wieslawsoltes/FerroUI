//! The tools that draw something new with the pointer, and the one that copies formatting.

use super::pointer::Keys;
use super::{WordCanvas, WordPen};
use crate::session::{CopiedFormat, WordView};
use ferroui_base::input::StandardCursorType;
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::{Point, Rect};
use ferroui_openxml::units::pixels_to_emu;
use ferroui_word_model::edit::{Action, Editor};
use ferroui_word_model::{Anchor, HorizontalBase, Place, TextWrap, VerticalBase};
use std::rc::Rc;

/// What a press on a page does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum WordTool {
    /// Selects and changes what is there.
    #[default]
    Select,
    /// Draws a shape by its name in DrawingML, such as `ellipse`. `line` and `lineArrow` are lines.
    Shape(String),
    TextBox,
    /// Draws a table: the frame of a new one, and lines that divide the cells of one. It stays
    /// until another tool is chosen.
    Table,
    /// Wipes away lines of a table, which makes one cell of those beside them.
    Eraser,
    /// Gives the copied format to what is selected.
    FormatPainter {
        /// Whether it stays for more than one text.
        keeps: bool,
    },
    /// Draws strokes. It stays until another tool is chosen.
    Pen(WordPen),
    /// Wipes strokes away: whole ones, or what is in a circle of a width in thousandths of a
    /// centimeter.
    InkEraser(Option<u32>),
}

impl WordTool {
    pub(super) fn cursor(&self) -> Option<StandardCursorType> {
        match self {
            Self::Select => None,
            Self::FormatPainter { .. } => Some(StandardCursorType::Ibeam),
            _ => Some(StandardCursorType::Cross),
        }
    }
}

impl WordCanvas {
    pub fn tool(&self) -> WordTool {
        self.tool.borrow().clone()
    }

    pub fn set_tool(&self, tool: WordTool) {
        if *self.tool.borrow() == tool {
            return;
        }
        self.cancel_drag();
        let draws = matches!(
            tool,
            WordTool::Shape(_) | WordTool::TextBox | WordTool::Pen(_) | WordTool::InkEraser(_)
        );
        if draws && matches!(self.view(), WordView::Draft | WordView::Outline) {
            // What floats beside the text is not seen there.
            self.set_view(WordView::Print);
        }
        *self.tool.borrow_mut() = tool;
        self.last_ink.take();
        for (_, handler) in self.tool_handlers.snapshot().iter() {
            handler();
        }
        self.overlay.invalidate_visual();
        self.update_cursor();
    }

    /// Calls a handler when another tool is chosen, also by the end of a drawing.
    pub fn tool_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        let handlers = Rc::clone(&self.tool_handlers);
        let token = handlers.add(Rc::new(handler));
        let disposable: Rc<dyn IDisposable> = Disposable::create(move || {
            handlers.remove(token);
        });
        disposable.into()
    }

    /// Makes what the tool is for of the rectangle that was drawn.
    pub(super) fn draw(&self, start: Point, end: Point, keys: Keys) {
        let tool = self.tool();
        match &tool {
            WordTool::Table if !keys.shift => return self.draw_in_table(start, end),
            WordTool::Table | WordTool::Eraser => return self.erase(start, end),
            _ => self.set_tool(WordTool::Select),
        }
        let Some(page) = self.page_at(start) else {
            return;
        };
        let Some(session) = self.session() else {
            return;
        };
        let is_line = matches!(&tool, WordTool::Shape(name) if name.starts_with("line"));
        let area = drawn_area(start, end, is_line, keys);
        let from = self.to_page(page, area.position());
        let zoom = self.zoom.get();
        let (mut width, mut height) = (area.width / zoom, area.height / zoom);
        if width < 4.0 && height < 4.0 {
            // A click makes one of the usual size.
            (width, height) = match tool {
                WordTool::TextBox => (192.0, 72.0),
                _ if is_line => (96.0, 0.0),
                _ => (96.0, 96.0),
            };
        }
        let (geometry, with_text) = match &tool {
            WordTool::Shape(name) => (name.as_str(), false),
            _ => ("rect", true),
        };
        let story = self
            .edge_story()
            .unwrap_or(ferroui_word_model::StoryId::BODY);
        let near = session.locate(|_, locator| locator.anchor_near(page, story, (from.x, from.y)));
        let Some((position, origin)) = near else {
            return;
        };
        let offset = |length: f64| Place::Offset(pixels_to_emu(length));
        let anchor = Anchor {
            horizontal: (HorizontalBase::Column, offset(from.x - origin.x)),
            vertical: (VerticalBase::Paragraph, offset(from.y - origin.y)),
            wrap: TextWrap::None,
            ..Anchor::default()
        };
        let size = (pixels_to_emu(width), pixels_to_emu(height));
        let flips = (is_line && end.x < start.x, is_line && end.y < start.y);
        session.edit(|editor| {
            editor.change(Action::InsertShape, |editor| {
                editor.set_caret(position);
                editor.insert_shape(geometry, size, &anchor, with_text);
                let Some(at) = editor.selected_object() else {
                    return;
                };
                for (flip, horizontal) in [(flips.0, true), (flips.1, false)] {
                    if flip {
                        editor.change_drawing(&at, |drawing| {
                            drawing.flip(horizontal);
                        });
                    }
                }
            });
        });
    }

    // ----- Formatting -----

    /// Keeps the formatting of the selection for other text. The formatting of the paragraph is
    /// kept too, unless only a part of it is selected.
    pub fn copy_format(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let copied = session.read(|editor| {
            let range = editor.selection().range();
            let paragraph = editor.document().paragraph(&range.start)?;
            let is_part = !range.is_empty()
                && range.start.path == range.end.path
                && (range.start.offset, range.end.offset) != (0, paragraph.len() as u32);
            let run = match paragraph.run_of(range.start.offset as usize) {
                Some(run) if !range.is_empty() => run.props.clone(),
                _ => editor.typing_props(),
            };
            let mut props = (*paragraph.props).clone();
            let style = props.style.take();
            props.change = None;
            let mut run = (*run).clone();
            run.change = None;
            Some(CopiedFormat {
                run,
                paragraph: (!is_part).then_some(props),
                paragraph_style: style.filter(|_| !is_part),
            })
        });
        let Some(copied) = copied else { return false };
        session.set_copied_format(Some(Rc::new(copied)));
        true
    }

    /// Gives the copied formatting to the selection, or to the word with the caret.
    pub fn paste_format(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let Some(copied) = session.copied_format() else {
            return false;
        };
        let word = session.locate(|editor, locator| {
            let selection = editor.selection();
            if !selection.is_caret() {
                return None;
            }
            let (range, end) = locator.word(&selection.focus)?;
            Some(ferroui_word_model::TextRange::new(range.start, end))
        });
        session.edit(|editor| {
            let selection = editor.selection().clone();
            editor.change(Action::Format, |editor| {
                if let Some(props) = &copied.paragraph {
                    give_paragraph(editor, &copied, props);
                }
                if let Some(word) = word {
                    editor.select_range(word);
                }
                editor.clear_text_format();
                editor.format_text(&copied.run);
                editor.select(selection);
            });
        });
        true
    }

    /// Ends the press of the tool that copies formatting.
    pub(super) fn paint_format(&self) {
        let keeps = matches!(self.tool(), WordTool::FormatPainter { keeps: true });
        self.paste_format();
        if !keeps {
            self.set_tool(WordTool::Select);
        }
    }
}

fn give_paragraph(
    editor: &mut Editor,
    copied: &CopiedFormat,
    props: &ferroui_word_model::ParagraphProps,
) {
    let styles = &editor.document().styles;
    let usual = styles.default_style(ferroui_word_model::StyleKind::Paragraph);
    let style = copied
        .paragraph_style
        .clone()
        .or_else(|| usual.map(|style| style.id.clone()));
    if let Some(style) = style {
        editor.set_style(&style);
    }
    editor.format_paragraphs(props);
}

/// The rectangle between two points. With Shift it is a square, or a line with an even angle.
pub(super) fn drawn_area(start: Point, end: Point, is_line: bool, keys: Keys) -> Rect {
    let (mut x, mut y) = (end.x - start.x, end.y - start.y);
    if keys.shift && is_line {
        let angle =
            (y.atan2(x) / std::f64::consts::FRAC_PI_4).round() * std::f64::consts::FRAC_PI_4;
        let length = (x * x + y * y).sqrt();
        (x, y) = (length * angle.cos(), length * angle.sin());
    } else if keys.shift {
        let side = x.abs().max(y.abs());
        (x, y) = (side.copysign(x), side.copysign(y));
    }
    Rect::new(start.x + x.min(0.0), start.y + y.min(0.0), x.abs(), y.abs())
}
