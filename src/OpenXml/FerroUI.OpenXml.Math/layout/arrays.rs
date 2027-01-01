//! Matrices and equation arrays.

use super::engine::{Engine, Level, Node};
use super::parts::{Laid, Part, RowMark};
use super::row::{Atom, AtomKind};
use crate::model::{BaseAlignment, ColumnAlignment, EquationArrayProperties, Matrix, Spacing};
use crate::operators::{spacing, Class};
use ferroui_openxml::units::twips_to_pixels;

/// The distance of two baselines of text in em.
const LINE: f64 = 1.2;
/// The least room between the ink of two rows in em.
const ROW_GAP: f64 = 0.2;

/// A row of an array: how far it goes up and down.
#[derive(Clone, Copy, Default)]
struct RowExtent {
    ascent: f64,
    descent: f64,
}

impl Engine<'_> {
    /// The baselines of the rows, from that of the first one down, and the height of all.
    fn baselines(&self, rows: &[RowExtent], rule: Spacing, size: f64) -> Vec<f64> {
        let mut at = 0.0;
        let mut baselines = vec![0.0; rows.len()];
        for index in 1..rows.len() {
            let least = rows[index - 1].descent + rows[index].ascent;
            at += match rule {
                Spacing::Lines(lines) => {
                    (lines * LINE * size).max(least + lines.max(0.5) * ROW_GAP * size)
                }
                // A length is from one row to the next one, and rows are not over each other.
                Spacing::Exact(twips) => twips_to_pixels(twips).max(least),
            };
            baselines[index] = at;
        }
        baselines
    }

    /// How far the rows are moved down for the base of the array to be on the baseline.
    fn base_shift(
        &self,
        rows: &[RowExtent],
        baselines: &[f64],
        base: Option<BaseAlignment>,
        size: f64,
    ) -> f64 {
        let (Some(first), Some(last), Some(end)) = (rows.first(), rows.last(), baselines.last())
        else {
            return 0.0;
        };
        match base.unwrap_or(BaseAlignment::Center) {
            BaseAlignment::Top => 0.0,
            BaseAlignment::Bottom => -end,
            BaseAlignment::Center | BaseAlignment::Inline => {
                -self.axis(size) - (end + last.descent - first.ascent) / 2.0
            }
        }
    }

    pub fn matrix(&mut self, node: &Node<'_>, matrix: &Matrix) -> Laid {
        let size = node.size;
        let style = if node.style.is_display() {
            node.style.with(Level::Text)
        } else {
            node.style
        };
        let columns = matrix.width();
        let mut cells: Vec<Vec<Laid>> = Vec::with_capacity(matrix.rows.len());
        let mut argument = 0;
        for count in &matrix.rows {
            let row = (argument..argument + count).map(|argument| {
                let is_empty = node
                    .object
                    .arguments
                    .get(argument)
                    .is_none_or(|cell| cell.is_empty());
                let cell = self.argument(node, argument, style);
                if is_empty && matrix.spacing.hide_placeholders == Some(true) {
                    without_placeholder(cell)
                } else {
                    cell
                }
            });
            cells.push(row.collect());
            argument += count;
        }
        let rows: Vec<RowExtent> = cells.iter().map(|row| extent(row.iter(), size)).collect();
        let baselines = self.baselines(&rows, matrix.spacing.rows(), size);
        let shift = self.base_shift(&rows, &baselines, matrix.spacing.base, size);
        let least = twips_to_pixels(matrix.spacing.column_width.unwrap_or(0).clamp(0, 31_680));
        let gap = match matrix.spacing.columns() {
            Spacing::Lines(ems) => ems * size,
            Spacing::Exact(twips) => twips_to_pixels(twips),
        };
        let widths: Vec<f64> = (0..columns)
            .map(|column| {
                cells
                    .iter()
                    .filter_map(|row| row.get(column))
                    .map(Laid::full_width)
                    .fold(least, f64::max)
            })
            .collect();
        let mut starts = Vec::with_capacity(columns);
        let mut x = 0.0;
        for width in &widths {
            starts.push(x);
            x += width + gap;
        }
        let alignments = matrix.alignments(columns);
        let mut laid = Laid {
            width: (x - gap).max(0.0),
            ..Laid::default()
        };
        for (row, baseline) in cells.into_iter().zip(&baselines) {
            for (column, cell) in row.into_iter().enumerate() {
                let spare = widths[column] - cell.full_width();
                let x = starts[column]
                    + match alignments[column] {
                        ColumnAlignment::Left => 0.0,
                        ColumnAlignment::Center => spare / 2.0,
                        ColumnAlignment::Right => spare,
                    };
                laid.add(cell, x, baseline + shift);
            }
        }
        cover_rows(&mut laid, &rows, &baselines, shift);
        laid
    }

    pub fn equation_array(
        &mut self,
        node: &Node<'_>,
        properties: &EquationArrayProperties,
    ) -> Laid {
        let size = node.size;
        let count = node.object.arguments.len();
        let mut rows = Vec::with_capacity(count);
        for (number, argument) in node.object.arguments.iter().enumerate() {
            let row = self.in_argument(node, number, |engine| {
                let whole = |laid: Laid| Row {
                    pieces: vec![laid],
                    is_aligned: false,
                    number: None,
                };
                if argument.is_empty() {
                    return whole(engine.row(argument, node.style));
                }
                let style = node.style.resized(argument.size);
                let atoms = engine.atoms(argument, style);
                if atoms
                    .iter()
                    .any(|atom| matches!(atom.kind, AtomKind::Align | AtomKind::Number))
                {
                    return engine.aligned_row(atoms, style);
                }
                let row = engine.enter();
                whole(engine.assemble(atoms, row, 0, style))
            });
            rows.push(row);
        }
        let extents: Vec<RowExtent> = rows
            .iter()
            .map(|row| extent(row.pieces.iter().chain(&row.number), size))
            .collect();
        let baselines = self.baselines(&extents, properties.rows(), size);
        let shift = self.base_shift(&extents, &baselines, properties.base, size);
        // Rows with signs have their pieces in columns; the others are centred over all.
        let columns = rows
            .iter()
            .filter(|row| row.is_aligned)
            .map(|row| row.pieces.len())
            .max()
            .unwrap_or(0);
        let mut widths = vec![0.0f64; columns];
        for row in rows.iter().filter(|row| row.is_aligned) {
            for (width, piece) in widths.iter_mut().zip(&row.pieces) {
                *width = width.max(piece.full_width());
            }
        }
        let aligned: f64 = widths.iter().sum();
        let content = rows
            .iter()
            .filter(|row| !row.is_aligned)
            .map(|row| row.pieces[0].full_width())
            .fold(aligned, f64::max);
        let has_number = rows.iter().any(|row| row.number.is_some());
        let is_full = (properties.full_width == Some(true) || has_number)
            && self.at.path.is_empty()
            && self.options.width.is_finite();
        let numbers = rows
            .iter()
            .filter_map(|row| row.number.as_ref())
            .map(Laid::full_width)
            .fold(0.0, f64::max);
        let width = if is_full {
            self.options
                .width
                .max(content + (numbers + size) * f64::from(u8::from(has_number)))
        } else {
            content
                + if has_number {
                    numbers + size * 2.0
                } else {
                    0.0
                }
        };
        let room = if is_full { width } else { content };
        let mut laid = Laid {
            width,
            ..Laid::default()
        };
        for (row, baseline) in rows.into_iter().zip(&baselines) {
            let y = baseline + shift;
            let start = if row.is_aligned && columns > 1 {
                (room - aligned) / 2.0
            } else {
                (room - row.pieces.iter().map(Laid::full_width).sum::<f64>()) / 2.0
            };
            self.place_row(&mut laid, row, &widths, start, width, y);
        }
        cover_rows(&mut laid, &extents, &baselines, shift);
        let (left, right) = (Class::Ordinary, Class::Ordinary);
        laid.with_class(left, right)
    }

    /// Cuts a row at the signs for alignment. The signs themselves are not drawn.
    fn aligned_row(&mut self, atoms: Vec<Atom>, style: super::engine::Style) -> Row {
        let row = self.enter();
        let mut pieces = Vec::new();
        let mut number = None;
        let mut piece: Vec<Atom> = Vec::new();
        let (mut offset, mut first) = (0, 0);
        let mut is_number = false;
        // The operator behind a sign keeps its room to what is before the sign.
        let mut before = None;
        let mut lead = 0.0;
        let finish = |engine: &Self, piece: &mut Vec<Atom>, first: usize, lead: &mut f64| {
            let inner = engine.assemble(std::mem::take(piece), row, first, style);
            let start = std::mem::take(lead);
            let mut laid = Laid {
                width: inner.width + start,
                italic: inner.italic,
                ..Laid::default()
            };
            laid.add(inner, start, 0.0);
            laid
        };
        for atom in atoms {
            let length = atom.length;
            if atom.kind == AtomKind::Align || atom.kind == AtomKind::Number && !is_number {
                let laid = finish(self, &mut piece, first, &mut lead);
                pieces.push(laid);
                first = offset + length;
                is_number = atom.kind == AtomKind::Number;
                if is_number {
                    before = None;
                }
            } else {
                if atom.kind == AtomKind::Normal {
                    if let Some(class) = before.filter(|_| piece.is_empty()) {
                        lead = spacing(class, atom.laid.left, style.is_script()) / 18.0 * atom.size;
                    }
                    before = Some(atom.laid.right);
                }
                piece.push(atom);
            }
            offset += length;
        }
        let laid = finish(self, &mut piece, first, &mut lead);
        if is_number {
            number = Some(laid);
        } else {
            pieces.push(laid);
        }
        Row {
            pieces,
            is_aligned: true,
            number,
        }
    }

    /// Puts the pieces of a row in their columns: the first one is at the right of its column,
    /// the next one at the left, and so on.
    fn place_row(&self, laid: &mut Laid, row: Row, widths: &[f64], start: f64, width: f64, y: f64) {
        let is_aligned = row.is_aligned && widths.len() > 1;
        let mut x = start;
        for (column, piece) in row.pieces.into_iter().enumerate() {
            let own = piece.full_width();
            let column_width = if is_aligned { widths[column] } else { own };
            let spare = if column % 2 == 0 {
                column_width - own
            } else {
                0.0
            };
            laid.add(piece, x + spare, y);
            x += column_width;
        }
        if let Some(number) = row.number {
            let x = width - number.full_width();
            laid.add(number, x, y);
        }
    }
}

/// A row of an equation array.
struct Row {
    /// What is between the signs for alignment.
    pieces: Vec<Laid>,
    /// Whether there are signs.
    is_aligned: bool,
    /// What is behind the sign for a number.
    number: Option<Laid>,
}

fn extent<'l>(cells: impl Iterator<Item = &'l Laid>, size: f64) -> RowExtent {
    // A row without tall letters is as high as one with them.
    let least = RowExtent {
        ascent: 0.5 * size,
        descent: 0.0,
    };
    cells.fold(least, |extent, cell| RowExtent {
        ascent: extent.ascent.max(cell.ascent),
        descent: extent.descent.max(cell.descent),
    })
}

fn cover_rows(laid: &mut Laid, rows: &[RowExtent], baselines: &[f64], shift: f64) {
    if let (Some(first), Some(last), Some(end)) = (rows.first(), rows.last(), baselines.last()) {
        laid.ascent = laid.ascent.max(first.ascent - shift);
        laid.descent = laid.descent.max(end + shift + last.descent);
    }
}

fn without_placeholder(mut cell: Laid) -> Laid {
    cell.parts
        .retain(|placed| !matches!(placed.part, Part::Placeholder { .. }));
    if cell
        .parts
        .iter()
        .all(|placed| matches!(&placed.part, Part::Row(RowMark { .. })))
    {
        cell.width = 0.0;
    }
    cell
}
