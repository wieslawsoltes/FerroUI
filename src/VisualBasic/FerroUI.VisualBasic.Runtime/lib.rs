//! The runtime of Visual Basic 6 and of Visual Basic for Applications.
//!
//! A [`Machine`] runs a [`Program`] that the crate `ferroui-visualbasic-compiler` made. It never
//! blocks: what has to wait for the user is a [`Progress::Waiting`], so that the same program runs
//! on a desktop and in a browser. [`standard_library`] is the library that every program has, and a
//! [`Library`] describes the object model of an application: with its functions for the machine, and
//! with its names and types for the compiler and for an editor.
//!
//! A program reaches the world only through an [`Environment`]: without one, it has no files, no
//! other programs and no clock. With the feature `native` there is one for programs that the user
//! trusts, with the files of the computer.
//!
//! ```
//! use ferroui_visualbasic_runtime::{Text, Value};
//!
//! let sum = Value::Integer(32_767).add(&Value::Integer(1))?;
//! assert_eq!(sum, Value::Long(32_768));
//! assert_eq!(Value::Double(0.1).join(&Value::text("%"))?, Value::text("0.1%"));
//! # Ok::<(), ferroui_visualbasic_runtime::Fault>(())
//! ```

mod array;
mod bytes;
mod convert;
mod decimal;
mod environment;
mod fault;
mod format;
mod library;
mod machine;
#[cfg(feature = "native")]
mod native;
mod object;
mod operators;
mod program;
mod standard;
mod text;
mod value;

pub use array::{Array, Dimension};
pub use convert::{parse_number, shown};
pub use decimal::Decimal;
pub use environment::{Environment, FileInfo, FileSystem, NoEnvironment};
pub use fault::{message_of, ErrorInfo, Fault, Outcome};
pub use format::format_value;
pub use library::{
    CallKind, Class, ClassBuilder, Enumeration, Library, MemberInfo, ModuleBuilder, ParameterInfo, ResultType, Signature, Symbol,
    TypeInfo,
};
pub use machine::{
    Call, Continuation, DebugStep, Finished, FrameInfo, Machine, Part, Place, Planned, Progress, Request, Then, Variable,
};
#[cfg(feature = "native")]
pub use native::{settings_folder, NativeEnvironment, NativeFiles};
pub use object::{Connections, Enumerator, HostObject, Items, Object};
pub use operators::{compare_texts, is_like};
pub use program::{
    Base, ClassInfo, ClassMember, Declared, Handlers, LateCall, Link, Local, Module, ModuleKind, Op, Parameter, PlaceInfo,
    Procedure, Program, Resize, Statement, Step, Target,
};
pub use standard::{standard_library, Collection};
pub use text::{ansi_of, unit_of_ansi, Text};
pub use value::{Member, Record, RecordType, Type, Value};
