//! ferroui-capi-gen: the generator of the C ABI of FerroUI (docs/c-abi-generator.md, #2107).
//!
//! **Stage one, the extractor** (`extract`, #2095): reads the code of every public crate of
//! the workspace with `syn`, without building anything, and writes API model format 2:
//!
//! - `bindings/model/crates/<crate>.json`: every item of the public API of the crate (functions,
//!   methods, constructors, structs, enumerations, traits, constants, statics, aliases, classes
//!   and macros) with its documentation, module, public paths, `cfg` conditions and features,
//!   signature (each type as written and its shape at the C boundary), the thread it belongs to,
//!   and what the ABI does with it (generated, covered by the generic calls, exportable, pending
//!   or excluded, with the reason);
//! - `bindings/model/ids/`: the append-only tables of the stable IDs of the crates and items;
//! - the facts of the object model the generic calls reach (classes, properties, events and
//!   enumerations of the base crate and the controls), which `scripts/generate_api_model.py`
//!   composes into the main file of the model, `bindings/model/ferroui-api.json`, with the C
//!   header's functions and the layouts of frames and signals.
//!
//! `--check` writes nothing and fails when a file is stale; CI runs it.
//!
//! **Why `syn` and not rustdoc JSON:** rustdoc's JSON output needs `-Z unstable-options` (a
//! nightly compiler, or the bootstrap escape hatch on the pinned stable one), its format changes
//! with the compiler, and it documents one target and one set of features per build after
//! compiling every crate. The code read as text give every `cfg` branch of every platform at
//! once, in seconds, with no build.

pub mod api;
pub mod code;
pub mod coverage;
pub mod facts;
pub mod ids;
pub mod items;
pub mod json;
pub mod model;
pub mod pure;
pub mod shape;
pub mod shims;
pub mod workspace;
