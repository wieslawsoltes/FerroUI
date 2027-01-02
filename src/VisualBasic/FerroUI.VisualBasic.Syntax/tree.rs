//! The tree of a module.

use crate::{Span, SyntaxError};
use std::rc::Rc;

/// A name as it is written, without the sign of its type.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub text: Rc<str>,
    pub span: Span,
    /// The type that a sign behind the name gives, such as `$`.
    pub sign: Option<BasicType>,
}

/// The types of the language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BasicType {
    Boolean,
    Byte,
    Integer,
    Long,
    LongLong,
    LongPtr,
    Single,
    Double,
    Currency,
    Decimal,
    Date,
    String,
    Object,
    Variant,
    /// A parameter of a library that takes everything.
    Any,
}

impl BasicType {
    pub fn name(self) -> &'static str {
        match self {
            Self::Boolean => "Boolean",
            Self::Byte => "Byte",
            Self::Integer => "Integer",
            Self::Long => "Long",
            Self::LongLong => "LongLong",
            Self::LongPtr => "LongPtr",
            Self::Single => "Single",
            Self::Double => "Double",
            Self::Currency => "Currency",
            Self::Decimal => "Decimal",
            Self::Date => "Date",
            Self::String => "String",
            Self::Object => "Object",
            Self::Variant => "Variant",
            Self::Any => "Any",
        }
    }

    pub(crate) fn of_sign(sign: char) -> Option<Self> {
        Some(match sign {
            '%' => Self::Integer,
            '&' => Self::Long,
            '^' => Self::LongLong,
            '!' => Self::Single,
            '#' => Self::Double,
            '@' => Self::Currency,
            '$' => Self::String,
            _ => return None,
        })
    }
}

/// A type as it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeName {
    pub kind: TypeNameKind,
    pub span: Span,
    /// `As New Class`: the object is made when it is used first.
    pub is_new: bool,
    /// `As Long()`, of a function that gives an array.
    pub is_array: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeNameKind {
    Basic(BasicType),
    /// `String * 20`
    FixedString(Box<Expression>),
    /// A class, a type or an enumeration, with the names of its library and module before it.
    Named(Vec<Name>),
}

/// A module.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Module {
    pub options: Options,
    /// What the file says of the module, which the editor does not show.
    pub attributes: Vec<Attribute>,
    pub items: Vec<Item>,
    pub errors: Vec<SyntaxError>,
}

impl Module {
    pub fn procedures(&self) -> impl Iterator<Item = &Procedure> {
        self.items.iter().filter_map(|item| match item {
            Item::Procedure(procedure) => Some(&**procedure),
            _ => None,
        })
    }

    /// The procedure that a place of the source is in.
    pub fn procedure_at(&self, place: u32) -> Option<&Procedure> {
        self.procedures().find(|procedure| (procedure.span.start..=procedure.span.end).contains(&place))
    }

    pub fn attribute(&self, name: &str) -> Option<&Literal> {
        let found = self.attributes.iter().find(|attribute| crate::is_same_name(&attribute.name, name));
        found.and_then(|attribute| attribute.values.first())
    }
}

/// The `Option` statements of a module.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub is_explicit: bool,
    /// The lowest index of arrays that state none, 0 or 1.
    pub base: u8,
    pub compares_text: bool,
    /// `Option Private Module`
    pub is_private: bool,
}

/// `Attribute VB_Name = "Module1"`, or `Attribute Item.VB_UserMemId = 0` in a procedure.
#[derive(Clone, Debug, PartialEq)]
pub struct Attribute {
    /// The member that it says something of.
    pub of: Option<Rc<str>>,
    pub name: Rc<str>,
    pub values: Vec<Literal>,
}

/// Who can use something that a module declares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
    /// It is not written: variables are private then, and procedures are public.
    #[default]
    Unstated,
    Private,
    Public,
    Friend,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Variables(Variables),
    Constants(Constants),
    Type(TypeDeclaration),
    Enumeration(Enumeration),
    Declare(Box<Declare>),
    Event(Event),
    Implements(TypeName),
    DefaultTypes(DefaultTypes),
    Procedure(Box<Procedure>),
}

/// `Dim a As Long, b(5)`, also with `Public`, `Private` or `Static`.
#[derive(Clone, Debug, PartialEq)]
pub struct Variables {
    pub access: Access,
    pub is_static: bool,
    pub list: Vec<Variable>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Variable {
    pub name: Name,
    /// The dimensions of an array; an empty list for one that `ReDim` sizes.
    pub bounds: Option<Vec<Bounds>>,
    pub of: Option<TypeName>,
    pub has_events: bool,
    pub span: Span,
}

/// An array that `ReDim` sizes. One that is not declared yet is declared by it.
#[derive(Clone, Debug, PartialEq)]
pub struct Resized {
    pub target: Expression,
    pub bounds: Vec<Bounds>,
    pub of: Option<TypeName>,
    pub span: Span,
}

/// `1 To 10`, or only the highest index.
#[derive(Clone, Debug, PartialEq)]
pub struct Bounds {
    pub lowest: Option<Expression>,
    pub highest: Expression,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Constants {
    pub access: Access,
    pub list: Vec<Constant>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Constant {
    pub name: Name,
    pub of: Option<TypeName>,
    pub value: Expression,
}

/// `Type … End Type`
#[derive(Clone, Debug, PartialEq)]
pub struct TypeDeclaration {
    pub access: Access,
    pub name: Name,
    pub members: Vec<Variable>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Enumeration {
    pub access: Access,
    pub name: Name,
    pub members: Vec<(Name, Option<Expression>)>,
    pub span: Span,
}

/// `Declare PtrSafe Function … Lib "kernel32" Alias "…" (…) As Long`
#[derive(Clone, Debug, PartialEq)]
pub struct Declare {
    pub access: Access,
    pub is_function: bool,
    pub name: Name,
    pub library: Rc<str>,
    pub alias: Option<Rc<str>>,
    pub parameters: Vec<Parameter>,
    pub result: Option<TypeName>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub access: Access,
    pub name: Name,
    pub parameters: Vec<Parameter>,
    pub span: Span,
}

/// `DefInt I-N`: the type of names by their first letter.
#[derive(Clone, Debug, PartialEq)]
pub struct DefaultTypes {
    pub of: BasicType,
    pub letters: Vec<(char, char)>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProcedureKind {
    Sub,
    Function,
    PropertyGet,
    PropertyLet,
    PropertySet,
}

impl ProcedureKind {
    /// The words before its name.
    pub fn text(self) -> &'static str {
        match self {
            Self::Sub => "Sub",
            Self::Function => "Function",
            Self::PropertyGet => "Property Get",
            Self::PropertyLet => "Property Let",
            Self::PropertySet => "Property Set",
        }
    }

    pub fn has_result(self) -> bool {
        matches!(self, Self::Function | Self::PropertyGet)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Procedure {
    pub access: Access,
    /// All of its variables keep their values.
    pub is_static: bool,
    pub kind: ProcedureKind,
    pub name: Name,
    pub parameters: Vec<Parameter>,
    pub result: Option<TypeName>,
    pub attributes: Vec<Attribute>,
    pub body: Vec<Statement>,
    /// From its first word to the end of `End Sub`.
    pub span: Span,
    pub header: Span,
    /// `End Sub`
    pub end: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub name: Name,
    /// By a copy, and not by its place. That is the usual way.
    pub is_by_value: bool,
    pub is_optional: bool,
    pub is_list: bool,
    pub is_array: bool,
    pub of: Option<TypeName>,
    pub usual: Option<Expression>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    /// The line of the statement that a debugger marks: the first one of a block.
    pub span: Span,
    pub kind: StatementKind,
}

/// Where `GoTo` goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Label(Name),
    Line(u32, Span),
}

#[derive(Clone, Debug, PartialEq)]
pub enum StatementKind {
    Label(Target),
    Variables(Variables),
    Constants(Constants),
    Let {
        target: Expression,
        value: Expression,
    },
    Set {
        target: Expression,
        value: Expression,
    },
    /// `LSet`, or `RSet` where it is at the end.
    Align {
        target: Expression,
        value: Expression,
        is_right: bool,
    },
    /// `Mid(text, 2, 3) = "abc"`
    Mid {
        target: Expression,
        start: Expression,
        length: Option<Expression>,
        value: Expression,
        is_bytes: bool,
    },
    /// The procedure, with its arguments if it has some.
    Call(Expression),
    ReDim {
        preserves: bool,
        list: Vec<Resized>,
    },
    Erase(Vec<Expression>),
    If(If),
    Select(Select),
    For(Box<For>),
    ForEach(Box<ForEach>),
    /// Also `While … Wend`.
    Do(Do),
    With {
        object: Expression,
        body: Vec<Statement>,
        end: Span,
    },
    GoTo(Target),
    GoSub(Target),
    Return,
    /// `On number GoTo first, second`
    OnNumber {
        number: Expression,
        targets: Vec<Target>,
        is_gosub: bool,
    },
    OnError(OnError),
    Resume(Resume),
    Exit(Block),
    End,
    Stop,
    Error(Expression),
    RaiseEvent {
        name: Name,
        arguments: Vec<Argument>,
    },
    Print {
        to: PrintTarget,
        list: Vec<Printed>,
    },
    Write {
        file: Expression,
        list: Vec<Expression>,
    },
    Open(Box<Open>),
    /// Without files it closes all.
    Close(Vec<Expression>),
    Reset,
    Input {
        file: Expression,
        targets: Vec<Expression>,
    },
    LineInput {
        file: Expression,
        target: Expression,
    },
    Get {
        file: Expression,
        record: Option<Expression>,
        target: Expression,
    },
    Put {
        file: Expression,
        record: Option<Expression>,
        value: Expression,
    },
    Seek {
        file: Expression,
        place: Expression,
    },
    Lock {
        file: Expression,
        range: Option<Bounds>,
        is_unlock: bool,
    },
    Width {
        file: Expression,
        width: Expression,
    },
    Rename {
        from: Expression,
        to: Expression,
    },
    /// A line with a mistake.
    Mistake,
}

/// What `Exit` leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Block {
    Do,
    For,
    Sub,
    Function,
    Property,
}

#[derive(Clone, Debug, PartialEq)]
pub struct If {
    pub branches: Vec<Branch>,
    pub otherwise: Option<(Span, Vec<Statement>)>,
    /// `End If`; `None` where all is on one line.
    pub end: Option<Span>,
}

/// A condition with what it leads to.
#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub span: Span,
    pub condition: Expression,
    pub body: Vec<Statement>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Select {
    pub value: Expression,
    pub cases: Vec<Case>,
    pub otherwise: Option<(Span, Vec<Statement>)>,
    pub end: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub span: Span,
    pub tests: Vec<CaseTest>,
    pub body: Vec<Statement>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CaseTest {
    Value(Expression),
    Range(Expression, Expression),
    Is(BinaryOperator, Expression),
}

#[derive(Clone, Debug, PartialEq)]
pub struct For {
    pub variable: Expression,
    pub from: Expression,
    pub to: Expression,
    pub step: Option<Expression>,
    pub body: Vec<Statement>,
    pub end: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ForEach {
    pub variable: Expression,
    pub group: Expression,
    pub body: Vec<Statement>,
    pub end: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Do {
    pub condition: Option<Expression>,
    /// Until the condition is true, and not while it is.
    pub is_until: bool,
    /// The condition is behind the body.
    pub is_last: bool,
    /// `While … Wend`, which `Exit Do` does not leave.
    pub is_while: bool,
    pub body: Vec<Statement>,
    pub end: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OnError {
    GoTo(Target),
    ResumeNext,
    /// `On Error GoTo 0`
    Off,
    /// `On Error GoTo -1`
    Forget,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Resume {
    Again,
    Next,
    At(Target),
}

#[derive(Clone, Debug, PartialEq)]
pub enum PrintTarget {
    /// The window for immediate results.
    Debug,
    File(Expression),
    /// A form or another object that text is printed on; without one it is the module itself.
    Object(Option<Expression>),
}

/// A piece of what `Print` writes.
#[derive(Clone, Debug, PartialEq)]
pub enum Printed {
    Value(Expression),
    /// `Spc(3)`
    Spaces(Expression),
    /// `Tab(20)`, or `Tab` for the next zone.
    Tab(Option<Expression>),
    /// `;`: what follows comes right behind.
    Join,
    /// `,`: what follows comes in the next zone.
    Zone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileMode {
    Append,
    Binary,
    Input,
    Output,
    Random,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    pub path: Expression,
    pub mode: FileMode,
    pub can_read: bool,
    pub can_write: bool,
    pub file: Expression,
    pub length: Option<Expression>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expression {
    pub span: Span,
    pub kind: ExpressionKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExpressionKind {
    Literal(Literal),
    Name(Name),
    /// `[A1:B2]`, which the application finds the meaning of.
    Bracketed(Rc<str>),
    Me,
    /// `object.member`; without an object it is that of the `With` around it.
    Member(Option<Box<Expression>>, Name),
    /// `object!name`, the same as `object("name")`.
    Item(Option<Box<Expression>>, Name),
    /// Something with arguments: a call, or an item of an array or of a collection.
    Call(Box<Expression>, Vec<Argument>),
    /// An expression in parentheses. As an argument it is a value without a place.
    Group(Box<Expression>),
    Unary(UnaryOperator, Box<Expression>),
    Binary(BinaryOperator, Box<Expression>, Box<Expression>),
    /// `TypeOf object Is Class`
    IsType(Box<Expression>, TypeName),
    New(TypeName),
    AddressOf(Box<Expression>),
    /// Where the source has a mistake.
    Mistake,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Argument {
    /// `name := value`
    pub name: Option<Name>,
    /// `None` between two commas with nothing between them.
    pub value: Option<Expression>,
    /// `ByVal value`, for a procedure of a library.
    pub is_by_value: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    Empty,
    Null,
    Nothing,
    Boolean(bool),
    Integer(i16),
    Long(i32),
    LongLong(i64),
    Single(f32),
    Double(f64),
    /// In ten thousandths.
    Currency(i64),
    /// The days since 30 December 1899.
    Date(f64),
    String(Rc<str>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnaryOperator {
    Negate,
    Plus,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinaryOperator {
    Power,
    Multiply,
    Divide,
    /// `\`
    DivideWhole,
    Modulo,
    Add,
    Subtract,
    Join,
    Equal,
    Unequal,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
    Like,
    Is,
    And,
    Or,
    Xor,
    /// `Eqv`
    Equivalent,
    /// `Imp`
    Implies,
}

impl BinaryOperator {
    pub fn text(self) -> &'static str {
        match self {
            Self::Power => "^",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::DivideWhole => "\\",
            Self::Modulo => "Mod",
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Join => "&",
            Self::Equal => "=",
            Self::Unequal => "<>",
            Self::Less => "<",
            Self::Greater => ">",
            Self::LessEqual => "<=",
            Self::GreaterEqual => ">=",
            Self::Like => "Like",
            Self::Is => "Is",
            Self::And => "And",
            Self::Or => "Or",
            Self::Xor => "Xor",
            Self::Equivalent => "Eqv",
            Self::Implies => "Imp",
        }
    }

    pub fn is_comparison(self) -> bool {
        matches!(self, Self::Equal | Self::Unequal | Self::Less | Self::Greater | Self::LessEqual | Self::GreaterEqual)
    }
}

impl Expression {
    /// Whether something can be stored in it, as far as its form says.
    pub fn is_place(&self) -> bool {
        matches!(
            self.kind,
            ExpressionKind::Name(_)
                | ExpressionKind::Member(..)
                | ExpressionKind::Item(..)
                | ExpressionKind::Call(..)
                | ExpressionKind::Bracketed(_)
        )
    }
}
