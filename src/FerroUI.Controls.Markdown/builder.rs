//! Turns the events of the Markdown parser into blocks of the rich text document.
//!
//! The text is untrusted, so nothing here recurses over its structure: the open elements are
//! kept on explicit stacks, spans nest only to [`MAX_INLINE_DEPTH`] (a deeper span adds its text
//! to the one around it, because layout walks nested spans recursively), and indentation, the
//! size of a table, the number of footnotes and the runs of a highlighted code block are bounded.
//!
//! The builder gives the elements their structure only. Their colours, the font of code and the
//! sizes of headings come from the properties of the control, which [`Styled`] applies after a
//! build and again whenever one of them changes, without parsing the text again.

use crate::autolink::{find_autolink, Autolink};
use crate::highlighting::{MarkdownCodeHighlighter, MarkdownCodeToken};
use crate::markdown_text_block::MarkdownImageResolver;
use ferroui_base::media::{FontStyle, FontVariants, FontWeight, TextAlignment, TextDecorations, TextWrapping};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::documents::{
    Block, Bold, Hyperlink, HyperlinkClickEventArgs, InlineCollection, InlineUIContainer, Italic, LineBreak,
    Paragraph, Run, Span, TextElement, Typography,
};
use ferroui_controls::{Border, ColumnDefinition, Control, Grid, GridLength, Image, RichTextBlock, RowDefinition};
use pulldown_cmark::utils::TextMergeStream;
use pulldown_cmark::{Alignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::collections::HashMap;
use std::rc::Rc;

/// How deep spans nest; a deeper one adds its text to the span around it.
pub(crate) const MAX_INLINE_DEPTH: usize = 16;
/// How many levels of lists and quotes indent the text; deeper ones keep this indentation.
pub(crate) const MAX_INDENT_DEPTH: usize = 12;
/// The columns of a table that are shown.
pub(crate) const MAX_TABLE_COLUMNS: usize = 64;
/// The rows of a table that are shown; a last line says how many were left out.
pub(crate) const MAX_TABLE_ROWS: usize = 2000;
/// The footnotes that are numbered; the definitions past them are left out.
pub(crate) const MAX_FOOTNOTES: usize = 1000;
/// The tokens of one code block that the highlighter colours; the rest of the block is plain.
pub(crate) const MAX_CODE_TOKENS: usize = 20_000;

const INDENT: f64 = 24.0;
const BLOCK_SPACING: f64 = 12.0;

/// The parser options: CommonMark with the extensions of GitHub that the parser has.
pub(crate) fn parser_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_GFM
}

/// What the document is built with.
pub(crate) struct BuildOptions {
    pub image_resolver: Option<MarkdownImageResolver>,
    pub code_highlighter: Option<MarkdownCodeHighlighter>,
    /// Called when a link is clicked, before its address is opened.
    pub on_link: Rc<dyn Fn(&HyperlinkClickEventArgs)>,
}

/// How a control sized by the control's width follows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Sizing {
    /// A thematic break: as wide as the control.
    Width,
    /// An image: at most as wide as the control.
    MaxWidth,
}

/// The elements whose look comes from the properties of the control.
#[derive(Default)]
pub(crate) struct Styled {
    /// The runs and paragraphs of code; `true` when the text takes the code foreground (a
    /// highlighted run has its own).
    pub code: Vec<(Ref<TextElement>, bool)>,
    /// Quotes, notes and the line under a cut table: the quote foreground.
    pub quotes: Vec<Ref<Paragraph>>,
    pub rules: Vec<Ref<Border>>,
    /// The borders of tables and their cells; `true` for a cell of the head.
    pub table_cells: Vec<(Ref<Border>, bool)>,
    pub headings: Vec<(Ref<Paragraph>, u8)>,
    /// The controls that follow the width of the control.
    pub sized: Vec<(Ref<Control>, Sizing)>,
}

/// The built document.
pub(crate) struct Built {
    pub blocks: Vec<Ref<Block>>,
    pub styled: Styled,
}

/// Whether a link may open its address: a relative address, which only an application's handler
/// can use, or one of the schemes that open a page or a mail. Others (`file:`, `javascript:`, an
/// application's own scheme) stay text, because the Markdown may come from anyone.
pub(crate) fn is_safe_link(address: &str) -> bool {
    let address = address.trim_start();
    let scheme_end = address.find(|c: char| matches!(c, ':' | '/' | '?' | '#'));
    match scheme_end {
        Some(end) if address.as_bytes()[end] == b':' => {
            let scheme = &address[..end];
            ["http", "https", "mailto"].iter().any(|safe| scheme.eq_ignore_ascii_case(safe))
        }
        _ => true,
    }
}

/// The size of a heading as a multiple of the font size of the control.
pub(crate) fn heading_scale(level: u8) -> f64 {
    match level {
        1 => 2.0,
        2 => 1.5,
        3 => 1.25,
        4 => 1.125,
        5 => 1.0,
        _ => 0.875,
    }
}

fn heading_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn alert_title(kind: BlockQuoteKind) -> &'static str {
    match kind {
        BlockQuoteKind::Note => "Note",
        BlockQuoteKind::Tip => "Tip",
        BlockQuoteKind::Important => "Important",
        BlockQuoteKind::Warning => "Warning",
        BlockQuoteKind::Caution => "Caution",
    }
}

/// A table while its cells are read.
struct TableState {
    alignments: Vec<Alignment>,
    rows: Vec<Vec<Ref<Paragraph>>>,
    row: Vec<Ref<Paragraph>>,
    in_head: bool,
    head_rows: usize,
    left_out_rows: usize,
}

/// A footnote definition while its blocks are read.
struct FootnoteState {
    number: usize,
    blocks: Vec<Ref<Block>>,
}

struct Builder<'a> {
    options: &'a BuildOptions,
    blocks: Vec<Ref<Block>>,
    styled: Styled,
    paragraph: Option<Ref<Paragraph>>,
    /// The open spans; `None` for one past [`MAX_INLINE_DEPTH`].
    spans: Vec<Option<Ref<Span>>>,
    /// How many links are open: text inside a link is not searched for addresses.
    link_depth: usize,
    /// The open lists: the next number of an ordered list.
    lists: Vec<Option<u64>>,
    quote_depth: usize,
    /// The marker of a list item or a footnote whose first paragraph has not started.
    item_open: bool,
    /// The text and the language of the code block being read.
    code: Option<(String, Option<String>)>,
    /// The text of the HTML block being read, shown as text.
    html: Option<String>,
    /// The alternative text of the images being read, innermost last.
    images: Vec<(String, String)>,
    table: Option<TableState>,
    cell: Option<Ref<Paragraph>>,
    /// The number of each footnote label, in the order the labels first appear.
    footnote_numbers: HashMap<String, usize>,
    footnote: Option<FootnoteState>,
    footnotes: Vec<FootnoteState>,
}

/// Builds the blocks of `markdown`.
pub(crate) fn build(markdown: &str, options: &BuildOptions) -> Built {
    let mut builder = Builder {
        options,
        blocks: Vec::new(),
        styled: Styled::default(),
        paragraph: None,
        spans: Vec::new(),
        link_depth: 0,
        lists: Vec::new(),
        quote_depth: 0,
        item_open: false,
        code: None,
        html: None,
        images: Vec::new(),
        table: None,
        cell: None,
        footnote_numbers: HashMap::new(),
        footnote: None,
        footnotes: Vec::new(),
    };
    // Adjacent text events are merged, so that an address split by the parser is found whole.
    for event in TextMergeStream::new(Parser::new_ext(markdown, parser_options())) {
        builder.event(event);
    }
    builder.close_paragraph();
    builder.close_footnote();
    builder.append_footnotes();
    Built { blocks: builder.blocks, styled: builder.styled }
}

impl Builder<'_> {
    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text),
            // HTML is shown as the text it is, and never interpreted.
            Event::Html(text) => match &mut self.html {
                Some(html) => html.push_str(&text),
                None => self.plain_text(&text),
            },
            Event::InlineHtml(text) => self.plain_text(&text),
            Event::Code(text) => self.inline_code(&text),
            Event::SoftBreak => self.plain_text(" "),
            Event::HardBreak => {
                if self.images.is_empty() {
                    self.inlines().add(LineBreak::new());
                }
            }
            Event::Rule => self.rule(),
            Event::TaskListMarker(checked) => self.plain_text(if checked { "\u{2611} " } else { "\u{2610} " }),
            Event::FootnoteReference(label) => self.footnote_reference(&label),
            // The options that produce the others are not turned on.
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => {
                if self.cell.is_none() && !self.item_open {
                    self.close_paragraph();
                }
                self.item_open = false;
            }
            Tag::Heading { level, .. } => {
                self.close_paragraph();
                let level = heading_number(level);
                let paragraph = self.open_paragraph();
                paragraph.set_font_weight(FontWeight::SemiBold);
                AutomationProperties::set_heading_level(&paragraph, i32::from(level));
                self.styled.headings.push((paragraph, level));
            }
            Tag::BlockQuote(kind) => {
                self.close_paragraph();
                self.quote_depth += 1;
                if let Some(kind) = kind {
                    let title = self.open_paragraph();
                    let bold = Bold::new();
                    bold.inlines().add(Run::with_text(Some(alert_title(kind))));
                    title.inlines().add(bold);
                    self.close_paragraph();
                }
            }
            Tag::CodeBlock(kind) => {
                self.close_paragraph();
                let language = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.split_whitespace().next().filter(|language| !language.is_empty()).map(str::to_owned)
                    }
                    CodeBlockKind::Indented => None,
                };
                self.code = Some((String::new(), language));
            }
            Tag::HtmlBlock => {
                self.close_paragraph();
                self.html = Some(String::new());
            }
            Tag::List(first) => {
                self.close_paragraph();
                self.item_open = false;
                self.lists.push(first);
            }
            Tag::Item => {
                self.close_paragraph();
                let marker = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        let marker = format!("{number}. ");
                        *number = number.saturating_add(1);
                        marker
                    }
                    _ => "\u{2022} ".to_string(),
                };
                self.open_paragraph().inlines().add(Run::with_text(Some(&marker)));
                self.item_open = true;
            }
            Tag::FootnoteDefinition(label) => {
                self.close_paragraph();
                self.close_footnote();
                if let Some(number) = self.footnote_number(&label) {
                    self.footnote = Some(FootnoteState { number, blocks: Vec::new() });
                    self.open_paragraph().inlines().add(Run::with_text(Some(&format!("{number}. "))));
                    self.item_open = true;
                } else {
                    // Past the limit: the blocks of the definition go nowhere.
                    self.footnote = Some(FootnoteState { number: 0, blocks: Vec::new() });
                }
            }
            Tag::Table(alignments) => {
                self.close_paragraph();
                self.table = Some(TableState {
                    alignments,
                    rows: Vec::new(),
                    row: Vec::new(),
                    in_head: false,
                    head_rows: 0,
                    left_out_rows: 0,
                });
            }
            Tag::TableHead => {
                if let Some(table) = &mut self.table {
                    table.in_head = true;
                }
            }
            Tag::TableCell => {
                let paragraph = Paragraph::new();
                if self.table.as_ref().is_some_and(|table| table.in_head) {
                    paragraph.set_font_weight(FontWeight::SemiBold);
                }
                self.cell = Some(paragraph);
            }
            Tag::Emphasis => self.push_span(|| Italic::new().upcast()),
            Tag::Strong => self.push_span(|| Bold::new().upcast()),
            Tag::Strikethrough => self.push_span(|| {
                let span = Span::new();
                span.set_text_decorations(Some(TextDecorations::strikethrough()));
                span
            }),
            Tag::Link { dest_url, .. } => {
                self.link_depth += 1;
                let address = dest_url.into_string();
                let on_link = self.options.on_link.clone();
                self.push_span(move || link_span(address, on_link));
            }
            Tag::Image { dest_url, .. } => self.images.push((dest_url.into_string(), String::new())),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) => {
                if self.cell.is_none() {
                    self.close_paragraph();
                }
            }
            TagEnd::BlockQuote(_) => {
                self.close_paragraph();
                self.quote_depth = self.quote_depth.saturating_sub(1);
            }
            TagEnd::CodeBlock => self.close_code_block(),
            TagEnd::HtmlBlock => self.close_html_block(),
            TagEnd::List(_) => {
                self.close_paragraph();
                self.lists.pop();
            }
            TagEnd::Item => {
                self.close_paragraph();
                self.item_open = false;
            }
            TagEnd::FootnoteDefinition => {
                self.close_paragraph();
                self.item_open = false;
                self.close_footnote();
            }
            TagEnd::Table => self.close_table(),
            TagEnd::TableHead => {
                if let Some(table) = &mut self.table {
                    table.in_head = false;
                    Self::close_row(table);
                    table.head_rows = table.rows.len();
                }
            }
            TagEnd::TableRow => {
                if let Some(table) = &mut self.table {
                    Self::close_row(table);
                }
            }
            TagEnd::TableCell => {
                if let (Some(table), Some(cell)) = (&mut self.table, self.cell.take()) {
                    table.row.push(cell);
                }
            }
            TagEnd::Link => {
                self.link_depth = self.link_depth.saturating_sub(1);
                self.spans.pop();
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
                self.spans.pop();
            }
            TagEnd::Image => self.close_image(),
            _ => {}
        }
    }

    fn close_row(table: &mut TableState) {
        let row = std::mem::take(&mut table.row);
        if table.rows.len() < MAX_TABLE_ROWS {
            table.rows.push(row);
        } else {
            table.left_out_rows += 1;
        }
    }

    /// The indentation of a block at the current depth of lists and quotes.
    fn indent(&self) -> f64 {
        (self.lists.len() + self.quote_depth).min(MAX_INDENT_DEPTH) as f64 * INDENT
    }

    fn open_paragraph(&mut self) -> Ref<Paragraph> {
        if let Some(paragraph) = &self.paragraph {
            return paragraph.clone();
        }
        let paragraph = Paragraph::new();
        paragraph.set_left_indent(self.indent());
        paragraph.set_margin(Thickness::new(0.0, 0.0, 0.0, BLOCK_SPACING));
        if self.quote_depth > 0 {
            self.styled.quotes.push(paragraph.clone());
        }
        self.paragraph = Some(paragraph.clone());
        paragraph
    }

    fn close_paragraph(&mut self) {
        self.spans.clear();
        if let Some(paragraph) = self.paragraph.take() {
            self.push_block(paragraph.upcast());
        }
    }

    /// Adds a finished block to the document, or to the footnote being read.
    fn push_block(&mut self, block: Ref<Block>) {
        match &mut self.footnote {
            Some(footnote) if footnote.number == 0 => {}
            Some(footnote) => footnote.blocks.push(block),
            None => self.blocks.push(block),
        }
    }

    /// Where inline content goes now.
    fn inlines(&mut self) -> InlineCollection {
        if let Some(span) = self.spans.iter().rev().flatten().next() {
            return span.inlines();
        }
        if let Some(cell) = &self.cell {
            return cell.inlines();
        }
        self.open_paragraph().inlines()
    }

    fn push_span(&mut self, create: impl FnOnce() -> Ref<Span>) {
        if !self.images.is_empty() || self.spans.len() >= MAX_INLINE_DEPTH {
            self.spans.push(None);
            return;
        }
        let span = create();
        self.inlines().add(span.clone());
        self.spans.push(Some(span));
    }

    /// Text of the Markdown: code, the description of an image, or inline text whose web and
    /// mail addresses become links (the autolinks extension of GitHub).
    fn text(&mut self, text: &str) {
        if let Some((code, _)) = &mut self.code {
            code.push_str(text);
            return;
        }
        if let Some(html) = &mut self.html {
            html.push_str(text);
            return;
        }
        if !self.images.is_empty() || self.link_depth > 0 {
            self.plain_text(text);
            return;
        }
        let mut rest = text;
        while let Some(Autolink { start, end, address }) = find_autolink(rest) {
            if start > 0 {
                self.plain_text(&rest[..start]);
            }
            let label = &rest[start..end];
            let on_link = self.options.on_link.clone();
            let mut added = false;
            if self.spans.len() < MAX_INLINE_DEPTH {
                let span = link_span(address, on_link);
                span.inlines().add(Run::with_text(Some(label)));
                self.inlines().add(span);
                added = true;
            }
            if !added {
                self.plain_text(label);
            }
            rest = &rest[end..];
        }
        if !rest.is_empty() {
            self.plain_text(rest);
        }
    }

    /// Text added as it is.
    fn plain_text(&mut self, text: &str) {
        if let Some((code, _)) = &mut self.code {
            code.push_str(text);
        } else if let Some((_, alternative)) = self.images.last_mut() {
            alternative.push_str(text);
        } else {
            self.inlines().add(Run::with_text(Some(text)));
        }
    }

    fn inline_code(&mut self, text: &str) {
        if let Some((_, alternative)) = self.images.last_mut() {
            alternative.push_str(text);
            return;
        }
        let run = Run::with_text(Some(text));
        self.styled.code.push((run.clone().upcast(), true));
        self.inlines().add(run);
    }

    fn footnote_number(&mut self, label: &str) -> Option<usize> {
        if let Some(number) = self.footnote_numbers.get(label) {
            return Some(*number);
        }
        if self.footnote_numbers.len() >= MAX_FOOTNOTES {
            return None;
        }
        let number = self.footnote_numbers.len() + 1;
        self.footnote_numbers.insert(label.to_owned(), number);
        Some(number)
    }

    fn footnote_reference(&mut self, label: &str) {
        let Some(number) = self.footnote_number(label) else { return };
        let marker = format!("[{number}]");
        if let Some((_, alternative)) = self.images.last_mut() {
            alternative.push_str(&marker);
            return;
        }
        let run = Run::with_text(Some(&marker));
        Typography::set_variants(&run, FontVariants::Superscript);
        self.inlines().add(run);
    }

    fn close_footnote(&mut self) {
        if let Some(footnote) = self.footnote.take() {
            if footnote.number != 0 {
                self.footnotes.push(footnote);
            }
        }
    }

    /// The footnotes after the document, by number, under a thematic break.
    fn append_footnotes(&mut self) {
        if self.footnotes.is_empty() {
            return;
        }
        let mut footnotes = std::mem::take(&mut self.footnotes);
        footnotes.sort_by_key(|footnote| footnote.number);
        self.rule();
        for footnote in footnotes {
            for block in footnote.blocks {
                if let Some(paragraph) = block.cast::<Paragraph>() {
                    self.styled.quotes.push(paragraph);
                }
                self.blocks.push(block);
            }
        }
    }

    fn close_html_block(&mut self) {
        let Some(html) = self.html.take() else { return };
        let paragraph = self.open_paragraph();
        let inlines = paragraph.inlines();
        for (index, line) in html.trim_end_matches('\n').split('\n').enumerate() {
            if index != 0 {
                inlines.add(LineBreak::new());
            }
            inlines.add(Run::with_text(Some(line)));
        }
        self.close_paragraph();
    }

    fn close_code_block(&mut self) {
        let Some((code, language)) = self.code.take() else { return };
        let code = code.strip_suffix('\n').unwrap_or(&code);
        let paragraph = self.open_paragraph();
        self.styled.code.push((paragraph.clone().upcast(), true));
        let tokens = match (&self.options.code_highlighter, language.as_deref()) {
            (Some(highlighter), Some(language)) => highlighter(language, code),
            _ => Vec::new(),
        };
        let inlines = paragraph.inlines();
        let mut at_line_start = true;
        let mut position = 0;
        for token in tokens.iter().take(MAX_CODE_TOKENS) {
            let range = token.range.clone();
            if range.start < position
                || range.end <= range.start
                || range.end > code.len()
                || !code.is_char_boundary(range.start)
                || !code.is_char_boundary(range.end)
            {
                continue;
            }
            if range.start > position {
                self.code_piece(&inlines, &code[position..range.start], None, &mut at_line_start);
            }
            self.code_piece(&inlines, &code[range.clone()], Some(token), &mut at_line_start);
            position = range.end;
        }
        if position < code.len() || code.is_empty() {
            self.code_piece(&inlines, &code[position..], None, &mut at_line_start);
        }
        self.close_paragraph();
    }

    /// Adds a piece of a code block, a line break for each of its line ends.
    fn code_piece(
        &mut self,
        inlines: &InlineCollection,
        text: &str,
        token: Option<&MarkdownCodeToken>,
        at_line_start: &mut bool,
    ) {
        for (index, line) in text.split('\n').enumerate() {
            if index != 0 {
                inlines.add(LineBreak::new());
                *at_line_start = true;
            }
            if line.is_empty() && !*at_line_start {
                continue;
            }
            let run = Run::with_text(Some(line));
            let takes_foreground = match token {
                Some(token) => {
                    if let Some(color) = token.foreground {
                        run.set_foreground(Some(Rc::new(ImmutableSolidColorBrush::new(color))));
                    }
                    if token.is_bold {
                        run.set_font_weight(FontWeight::Bold);
                    }
                    if token.is_italic {
                        run.set_font_style(FontStyle::Italic);
                    }
                    token.foreground.is_none()
                }
                None => true,
            };
            self.styled.code.push((run.clone().upcast(), takes_foreground));
            inlines.add(run);
            *at_line_start = false;
        }
    }

    fn close_image(&mut self) {
        let Some((address, alternative)) = self.images.pop() else { return };
        if !self.images.is_empty() {
            // An image inside the description of an image is part of that description.
            if let Some((_, outer)) = self.images.last_mut() {
                outer.push_str(&alternative);
            }
            return;
        }
        let source = self.options.image_resolver.as_ref().and_then(|resolve| resolve(&address));
        match source {
            Some(source) => {
                let image = Image::new();
                image.set_source(Some(source));
                AutomationProperties::set_name(&image, Some(alternative.as_str()));
                self.styled.sized.push((image.clone().upcast(), Sizing::MaxWidth));
                self.inlines().add(InlineUIContainer::with_child(image));
            }
            None if !alternative.is_empty() => self.plain_text(&alternative),
            None => {}
        }
    }

    fn rule(&mut self) {
        self.close_paragraph();
        let rule = Border::new();
        rule.set_height(1.0);
        let paragraph = self.open_paragraph();
        paragraph.inlines().add(InlineUIContainer::with_child(rule.clone()));
        self.styled.sized.push((rule.clone().upcast(), Sizing::Width));
        self.styled.rules.push(rule);
        self.close_paragraph();
    }

    fn close_table(&mut self) {
        let Some(table) = self.table.take() else { return };
        self.cell = None;
        let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0).min(MAX_TABLE_COLUMNS);
        if columns == 0 {
            return;
        }
        let grid = Grid::new();
        for _ in 0..columns {
            grid.column_definitions().add(ColumnDefinition::with_width(GridLength::AUTO));
        }
        for _ in 0..table.rows.len() {
            grid.row_definitions().add(RowDefinition::with_height(GridLength::AUTO));
        }
        for (row_index, row) in table.rows.into_iter().enumerate() {
            let is_head = row_index < table.head_rows;
            for (column, paragraph) in row.into_iter().take(columns).enumerate() {
                if let Some(alignment) = table.alignments.get(column).and_then(|alignment| match alignment {
                    Alignment::None => None,
                    Alignment::Left => Some(TextAlignment::Left),
                    Alignment::Center => Some(TextAlignment::Center),
                    Alignment::Right => Some(TextAlignment::Right),
                }) {
                    paragraph.set_text_alignment(alignment);
                }
                let text = RichTextBlock::new();
                text.set_text_wrapping(TextWrapping::NoWrap);
                text.set_padding(Thickness::new(8.0, 4.0, 8.0, 4.0));
                text.blocks().add(paragraph);
                // Each cell draws its right and bottom edge; the table draws its left and top.
                let cell = Border::new();
                cell.set_border_thickness(Thickness::new(0.0, 0.0, 1.0, 1.0));
                cell.set_child(Some(text.upcast()));
                self.styled.table_cells.push((cell.clone(), is_head));
                let control: Ref<Control> = cell.upcast();
                Grid::set_column(&control, column as i32);
                Grid::set_row(&control, row_index as i32);
                grid.children().add(control);
            }
        }
        let frame = Border::new();
        frame.set_border_thickness(Thickness::new(1.0, 1.0, 0.0, 0.0));
        frame.set_child(Some(grid.upcast()));
        self.styled.table_cells.push((frame.clone(), false));
        let paragraph = self.open_paragraph();
        paragraph.inlines().add(InlineUIContainer::with_child(frame));
        self.close_paragraph();
        if table.left_out_rows > 0 {
            let note = self.open_paragraph();
            note.inlines().add(Run::with_text(Some(&format!("{} more rows", table.left_out_rows))));
            self.styled.quotes.push(note);
            self.close_paragraph();
        }
    }
}

/// The span of a link: a hyperlink for an address that may open, plain text for another.
fn link_span(address: String, on_link: Rc<dyn Fn(&HyperlinkClickEventArgs)>) -> Ref<Span> {
    if !is_safe_link(&address) {
        return Span::new();
    }
    let link = Hyperlink::new();
    link.set_navigate_uri(Some(address));
    link.click(move |args| on_link(args)).detach();
    link.upcast()
}
