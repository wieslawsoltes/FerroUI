//! The model of equations: arguments with runs of text and objects, which have arguments again.

mod read;
mod values;
mod write;

pub use values::{
    AccentProperties, Alphabet, BarProperties, BaseAlignment, BorderBoxProperties, BoxProperties,
    BracketShape, Break, ColumnAlignment, DelimiterProperties, EquationArrayProperties,
    FractionKind, FractionProperties, GroupCharacterProperties, Justification, LetterStyle,
    LimitPlace, MathDefaults, MatrixSpacing, NaryProperties, OperatorBreak, PhantomProperties,
    RadicalProperties, Side, Sign, Spacing, SubSuperscriptProperties, SubtractionBreak,
};

use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

/// How deep arguments may be in each other. What is deeper in a file is kept, but not laid out:
/// a file must not be able to use up the stack.
pub const MAX_DEPTH: usize = 40;

/// The equations of one place of a document: one in the text (`m:oMath`), or one or more on
/// lines of their own (`m:oMathPara`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Math {
    /// The equations are on lines of their own.
    pub is_display: bool,
    /// How they are aligned there (`m:jc`), when the element says it itself.
    pub justification: Option<Justification>,
    /// There is always one at least.
    pub equations: Vec<Argument>,
    /// The equations began with these attributes, and with other children before the equation of
    /// that number. They are written back.
    pub(crate) kept: Kept,
}

/// What an element had that the model has no meaning for.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Kept {
    /// An element with the attributes and the declarations of the original one.
    pub shell: Option<Arc<Element>>,
    /// Children of a paragraph of equations, with the number of the equation they are before.
    pub children: Vec<(usize, Arc<Element>)>,
    /// Children of the properties.
    pub properties: Vec<Arc<Element>>,
}

/// A place for content: an equation as a whole, a numerator, a cell of a matrix.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Argument {
    /// How many steps the text is larger (up to 2) or smaller (down to -2) than usual in this
    /// place (`m:argSz`).
    pub size: i8,
    pub items: Vec<Item>,
    /// The formatting of the end of the argument (`m:ctrlPr`), as the file has it.
    pub control: Option<Arc<Element>>,
}

/// A part of an argument.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Run(Run),
    Object(Box<MathObject>),
    /// An element of the file that is no part of an equation: a bookmark, a comment mark, a run
    /// of the document with a picture, a line break.
    Other(Arc<Element>),
}

/// Text with one formatting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub properties: RunProperties,
    /// The properties of the run in the document, `w:rPr` or `a:rPr`, as the file has them.
    pub format: Option<Arc<Element>>,
    pub(crate) shell: Option<Arc<Element>>,
}

/// The properties of a run that only equations have (`m:rPr`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunProperties {
    /// The characters stand for themselves and are not built up (`m:lit`).
    pub is_literal: bool,
    /// Text that is not mathematics (`m:nor`): it has the fonts of the run.
    pub is_normal: bool,
    pub alphabet: Option<Alphabet>,
    /// Letters are italic when this says nothing.
    pub style: Option<LetterStyle>,
    /// A line of the equation begins with this run (`m:brk`).
    pub line_break: Option<Break>,
    /// The first operator of the run is set under those of the other lines (`m:aln`).
    pub align: bool,
    pub(crate) other: Vec<Arc<Element>>,
}

/// An object of an equation: what it is, and its arguments in the order of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct MathObject {
    pub kind: Kind,
    pub arguments: Vec<Argument>,
    /// The formatting of what the object draws itself, its bar or its brackets (`m:ctrlPr`), as
    /// the file has it.
    pub control: Option<Arc<Element>>,
    pub(crate) kept: Kept,
}

/// What an object is, with its properties. The comments name its arguments.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// The base.
    Accent(AccentProperties),
    /// The base.
    Bar(BarProperties),
    /// The content.
    Box(BoxProperties),
    /// The content.
    BorderBox(BorderBoxProperties),
    /// One or more parts with separators between them.
    Delimiter(DelimiterProperties),
    /// One equation for each row.
    EquationArray(EquationArrayProperties),
    /// The numerator and the denominator.
    Fraction(FractionProperties),
    /// The name and the operand.
    Function,
    /// The base.
    GroupCharacter(GroupCharacterProperties),
    /// The base and the limit under it.
    LowerLimit,
    /// The base and the limit over it.
    UpperLimit,
    /// The cells, row by row.
    Matrix(Matrix),
    /// The lower limit, the upper limit and the operand.
    Nary(NaryProperties),
    /// The content.
    Phantom(PhantomProperties),
    /// The degree and the radicand.
    Radical(RadicalProperties),
    /// The subscript, the superscript and the base they are in front of.
    PreScript,
    /// The base and the subscript.
    Subscript,
    /// The base, the subscript and the superscript.
    SubSuperscript(SubSuperscriptProperties),
    /// The base and the superscript.
    Superscript,
    /// An element of the document around a part of an equation: an insertion, a hyperlink, a
    /// content control. Its content is the argument; the rest is the element here.
    Container(Arc<Element>),
}

/// The columns and rows of a matrix.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Matrix {
    pub spacing: MatrixSpacing,
    /// Groups of columns with one alignment. Columns beyond them are centred.
    pub columns: Vec<ColumnGroup>,
    /// The count of cells of each row. Files have rows of unequal length.
    pub rows: Vec<usize>,
}

/// Columns of a matrix beside each other with one alignment (`m:mc`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnGroup {
    pub count: usize,
    pub alignment: Option<ColumnAlignment>,
}

/// What an argument is for its object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// The base, the content, the radicand, the operand.
    Base,
    Numerator,
    Denominator,
    Subscript,
    Superscript,
    Degree,
    /// The name of a function.
    Name,
    Limit,
    /// A cell of a matrix, an equation of an array, or a part between separators.
    Cell,
}

/// The name of a structure in the markup, of its properties, and of its arguments.
pub(crate) struct Names {
    pub object: &'static str,
    pub properties: &'static str,
    pub arguments: &'static [(&'static str, Role)],
}

const BASE: (&str, Role) = ("e", Role::Base);
const SUB: (&str, Role) = ("sub", Role::Subscript);
const SUP: (&str, Role) = ("sup", Role::Superscript);
const LIMIT: (&str, Role) = ("lim", Role::Limit);
const CELL: (&str, Role) = ("e", Role::Cell);

impl Kind {
    pub(crate) fn names(&self) -> Names {
        let (object, properties, arguments): (_, _, &'static [(&'static str, Role)]) = match self {
            Kind::Accent(_) => ("acc", "accPr", &[BASE]),
            Kind::Bar(_) => ("bar", "barPr", &[BASE]),
            Kind::Box(_) => ("box", "boxPr", &[BASE]),
            Kind::BorderBox(_) => ("borderBox", "borderBoxPr", &[BASE]),
            Kind::Delimiter(_) => ("d", "dPr", &[CELL]),
            Kind::EquationArray(_) => ("eqArr", "eqArrPr", &[CELL]),
            Kind::Fraction(_) => (
                "f",
                "fPr",
                &[("num", Role::Numerator), ("den", Role::Denominator)],
            ),
            Kind::Function => ("func", "funcPr", &[("fName", Role::Name), BASE]),
            Kind::GroupCharacter(_) => ("groupChr", "groupChrPr", &[BASE]),
            Kind::LowerLimit => ("limLow", "limLowPr", &[BASE, LIMIT]),
            Kind::UpperLimit => ("limUpp", "limUppPr", &[BASE, LIMIT]),
            Kind::Matrix(_) => ("m", "mPr", &[CELL]),
            Kind::Nary(_) => ("nary", "naryPr", &[SUB, SUP, BASE]),
            Kind::Phantom(_) => ("phant", "phantPr", &[BASE]),
            Kind::Radical(_) => ("rad", "radPr", &[("deg", Role::Degree), BASE]),
            Kind::PreScript => ("sPre", "sPrePr", &[SUB, SUP, BASE]),
            Kind::Subscript => ("sSub", "sSubPr", &[BASE, SUB]),
            Kind::SubSuperscript(_) => ("sSubSup", "sSubSupPr", &[BASE, SUB, SUP]),
            Kind::Superscript => ("sSup", "sSupPr", &[BASE, SUP]),
            Kind::Container(_) => ("", "", &[BASE]),
        };
        Names {
            object,
            properties,
            arguments,
        }
    }

    /// What the argument of this number is.
    pub fn role(&self, argument: usize) -> Role {
        let arguments = self.names().arguments;
        arguments[argument.min(arguments.len() - 1)].1
    }

    /// Whether the object may have any count of arguments.
    pub fn is_list(&self) -> bool {
        matches!(
            self,
            Kind::Delimiter(_) | Kind::EquationArray(_) | Kind::Matrix(_)
        )
    }

    /// Whether an argument is not shown at all, such as the degree of a square root.
    pub fn is_hidden(&self, argument: usize) -> bool {
        match self {
            Kind::Radical(root) => argument == 0 && root.hide_degree == Some(true),
            Kind::Nary(nary) => {
                argument == 0 && nary.hide_lower == Some(true)
                    || argument == 1 && nary.hide_upper == Some(true)
            }
            _ => false,
        }
    }
}

impl AccentProperties {
    pub fn sign(&self) -> Option<char> {
        self.character.map_or(Some('\u{302}'), |sign| sign.0)
    }
}

impl DelimiterProperties {
    pub fn new(open: Option<char>, close: Option<char>) -> Self {
        let sign = |sign: Option<char>, usual| (sign != Some(usual)).then_some(Sign(sign));
        Self {
            open: sign(open, '('),
            close: sign(close, ')'),
            ..Self::default()
        }
    }

    pub fn open_sign(&self) -> Option<char> {
        self.open.map_or(Some('('), |sign| sign.0)
    }

    pub fn close_sign(&self) -> Option<char> {
        self.close.map_or(Some(')'), |sign| sign.0)
    }

    pub fn separator_sign(&self) -> Option<char> {
        self.separator.map_or(Some('|'), |sign| sign.0)
    }
}

impl GroupCharacterProperties {
    pub fn sign(&self) -> Option<char> {
        self.character.map_or(Some('\u{23DF}'), |sign| sign.0)
    }
}

impl NaryProperties {
    pub fn sign(&self) -> Option<char> {
        self.character.map_or(Some('\u{222B}'), |sign| sign.0)
    }
}

impl MatrixSpacing {
    pub fn rows(&self) -> Spacing {
        Spacing::of(self.row_rule, self.row_spacing)
    }

    pub fn columns(&self) -> Spacing {
        Spacing::of(self.column_rule, self.column_gap)
    }
}

impl EquationArrayProperties {
    pub fn rows(&self) -> Spacing {
        Spacing::of(self.row_rule, self.row_spacing)
    }
}

impl Matrix {
    /// A matrix of centred columns.
    pub fn new(rows: usize, columns: usize) -> Self {
        Self {
            spacing: MatrixSpacing::default(),
            columns: vec![ColumnGroup {
                count: columns,
                alignment: Some(ColumnAlignment::Center),
            }],
            rows: vec![columns; rows],
        }
    }

    /// The count of columns.
    pub fn width(&self) -> usize {
        self.rows.iter().copied().max().unwrap_or(0)
    }

    /// The alignment of each column.
    pub fn alignments(&self, columns: usize) -> Vec<ColumnAlignment> {
        let mut all = Vec::with_capacity(columns);
        for group in &self.columns {
            let room = columns - all.len();
            if room == 0 {
                break;
            }
            let alignment = group.alignment.unwrap_or(ColumnAlignment::Center);
            all.extend(std::iter::repeat_n(alignment, group.count.min(room)));
        }
        all.resize(columns, ColumnAlignment::Center);
        all
    }

    /// The row and the column of an argument.
    pub fn cell(&self, argument: usize) -> (usize, usize) {
        let mut first = 0;
        for (row, count) in self.rows.iter().enumerate() {
            if argument < first + count {
                return (row, argument - first);
            }
            first += count;
        }
        (self.rows.len(), argument - first)
    }

    /// The argument in a row and a column, when the row has that many.
    pub fn argument(&self, row: usize, column: usize) -> Option<usize> {
        let count = *self.rows.get(row)?;
        (column < count).then(|| self.rows[..row].iter().sum::<usize>() + column)
    }
}

impl MathObject {
    pub fn new(kind: Kind, arguments: Vec<Argument>) -> Self {
        let mut object = Self {
            kind,
            arguments,
            control: None,
            kept: Kept::default(),
        };
        object.complete();
        object
    }

    /// Adds the arguments that are missing. An object always has those its kind needs.
    pub(crate) fn complete(&mut self) {
        let least = match &self.kind {
            Kind::Matrix(matrix) => matrix.rows.iter().sum(),
            kind if kind.is_list() => 1,
            kind => kind.names().arguments.len(),
        };
        if self.arguments.len() < least {
            self.arguments.resize_with(least, Argument::default);
        }
    }
}

impl Run {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// Text with the letters upright, such as the name of a function.
    pub fn upright(text: impl Into<String>) -> Self {
        let properties = RunProperties {
            style: Some(LetterStyle::Plain),
            ..RunProperties::default()
        };
        Self {
            text: text.into(),
            properties,
            ..Self::default()
        }
    }

    /// Text that is not mathematics.
    pub fn normal(text: impl Into<String>) -> Self {
        let properties = RunProperties {
            is_normal: true,
            ..RunProperties::default()
        };
        Self {
            text: text.into(),
            properties,
            ..Self::default()
        }
    }

    /// The count of places in the text.
    pub fn length(&self) -> usize {
        self.text.chars().count()
    }

    /// Whether the text of the other run can follow in this one without a change. A break and a
    /// sign for alignment belong to the start of a run, so only the other one must not have them.
    pub fn joins(&self, other: &Run) -> bool {
        let (own, next) = (&self.properties, &other.properties);
        (
            own.is_literal,
            own.is_normal,
            own.alphabet,
            own.style,
            &own.other,
        ) == (
            next.is_literal,
            next.is_normal,
            next.alphabet,
            next.style,
            &next.other,
        ) && next.line_break.is_none()
            && !next.align
            && self.format == other.format
            && self.shell == other.shell
    }

    pub(crate) fn byte_at(&self, offset: usize) -> usize {
        self.text
            .char_indices()
            .nth(offset)
            .map_or(self.text.len(), |(at, _)| at)
    }

    /// Takes the text from an offset on away into a run of its own.
    pub(crate) fn split(&mut self, offset: usize) -> Run {
        let text = self.text.split_off(self.byte_at(offset));
        let properties = RunProperties {
            line_break: None,
            align: false,
            ..self.properties.clone()
        };
        Run {
            text,
            properties,
            format: self.format.clone(),
            shell: self.shell.clone(),
        }
    }
}

impl From<MathObject> for Item {
    fn from(object: MathObject) -> Self {
        Item::Object(Box::new(object))
    }
}

impl From<Run> for Item {
    fn from(run: Run) -> Self {
        Item::Run(run)
    }
}

impl Item {
    /// How many places the item takes: one for each character of a text, one for an object, none
    /// for a mark that is not shown.
    pub fn length(&self) -> usize {
        match self {
            Item::Run(run) => run.length(),
            Item::Object(_) => 1,
            Item::Other(element) => usize::from(element.local == "r"),
        }
    }

    pub fn object(&self) -> Option<&MathObject> {
        match self {
            Item::Object(object) => Some(object),
            _ => None,
        }
    }

    /// Whether this is a line break that was typed in.
    pub fn is_line_break(&self) -> bool {
        match self {
            Item::Other(element) => {
                element.child(Ns::W, "br").is_some() || element.child(Ns::W, "cr").is_some()
            }
            _ => false,
        }
    }
}

impl From<Vec<Item>> for Argument {
    fn from(items: Vec<Item>) -> Self {
        let mut argument = Self {
            items,
            ..Self::default()
        };
        argument.join();
        argument
    }
}

impl From<Item> for Argument {
    fn from(item: Item) -> Self {
        vec![item].into()
    }
}

impl From<&str> for Argument {
    fn from(text: &str) -> Self {
        Item::from(Run::new(text)).into()
    }
}

impl Argument {
    /// The count of places.
    pub fn length(&self) -> usize {
        self.items.iter().map(Item::length).sum()
    }

    /// Whether there is nothing to see, so that a placeholder shows where content goes.
    pub fn is_empty(&self) -> bool {
        self.items.iter().all(|item| item.length() == 0)
    }

    /// The item at an offset and the offset in it. Between two items it is the later one; at the
    /// end there is none.
    pub fn item_at(&self, offset: usize) -> Option<(usize, usize)> {
        let mut first = 0;
        for (index, item) in self.items.iter().enumerate() {
            let length = item.length();
            if offset < first + length {
                return Some((index, offset - first));
            }
            first += length;
        }
        None
    }

    /// The object at an offset.
    pub fn object_at(&self, offset: usize) -> Option<&MathObject> {
        match self.item_at(offset)? {
            (index, 0) => self.items[index].object(),
            _ => None,
        }
    }

    pub fn object_at_mut(&mut self, offset: usize) -> Option<&mut MathObject> {
        match self.item_at(offset)? {
            (index, 0) => match &mut self.items[index] {
                Item::Object(object) => Some(object),
                _ => None,
            },
            _ => None,
        }
    }

    /// The character at an offset, when there is text.
    pub fn character_at(&self, offset: usize) -> Option<char> {
        let (index, at) = self.item_at(offset)?;
        match &self.items[index] {
            Item::Run(run) => run.text.chars().nth(at),
            _ => None,
        }
    }

    /// Joins runs of one formatting, and drops those without text.
    pub(crate) fn join(&mut self) {
        let mut items: Vec<Item> = Vec::with_capacity(self.items.len());
        for item in self.items.drain(..) {
            match (items.last_mut(), item) {
                (_, Item::Run(run)) if run.text.is_empty() => {}
                (Some(Item::Run(last)), Item::Run(run)) if last.joins(&run) => {
                    last.text.push_str(&run.text)
                }
                (_, item) => items.push(item),
            }
        }
        self.items = items;
    }

    /// Makes an item begin at an offset and gives its number.
    pub(crate) fn split_at(&mut self, offset: usize) -> usize {
        match self.item_at(offset) {
            None => self.items.len(),
            Some((index, 0)) => index,
            Some((index, at)) => {
                if let Item::Run(run) = &mut self.items[index] {
                    let rest = run.split(at);
                    self.items.insert(index + 1, Item::Run(rest));
                }
                index + 1
            }
        }
    }

    /// The items between two offsets.
    pub(crate) fn slice(&self, start: usize, end: usize) -> Vec<Item> {
        let mut copy = self.clone();
        let last = copy.split_at(end);
        copy.items.truncate(last);
        let first = copy.split_at(start);
        copy.items.split_off(first)
    }

    /// Calls `visit` for this argument and for all arguments in it.
    pub fn visit<'a>(&'a self, visit: &mut dyn FnMut(&'a Argument)) {
        visit(self);
        for object in self.items.iter().filter_map(Item::object) {
            for argument in &object.arguments {
                argument.visit(visit);
            }
        }
    }

    /// Calls `visit` for this argument and for all arguments in it, each before its content.
    pub fn visit_mut(&mut self, visit: &mut dyn FnMut(&mut Argument)) {
        visit(self);
        for item in &mut self.items {
            if let Item::Object(object) = item {
                for argument in &mut object.arguments {
                    argument.visit_mut(visit);
                }
            }
        }
    }
}

impl Math {
    /// One equation, in the text or on a line of its own.
    pub fn new(equation: Argument, is_display: bool) -> Self {
        Self {
            is_display,
            equations: vec![equation],
            ..Self::default()
        }
    }

    /// The text of all runs, for a search or a screen reader that has nothing better.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for equation in &self.equations {
            equation.visit(&mut |argument| {
                for item in &argument.items {
                    if let Item::Run(run) = item {
                        out.push_str(&run.text);
                    }
                }
            });
        }
        out
    }
}
