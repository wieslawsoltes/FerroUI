//! Arrays.

use crate::{Fault, Outcome, RecordType, Type, Value};

/// One dimension of an array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dimension {
    pub lowest: i32,
    pub count: u32,
}

impl Dimension {
    pub fn highest(&self) -> i32 {
        (i64::from(self.lowest) + i64::from(self.count) - 1) as i32
    }
}

/// The most elements an array can have.
const MOST_ITEMS: u64 = 1 << 28;

/// The elements of an array. Numbers take no more room than they need.
#[derive(Clone, Debug)]
pub enum Elements {
    Bytes(Vec<u8>),
    Booleans(Vec<bool>),
    Integers(Vec<i16>),
    Longs(Vec<i32>),
    LongLongs(Vec<i64>),
    Singles(Vec<f32>),
    Doubles(Vec<f64>),
    Currencies(Vec<i64>),
    Dates(Vec<f64>),
    Values(Vec<Value>),
}

/// The same for each kind of elements.
macro_rules! each {
    ($elements:expr, $list:ident => $does:expr) => {
        match $elements {
            Elements::Bytes($list) => $does,
            Elements::Booleans($list) => $does,
            Elements::Integers($list) => $does,
            Elements::Longs($list) => $does,
            Elements::LongLongs($list) => $does,
            Elements::Singles($list) => $does,
            Elements::Doubles($list) => $does,
            Elements::Currencies($list) => $does,
            Elements::Dates($list) => $does,
            Elements::Values($list) => $does,
        }
    };
}

impl Elements {
    fn new(element: &Type, count: usize, records: &[RecordType]) -> Self {
        match element {
            Type::Byte => Self::Bytes(vec![0; count]),
            Type::Boolean => Self::Booleans(vec![false; count]),
            Type::Integer => Self::Integers(vec![0; count]),
            Type::Long => Self::Longs(vec![0; count]),
            Type::LongLong => Self::LongLongs(vec![0; count]),
            Type::Single => Self::Singles(vec![0.0; count]),
            Type::Double => Self::Doubles(vec![0.0; count]),
            Type::Currency => Self::Currencies(vec![0; count]),
            Type::Date => Self::Dates(vec![0.0; count]),
            _ if count == 0 => Self::Values(Vec::new()),
            other => Self::Values(vec![other.first_value(records); count]),
        }
    }

    fn len(&self) -> usize {
        each!(self, list => list.len())
    }

    #[inline]
    fn get(&self, at: usize) -> Option<Value> {
        Some(match self {
            Self::Bytes(list) => Value::Byte(*list.get(at)?),
            Self::Booleans(list) => Value::Boolean(*list.get(at)?),
            Self::Integers(list) => Value::Integer(*list.get(at)?),
            Self::Longs(list) => Value::Long(*list.get(at)?),
            Self::LongLongs(list) => Value::LongLong(*list.get(at)?),
            Self::Singles(list) => Value::Single(*list.get(at)?),
            Self::Doubles(list) => Value::Double(*list.get(at)?),
            Self::Currencies(list) => Value::Currency(*list.get(at)?),
            Self::Dates(list) => Value::Date(*list.get(at)?),
            Self::Values(list) => list.get(at)?.clone(),
        })
    }

    /// Stores a value where it has the type of the elements.
    #[inline]
    fn set(&mut self, at: usize, value: &Value) -> bool {
        match (self, value) {
            (Self::Bytes(list), Value::Byte(value)) => list[at] = *value,
            (Self::Booleans(list), Value::Boolean(value)) => list[at] = *value,
            (Self::Integers(list), Value::Integer(value)) => list[at] = *value,
            (Self::Longs(list), Value::Long(value)) => list[at] = *value,
            (Self::LongLongs(list), Value::LongLong(value)) => list[at] = *value,
            (Self::Singles(list), Value::Single(value)) => list[at] = *value,
            (Self::Doubles(list), Value::Double(value)) => list[at] = *value,
            (Self::Currencies(list), Value::Currency(value)) => list[at] = *value,
            (Self::Dates(list), Value::Date(value)) => list[at] = *value,
            _ => return false,
        }
        true
    }

    fn resize(&mut self, count: usize, first: &Value) {
        match self {
            Self::Bytes(list) => list.resize(count, 0),
            Self::Booleans(list) => list.resize(count, false),
            Self::Integers(list) => list.resize(count, 0),
            Self::Longs(list) => list.resize(count, 0),
            Self::LongLongs(list) | Self::Currencies(list) => list.resize(count, 0),
            Self::Singles(list) => list.resize(count, 0.0),
            Self::Doubles(list) | Self::Dates(list) => list.resize(count, 0.0),
            Self::Values(list) => list.resize(count, first.clone()),
        }
    }
}

/// An array. The first dimension changes fastest.
#[derive(Clone, Debug)]
pub struct Array {
    element: Type,
    /// Empty for a dynamic array without a size.
    pub bounds: Vec<Dimension>,
    elements: Elements,
    /// Whether `ReDim` cannot change it.
    pub is_fixed: bool,
}

impl PartialEq for Array {
    fn eq(&self, other: &Self) -> bool {
        self.bounds == other.bounds && self.iter().eq(other.iter())
    }
}

impl Array {
    /// An array that `ReDim` did not size yet.
    pub fn unsized_of(element: Type) -> Self {
        let elements = Elements::new(&element, 0, &[]);
        Self { element, bounds: Vec::new(), elements, is_fixed: false }
    }

    /// An array of one dimension that begins at 0. The values have the type of the elements.
    pub fn list(element: Type, items: Vec<Value>) -> Self {
        let bounds = vec![Dimension { lowest: 0, count: items.len() as u32 }];
        let mut array = Self { bounds, ..Self::unsized_of(element) };
        array.fill_with(items);
        array
    }

    /// An array of bytes, such as the content of a file.
    pub fn bytes(bytes: Vec<u8>) -> Self {
        let bounds = vec![Dimension { lowest: 0, count: bytes.len() as u32 }];
        Self { element: Type::Byte, bounds, elements: Elements::Bytes(bytes), is_fixed: false }
    }

    /// An array of values, row by row, that begins at 1, such as the values of cells.
    pub fn table(rows: usize, columns: usize, mut value: impl FnMut(usize, usize) -> Value) -> Self {
        let mut items = Vec::with_capacity(rows * columns);
        for column in 0..columns {
            items.extend((0..rows).map(|row| value(row, column)));
        }
        let of = |count: usize| Dimension { lowest: 1, count: count as u32 };
        Self { element: Type::Variant, bounds: vec![of(rows), of(columns)], elements: Elements::Values(items), is_fixed: false }
    }

    /// An array with these lowest and highest indexes.
    pub fn sized(element: Type, bounds: &[(i32, i32)], records: &[RecordType]) -> Outcome<Self> {
        let mut count = 1_u64;
        let mut dimensions = Vec::with_capacity(bounds.len());
        for (lowest, highest) in bounds {
            // An empty dimension is possible only as the result of a function.
            let size = i64::from(*highest) - i64::from(*lowest) + 1;
            if size < 1 {
                return Err(Fault::error(9));
            }
            count = count.saturating_mul(size as u64);
            dimensions.push(Dimension { lowest: *lowest, count: size as u32 });
        }
        if count > MOST_ITEMS {
            return Err(Fault::error(7));
        }
        let elements = Elements::new(&element, count as usize, records);
        Ok(Self { element, bounds: dimensions, elements, is_fixed: false })
    }

    /// The type of the elements.
    pub fn element(&self) -> &Type {
        &self.element
    }

    /// The place of an element in the order of all of them.
    #[inline]
    pub fn place(&self, indexes: &[i32]) -> Option<usize> {
        if let ([index], [dimension]) = (indexes, self.bounds.as_slice()) {
            let at = i64::from(*index) - i64::from(dimension.lowest);
            return (0..i64::from(dimension.count)).contains(&at).then_some(at as usize);
        }
        if indexes.len() != self.bounds.len() || indexes.is_empty() {
            return None;
        }
        let (mut place, mut step) = (0, 1);
        for (index, dimension) in indexes.iter().zip(&self.bounds) {
            let at = i64::from(*index) - i64::from(dimension.lowest);
            if !(0..i64::from(dimension.count)).contains(&at) {
                return None;
            }
            place += at as usize * step;
            step *= dimension.count as usize;
        }
        Some(place)
    }

    pub fn get(&self, indexes: &[i32]) -> Option<Value> {
        self.at(self.place(indexes)?)
    }

    /// An element by its place.
    #[inline]
    pub fn at(&self, place: usize) -> Option<Value> {
        self.elements.get(place)
    }

    /// An element that is stored as a value, such as a record or what a variant has.
    pub(crate) fn value(&self, place: usize) -> Option<&Value> {
        match &self.elements {
            Elements::Values(list) => list.get(place),
            _ => None,
        }
    }

    pub(crate) fn value_mut(&mut self, place: usize) -> Option<&mut Value> {
        match &mut self.elements {
            Elements::Values(list) => list.get_mut(place),
            _ => None,
        }
    }

    /// Stores an element, in the type that the elements have.
    #[inline]
    pub fn set_at(&mut self, place: usize, value: Value) -> Outcome<()> {
        if place >= self.len() {
            return Err(Fault::error(9));
        }
        if let Elements::Values(list) = &mut self.elements {
            let is_fit = self.element == Type::Variant || self.element == Type::String && matches!(value, Value::String(_));
            list[place] = if is_fit { value } else { value.to_kind(&self.element, 1900)? };
            return Ok(());
        }
        if !self.elements.set(place, &value) {
            self.elements.set(place, &value.to_kind(&self.element, 1900)?);
        }
        Ok(())
    }

    /// Stores a number without a look at other types.
    #[inline]
    pub(crate) fn set_simple(&mut self, place: usize, value: &Value) -> bool {
        place < self.len() && self.elements.set(place, value)
    }

    /// The count of elements.
    #[inline]
    pub fn len(&self) -> usize {
        self.elements.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = Value> + '_ {
        (0..self.len()).filter_map(|place| self.at(place))
    }

    /// All elements in a new list.
    pub fn to_vec(&self) -> Vec<Value> {
        match &self.elements {
            Elements::Values(list) => list.clone(),
            _ => self.iter().collect(),
        }
    }

    /// The elements of an array of bytes.
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match &self.elements {
            Elements::Bytes(list) => Some(list),
            _ => None,
        }
    }

    /// Replaces all elements. What is of another type becomes the first value of the type.
    fn fill_with(&mut self, items: Vec<Value>) {
        if matches!(self.elements, Elements::Values(_)) {
            self.elements = Elements::Values(items);
            return;
        }
        self.elements = Elements::new(&self.element, items.len(), &[]);
        for (place, value) in items.into_iter().enumerate() {
            if !self.elements.set(place, &value) {
                if let Ok(value) = value.to_kind(&self.element, 1900) {
                    self.elements.set(place, &value);
                }
            }
        }
    }

    /// The same array with other elements.
    pub(crate) fn with(&self, items: Vec<Value>) -> Self {
        let mut array = Self { bounds: self.bounds.clone(), is_fixed: self.is_fixed, ..Self::unsized_of(self.element.clone()) };
        array.fill_with(items);
        array
    }

    /// Gives all elements their first value.
    pub(crate) fn clear(&mut self, records: &[RecordType]) {
        self.elements = Elements::new(&self.element, self.len(), records);
    }

    /// The rows and columns of a table; a list is one row.
    pub fn size(&self) -> (usize, usize) {
        match self.bounds.as_slice() {
            [rows, columns, ..] => (rows.count as usize, columns.count as usize),
            [columns] => (1, columns.count as usize),
            [] => (0, 0),
        }
    }

    /// Gives the array other bounds, and keeps the elements that both have.
    pub(crate) fn resize(&mut self, bounds: &[(i32, i32)], records: &[RecordType]) -> Outcome<()> {
        let others = self.bounds.len().max(1) - 1;
        let keeps = self.bounds.len() == bounds.len()
            && self.bounds.iter().zip(bounds).take(others).all(|(old, new)| (old.lowest, old.highest()) == *new);
        if !keeps {
            return Err(Fault::error(9));
        }
        let (lowest, highest) = bounds[others];
        let count = i64::from(highest) - i64::from(lowest) + 1;
        let step: u64 = self.bounds[..others].iter().map(|dimension| u64::from(dimension.count)).product();
        if count < 1 || lowest != self.bounds[others].lowest {
            return Err(Fault::error(9));
        }
        if step.saturating_mul(count as u64) > MOST_ITEMS {
            return Err(Fault::error(7));
        }
        let first = self.element.first_value(records);
        self.elements.resize(step as usize * count as usize, &first);
        self.bounds[others].count = count as u32;
        Ok(())
    }
}
