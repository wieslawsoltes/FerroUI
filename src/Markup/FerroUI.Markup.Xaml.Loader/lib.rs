//! ferroui-markup-xaml-loader
//!
//! The XAML language of the framework: the compiler extensions (language definition,
//! well-known types, AST nodes, transformers) that turn a parsed XAML document into the typed
//! AST the back ends consume. The crate builds on `xamlx` and mirrors the layout of the
//! upstream loader project module for module:
//!
//! | Module | Upstream | Contents |
//! |---|---|---|
//! | [`compiler_extensions`] | `CompilerExtensions/` | language, well-known types, nodes, transformers |
//! | [`parsers`] | `Markup.Xaml/Parsers` | parsers shared with the markup runtime |
//! | [`back_end`] | (none) | what the interpreter and the emitter of Rust source share |
//! | [`testing`] | (none) | the in-memory framework fixture for unit tests (feature `testing`) |
//!
//! There is no IL back end. Types that generate IL upstream carry their data and document the
//! semantics a back end has to implement; see the table in [`compiler_extensions`].

#![forbid(unsafe_code)]
// The port keeps the upstream shapes (constructor argument lists, callback signatures).
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

/// What the run-time and the build-time back end share, read from the transformed AST alone.
pub mod back_end;
pub mod compiler_extensions;
/// The closed table of runtime library types, shared by the run-time and the build-time type system.
pub mod core_table;
pub mod parsers;
#[cfg(all(debug_assertions, feature = "hot-reload"))]
pub mod binding_capture;

/// Which built-in crate a type is in, for the errors of the build-time compiler and, with the
/// feature `built-in-type-hints`, of the run-time loader. Without that feature the run-time loader
/// does not compile it, so no application links the table.
#[cfg(any(feature = "compiler", feature = "built-in-type-hints", test))]
mod built_in_types;

/// The run-time back end: the run-time type system and the AST interpreter.
#[cfg(feature = "runtime")]
pub mod runtime;

/// The emitter of Rust source: the build-time back end over the same transformed AST.
#[cfg(any(feature = "compiler", all(test, feature = "runtime")))]
pub mod rust_emitter;

#[cfg(feature = "runtime")]
mod ferro_runtime_xaml_loader;
#[cfg(feature = "runtime")]
mod ferro_xaml_il_runtime_compiler;

#[cfg(feature = "runtime")]
pub use ferro_runtime_xaml_loader::{DocumentGroup, FerroRuntimeXamlLoader};
#[cfg(feature = "runtime")]
pub use ferro_xaml_il_runtime_compiler::FerroXamlIlRuntimeCompiler;

/// The in-memory framework type system used by unit tests of the compiler extensions.
#[cfg(any(test, feature = "testing"))]
pub mod testing;
