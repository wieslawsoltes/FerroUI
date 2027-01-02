//! The errors of Visual Basic, with their numbers.

use crate::machine::Request;
use crate::{Text, Value};
use std::fmt;

/// An error that a program can catch with `On Error`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ErrorInfo {
    pub number: i32,
    pub description: Text,
    pub source: Text,
    pub help_file: Text,
    pub help_context: i32,
}

/// Why a function did not give a value.
pub struct Fault(Box<FaultKind>);

pub(crate) enum FaultKind {
    Error(ErrorInfo),
    /// The host is asked for something, and its answer is the value.
    Ask(Request),
    /// Procedures of the program run first, and then the rest of the function.
    Run(crate::machine::Continuation),
    /// `End`.
    End,
}

impl Fault {
    /// An error with its usual text.
    pub fn error(number: i32) -> Self {
        Self::described(number, message_of(number))
    }

    /// An error with a text of its own.
    pub fn described(number: i32, description: impl Into<Text>) -> Self {
        Self::info(ErrorInfo { number, description: description.into(), ..ErrorInfo::default() })
    }

    /// The error that the objects of Office give, with the number 1004.
    pub fn application(description: impl Into<Text>) -> Self {
        Self::described(1004, description)
    }

    pub fn info(info: ErrorInfo) -> Self {
        Self(Box::new(FaultKind::Error(info)))
    }

    /// Asks the host. The program waits until [`crate::Machine::answer`] has the value.
    pub fn ask(request: Request) -> Self {
        Self(Box::new(FaultKind::Ask(request)))
    }

    /// Ends the program.
    pub fn end() -> Self {
        Self(Box::new(FaultKind::End))
    }

    pub(crate) fn run(continuation: crate::machine::Continuation) -> Self {
        Self(Box::new(FaultKind::Run(continuation)))
    }

    pub(crate) fn of_kind(kind: FaultKind) -> Self {
        Self(Box::new(kind))
    }

    pub(crate) fn into_kind(self) -> FaultKind {
        *self.0
    }

    /// The error, unless it is one of the other reasons.
    pub fn as_error(&self) -> Option<&ErrorInfo> {
        match &*self.0 {
            FaultKind::Error(info) => Some(info),
            _ => None,
        }
    }

    pub fn number(&self) -> i32 {
        self.as_error().map_or(0, |info| info.number)
    }

    /// The value is of a type that does not fit.
    pub fn mismatch() -> Self {
        Self::error(13)
    }

    pub fn overflow() -> Self {
        Self::error(6)
    }

    /// An argument has a value that is not possible.
    pub fn argument() -> Self {
        Self::error(5)
    }
}

impl fmt::Debug for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &*self.0 {
            FaultKind::Error(info) => write!(f, "error {}: {}", info.number, info.description),
            FaultKind::Ask(_) => f.write_str("a question for the host"),
            FaultKind::Run(_) => f.write_str("procedures to run"),
            FaultKind::End => f.write_str("the end of the program"),
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.as_error() {
            Some(info) => fmt::Display::fmt(&info.description, f),
            None => fmt::Debug::fmt(self, f),
        }
    }
}

impl std::error::Error for Fault {}

/// What a function of the library gives.
pub type Outcome<T = Value> = Result<T, Fault>;

/// The text of an error that a program can catch.
pub fn message_of(number: i32) -> &'static str {
    match number {
        0 => "",
        3 => "Return without GoSub",
        5 => "Invalid procedure call or argument",
        6 => "Overflow",
        7 => "Out of memory",
        9 => "Subscript out of range",
        10 => "This array is fixed or temporarily locked",
        11 => "Division by zero",
        13 => "Type mismatch",
        14 => "Out of string space",
        16 => "Expression too complex",
        17 => "Can't perform requested operation",
        18 => "User interrupt occurred",
        20 => "Resume without error",
        28 => "Out of stack space",
        35 => "Sub or Function not defined",
        47 => "Too many DLL application clients",
        48 => "Error in loading DLL",
        49 => "Bad DLL calling convention",
        51 => "Internal error",
        52 => "Bad file name or number",
        53 => "File not found",
        54 => "Bad file mode",
        55 => "File already open",
        57 => "Device I/O error",
        58 => "File already exists",
        59 => "Bad record length",
        61 => "Disk full",
        62 => "Input past end of file",
        63 => "Bad record number",
        67 => "Too many files",
        68 => "Device unavailable",
        70 => "Permission denied",
        71 => "Disk not ready",
        74 => "Can't rename with different drive",
        75 => "Path/File access error",
        76 => "Path not found",
        91 => "Object variable or With block variable not set",
        92 => "For loop not initialized",
        93 => "Invalid pattern string",
        94 => "Invalid use of Null",
        96 => "Unable to sink events of object because the object is already firing events to the maximum number of event receivers that it supports",
        97 => "Can not call friend function on object which is not an instance of defining class",
        98 => "A property or method call cannot include a reference to a private object, either as an argument or as a return value",
        321 => "Invalid file format",
        322 => "Can't create necessary temporary file",
        325 => "Invalid format in resource file",
        380 => "Invalid property value",
        381 => "Invalid property array index",
        382 => "Set not supported at runtime",
        383 => "Set not supported (read-only property)",
        385 => "Need property array index",
        387 => "Set not permitted",
        393 => "Get not supported at runtime",
        394 => "Get not supported (write-only property)",
        422 => "Property not found",
        423 => "Property or method not found",
        424 => "Object required",
        429 => "ActiveX component can't create object",
        430 => "Class does not support Automation or does not support expected interface",
        432 => "File name or class name not found during Automation operation",
        438 => "Object doesn't support this property or method",
        440 => "Automation error",
        442 => "Connection to type library or object library for remote process has been lost. Press OK for dialog to remove reference.",
        443 => "Automation object does not have a default value",
        445 => "Object doesn't support this action",
        446 => "Object doesn't support named arguments",
        447 => "Object doesn't support current locale setting",
        448 => "Named argument not found",
        449 => "Argument not optional",
        450 => "Wrong number of arguments or invalid property assignment",
        451 => "Property let procedure not defined and property get procedure did not return an object",
        452 => "Invalid ordinal",
        453 => "Specified DLL function not found",
        454 => "Code resource not found",
        455 => "Code resource lock error",
        457 => "This key is already associated with an element of this collection",
        458 => "Variable uses an Automation type not supported in Visual Basic",
        459 => "Object or class does not support the set of events",
        460 => "Invalid clipboard format",
        461 => "Method or data member not found",
        462 => "The remote server machine does not exist or is unavailable",
        463 => "Class not registered on local machine",
        481 => "Invalid picture",
        482 => "Printer error",
        735 => "Can't save file to TEMP",
        744 => "Search text not found",
        746 => "Replacements too long",
        _ => "Application-defined or object-defined error",
    }
}
