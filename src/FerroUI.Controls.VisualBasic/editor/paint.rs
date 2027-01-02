//! How the code looks: the colors of its words, the lines that are marked, and the margin beside it.

use super::files::{CodeFile, Mark};
use crate::style::{brush, themed, Role};
use ferroui_base::input::{Cursor, InputElementImpl, PointerPressedEventArgs, StandardCursorType};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{DrawingContext, Geometry, IBrush, IPen, Pen, StreamGeometry};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, IntoRef, Point, Rect, Ref, Size, StyledElementImpl, Thickness,
    VisualImpl, WeakRef,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_edit::core::document::SimpleSegment;
use ferroui_edit::{
    DocumentColorizingTransformer, IBackgroundRenderer, ITextViewConnect, ITextViewMargin, KnownLayer, TextArea, TextEditor,
    TextViewMargin, VisualLineError, VisualLineTransformerRef,
};
use ferroui_visualbasic_syntax::{tokens, Keyword, Symbol, Token, TokenKind};
use std::cell::{Cell, OnceCell, RefCell};
use std::ops::Range;
use std::rc::Rc;

/// What a piece of a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ink {
    Keyword,
    Comment,
}

/// The functions whose names are words of the language.
const COLORED_NAMES: &[&str] = &[
    "Abs", "Array", "CBool", "CByte", "CCur", "CDate", "CDbl", "CDec", "CInt", "CLng", "CLngLng", "CLngPtr", "CSng", "CStr",
    "CVar", "CVErr", "Debug", "DoEvents", "Fix", "Int", "LBound", "LenB", "Sgn", "UBound",
];

/// Whether a word that is a name elsewhere means something at its place in a line.
fn has_meaning(word: Keyword, line: &[Token], at: usize) -> bool {
    use Keyword as K;
    let words: Vec<(usize, K)> = line.iter().enumerate().filter_map(|(at, token)| Some((at, token.keyword()?))).collect();
    // A statement begins behind a colon as well.
    let begin = line[..at].iter().rposition(|token| token.is(Symbol::Colon)).map_or(0, |colon| colon + 1);
    let has = |other: K| words.iter().any(|(place, own)| (begin..at).contains(place) && *own == other);
    let before = at.checked_sub(1).and_then(|at| line[at].keyword());
    let after = line.get(at + 1);
    match word {
        K::Explicit | K::Base | K::Compare | K::Database | K::Text | K::Module => has(K::Option),
        K::Binary => has(K::Option) || has(K::Open),
        K::Access | K::Append | K::Output | K::Random | K::Read => has(K::Open),
        K::Lib | K::Alias | K::PtrSafe | K::CDecl => has(K::Declare),
        K::Step => has(K::For),
        K::Len => !has(K::Open) || before == Some(K::Random) || after.is_some_and(|after| after.is(Symbol::Equal)),
        K::Object => matches!(before, Some(K::As | K::New)),
        K::Error => before == Some(K::On) || at == begin && after.is_some_and(|after| !after.is(Symbol::Dot)),
        K::Line => at == begin && after.and_then(Token::keyword) == Some(K::Input),
        K::Name => at == begin && has_as(&line[at..]),
        K::Reset => at == begin && after.is_none(),
        K::Mid | K::MidB => false,
        K::Property => {
            matches!(before, Some(K::End | K::Exit)) || matches!(after.and_then(Token::keyword), Some(K::Get | K::Let | K::Set))
        }
        K::Attribute => at == 0,
        _ => false,
    }
}

fn has_as(line: &[Token]) -> bool {
    line.iter().any(|token| token.keyword() == Some(Keyword::As))
}

/// The pieces of a line that have a color, in bytes.
pub(super) fn inks_of_line(line: &str, goes_on_comment: bool) -> Vec<(Range<usize>, Ink)> {
    if goes_on_comment {
        return vec![(0..line.len(), Ink::Comment)];
    }
    let line_tokens = tokens(line);
    let mut inks = Vec::new();
    for (at, token) in line_tokens.iter().enumerate() {
        let place = token.span.start as usize..token.span.end as usize;
        let ink = match token.kind {
            TokenKind::Comment => Ink::Comment,
            TokenKind::Word(word) => {
                let last = at.checked_sub(1).map(|at| line_tokens[at]);
                let is_member = last.is_some_and(|last| last.is(Symbol::Dot) || last.is(Symbol::Bang));
                let text = token.span.of(line);
                let is_debug = || {
                    let object = at.checked_sub(2).map(|at| line_tokens[at].span.of(line));
                    object.is_some_and(|object| object.eq_ignore_ascii_case("Debug"))
                };
                let is_word = match word {
                    Some(word) if word.is_always_colored() => !is_member || word == Keyword::Print && is_debug(),
                    Some(word) => !is_member && has_meaning(word, &line_tokens, at),
                    None => !is_member && COLORED_NAMES.iter().any(|name| name.eq_ignore_ascii_case(text.trim_end_matches('$'))),
                };
                if !is_word {
                    continue;
                }
                Ink::Keyword
            }
            _ => continue,
        };
        inks.push((place, ink));
    }
    inks
}

/// Whether a line is the rest of a comment that goes on with an underscore.
pub(super) fn goes_on_comment<'a>(mut before: impl Iterator<Item = &'a str>) -> bool {
    let mut lines = Vec::new();
    for line in before.by_ref() {
        if !line.trim_end().ends_with(" _") {
            break;
        }
        lines.push(line);
    }
    lines.iter().rev().any(|line| tokens(line).last().is_some_and(|token| token.kind == TokenKind::Comment))
}

/// The colors of the code.
#[derive(Clone)]
pub(super) struct Palette {
    pub keyword: Rc<dyn IBrush>,
    pub comment: Rc<dyn IBrush>,
    pub error: Rc<dyn IBrush>,
    pub warning: Rc<dyn IBrush>,
    /// The statement that comes next.
    pub execution: Rc<dyn IBrush>,
    /// The statement whose call runs, for a procedure of the list of calls.
    pub call: Rc<dyn IBrush>,
    pub breakpoint: Rc<dyn IBrush>,
    pub separator: Rc<dyn IBrush>,
}

impl Palette {
    pub fn new(is_dark: bool) -> Self {
        let colors: [u32; 8] = if is_dark {
            [0xFF6C_A8F0, 0xFF6F_B36F, 0xFFFF_7B72, 0xFFE0_A21B, 0xFF6B_5A12, 0xFF2D_5A36, 0xFF6E_2A2A, 0xFF50_5050]
        } else {
            [0xFF00_00B8, 0xFF00_7A1F, 0xFFD0_1818, 0xFFC0_8A00, 0xFFFF_E97A, 0xFFB8_E6BE, 0xFFF4_C4C0, 0xFFC8_C8C8]
        };
        let [keyword, comment, error, warning, execution, call, breakpoint, separator] = colors.map(brush);
        Self { keyword, comment, error, warning, execution, call, breakpoint, separator }
    }
}

/// A mistake in the code.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Flaw {
    /// In units of the text editor.
    pub place: Range<usize>,
    pub text: String,
    pub is_warning: bool,
    /// The line is no Visual Basic at all.
    pub is_syntax: bool,
}

/// What the code shows beside its text.
pub(super) struct Paint {
    pub file: Rc<CodeFile>,
    pub palette: RefCell<Palette>,
    pub flaws: RefCell<Vec<Flaw>>,
    /// The line that is written now: its mistakes wait until it is left.
    pub own_line: Cell<usize>,
    pub execution: RefCell<Option<Range<usize>>>,
    pub call: RefCell<Option<Range<usize>>>,
    /// The lines that have a line above them, from 1.
    pub separators: RefCell<Vec<usize>>,
}

impl Paint {
    pub fn new(file: &Rc<CodeFile>) -> Rc<Self> {
        Rc::new(Self {
            file: file.clone(),
            palette: RefCell::new(Palette::new(false)),
            flaws: RefCell::default(),
            own_line: Cell::new(0),
            execution: RefCell::default(),
            call: RefCell::default(),
            separators: RefCell::default(),
        })
    }

    /// Lets an editor show it.
    pub fn attach(self: &Rc<Self>, editor: &TextEditor) {
        let own = Rc::downgrade(self);
        let transformer = DocumentColorizingTransformer::new(move |_, line| {
            let Some(this) = own.upgrade() else { return Ok(()) };
            this.colorize(line)
        });
        let area = editor.text_area();
        area.line_transformers().add(VisualLineTransformerRef::from(Rc::new(transformer)));
        area.background_renderers().add(Rc::new(CodeBackground(Rc::downgrade(self))).into());
    }

    fn colorize(&self, line: &mut ferroui_edit::DocumentLineColorizer<'_>) -> Result<(), VisualLineError> {
        let own = line.document_line();
        let document = &self.file.document;
        let Ok(text) = document.get_text(own.offset, own.length) else { return Ok(()) };
        let palette = self.palette.borrow();
        let paint = |line: &mut ferroui_edit::DocumentLineColorizer<'_>, place: Range<usize>, color: &Rc<dyn IBrush>| {
            line.change_line_part(place.start, place.end, |element| {
                element.data_mut().text_run_properties_mut().set_foreground_brush(Some(color.clone()));
            })
        };
        let is_wrong = own.line_number != self.own_line.get()
            && self
                .flaws
                .borrow()
                .iter()
                .any(|flaw| flaw.is_syntax && flaw.place.start >= own.offset && flaw.place.start <= own.end_offset());
        if is_wrong {
            return paint(line, own.offset..own.end_offset(), &palette.error);
        }
        let before = (1..own.line_number).rev().map_while(|number| {
            let line = document.get_line_by_number(number).ok()?;
            document.get_text(line.offset, line.length).ok()
        });
        let goes_on = {
            let lines: Vec<String> = before.take_while(|line| line.trim_end().ends_with(" _")).collect();
            goes_on_comment(lines.iter().map(String::as_str))
        };
        let source = super::text::SourceText::new(text);
        for (place, ink) in inks_of_line(&source.text, goes_on) {
            let place = own.offset + source.offset_of(place.start)..own.offset + source.offset_of(place.end);
            let color = match ink {
                Ink::Keyword => &palette.keyword,
                Ink::Comment => &palette.comment,
            };
            if !place.is_empty() {
                paint(line, place, color)?;
            }
        }
        Ok(())
    }

    /// The places of the statements with breakpoints.
    fn breakpoints(&self) -> Vec<Range<usize>> {
        let place = |line: usize| {
            let first = self.file.document.get_line_by_number(line).ok()?;
            let text = self.file.document.get_text(first.offset, first.length).ok()?;
            let blank = text.len() - text.trim_start().len();
            // The statement goes on below it.
            let mut last = (first, text);
            while last.1.trim_end().ends_with(" _") {
                let Ok(next) = self.file.document.get_line_by_number(last.0.line_number + 1) else { break };
                last = (next, self.file.document.get_text(next.offset, next.length).ok()?);
            }
            Some(first.offset + blank..last.0.end_offset())
        };
        self.file.lines_with(Mark::Breakpoint).into_iter().filter_map(place).collect()
    }
}

struct CodeBackground(std::rc::Weak<Paint>);

impl ITextViewConnect for CodeBackground {}

impl IBackgroundRenderer for CodeBackground {
    fn layer(&self) -> KnownLayer {
        KnownLayer::Background
    }

    fn draw(&self, view: &TextArea, context: &mut DrawingContext) -> Result<(), VisualLineError> {
        let Some(paint) = self.0.upgrade() else { return Ok(()) };
        let palette = paint.palette.borrow().clone();
        let fill = |context: &mut DrawingContext, place: &Range<usize>, color: &Rc<dyn IBrush>| {
            let segment = SimpleSegment { offset: place.start, length: place.len() };
            for area in view.segment_rectangles(&segment, false)? {
                context.draw_rectangle(
                    Some(color),
                    None,
                    area.inflate_thickness(Thickness::new(1.0, 0.0, 1.0, 0.0)),
                    2.0,
                    2.0,
                    &Default::default(),
                );
            }
            Ok::<_, VisualLineError>(())
        };
        let execution = paint.execution.borrow().clone();
        for place in paint.breakpoints() {
            if execution.as_ref().is_none_or(|own| own.end <= place.start || own.start >= place.end) {
                fill(context, &place, &palette.breakpoint)?;
            }
        }
        if let Some(place) = &*paint.call.borrow() {
            fill(context, place, &palette.call)?;
        }
        if let Some(place) = &execution {
            fill(context, place, &palette.execution)?;
        }
        let width = view.content_viewport();
        let pen: Rc<dyn IPen> = Pen::with_brush(Some(palette.separator.clone()), 1.0).into();
        for line in paint.separators.borrow().iter() {
            if let Some(area) = view.visual_line_bounds(*line) {
                let top = area.y.round() + 0.5;
                context.draw_line(&pen, Point::new(width.x, top), Point::new(width.right(), top));
            }
        }
        for flaw in paint.flaws.borrow().iter().filter(|flaw| !flaw.is_syntax) {
            let color = if flaw.is_warning { &palette.warning } else { &palette.error };
            let length = flaw.place.len().max(1);
            let length = length.min(paint.file.document.text_length().saturating_sub(flaw.place.start));
            for area in view.segment_rectangles(&SimpleSegment { offset: flaw.place.start, length }, false)? {
                draw_wave(context, area, color);
            }
        }
        Ok(())
    }
}

/// A wave below a word.
fn draw_wave(context: &mut DrawingContext, area: Rect, color: &Rc<dyn IBrush>) {
    const STEP: f64 = 2.0;
    let bottom = area.bottom() - 1.0;
    let geometry = StreamGeometry::new();
    {
        let mut open = geometry.open();
        open.begin_figure(Point::new(area.x, bottom), false);
        let mut x = area.x;
        let mut is_up = true;
        while x < area.right() {
            x += STEP;
            open.line_to(Point::new(x, if is_up { bottom - STEP } else { bottom }), true);
            is_up = !is_up;
        }
        open.end_figure(false);
    }
    let pen: Rc<dyn IPen> = Pen::with_brush(Some(color.clone()), 1.0).into();
    let geometry: Ref<Geometry> = geometry.into_ref();
    context.draw_geometry(None, Some(&pen), &geometry);
}

/// The margin with the breakpoints, the bookmarks and the statement that comes next.
#[repr(C)]
pub struct MarkMargin {
    base: Control,
    paint: OnceCell<Rc<Paint>>,
    view: RefCell<Option<WeakRef<TextArea>>>,
    toggle: RefCell<Option<Toggle>>,
}

/// What a press beside a line does.
type Toggle = Rc<dyn Fn(usize)>;

const WIDTH: f64 = 18.0;

ferro_class!(MarkMargin: Control);
ferroui_base::ferro_class_info!(MarkMargin { new: MarkMargin::new });
ferro_impl_classes!(MarkMargin: StyledElementImpl, InteractiveImpl, FerroObjectImpl, ControlImpl);

impl LayoutableImpl for MarkMargin {
    fn measure_override(_: &Self, _: Size) -> Size {
        Size::new(WIDTH, 0.0)
    }
}

impl InputElementImpl for MarkMargin {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        let Some(line) = this.line_at(e.get_position(Some(this)).y) else { return };
        let toggle = this.toggle.borrow().clone();
        if let Some(toggle) = toggle {
            toggle(line);
        }
        e.set_handled(true);
    }
}

impl VisualImpl for MarkMargin {
    fn render(this: &Self, context: &mut DrawingContext) {
        let size = this.bounds().size();
        let background = Role::Raised.of(this);
        context.draw_rectangle(Some(&background), None, Rect::from_size(size), 0.0, 0.0, &Default::default());
        let (Some(paint), Some(view)) = (this.paint.get(), this.view()) else { return };
        let breakpoints = paint.file.lines_with(Mark::Breakpoint);
        let bookmarks = paint.file.lines_with(Mark::Bookmark);
        let line_of = |place: &Option<Range<usize>>| {
            let place = place.as_ref()?;
            paint.file.document.get_line_by_offset(place.start).ok().map(|line| line.line_number)
        };
        let (execution, call) = (line_of(&paint.execution.borrow()), line_of(&paint.call.borrow()));
        for (line, area) in this.lines(&view) {
            let middle = Point::new(WIDTH / 2.0, area.center().y);
            let height = view.line_height().min(area.height);
            let middle = Point::new(middle.x, area.y + height / 2.0);
            if bookmarks.binary_search(&line).is_ok() {
                let color = brush(0xFF2F_80DA);
                let place = Rect::new(middle.x - 6.0, middle.y - 5.0, 12.0, 10.0);
                context.draw_rectangle(Some(&color), None, place, 3.0, 3.0, &Default::default());
            }
            if breakpoints.binary_search(&line).is_ok() {
                context.draw_ellipse_at(Some(&brush(0xFFC4_2B2B)), None, middle, 5.5, 5.5);
            }
            for (own, color) in [(call, 0xFF3A_A655), (execution, 0xFFE8_B400)] {
                if own == Some(line) {
                    draw_arrow(context, middle, color);
                }
            }
        }
    }
}

fn draw_arrow(context: &mut DrawingContext, middle: Point, color: u32) {
    let geometry = StreamGeometry::new();
    {
        let mut open = geometry.open();
        let at = |x: f64, y: f64| Point::new(middle.x + x, middle.y + y);
        open.begin_figure(at(-5.5, -2.0), true);
        for point in [at(0.0, -2.0), at(0.0, -5.0), at(5.5, 0.0), at(0.0, 5.0), at(0.0, 2.0), at(-5.5, 2.0)] {
            open.line_to(point, true);
        }
        open.end_figure(true);
    }
    let pen: Rc<dyn IPen> = Pen::with_brush(Some(brush(0xFF70_5400)), 0.8).into();
    let geometry: Ref<Geometry> = geometry.into_ref();
    context.draw_geometry(Some(&brush(color)), Some(&pen), &geometry);
}

impl MarkMargin {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Control::construct(), paint: OnceCell::new(), view: RefCell::default(), toggle: RefCell::default() }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Puts a margin beside the code of an editor. A press on it runs `toggle` with the line.
    pub(super) fn attach(editor: &TextEditor, paint: &Rc<Paint>, toggle: impl Fn(usize) + 'static) -> Ref<Self> {
        let this = Self::new();
        _ = this.paint.set(paint.clone());
        *this.toggle.borrow_mut() = Some(Rc::new(toggle));
        this.set_cursor(Some(Cursor::new(StandardCursorType::Arrow)));
        themed(&this, |this| this.invalidate_visual());
        let control: Ref<Control> = (&this).into_ref();
        let margin = TextViewMargin::with_behavior(control, Rc::new(MarginOf(this.downgrade())));
        let inserted = editor.text_area().insert_left_margin(0, margin);
        debug_assert!(inserted.is_ok());
        this
    }

    fn view(&self) -> Option<Ref<TextArea>> {
        self.view.borrow().as_ref().and_then(WeakRef::upgrade)
    }

    /// The visible lines with their places in the margin.
    fn lines(&self, view: &TextArea) -> Vec<(usize, Rect)> {
        let offset = view.translate_point(Point::new(0.0, 0.0), self).unwrap_or_default();
        let lines = view.visible_visual_lines().unwrap_or_default();
        lines.iter().map(|own| (own.line.first_document_line().line_number(), own.bounds.translate(offset.into()))).collect()
    }

    fn line_at(&self, y: f64) -> Option<usize> {
        let view = self.view()?;
        self.lines(&view).into_iter().find(|(_, area)| (area.y..area.bottom()).contains(&y)).map(|(line, _)| line)
    }
}

/// Lets the margin follow the code.
struct MarginOf(WeakRef<MarkMargin>);

impl ITextViewConnect for MarginOf {
    fn add_to_text_view(&self, view: &TextArea) {
        if let Some(margin) = self.0.upgrade() {
            *margin.view.borrow_mut() = Some(view.to_ref().downgrade());
        }
    }

    fn remove_from_text_view(&self, _: &TextArea) {
        if let Some(margin) = self.0.upgrade() {
            margin.view.take();
        }
    }
}

impl ITextViewMargin for MarginOf {
    fn viewport_changed(&self, _: &TextArea) {
        if let Some(margin) = self.0.upgrade() {
            margin.invalidate_visual();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colored(line: &str) -> Vec<&str> {
        inks_of_line(line, false).into_iter().map(|(place, _)| &line[place]).collect()
    }

    #[test]
    fn words_of_the_language_are_colored() {
        assert_eq!(colored("Public Property Get Name() As String"), ["Public", "Property", "Get", "As", "String"]);
        assert_eq!(colored("x.Open Name, Step"), Vec::<&str>::new());
        assert_eq!(colored("For i = 1 To 5 Step 2 ' all"), ["For", "To", "Step", "' all"]);
        assert_eq!(colored("Debug.Print CStr(5); x.Print"), ["Debug", "Print", "CStr"]);
        assert_eq!(colored("Option Explicit: Line = 5"), ["Option", "Explicit"]);
        assert_eq!(colored("Open f For Binary Access Read As #1"), ["Open", "For", "Binary", "Access", "Read", "As"]);
        assert_eq!(colored("Name a As b"), ["Name", "As"]);
        assert_eq!(colored("Name = 5"), Vec::<&str>::new());
        assert_eq!(colored("On Error GoTo 0"), ["On", "Error", "GoTo"]);
    }

    #[test]
    fn comments_go_on() {
        assert!(goes_on_comment(["' one _"].into_iter()));
        assert!(goes_on_comment(["two _", "' one _"].into_iter()));
        assert!(!goes_on_comment(["x = 1 + _"].into_iter()));
        assert!(!goes_on_comment(["' one", "' two _"].into_iter()));
    }
}
