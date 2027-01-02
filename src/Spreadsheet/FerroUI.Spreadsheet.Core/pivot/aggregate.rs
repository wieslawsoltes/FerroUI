//! Sums of the records for the items of the rows and the columns.

use super::filter::Conditions;
use super::{AxisField, PivotCache, PivotFunction, PivotItem, PivotSort, PivotTable, PivotValue};
use crate::calc::{compare_numbers, CalculationEnvironment, Sum};
use crate::date::DateSystem;
use crate::value::ErrorKind;
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::cmp::Ordering;

/// What is known of the values of some records.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tally {
    /// Values that are not blank, and numbers among them.
    count: u32,
    numbers: u32,
    sum: Sum,
    minimum: f64,
    maximum: f64,
    product: f64,
    mean: f64,
    /// The sum of the squares of the differences from the mean.
    squares: f64,
    error: Option<ErrorKind>,
}

impl Default for Tally {
    fn default() -> Self {
        Self {
            count: 0,
            numbers: 0,
            sum: Sum::default(),
            minimum: f64::INFINITY,
            maximum: f64::NEG_INFINITY,
            product: 1.0,
            mean: 0.0,
            squares: 0.0,
            error: None,
        }
    }
}

impl Tally {
    fn add(&mut self, value: &PivotValue) {
        let number = match value {
            PivotValue::Blank => return,
            PivotValue::Number(number) | PivotValue::Date(number) => *number,
            other => {
                self.count += 1;
                if let PivotValue::Error(error) = other {
                    self.error.get_or_insert(*error);
                }
                return;
            }
        };
        self.count += 1;
        self.numbers += 1;
        self.sum.add(number);
        self.minimum = self.minimum.min(number);
        self.maximum = self.maximum.max(number);
        self.product *= number;
        let distance = number - self.mean;
        self.mean += distance / f64::from(self.numbers);
        self.squares += distance * (number - self.mean);
    }

    /// The result of a function; `None` where there is nothing to show.
    pub fn result(&self, function: PivotFunction) -> Option<Result<f64, ErrorKind>> {
        if function == PivotFunction::Count {
            return Some(Ok(f64::from(self.count)));
        }
        if function == PivotFunction::CountNumbers {
            return Some(Ok(f64::from(self.numbers)));
        }
        if let Some(error) = self.error {
            return Some(Err(error));
        }
        let count = f64::from(self.numbers);
        let needs =
            |least: u32, number: f64| Some(if self.numbers >= least { Ok(number) } else { Err(ErrorKind::DivisionByZero) });
        match function {
            PivotFunction::Average => needs(1, self.sum.total() / count),
            PivotFunction::StandardDeviation => needs(2, (self.squares / (count - 1.0)).sqrt()),
            PivotFunction::StandardDeviationOfAll => needs(1, (self.squares / count).sqrt()),
            PivotFunction::Variance => needs(2, self.squares / (count - 1.0)),
            PivotFunction::VarianceOfAll => needs(1, self.squares / count),
            _ if self.numbers == 0 => Some(Ok(0.0)),
            PivotFunction::Maximum => Some(Ok(self.maximum)),
            PivotFunction::Minimum => Some(Ok(self.minimum)),
            PivotFunction::Product => Some(Ok(self.product)),
            _ => Some(Ok(self.sum.total())),
        }
    }
}

/// An item inside of other items. The first node is that of everything.
#[derive(Clone, Debug)]
pub(super) struct Node {
    pub parent: u32,
    /// Its place in the items of its field.
    pub item: u32,
    pub depth: u32,
    pub children: Vec<u32>,
}

/// The items of an axis that have records.
#[derive(Clone, Debug)]
pub(super) struct Tree {
    pub nodes: Vec<Node>,
    places: FxHashMap<(u32, u32), u32>,
    /// The fields of the levels.
    pub fields: Vec<u32>,
}

pub(super) const ROOT: u32 = 0;

impl Tree {
    fn new(axis: &[AxisField]) -> Self {
        let fields = axis
            .iter()
            .filter_map(|field| match field {
                AxisField::Field(field) => Some(*field),
                AxisField::Values => None,
            })
            .collect();
        let root = Node { parent: ROOT, item: 0, depth: 0, children: Vec::new() };
        Self { nodes: vec![root], places: FxHashMap::default(), fields }
    }

    fn child(&mut self, parent: u32, item: u32) -> u32 {
        let nodes = &mut self.nodes;
        *self.places.entry((parent, item)).or_insert_with(|| {
            let place = nodes.len() as u32;
            let depth = nodes[parent as usize].depth + 1;
            nodes.push(Node { parent, item, depth, children: Vec::new() });
            nodes[parent as usize].children.push(place);
            place
        })
    }

    /// The node of items from the outermost on.
    pub fn find(&self, path: impl IntoIterator<Item = u32>) -> Option<u32> {
        path.into_iter().try_fold(ROOT, |node, item| self.places.get(&(node, item)).copied())
    }

    pub fn path(&self, mut node: u32) -> Vec<u32> {
        let mut path = Vec::new();
        while node != ROOT {
            let known = &self.nodes[node as usize];
            path.push(known.item);
            node = known.parent;
        }
        path.reverse();
        path
    }
}

/// All sums of a pivot table.
pub(super) struct Aggregation<'a> {
    pub table: &'a PivotTable,
    cache: &'a PivotCache,
    /// The formulas of the values that are calculated.
    pub formulas: Vec<Option<super::show::FieldFormula>>,
    pub rows: Tree,
    pub columns: Tree,
    places: FxHashMap<(u32, u32), u32>,
    tallies: Vec<Tally>,
    /// The fields that are summed up: first those of the values, then what formulas need.
    summed: Vec<u32>,
    /// The records that a filter takes away.
    is_out: Vec<bool>,
}

/// The items of the records in a field, as places in the items of the table.
struct Level<'a> {
    values: Cow<'a, [u32]>,
    items: Vec<u32>,
}

const NOWHERE: u32 = u32::MAX;

impl<'a> Level<'a> {
    fn new(table: &PivotTable, cache: &'a PivotCache, field: u32, dates: DateSystem) -> Option<Self> {
        let values = cache.places(field, dates)?;
        let mut items = vec![NOWHERE; cache.fields[field as usize].items().len()];
        for (place, item) in table.fields[field as usize].items.iter().enumerate() {
            if let Some(known) = items.get_mut(item.value as usize) {
                *known = place as u32;
            }
        }
        Some(Self { values, items })
    }

    fn item(&self, record: usize) -> u32 {
        self.values.get(record).map_or(NOWHERE, |value| self.items[*value as usize])
    }
}

impl PivotTable {
    /// Whether a slicer filters a field, which does not have to be on an axis then.
    pub fn is_sliced(&self, cache: &PivotCache, field: u32) -> bool {
        let Some(known) = cache.fields.get(field as usize) else { return false };
        self.slicers.iter().any(|own| own.field == known.name)
    }

    /// The items of a field: whether its filters leave them, and whether those of the other fields
    /// leave records that they have.
    pub(crate) fn item_states(
        &self,
        cache: &PivotCache,
        field: u32,
        environment: &CalculationEnvironment,
        dates: DateSystem,
    ) -> Vec<(PivotItem, bool, bool)> {
        let mut table = Cow::Borrowed(self);
        if field as usize >= self.fields.len() {
            return Vec::new();
        }
        if self.fields[field as usize].items.len() < cache.fields[field as usize].items().len() {
            table.to_mut().complete_items(cache, field);
        }
        let conditions = Conditions::new(&table, cache, environment, dates);
        let items = &table.fields[field as usize].items;
        let mut has_data = vec![!cache.has_records(); items.len()];
        let own = Level::new(&table, cache, field, dates).filter(|_| cache.has_records());
        if let Some(own) = own {
            let others = conditions.items.iter().enumerate().filter(|(at, _)| *at as u32 != field);
            let others: Vec<(Level<'_>, &Vec<bool>)> = others
                .filter_map(|(at, allowed)| Some((Level::new(&table, cache, at as u32, dates)?, allowed.as_ref()?)))
                .collect();
            for record in 0..cache.count {
                let Some(known) = has_data.get_mut(own.item(record) as usize).filter(|known| !**known) else { continue };
                *known = others.iter().all(|(level, allowed)| allowed.get(level.item(record) as usize) == Some(&true));
            }
        }
        let chosen = &conditions.items[field as usize];
        let is_chosen = |place: usize| chosen.as_ref().is_none_or(|chosen| chosen.get(place) == Some(&true));
        items
            .iter()
            .zip(has_data)
            .enumerate()
            .map(|(place, (item, has_data))| (item.clone(), is_chosen(place), has_data))
            .collect()
    }
}

impl<'a> Aggregation<'a> {
    /// Sums up the records that the filters of the table leave.
    pub fn new(table: &'a PivotTable, cache: &'a PivotCache, environment: &CalculationEnvironment, dates: DateSystem) -> Self {
        let mut summed: Vec<u32> = table.values.iter().map(|value| value.field).collect();
        let formulas: Vec<_> = table.values.iter().map(|value| super::show::FieldFormula::new(cache, value.field)).collect();
        for field in formulas.iter().flatten().flat_map(|formula| &formula.fields) {
            if !summed.contains(field) {
                summed.push(*field);
            }
        }
        let mut new = Self {
            table,
            cache,
            formulas,
            rows: Tree::new(&table.rows),
            columns: Tree::new(&table.columns),
            places: FxHashMap::default(),
            tallies: Vec::new(),
            summed,
            is_out: Vec::new(),
        };
        let conditions = Conditions::new(table, cache, environment, dates);
        let mut is_out = vec![false; cache.count];
        for (field, allowed) in conditions.items.iter().enumerate() {
            let Some(allowed) = allowed else { continue };
            let Some(level) = Level::new(table, cache, field as u32, dates) else { continue };
            for (record, is_out) in is_out.iter_mut().enumerate() {
                *is_out |= !allowed.get(level.item(record) as usize).copied().unwrap_or(false);
            }
        }
        let levels =
            |tree: &Tree| tree.fields.iter().filter_map(|field| Level::new(table, cache, *field, dates)).collect::<Vec<_>>();
        let (row_levels, column_levels) = (levels(&new.rows), levels(&new.columns));
        new.add_records(&is_out, &row_levels, &column_levels);
        // A filter of totals takes items away, and then the totals are others.
        for filter in &table.filters {
            let is_rows = new.rows.fields.contains(&filter.field);
            let excluded = new.excluded(filter, is_rows);
            if excluded.is_empty() {
                continue;
            }
            let (tree, levels) = if is_rows { (&new.rows, &row_levels) } else { (&new.columns, &column_levels) };
            let depth = tree.fields.iter().position(|field| *field == filter.field).unwrap_or(0) + 1;
            for (record, is_out) in is_out.iter_mut().enumerate() {
                if !*is_out {
                    let node = tree.find(levels[..depth].iter().map(|level| level.item(record)));
                    *is_out = node.is_some_and(|node| excluded.contains(&node));
                }
            }
            new.rows = Tree::new(&table.rows);
            new.columns = Tree::new(&table.columns);
            new.places.clear();
            new.tallies.clear();
            new.add_records(&is_out, &row_levels, &column_levels);
        }
        for is_rows in [true, false] {
            new.add_empty_items(is_rows, &conditions);
            new.sort(is_rows);
        }
        new.is_out = is_out;
        new
    }

    /// The records that belong to items of the rows and the columns.
    pub fn records(&self, row: u32, column: u32, dates: DateSystem) -> Vec<usize> {
        let wanted: Vec<(Level<'_>, u32)> = [(&self.rows, row), (&self.columns, column)]
            .into_iter()
            .flat_map(|(tree, node)| tree.fields.iter().copied().zip(tree.path(node)))
            .filter_map(|(field, item)| Some((Level::new(self.table, self.cache, field, dates)?, item)))
            .collect();
        let is_wanted = |record: &usize| !self.is_out[*record] && wanted.iter().all(|(level, item)| level.item(*record) == *item);
        (0..self.cache.count).filter(is_wanted).collect()
    }

    fn add_records(&mut self, is_out: &[bool], row_levels: &[Level<'_>], column_levels: &[Level<'_>]) {
        let (mut rows, mut columns) = (Vec::new(), Vec::new());
        let width = self.summed.len();
        let summed: Vec<(u32, &[PivotValue], &[u32])> = self
            .summed
            .iter()
            .zip(0..)
            .filter_map(|(field, place)| {
                // A grouped field sums up its own values.
                let field = self.cache.fields.get(*field as usize)?;
                let base = match &field.group {
                    Some(group) => self.cache.fields.get(group.base as usize)?,
                    None => field,
                };
                (field.formula.is_none()).then_some((place, &*base.values, &*base.records))
            })
            .collect();
        for (record, is_out) in is_out.iter().enumerate() {
            if *is_out {
                continue;
            }
            for (tree, levels, nodes) in
                [(&mut self.rows, row_levels, &mut rows), (&mut self.columns, column_levels, &mut columns)]
            {
                nodes.clear();
                nodes.push(ROOT);
                let mut node = ROOT;
                for level in levels {
                    node = tree.child(node, level.item(record));
                    nodes.push(node);
                }
            }
            for row in &rows {
                for column in &columns {
                    let tallies = &mut self.tallies;
                    let place = *self.places.entry((*row, *column)).or_insert_with(|| {
                        tallies.resize(tallies.len() + width, Tally::default());
                        (tallies.len() - width) as u32
                    });
                    for (at, values, records) in &summed {
                        if let Some(value) = records.get(record).and_then(|value| values.get(*value as usize)) {
                            tallies[(place + at) as usize].add(value);
                        }
                    }
                }
            }
        }
    }

    /// Whether there are records for a row and a column.
    pub fn has_records(&self, row: u32, column: u32) -> bool {
        self.places.contains_key(&(row, column))
    }

    pub fn tally(&self, row: u32, column: u32, value: u32) -> Option<&Tally> {
        self.tallies.get((self.places.get(&(row, column))? + value) as usize)
    }

    /// What is known of a field that a formula needs.
    pub fn tally_of_field(&self, row: u32, column: u32, field: u32) -> Option<&Tally> {
        let place = self.summed.iter().position(|known| *known == field)?;
        self.tally(row, column, place as u32)
    }

    /// The items that a filter of totals takes away.
    fn excluded(&self, filter: &super::PivotFilter, is_rows: bool) -> rustc_hash::FxHashSet<u32> {
        let tree = if is_rows { &self.rows } else { &self.columns };
        let Some(depth) = tree.fields.iter().position(|field| *field == filter.field) else { return Default::default() };
        let mut excluded = rustc_hash::FxHashSet::default();
        for parent in tree.nodes.iter().filter(|node| node.depth as usize == depth) {
            let total = |node: u32, value: u32| {
                let (row, column) = if is_rows { (node, ROOT) } else { (ROOT, node) };
                super::show::value(self, (row, column), value, None).and_then(Result::ok)
            };
            excluded.extend(super::filter::excluded(&filter.condition, &parent.children, total));
        }
        excluded
    }

    /// Adds the items without records to fields that show them.
    fn add_empty_items(&mut self, is_rows: bool, conditions: &Conditions) {
        let fields = if is_rows { self.rows.fields.clone() } else { self.columns.fields.clone() };
        for (depth, field) in fields.iter().enumerate() {
            let known = &self.table.fields[*field as usize];
            if !known.shows_empty_items {
                continue;
            }
            let allowed = conditions.items[*field as usize].as_deref();
            let tree = if is_rows { &mut self.rows } else { &mut self.columns };
            for parent in 0..tree.nodes.len() as u32 {
                if tree.nodes[parent as usize].depth as usize != depth || tree.nodes.len() > crate::MAX_ROWS as usize {
                    continue;
                }
                for item in 0..known.items.len() as u32 {
                    if allowed.is_none_or(|allowed| allowed[item as usize]) {
                        tree.child(parent, item);
                    }
                }
            }
        }
    }

    /// Puts the items in the order of their fields.
    fn sort(&mut self, is_rows: bool) {
        let tree = if is_rows { &self.rows } else { &self.columns };
        let mut sorted: Vec<Vec<u32>> = Vec::with_capacity(tree.nodes.len());
        for node in &tree.nodes {
            let mut children = node.children.clone();
            let item = |node: u32| tree.nodes[node as usize].item;
            children.sort_by_key(|child| item(*child));
            let field = tree.fields.get(node.depth as usize).map(|field| &self.table.fields[*field as usize]);
            if let Some((field, by)) = field.and_then(|field| Some((field, field.sort_by?))) {
                let total = |node: u32| {
                    let (row, column) = if is_rows { (node, ROOT) } else { (ROOT, node) };
                    super::show::value(self, (row, column), by, None).and_then(Result::ok)
                };
                let mut keyed: Vec<(Option<f64>, u32)> = children.iter().map(|child| (total(*child), *child)).collect();
                keyed.sort_by(|(a, _), (b, _)| match (a, b) {
                    (Some(a), Some(b)) if field.sort == PivotSort::Descending => compare_numbers(*b, *a),
                    (Some(a), Some(b)) => compare_numbers(*a, *b),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => Ordering::Equal,
                });
                children = keyed.into_iter().map(|(_, child)| child).collect();
            }
            sorted.push(children);
        }
        let tree = if is_rows { &mut self.rows } else { &mut self.columns };
        for (node, children) in tree.nodes.iter_mut().zip(sorted) {
            node.children = children;
        }
    }
}
