//! The rows and columns of matrices, and the rows of equation arrays.

use super::Position;
use crate::model::*;

impl Math {
    /// The matrix or the equation array around a position, with the argument the position is in.
    pub fn grid_around(&self, position: &Position) -> Option<(Position, usize)> {
        let mut at = position.clone();
        loop {
            let (outer, argument) = at.outside()?;
            if matches!(
                self.object(&outer)?.kind,
                Kind::Matrix(_) | Kind::EquationArray(_)
            ) {
                return Some((outer, argument));
            }
            at = outer;
        }
    }

    /// Adds a row to the matrix or the equation array around a position, and gives the place of
    /// its first cell.
    pub fn insert_row(&mut self, position: &Position, is_behind: bool) -> Option<Position> {
        let (outer, argument) = self.grid_around(position)?;
        let object = self.object_mut(&outer)?;
        let (first, count) = match &mut object.kind {
            Kind::Matrix(matrix) => {
                let (row, _) = matrix.cell(argument);
                let row = row + usize::from(is_behind);
                let first = matrix.rows.iter().take(row).sum();
                let width = matrix.width();
                matrix.rows.insert(row.min(matrix.rows.len()), width);
                (first, width)
            }
            _ => (argument + usize::from(is_behind), 1),
        };
        object.arguments.splice(
            first..first,
            std::iter::repeat_n(Argument::default(), count),
        );
        Some(outer.inside(first, 0))
    }

    /// Adds a column to the matrix around a position, and gives the place of its cell in the
    /// row of the position.
    pub fn insert_column(&mut self, position: &Position, is_behind: bool) -> Option<Position> {
        let (outer, argument) = self.grid_around(position)?;
        let object = self.object_mut(&outer)?;
        let Kind::Matrix(matrix) = &mut object.kind else {
            return None;
        };
        let (own_row, column) = matrix.cell(argument);
        let column = column + usize::from(is_behind);
        let mut first = 0;
        let mut place = argument;
        for (row, count) in matrix.rows.iter_mut().enumerate() {
            let at = first + column.min(*count);
            object.arguments.insert(at, Argument::default());
            if row == own_row {
                place = at;
            }
            *count += 1;
            first += *count;
        }
        // The new column is in the group of the one it was made at.
        let mut end = 0;
        let at = if is_behind { column - 1 } else { column };
        for group in &mut matrix.columns {
            end += group.count;
            if at < end {
                group.count += 1;
                break;
            }
        }
        Some(outer.inside(place, 0))
    }

    /// Removes the row a position is in. The object goes with its last row.
    pub fn delete_row(&mut self, position: &Position) -> Option<Position> {
        let (outer, argument) = self.grid_around(position)?;
        let object = self.object_mut(&outer)?;
        let first = match &mut object.kind {
            Kind::Matrix(matrix) => {
                let (row, _) = matrix.cell(argument);
                let first: usize = matrix.rows[..row].iter().sum();
                let count = matrix.rows.remove(row);
                object.arguments.drain(first..first + count);
                first
            }
            _ => {
                object.arguments.remove(argument);
                argument
            }
        };
        self.after_removal(outer, first)
    }

    /// Removes the column a position is in. The matrix goes with its last column.
    pub fn delete_column(&mut self, position: &Position) -> Option<Position> {
        let (outer, argument) = self.grid_around(position)?;
        let object = self.object_mut(&outer)?;
        let Kind::Matrix(matrix) = &mut object.kind else {
            return None;
        };
        let (own_row, column) = matrix.cell(argument);
        let (mut first, mut place) = (0, 0);
        for (row, count) in matrix.rows.iter_mut().enumerate() {
            if column < *count {
                object.arguments.remove(first + column);
                *count -= 1;
            }
            if row == own_row {
                place = first + column.min(count.saturating_sub(1));
            }
            first += *count;
        }
        let mut end = 0;
        for group in &mut matrix.columns {
            end += group.count;
            if column < end {
                group.count -= 1;
                break;
            }
        }
        matrix.columns.retain(|group| group.count > 0);
        self.after_removal(outer, place)
    }

    fn after_removal(&mut self, outer: Position, place: usize) -> Option<Position> {
        let count = self.object(&outer)?.arguments.len();
        if count == 0 {
            return Some(self.delete(&super::Selection {
                anchor: outer.clone(),
                focus: outer.at(outer.offset + 1),
            }));
        }
        Some(outer.inside(place.min(count - 1), 0))
    }
}
