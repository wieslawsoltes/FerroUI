//! A compiled program.

use crate::{CallKind, Member, RecordType, Type, Value};
use std::rc::Rc;

macro_rules! operations {
    ($($(#[$about:meta])* $name:ident($($field:ident),*);)*) => {
        /// One step of the machine. Most of them work on the registers of the procedure, which are
        /// numbered from 0.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Op {
            $($(#[$about])* $name { $($field: u16),* }),*
        }

        impl Op {
            /// The step as its number and its fields.
            pub(crate) fn parts(self) -> (u8, [u16; 3]) {
                let mut fields = [0; 3];
                match self {
                    $(Self::$name { $($field),* } => {
                        let _at = 0;
                        $(
                            fields[_at] = $field;
                            let _at = _at + 1;
                        )*
                    }),*
                }
                (self.number(), fields)
            }

            /// The count of its fields.
            pub(crate) fn count(self) -> usize {
                match self {
                    $(Self::$name { .. } => {
                        let names: &[&str] = &[$(stringify!($field)),*];
                        names.len()
                    }),*
                }
            }

            fn number(self) -> u8 {
                #[repr(u8)]
                enum Place { $($name),* }
                match self { $(Self::$name { .. } => Place::$name as u8),* }
            }

            pub(crate) fn from_parts(number: u8, fields: [u16; 3]) -> Option<Self> {
                let mut at = 0;
                $(
                    if number == at {
                        let _field = 0;
                        $(
                            let $field = fields[_field];
                            let _field = _field + 1;
                        )*
                        return Some(Self::$name { $($field),* });
                    }
                    at += 1;
                )*
                let _ = at;
                None
            }
        }
    };
}

operations! {
    /// Empties a register.
    Clear(to);
    Copy(to, from);
    /// Like `Copy`, for a register that is not used again.
    Move(to, from);
    /// One of the constants of the procedure.
    Constant(to, index);
    Integer(to, value);
    Long(to, low, high);
    Boolean(to, value);

    /// A variable of a module.
    Global(to, index);
    SetGlobal(index, from);
    /// A variable of the object that the procedure belongs to.
    Field(to, index);
    SetField(index, from);
    /// The value at the place that a register refers to.
    Follow(to, reference);
    SetFollowed(reference, from);
    /// A place of the procedure: a variable with indexes and members.
    Get(to, place);
    Put(place, from);
    Refer(to, place);
    /// An element of an array of one dimension in a register.
    Item(to, array, index);
    PutItem(array, index, from);

    /// `variable = value`, where a variant that holds an object gives the value to its usual member.
    Let(to, from);
    PutLet(place, from);

    /// Makes a value of one of the types of the procedure.
    Convert(to, from, kind);
    LongToDouble(to, from);
    IntegerToLong(to, from);
    /// The value that an object stands for; other values stay.
    Plain(to, from);
    /// The same for the new value of a property, which can be the object itself where that stands for
    /// no value.
    Offer(to, from);
    /// Numbers and texts for a comparison; `Null` stays.
    ToNumber(to, from);
    ToText(to, from);
    /// Fails unless the register has an object of one of the types of the procedure.
    CheckObject(register, kind);

    AddInteger(to, one, two);
    SubtractInteger(to, one, two);
    MultiplyInteger(to, one, two);
    AddLong(to, one, two);
    SubtractLong(to, one, two);
    MultiplyLong(to, one, two);
    DivideLong(to, one, two);
    ModuloLong(to, one, two);
    /// Adds a small constant to a `Long`.
    AddSmall(to, one, value);
    AddDouble(to, one, two);
    SubtractDouble(to, one, two);
    MultiplyDouble(to, one, two);
    DivideDouble(to, one, two);

    Add(to, one, two);
    Subtract(to, one, two);
    Multiply(to, one, two);
    Divide(to, one, two);
    DivideWhole(to, one, two);
    Modulo(to, one, two);
    Power(to, one, two);
    Join(to, one, two);
    /// Puts a text behind the one in a register, as `to = to & from`.
    Append(to, from);
    And(to, one, two);
    Or(to, one, two);
    Xor(to, one, two);
    Equivalent(to, one, two);
    Implies(to, one, two);
    Not(to, from);
    Negate(to, from);

    Equal(to, one, two);
    Unequal(to, one, two);
    Less(to, one, two);
    LessEqual(to, one, two);
    Greater(to, one, two);
    GreaterEqual(to, one, two);
    /// The same without regard to case.
    EqualText(to, one, two);
    UnequalText(to, one, two);
    LessText(to, one, two);
    LessEqualText(to, one, two);
    GreaterText(to, one, two);
    GreaterEqualText(to, one, two);
    Is(to, one, two);
    Like(to, one, two);
    LikeText(to, one, two);
    /// Whether the object is of one of the types of the procedure.
    IsType(to, object, kind);

    Jump(target);
    JumpIf(condition, target);
    JumpUnless(condition, target);
    /// Jumps unless the two numbers of type `Long` are in this order.
    UnlessEqual(one, two, target);
    UnlessUnequal(one, two, target);
    UnlessLess(one, two, target);
    UnlessLessEqual(one, two, target);
    UnlessGreater(one, two, target);
    UnlessGreaterEqual(one, two, target);
    JumpIfObject(object, target);
    /// Jumps when a call by name left an argument as it was.
    JumpIfMissing(register, target);
    /// Begins a loop with `For`. The register `state` has its last value, and the next one its step.
    First(variable, state, exit);
    Next(variable, state, body);
    /// Begins a loop with `For Each`.
    Each(state, group);
    EachNext(state, to, exit);

    /// Calls a procedure. Its registers begin at `first`: the result, the object where it is of a
    /// class, and the arguments.
    Call(procedure, first);
    /// Calls a member of a class of the program, which the object can also implement.
    CallMember(first, class, member);
    /// Calls a function of a library. What `first` is for a procedure is the same here.
    CallHost(link, first, count);
    /// Calls a member by its name.
    CallLate(call, first);
    /// Calls a function that is declared in a library of the system.
    CallDeclared(declared, first);
    /// Makes an object of one of the classes of the program.
    New(first, class);
    /// The object that a module of a class has of itself.
    Predeclared(first, module);
    Raise(event, first, count);
    /// Gives an object to a variable with `WithEvents`.
    Connect(field, from);
    Return();
    /// An array of the arguments that a parameter with `ParamArray` takes.
    List(to, first, count);

    /// Sizes an array.
    ReDim(size);
    Erase(place);
    /// Runs `Class_Terminate` of objects that are gone.
    Settle();

    OnErrorGoTo(target);
    OnErrorNext();
    OnErrorOff();
    OnErrorForget();
    Resume();
    ResumeNext();
    ResumeAt(target);
    /// `Error number`, or a text with what is wrong.
    Fail(number);
    GoSub(target);
    EndSub();
    /// Jumps to one of the targets of a list, by a number from 1.
    OnNumber(number, list);
    OnNumberSub(number, list);
    End();
    Stop();
}

/// A variable with what is behind it, such as `cells(i).Name`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceInfo {
    pub base: Base,
    pub steps: Vec<Step>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    Register(u16),
    /// What a register refers to.
    Followed(u16),
    Global(u16),
    /// A variable of the object of the procedure.
    Field(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// An element: its indexes are in registers.
    Item {
        first: u16,
        count: u16,
    },
    Member(u16),
}

/// `ReDim`, whose bounds are in pairs of registers.
#[derive(Clone, Debug, PartialEq)]
pub struct Resize {
    pub place: u16,
    pub element: Type,
    pub first: u16,
    pub dimensions: u16,
    pub preserves: bool,
}

/// A member of a library that a procedure uses.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Link {
    pub library: Rc<str>,
    pub class: Rc<str>,
    pub member: Rc<str>,
    pub kind: CallKind,
    /// Whether the register behind the result has the object.
    pub has_object: bool,
    /// Whether the function changes arguments, which the program takes back.
    pub changes: bool,
}

/// A call of a member that is found while the program runs.
#[derive(Clone, Debug, PartialEq)]
pub struct LateCall {
    /// The name in lower case; empty for the member that stands for the object.
    pub name: Rc<str>,
    pub kind: CallKind,
    pub count: u16,
    /// The names of the last arguments, in lower case.
    pub names: Vec<Rc<str>>,
}

/// A parameter of a procedure.
#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub name: Rc<str>,
    pub kind: Type,
    pub is_by_ref: bool,
    /// What the parameter has when it is left out, where it can be.
    pub usual: Option<Value>,
    pub is_list: bool,
}

/// A variable of a procedure, for the debugger.
#[derive(Clone, Debug, PartialEq)]
pub struct Local {
    pub name: Rc<str>,
    pub kind: Type,
    pub place: Base,
}

/// The place of a statement in the steps and in the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Statement {
    pub step: u16,
    pub start: u32,
    /// The same as `start` for steps that have no text of their own.
    pub end: u32,
}

/// A compiled procedure.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Procedure {
    pub name: Rc<str>,
    pub module: u16,
    pub parameters: Vec<Parameter>,
    /// The type of the result of a function.
    pub result: Option<Type>,
    /// Whether the register 1 has an object.
    pub has_object: bool,
    /// Whether other modules can use it.
    pub is_public: bool,
    pub registers: u16,
    /// What the registers have at first, from the result on.
    pub first: Vec<Value>,
    pub code: Vec<Op>,
    pub constants: Vec<Value>,
    pub types: Vec<Type>,
    pub places: Vec<PlaceInfo>,
    pub sizes: Vec<Resize>,
    pub links: Vec<Link>,
    pub calls: Vec<LateCall>,
    pub jumps: Vec<Vec<u16>>,
    /// The statements in the order of their steps.
    pub statements: Vec<Statement>,
    /// The numbers of lines, for `Erl`.
    pub lines: Vec<(u16, i32)>,
    pub locals: Vec<Local>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModuleKind {
    #[default]
    Standard,
    Class,
    /// The module of a form.
    Form,
    /// The module of a part of a document, such as a sheet.
    Document,
}

/// How a member of a class is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Procedure(u16),
    /// A variable of the object.
    Field(u16),
}

/// A public member of a class.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassMember {
    /// The name in lower case.
    pub name: Rc<str>,
    pub kind: CallKind,
    pub target: Target,
    /// Whether calls by name find it.
    pub is_public: bool,
}

/// The procedures for the events of one variable with `WithEvents`.
#[derive(Clone, Debug, PartialEq)]
pub struct Handlers {
    /// The variable, or [`u16::MAX`] for the object that the module belongs to.
    pub field: u16,
    /// The names of the events in lower case.
    pub events: Vec<(Rc<str>, u16)>,
}

/// A compiled module.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Module {
    pub name: Rc<str>,
    pub kind: ModuleKind,
    /// The variables of each object.
    pub fields: Vec<Member>,
    pub members: Vec<ClassMember>,
    /// For each class that it implements: the place in [`Program::modules`], and the procedures in
    /// the order of its members.
    pub interfaces: Vec<(u16, Vec<Option<Target>>)>,
    pub handlers: Vec<Handlers>,
    /// The variables that the object of the host gives their objects, such as the controls of a
    /// form.
    pub parts: Vec<u16>,
    /// The member that stands for the object.
    pub default: Option<Rc<str>>,
    /// The member that gives what `For Each` goes through.
    pub items: Option<Rc<str>>,
    pub initialize: Option<u16>,
    pub terminate: Option<u16>,
    /// The variable of [`Program::globals`] with the object that the class has of itself.
    pub predeclared: Option<u16>,
    /// The procedures of the module, for calls by name.
    pub procedures: Vec<u16>,
    /// The variables of a standard module, as places in [`Program::globals`].
    pub globals: Vec<Local>,
}

/// A class that a program uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClassInfo {
    Module(u16),
    Library { library: Rc<str>, class: Rc<str> },
}

/// A function of a library of the system.
#[derive(Clone, Debug, PartialEq)]
pub struct Declared {
    pub library: Rc<str>,
    pub function: Rc<str>,
    pub count: u16,
    pub result: Option<Type>,
}

/// A compiled program: what [`crate::Machine`] runs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    pub name: Rc<str>,
    pub modules: Vec<Module>,
    pub procedures: Vec<Rc<Procedure>>,
    pub records: Vec<RecordType>,
    pub classes: Vec<ClassInfo>,
    pub declared: Vec<Declared>,
    /// The variables of standard modules, and those with `Static`.
    pub globals: Vec<Member>,
    /// The procedure that an executable begins with.
    pub start: Option<u16>,
}

impl Program {
    /// Finds a procedure by `Module.Name`, or by its name in any standard module.
    pub fn procedure_named(&self, name: &str) -> Option<u16> {
        // `Book1.xlsm!Module1.Show` names the file as well.
        let name = name.rsplit_once('!').map_or(name, |(_, name)| name).trim();
        let (module, name) = match name.rsplit_once('.') {
            Some((module, name)) => (Some(module.rsplit_once('.').map_or(module, |(_, module)| module)), name),
            None => (None, name),
        };
        self.modules.iter().find_map(|own| {
            let fits = match module {
                Some(module) => own.name.eq_ignore_ascii_case(module),
                None => own.kind == ModuleKind::Standard,
            };
            let mut procedures = own.procedures.iter().copied();
            fits.then(|| procedures.find(|at| self.procedures[usize::from(*at)].name.eq_ignore_ascii_case(name))).flatten()
        })
    }

    pub fn module_named(&self, name: &str) -> Option<u16> {
        self.modules.iter().position(|module| module.name.eq_ignore_ascii_case(name)).map(|at| at as u16)
    }
}

impl Procedure {
    /// The statement that a step belongs to.
    pub fn statement_at(&self, step: u16) -> Option<usize> {
        self.statements.partition_point(|statement| statement.step <= step).checked_sub(1)
    }

    /// The number of the last line with one before a step.
    pub(crate) fn line_at(&self, step: u16) -> i32 {
        self.lines.iter().rev().find(|(own, _)| *own <= step).map_or(0, |(_, line)| *line)
    }
}
