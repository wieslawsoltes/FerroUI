//! Tables: the widths of the columns, the heights of the rows, and rows over two pages.

use crate::context::Context;
use crate::exclusion::Exclusions;
use crate::flow::{Again, Content, Flow, Stop, Token};
use crate::node::{CellNode, Node, RowNode, TableNode};
use crate::objects::Place;
use crate::page::Notes;
use crate::shape::{Live, NoteAt, Uses};
use crate::units::{eighths, twips};
use ferroui_word_model::*;
use std::rc::Rc;
use std::sync::Arc;

/// The columns of a table in a width of the page.
#[derive(Clone, Debug, Default)]
pub(crate) struct Grid {
    /// The left edge of the table, from the left edge of the column of text.
    pub left: f64,
    /// The edges of the columns from left to right, from the left edge of the table.
    pub edges: Vec<f64>,
    /// The distance of the cells, when they do not touch.
    pub spacing: f64,
    pub right_to_left: bool,
}

impl Grid {
    pub fn width(&self) -> f64 {
        self.edges.last().copied().unwrap_or(0.0)
    }

    /// The left and the right edge of cells over columns of the grid.
    fn span(&self, column: usize, span: usize) -> (f64, f64) {
        let last = self.edges.len() - 1;
        let (from, to) = (column.min(last), (column + span).min(last));
        if self.right_to_left {
            let width = self.width();
            (width - self.edges[to], width - self.edges[from])
        } else {
            (self.edges[from], self.edges[to])
        }
    }
}

/// The margins of a cell: left, top, right, bottom.
fn margins(table: &TableProps, cell: &CellNode) -> [f64; 4] {
    let usual = table.cell_margins.unwrap_or_default();
    let own = cell.props.margins.unwrap_or_default();
    // Without a table style there are margins of 0.08 inches at the sides.
    [
        twips(own.left.or(usual.left).unwrap_or(115)),
        twips(own.top.or(usual.top).unwrap_or(0)),
        twips(own.right.or(usual.right).unwrap_or(115)),
        twips(own.bottom.or(usual.bottom).unwrap_or(0)),
    ]
}

impl CellNode {
    /// The widths of the widest word and of the whole text on one line, with the margins.
    fn widths(&self, context: &Context, table: &TableProps, live: &Live) -> (f64, f64) {
        if let Some((least, most)) = self.widths.get() {
            return (f64::from(least), f64::from(most));
        }
        let (mut least, mut most) = (0f64, 0f64);
        // The lines of turned text lie side by side: their heights are the width of the cell.
        let turned = self.turns() != 0;
        for node in self.nodes.iter().filter(|_| turned) {
            if let Node::Paragraph(node) = node {
                if !node.hidden {
                    let metrics = node.metrics(context);
                    let mark = &node.shape(context, live).mark;
                    least += metrics.space_before() + metrics.space_after() + mark.size * 1.2;
                }
            }
        }
        most = most.max(least);
        for node in self.nodes.iter().filter(|_| !turned) {
            let (one, other) = match node {
                Node::Paragraph(node) if !node.hidden => crate::lines::widths(context, node, live),
                Node::Table(node) => {
                    let grid = node.grid(context, 0.0, live);
                    (grid.width(), grid.width())
                }
                _ => continue,
            };
            least = least.max(one);
            most = most.max(other);
        }
        let [left, _, right, _] = margins(table, self);
        if self.props.no_wrap == Some(true) {
            least = most;
        }
        let (least, most) = (least + left + right + 0.5, most + left + right + 0.5);
        self.widths.set(Some((least as f32, most as f32)));
        (least, most)
    }

    fn turns(&self) -> i32 {
        self.props.text_direction.map_or(0, TextDirection::turns)
    }

    fn merge(&self) -> Option<CellMerge> {
        self.props.vertical_merge
    }
}

impl TableNode {
    /// The columns of the table for a width of the text.
    pub fn grid(&self, context: &Context, available: f64, live: &Live) -> Rc<Grid> {
        if let Some((known, grid)) = &*self.grid.borrow() {
            if *known == available {
                return grid.clone();
            }
        }
        let grid = Rc::new(self.make_grid(context, available, live));
        *self.grid.borrow_mut() = Some((available, grid.clone()));
        grid
    }

    fn make_grid(&self, context: &Context, available: f64, live: &Live) -> Grid {
        let props = &self.props;
        let count = self.columns.max(1);
        let listed = &self.table().grid;
        let mut widths: Vec<f64> = (0..count)
            .map(|column| listed.get(column).map_or(0.0, |width| twips(*width)))
            .collect();
        let spacing = props
            .cell_spacing
            .and_then(Measure::twips)
            .map_or(0.0, |space| twips(space).max(0.0));
        let usual = props.cell_margins.unwrap_or_default();
        let [left_side, right_side] =
            [usual.left, usual.right].map(|margin| twips(margin.unwrap_or(115)));
        // Text in the first cell stands at the edge of the text around the table, unless the
        // document says it is newer than that. So a whole width has the margins outside too.
        let outside = context.compatibility_mode() < 15 && props.position.is_none();
        let total = match props.width.unwrap_or_default() {
            Measure::Twips(width) if width > 0 => Some(twips(width)),
            Measure::Percent(percent) if percent > 0 && available > 0.0 => {
                let more = if outside { left_side + right_side } else { 0.0 };
                Some((available + more) * f64::from(percent) / 5000.0)
            }
            _ => None,
        };
        let fixed = props.layout == Some(TableLayout::Fixed);

        // What the cells ask for. A width over several columns counts only where no single cell
        // says more.
        let whole = total.unwrap_or(available);
        let wish = |cell: &CellNode| match cell.props.width.unwrap_or_default() {
            Measure::Twips(width) if width > 0 => Some(twips(width)),
            Measure::Percent(percent) if percent > 0 && whole > 0.0 => {
                Some(whole * f64::from(percent) / 5000.0)
            }
            _ => None,
        };
        let mut wishes: Vec<Option<f64>> = vec![None; count];
        let cells = || self.rows.iter().flat_map(|row| &row.cells);
        for cell in cells().filter(|cell| cell.span == 1) {
            if let (Some(width), Some(wish_of)) = (wish(cell), wishes.get_mut(cell.column)) {
                *wish_of = Some(wish_of.map_or(width, |known: f64| known.max(width)));
            }
        }
        let asked = wishes.iter().any(Option::is_some) || cells().any(|cell| wish(cell).is_some());
        for (width, wish) in widths.iter_mut().zip(&wishes) {
            if let Some(wish) = wish {
                *width = *wish;
            }
        }
        for cell in cells().filter(|cell| cell.span > 1) {
            let Some(width) = wish(cell) else { continue };
            let range = cell.column..(cell.column + cell.span).min(count);
            let known: f64 = widths[range.clone()].iter().sum();
            let open = range
                .clone()
                .filter(|column| widths[*column] == 0.0)
                .count();
            if open > 0 && width > known {
                for column in range.filter(|column| wishes[*column].is_none()) {
                    if widths[column] == 0.0 {
                        widths[column] = (width - known) / open as f64;
                    }
                }
            }
        }

        let by_content = !fixed && (!asked || widths.contains(&0.0));
        if by_content && total.is_none() {
            widths = self.content_widths(context, available, live, &wishes);
        } else if widths.iter().all(|width| *width == 0.0) {
            widths = vec![total.unwrap_or(available).max(1.0) / count as f64; count];
        } else {
            for width in &mut widths {
                if *width == 0.0 {
                    *width = 8.0;
                }
            }
        }
        if let Some(total) = total {
            let sum: f64 = widths.iter().sum();
            let scale = total / sum;
            if sum > 0.0 && (scale - 1.0).abs() > 0.001 && (!fixed || !asked) {
                widths.iter_mut().for_each(|width| *width *= scale);
            }
        }
        if !fixed {
            self.widen(
                context,
                &mut widths,
                total.unwrap_or(available).max(available),
                live,
            );
        }

        let mut edges = Vec::with_capacity(count + 1);
        let mut edge = 0.0;
        edges.push(edge);
        for width in &widths {
            edge += width;
            edges.push(edge);
        }
        let width = edge;
        let right_to_left = props.right_to_left == Some(true);
        let outdent = if outside { left_side } else { 0.0 };
        let indent = props.indent.and_then(Measure::twips).map_or(0.0, twips);
        let free = available - width;
        let row_side = self.rows.first().and_then(|row| row.props.justification);
        let left = match (
            props
                .justification
                .or(row_side)
                .unwrap_or(Justification::Start),
            right_to_left,
        ) {
            (Justification::Center, _) => free / 2.0,
            (Justification::End, false) | (Justification::Start, true) => {
                free + outdent - if right_to_left { indent } else { 0.0 }
            }
            (Justification::End, true) => 0.0,
            _ => indent - outdent,
        };
        Grid {
            left,
            edges,
            spacing,
            right_to_left,
        }
    }

    /// The widths by what is in the cells, as a table without any width gets them.
    fn content_widths(
        &self,
        context: &Context,
        available: f64,
        live: &Live,
        wishes: &[Option<f64>],
    ) -> Vec<f64> {
        let count = self.columns.max(1);
        let mut least = vec![8.0f64; count];
        let mut most = vec![8.0f64; count];
        for cell in self
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .filter(|cell| cell.span == 1)
        {
            let (one, other) = cell.widths(context, &self.props, live);
            least[cell.column] = least[cell.column].max(one);
            most[cell.column] = most[cell.column].max(other);
        }
        for cell in self
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .filter(|cell| cell.span > 1)
        {
            let (one, other) = cell.widths(context, &self.props, live);
            let range = cell.column..(cell.column + cell.span).min(count);
            for (widths, wanted) in [(&mut least, one), (&mut most, other)] {
                let known: f64 = widths[range.clone()].iter().sum();
                if wanted > known {
                    let more = (wanted - known) / range.len() as f64;
                    widths[range.clone()]
                        .iter_mut()
                        .for_each(|width| *width += more);
                }
            }
        }
        for (column, wish) in wishes.iter().enumerate() {
            if let Some(wish) = wish {
                most[column] = wish.max(least[column]);
                least[column] = most[column];
            }
        }
        let (low, high): (f64, f64) = (least.iter().sum(), most.iter().sum());
        if high <= available || available <= 0.0 {
            return most;
        }
        if low >= available {
            return least;
        }
        let share = (available - low) / (high - low);
        least
            .iter()
            .zip(&most)
            .map(|(least, most)| least + (most - least) * share)
            .collect()
    }

    /// Makes columns wider that are narrower than their widest word, and others narrower.
    fn widen(&self, context: &Context, widths: &mut [f64], limit: f64, live: &Live) {
        let mut least = vec![0f64; widths.len()];
        for cell in self
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .filter(|cell| cell.span == 1)
        {
            let Some(width) = widths.get(cell.column) else {
                continue;
            };
            if cell.widths.get().is_none()
                && cell.turns() == 0
                && surely_fits(context, &self.props, cell, *width)
            {
                continue;
            }
            least[cell.column] = least[cell.column].max(cell.widths(context, &self.props, live).0);
        }
        let missing: f64 = widths
            .iter()
            .zip(&least)
            .map(|(width, least)| (least - width).max(0.0))
            .sum();
        if missing <= 0.01 {
            return;
        }
        let spare: f64 = widths
            .iter()
            .zip(&least)
            .map(|(width, least)| (width - least.max(16.0)).max(0.0))
            .sum();
        let total: f64 = widths.iter().sum();
        // The table grows while there is room, and then takes from the other columns.
        let grows = (limit - total).clamp(0.0, missing);
        let takes = (missing - grows).min(spare);
        let given = if missing > 0.0 {
            (grows + takes) / missing
        } else {
            0.0
        };
        for (width, least) in widths.iter_mut().zip(&least) {
            if *least > *width {
                *width += (least - *width) * given;
            } else if spare > 0.0 {
                *width -= (*width - least.max(16.0)).max(0.0) / spare * takes;
            }
        }
    }
}

/// Whether the words of a cell fit without a look at their glyphs: most cells of most tables do,
/// and need no glyphs before they are seen.
fn surely_fits(context: &Context, table: &TableProps, cell: &CellNode, width: f64) -> bool {
    if cell.props.no_wrap == Some(true) {
        return false;
    }
    let [left, _, right, _] = margins(table, cell);
    let room = width - left - right;
    cell.nodes.iter().all(|node| match node {
        Node::Paragraph(node) => {
            let paragraph = node.paragraph();
            let props = node.props();
            let sides = twips(
                props.indent_start.unwrap_or(0).max(0) + props.indent_end.unwrap_or(0).max(0),
            );
            let mut size = 0f64;
            for run in &paragraph.runs {
                if matches!(run.content, Content_::Object(_)) {
                    return false;
                }
                size = size.max(context.look(&run.props, &node.format).size);
            }
            let (mut longest, mut count) = (0, 0);
            for &unit in &paragraph.text {
                // Text of East Asia breaks at each character, which is as wide as it is high.
                count = if unit <= 0x20 { 0 } else { count + 1 };
                longest = longest.max(count);
            }
            f64::from(longest) * size * 1.1 + sides <= room
        }
        Node::Table(_) => false,
        Node::Hidden(_) => true,
    })
}

use ferroui_word_model::Content as Content_;

/// Where a table goes on.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RowsToken {
    pub row: usize,
    /// The rest of the cells of a row that is divided; nothing for a cell that is done.
    pub cells: Option<Vec<Option<Token>>>,
    /// The rest of cells that reach over the break: their row, their index there, and where they
    /// go on.
    pub spans: Vec<(usize, usize, Option<Token>)>,
}

/// A cell at its place.
#[derive(Clone)]
pub(crate) struct CellBox {
    pub node: Rc<CellNode>,
    /// The row and the index of the cell in the table.
    pub row: usize,
    pub cell: usize,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    /// The corner of the content, from the corner of the cell, before the text is turned.
    pub inner_left: f64,
    pub inner_top: f64,
    pub turns: i32,
    pub content: Rc<Content>,
}

/// A row of a table, at its place.
#[derive(Clone)]
pub(crate) struct RowBox {
    pub row: usize,
    /// From the top of the table.
    pub top: f64,
    pub height: f64,
    /// The row repeats the one of the first page.
    pub repeated: bool,
}

/// A line of a border.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Edge {
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub border: Border,
}

/// A table, or some of its rows, at its place.
pub(crate) struct TableBox {
    pub node: Rc<TableNode>,
    /// The left edge, from the left edge of the page or the cell.
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub rows: Vec<RowBox>,
    /// The cells in the order of the rows. Their places count from the corner of the table.
    pub cells: Vec<CellBox>,
    pub edges: Vec<Edge>,
}

impl TableBox {
    /// Whether all rows have to be on one page with what follows.
    pub fn keeps_with_next(&self) -> bool {
        self.rows.first().is_some_and(|row| row.row == 0) && self.node.rows.iter().all(keeps_next)
    }
}

/// A row stays with the next one when its paragraphs do.
fn keeps_next(row: &Rc<RowNode>) -> bool {
    let first = row
        .cells
        .first()
        .and_then(|cell| cell.nodes.first())
        .and_then(Node::paragraph);
    first.is_some_and(|node| node.props().keep_next == Some(true))
}

/// A table while it gets its places.
pub(crate) struct Build<'b> {
    pub context: &'b Context,
    pub live: &'b Live,
    pub node: &'b Rc<TableNode>,
    pub grid: &'b Rc<Grid>,
    pub left: f64,
    pub top: f64,
    pub bottom: f64,
    pub notes: Option<&'b mut Notes>,
    pub own_notes: &'b mut Vec<NoteAt>,
    pub uses: &'b mut Uses,
    /// Something has to go into the room.
    pub forced: bool,
}

/// A cell over several rows that has not ended.
struct Open {
    /// Its place in the list of cells.
    cell: usize,
    /// The bottom its content needs.
    bottom: f64,
}

impl Build<'_> {
    fn limit(&self) -> f64 {
        self.bottom - self.notes.as_ref().map_or(0.0, |notes| notes.height())
    }

    /// The borders of the sides of a cell: left, top, right, bottom, as the cell, its style and
    /// the table give them. The flag says that the cell itself says it.
    fn borders(&self, row: usize, cell: &CellNode) -> [(Option<Border>, bool); 4] {
        let table = self.table_borders(row);
        let own = cell.props.borders.as_deref();
        let rows = self.node.rows.len();
        let spaced = self.grid.spacing > 0.0;
        let last_row = self.last_row_of(row, cell);
        let pick = |own: Option<&Border>,
                    outer: bool,
                    outside: fn(&TableBorders) -> &Option<Border>,
                    inside: fn(&TableBorders) -> &Option<Border>| {
            if let Some(own) = own {
                return (Some(own.clone()), true);
            }
            let side = if outer && !spaced { outside } else { inside };
            (
                table.as_deref().and_then(|table| side(table).clone()),
                false,
            )
        };
        let (first, last) = (
            cell.column == 0,
            cell.column + cell.span >= self.node.columns,
        );
        let (left_outer, right_outer) = if self.grid.right_to_left {
            (last, first)
        } else {
            (first, last)
        };
        [
            pick(
                own.and_then(|own| own.left.as_ref()),
                left_outer,
                |table| &table.left,
                |table| &table.inside_v,
            ),
            pick(
                own.and_then(|own| own.top.as_ref()),
                row == 0,
                |table| &table.top,
                |table| &table.inside_h,
            ),
            pick(
                own.and_then(|own| own.right.as_ref()),
                right_outer,
                |table| &table.right,
                |table| &table.inside_v,
            ),
            pick(
                own.and_then(|own| own.bottom.as_ref()),
                last_row + 1 == rows,
                |table| &table.bottom,
                |table| &table.inside_h,
            ),
        ]
    }

    fn table_borders(&self, row: usize) -> Option<Arc<TableBorders>> {
        let exception = self.node.rows[row]
            .row
            .props
            .exceptions
            .as_ref()
            .and_then(|props| props.borders.clone());
        match (&self.node.props.borders, exception) {
            (Some(table), Some(exception)) => {
                let mut borders = TableBorders::clone(table);
                borders.apply(&exception);
                Some(Arc::new(borders))
            }
            (table, exception) => exception.or_else(|| table.clone()),
        }
    }

    /// The last row a cell covers.
    fn last_row_of(&self, row: usize, cell: &CellNode) -> usize {
        if cell.merge() != Some(CellMerge::Restart) {
            return row;
        }
        let goes_on = |row: &&Rc<RowNode>| {
            row.cells.iter().any(|other| {
                other.column == cell.column && other.merge() == Some(CellMerge::Continue)
            })
        };
        row + self.node.rows[row + 1..].iter().take_while(goes_on).count()
    }

    /// The width of the widest border at the top of a row.
    fn top_border(&self, row: usize) -> f64 {
        let cells = self.node.rows[row].cells.iter();
        cells
            .filter(|cell| cell.merge() != Some(CellMerge::Continue))
            .filter_map(|cell| self.borders(row, cell)[1].0.as_ref().map(Border::width))
            .max()
            .map_or(0.0, eighths)
    }

    /// The content of a cell in a width, up to a height.
    fn content(
        &self,
        cell: &Rc<CellNode>,
        width: f64,
        height: f64,
        from: Option<&Token>,
    ) -> Result<(Rc<Content>, Option<Token>), Again> {
        let whole = height.is_infinite() && from.is_none();
        if whole {
            if let Some((known, content)) = &*cell.content.borrow() {
                if *known == width && !content.uses.any() {
                    return Ok((content.clone(), None));
                }
            }
        }
        let place = Place::cell(width);
        let mut known: Vec<crate::exclusion::Exclusion> = Vec::new();
        for attempt in 0.. {
            let mut exclusions = Exclusions(known.clone());
            let mut flow = Flow::new(
                self.context,
                self.live,
                &place,
                &mut exclusions,
                (0.0, width),
                (0.0, height),
            );
            flow.settled = attempt > 4;
            flow.forced = false;
            flow.in_table = true;
            flow.frames = false;
            flow.soft = from.is_some();
            match flow.run(
                &cell.nodes,
                cell.nodes.len(),
                from.cloned().unwrap_or_default(),
            ) {
                Ok(flowed) => {
                    let content = Rc::new(flowed.content);
                    if whole {
                        *cell.content.borrow_mut() = Some((width, content.clone()));
                    }
                    let next = (flowed.stop != Stop::End).then_some(flowed.next);
                    return Ok((content, next));
                }
                Err(Again(exclusion)) => {
                    known.retain(|other| other.key != exclusion.key);
                    known.push(exclusion);
                }
            }
        }
        unreachable!("the last attempt settles")
    }

    pub fn run(
        &mut self,
        from: Option<Rc<RowsToken>>,
    ) -> Result<(Option<TableBox>, Option<RowsToken>), Again> {
        let rows = &self.node.rows;
        let from = from
            .map(|token| RowsToken::clone(&token))
            .unwrap_or_default();
        let mut table = TableBox {
            node: self.node.clone(),
            left: self.left + self.grid.left,
            top: self.top,
            width: self.grid.width(),
            height: 0.0,
            rows: Vec::new(),
            cells: Vec::new(),
            edges: Vec::new(),
        };
        let headers = rows
            .iter()
            .take_while(|row| row.props.header == Some(true))
            .count();
        let mut open: Vec<Open> = Vec::new();
        let mut y = 0.0;
        if headers > 0 && headers < rows.len() && from.row >= headers {
            for row in 0..headers {
                let (height, _) = self
                    .row(&mut table, &mut open, row, y, f64::INFINITY, None, true)?
                    .unwrap_or_default();
                y += height;
            }
            // Headers that fill the page are left out.
            if y > (self.bottom - self.top) * 0.7 {
                table.rows.clear();
                table.cells.clear();
                y = 0.0;
            }
        }
        let repeated = table.rows.len();
        for (row, cell, token) in &from.spans {
            self.continue_span(
                &mut table,
                &mut open,
                *row,
                *cell,
                token.as_ref(),
                y,
                from.row,
            )?;
        }
        let mut next = None;
        let mut row = from.row;
        let mut rest = from.cells;
        while row < rows.len() {
            if !self.context.options.hidden_text && rows[row].is_hidden() {
                row += 1;
                continue;
            }
            let room = self.limit() - self.top - y;
            let marks = (
                table.cells.len(),
                open.len(),
                self.notes.as_ref().map_or(0, |notes| notes.count()),
            );
            let placed = self.row(&mut table, &mut open, row, y, room, rest.as_deref(), false)?;
            let first = table.rows.len() == repeated;
            match placed {
                Some((height, None)) => {
                    table.rows.push(RowBox {
                        row,
                        top: y,
                        height,
                        repeated: false,
                    });
                    y += height;
                    rest = None;
                    row += 1;
                }
                Some((height, Some(cells))) => {
                    table.rows.push(RowBox {
                        row,
                        top: y,
                        height,
                        repeated: false,
                    });
                    y += height;
                    next = Some(RowsToken {
                        row,
                        cells: Some(cells),
                        spans: Vec::new(),
                    });
                    break;
                }
                None => {
                    table.cells.truncate(marks.0);
                    open.truncate(marks.1);
                    if first && self.forced {
                        // The row is higher than the page; a part of it goes beyond the edge.
                        let (height, _) = self
                            .row(
                                &mut table,
                                &mut open,
                                row,
                                y,
                                f64::INFINITY,
                                rest.as_deref(),
                                false,
                            )?
                            .unwrap_or_default();
                        table.rows.push(RowBox {
                            row,
                            top: y,
                            height,
                            repeated: false,
                        });
                        y += height;
                        rest = None;
                        row += 1;
                        if row < rows.len() {
                            next = Some(RowsToken {
                                row,
                                cells: None,
                                spans: Vec::new(),
                            });
                            break;
                        }
                        continue;
                    }
                    if first {
                        return Ok((None, None));
                    }
                    let mut at = row;
                    while rest.is_none()
                        && at > table.rows[repeated].row
                        && keeps_next(&rows[at - 1])
                    {
                        at -= 1;
                    }
                    if at == table.rows[repeated].row {
                        if at == 0 && !self.forced {
                            return Ok((None, None));
                        }
                        at = row;
                    }
                    while table.rows.len() > repeated
                        && table.rows.last().is_some_and(|last| last.row >= at)
                    {
                        if let Some(last) = table.rows.pop() {
                            y = last.top;
                        }
                        table.cells.retain(|cell| cell.row < at);
                        open.retain(|open| open.cell < table.cells.len());
                    }
                    next = Some(RowsToken {
                        row: at,
                        cells: rest.take(),
                        spans: Vec::new(),
                    });
                    break;
                }
            }
        }
        if let Some(next) = &mut next {
            self.close_spans(&mut table, &open, next, y)?;
        }
        table.height = y;
        self.place_content(&mut table);
        self.edges(&mut table);
        if let Some(last) = table
            .edges
            .iter()
            .filter(|edge| edge.from.1 == edge.to.1 && edge.from.1 >= y - 0.01)
            .map(|edge| edge.border.width())
            .max()
        {
            table.height += eighths(last);
        }
        Ok((Some(table), next))
    }

    /// Places the cells of a row and returns its height, with the rest of the cells when the row
    /// is divided. Nothing when the row does not fit.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)] // The state of the table.
    fn row(
        &mut self,
        table: &mut TableBox,
        open: &mut Vec<Open>,
        index: usize,
        y: f64,
        room: f64,
        rest: Option<&[Option<Token>]>,
        repeated: bool,
    ) -> Result<Option<(f64, Option<Vec<Option<Token>>>)>, Again> {
        let node = self.node.rows[index].clone();
        let props = &node.props;
        let exact = props.height_rule == Some(LineRule::Exact);
        let asked = props.height.map_or(0.0, twips);
        let border = self.top_border(index);
        let spacing = self.grid.spacing;
        let first_cell = table.cells.len();
        let first_note = self.own_notes.len();
        let mut height = asked.max(if exact { asked } else { border });
        let mut turned = Vec::new();
        for (at, cell) in node.cells.iter().enumerate() {
            if cell.merge() == Some(CellMerge::Continue) && index > 0 {
                continue;
            }
            let (mut left, mut right) = self.grid.span(cell.column, cell.span);
            if spacing > 0.0 {
                left += if cell.column == 0 {
                    spacing
                } else {
                    spacing / 2.0
                };
                right -= if cell.column + cell.span >= self.node.columns {
                    spacing
                } else {
                    spacing / 2.0
                };
            }
            let [margin_left, margin_top, margin_right, margin_bottom] =
                margins(&self.node.props, cell);
            let token = rest.and_then(|rest| rest.get(at)).cloned();
            let done = rest.is_some() && token.as_ref().is_none_or(Option::is_none);
            let token = token.flatten();
            let mut content = Rc::default();
            let turns = cell.turns();
            if turns != 0 {
                turned.push(table.cells.len());
            } else if !done {
                let width = (right - left - margin_left - margin_right).max(1.0);
                content = self.content(cell, width, f64::INFINITY, token.as_ref())?.0;
                let needed = border + margin_top + content.height + margin_bottom + spacing;
                // An empty last paragraph does not make a row higher when its mark is hidden.
                let hides = cell.props.hide_mark == Some(true) && is_blank(cell);
                if self.last_row_of(index, cell) == index && !exact && !hides {
                    height = height.max(needed);
                }
            }
            table.cells.push(CellBox {
                node: cell.clone(),
                row: index,
                cell: at,
                left,
                top: y,
                width: right - left,
                height: 0.0,
                inner_left: margin_left,
                inner_top: border + margin_top,
                turns,
                content,
            });
        }
        for &at in &turned {
            // Turned text has lines as long as the row is high.
            let cell = &table.cells[at];
            let [left, top, right, bottom] = margins(&self.node.props, &cell.node);
            let length = if exact || asked > 0.0 {
                height - top - bottom
            } else {
                let (least, most) = cell.node.widths(self.context, &self.node.props, self.live);
                (most - left - right).min(least.max(height - top - bottom).max(96.0))
            };
            let content = self
                .content(&cell.node.clone(), length.max(1.0), f64::INFINITY, None)?
                .0;
            if !exact {
                height = height.max(length + top + bottom);
            }
            table.cells[at].content = content;
        }
        if repeated {
            self.finish_row(table, open, index, first_cell, y, &mut height);
            table.rows.push(RowBox {
                row: index,
                top: y,
                height,
                repeated: true,
            });
            return Ok(Some((height, None)));
        }
        // The cells from the rows above that end here may need more.
        for open in open.iter() {
            let cell = &table.cells[open.cell];
            if self.last_row_of(cell.row, &cell.node) == index && !exact {
                height = height.max(open.bottom - y);
            }
        }
        let refs: Vec<NoteAt> = table.cells[first_cell..]
            .iter()
            .flat_map(|cell| cell.content.notes.iter().cloned())
            .collect();
        let fits = height <= room + 0.02;
        let fits = fits
            && match &mut self.notes {
                Some(notes) if !refs.is_empty() => {
                    notes.add(self.context, &refs, room - height + notes.height(), false)
                }
                Some(_) => true,
                None => {
                    self.own_notes.extend(refs);
                    true
                }
            };
        if fits {
            for cell in &table.cells[first_cell..] {
                self.uses.join(cell.content.uses);
            }
            self.finish_row(table, open, index, first_cell, y, &mut height);
            return Ok(Some((height, None)));
        }
        self.own_notes.truncate(first_note);
        let whole_page = self.forced && table.rows.iter().all(|row| row.repeated);
        let divided = (props.cant_split != Some(true) || whole_page) && !exact && room.is_finite();
        if !divided || room < 12.0 {
            return Ok(None);
        }

        // Divides the row: each cell takes as much as fits.
        let mut tokens = Vec::with_capacity(node.cells.len());
        let mut heights = 0f64;
        let mut at_cell = first_cell;
        let mut progress = false;
        for (at, cell) in node.cells.iter().enumerate() {
            if cell.merge() == Some(CellMerge::Continue) && index > 0 {
                tokens.push(None);
                continue;
            }
            let place = at_cell;
            at_cell += 1;
            let known = rest.and_then(|rest| rest.get(at)).cloned();
            if rest.is_some() && known.as_ref().is_none_or(Option::is_none) {
                tokens.push(None);
                continue;
            }
            let [margin_left, margin_top, margin_right, margin_bottom] =
                margins(&self.node.props, cell);
            let width = (table.cells[place].width - margin_left - margin_right).max(1.0);
            let inside = room - border - margin_top - margin_bottom;
            let (content, next) = self.content(cell, width, inside, known.flatten().as_ref())?;
            if content.blocks.is_empty() && next.is_some() {
                // Not one line of the cell fits.
                return Ok(None);
            }
            progress |= !content.blocks.is_empty();
            heights = heights.max(border + margin_top + content.height + margin_bottom);
            table.cells[place].content = content;
            tokens.push(next);
        }
        let refs: Vec<NoteAt> = table.cells[first_cell..]
            .iter()
            .flat_map(|cell| cell.content.notes.iter().cloned())
            .collect();
        if !progress || tokens.iter().all(Option::is_none) && !whole_page {
            return Ok(None);
        }
        if let Some(notes) = &mut self.notes {
            if !refs.is_empty()
                && !notes.add(
                    self.context,
                    &refs,
                    room - heights + notes.height(),
                    whole_page,
                )
            {
                return Ok(None);
            }
        } else {
            self.own_notes.extend(refs);
        }
        let mut height = heights.max(border).min(room);
        self.finish_row(table, open, index, first_cell, y, &mut height);
        Ok(Some((height, Some(tokens))))
    }

    /// Gives the cells of a row their heights, now that the one of the row is known.
    fn finish_row(
        &self,
        table: &mut TableBox,
        open: &mut Vec<Open>,
        index: usize,
        first_cell: usize,
        y: f64,
        height: &mut f64,
    ) {
        for at in first_cell..table.cells.len() {
            let cell = &mut table.cells[at];
            cell.height = *height;
            if self.last_row_of(index, &cell.node) > index {
                let [_, _, _, bottom] = margins(&self.node.props, &cell.node);
                let bottom = y + cell.inner_top + cell.content.height + bottom;
                open.push(Open { cell: at, bottom });
            }
        }
        open.retain(|open| {
            let cell = &mut table.cells[open.cell];
            cell.height = y + *height - cell.top;
            self.last_row_of(cell.row, &cell.node) > index
        });
    }

    /// Divides the cells that reach over the end of the page.
    fn close_spans(
        &mut self,
        table: &mut TableBox,
        open: &[Open],
        next: &mut RowsToken,
        y: f64,
    ) -> Result<(), Again> {
        for open in open {
            let cell = table.cells[open.cell].clone();
            if next.row <= cell.row {
                continue;
            }
            let [left, _, right, bottom] = margins(&self.node.props, &cell.node);
            let mut token = None;
            if open.bottom > y + 0.02 && cell.turns == 0 {
                let width = (cell.width - left - right).max(1.0);
                let room = y - cell.top - cell.inner_top - bottom;
                let (content, rest) = self.content(&cell.node, width, room.max(0.0), None)?;
                table.cells[open.cell].content = content;
                token = rest;
            }
            table.cells[open.cell].height = y - cell.top;
            next.spans.push((cell.row, cell.cell, token));
        }
        Ok(())
    }

    /// Goes on with a cell that began on the page before.
    #[allow(clippy::too_many_arguments)] // The state of the table comes apart into these.
    fn continue_span(
        &mut self,
        table: &mut TableBox,
        open: &mut Vec<Open>,
        row: usize,
        cell: usize,
        token: Option<&Token>,
        y: f64,
        first: usize,
    ) -> Result<(), Again> {
        let node = self.node.rows[row].cells[cell].clone();
        let (left, right) = self.grid.span(node.column, node.span);
        let [margin_left, margin_top, margin_right, margin_bottom] =
            margins(&self.node.props, &node);
        let border = self.top_border(first);
        let content = match token {
            Some(token) => {
                let width = (right - left - margin_left - margin_right).max(1.0);
                self.content(&node, width, f64::INFINITY, Some(token))?.0
            }
            None => Rc::default(),
        };
        let bottom = y + border + margin_top + content.height + margin_bottom;
        open.push(Open {
            cell: table.cells.len(),
            bottom,
        });
        table.cells.push(CellBox {
            node,
            row,
            cell,
            left,
            top: y,
            width: right - left,
            height: 0.0,
            inner_left: margin_left,
            inner_top: border + margin_top,
            turns: 0,
            content,
        });
        Ok(())
    }

    /// Moves the content of the cells to the middle or the bottom.
    fn place_content(&self, table: &mut TableBox) {
        for cell in &mut table.cells {
            let [left, top, right, bottom] = margins(&self.node.props, &cell.node);
            let (room, used) = if cell.turns == 0 {
                (cell.height - cell.inner_top - bottom, cell.content.height)
            } else {
                // The lines of turned text lie side by side.
                (cell.width - left - right, cell.content.height)
            };
            let free = (room - used).max(0.0);
            let shift = match cell.node.props.vertical_align {
                Some(VerticalAlign::Center) => free / 2.0,
                Some(VerticalAlign::Bottom) => free,
                _ => 0.0,
            };
            match cell.turns {
                0 => cell.inner_top += shift,
                1 => {
                    // The first line is at the right side and reads downwards.
                    cell.inner_left = cell.width - right - shift;
                    cell.inner_top = top;
                }
                _ => {
                    cell.inner_left = left + shift;
                    cell.inner_top = cell.height - bottom;
                }
            }
        }
    }

    /// The lines of all borders. Cells that touch share one line, the stronger of the two.
    fn edges(&self, table: &mut TableBox) {
        let mut edges: Vec<(Edge, bool)> = Vec::new();
        let first_row = table.rows.first().map_or(0, |row| row.row);
        let mut add = |from: (f64, f64), to: (f64, f64), (border, own): (Option<Border>, bool)| {
            let Some(border) = border else { return };
            edges.push((Edge { from, to, border }, own));
        };
        for cell in &table.cells {
            let [left, mut top, right, bottom] = self.borders(cell.row, &cell.node);
            let (x0, y0) = (cell.left, cell.top);
            let (x1, y1) = (x0 + cell.width, y0 + cell.height);
            if cell.top == 0.0 && cell.row != first_row && top.0.is_none() {
                top.0 = self
                    .table_borders(cell.row)
                    .and_then(|borders| borders.top.clone());
            }
            add((x0, y0), (x1, y0), top);
            add((x0, y1), (x1, y1), bottom);
            add((x0, y0), (x0, y1), left);
            add((x1, y0), (x1, y1), right);
            if let Some(own) = cell.node.props.borders.as_deref() {
                if own.down.is_some() {
                    add((x0, y0), (x1, y1), (own.down.clone(), true));
                }
                if own.up.is_some() {
                    add((x1, y0), (x0, y1), (own.up.clone(), true));
                }
            }
        }
        if self.grid.spacing > 0.0 {
            if let Some(borders) = &self.node.props.borders {
                let (width, height) = (table.width, table.height);
                add((0.0, 0.0), (width, 0.0), (borders.top.clone(), false));
                add(
                    (0.0, height),
                    (width, height),
                    (borders.bottom.clone(), false),
                );
                add((0.0, 0.0), (0.0, height), (borders.left.clone(), false));
                add(
                    (width, 0.0),
                    (width, height),
                    (borders.right.clone(), false),
                );
            }
            table.edges = edges
                .into_iter()
                .map(|(edge, _)| edge)
                .filter(|edge| edge.border.is_visible())
                .collect();
            return;
        }
        table.edges = resolve(edges);
    }
}

/// Takes the lines apart where others lie on them, and keeps the strongest at each place.
fn resolve(edges: Vec<(Edge, bool)>) -> Vec<Edge> {
    let mut lines: Vec<Edge> = Vec::new();
    // The lines by their direction and their position across.
    #[allow(clippy::type_complexity)] // By direction and height, with the cells they are of.
    let mut groups: Vec<((bool, i64), Vec<(Edge, bool)>)> = Vec::new();
    let mut index: rustc_hash::FxHashMap<(bool, i64), usize> = rustc_hash::FxHashMap::default();
    for (edge, own) in edges {
        let across = (edge.from.1 - edge.to.1).abs() < 0.001;
        let down = (edge.from.0 - edge.to.0).abs() < 0.001;
        if !across && !down {
            if edge.border.is_visible() {
                lines.push(edge);
            }
            continue;
        }
        let position = if across { edge.from.1 } else { edge.from.0 };
        let key = (across, (position * 50.0).round() as i64);
        let at = *index.entry(key).or_insert_with(|| {
            groups.push((key, Vec::new()));
            groups.len() - 1
        });
        groups[at].1.push((edge, own));
    }
    for ((across, _), group) in groups {
        let along = |point: (f64, f64)| if across { point.0 } else { point.1 };
        let mut cuts: Vec<f64> = group
            .iter()
            .flat_map(|(edge, _)| [along(edge.from), along(edge.to)])
            .collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|one, other| (*one - *other).abs() < 0.02);
        let mut last: Option<Edge> = None;
        for pair in cuts.windows(2) {
            let middle = (pair[0] + pair[1]) / 2.0;
            let over = group
                .iter()
                .filter(|(edge, _)| along(edge.from) < middle && middle < along(edge.to));
            // What a cell says counts more than what the table says.
            let best = over.reduce(|one, other| {
                if weight(other) > weight(one) {
                    other
                } else {
                    one
                }
            });
            let best = best.filter(|(edge, _)| edge.border.is_visible());
            let Some((edge, _)) = best else {
                lines.extend(last.take());
                continue;
            };
            let point = |at: f64| {
                if across {
                    (at, edge.from.1)
                } else {
                    (edge.from.0, at)
                }
            };
            match &mut last {
                Some(last) if last.border == edge.border => last.to = point(pair[1]),
                last => {
                    lines.extend(last.take());
                    *last = Some(Edge {
                        from: point(pair[0]),
                        to: point(pair[1]),
                        border: edge.border.clone(),
                    });
                }
            }
        }
        lines.extend(last);
    }
    lines
}

fn weight((edge, own): &(Edge, bool)) -> (bool, i32, i32) {
    let border = &edge.border;
    let rgb = match border.color {
        Color::Rgb(rgb) | Color::Theme { rgb, .. } => rgb,
        Color::Auto => [0; 3],
    };
    let dark = 765 - rgb.iter().map(|part| i32::from(*part)).sum::<i32>();
    (*own, border.width(), dark)
}

fn is_blank(cell: &CellNode) -> bool {
    cell.nodes.iter().all(|node| {
        node.paragraph()
            .is_some_and(|node| node.paragraph().is_empty())
    })
}
