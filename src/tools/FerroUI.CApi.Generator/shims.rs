//! The typed functions of the C ABI, generated from the model (#2096, docs/c-abi-generator.md,
//! section 7). Each area of the API (`base`: `ferroui-base`, `controls`: `ferroui-controls`) has a
//! crate of its own (`ferroui-capi-<area>`) that holds its generated functions, its C structs
//! (`#[repr(C)]` mirrors of the value structs) and the conversions of its enumerations, and its
//! header (`include/ferroui_<area>.h`); a library has an area only when an application selects
//! one of its functions (scripts/capi/app_library.py), so an application compiles and links only
//! what it uses (#2118).
//!
//! A generated function is a small non-generic function over the helpers of `ferroui_capi::shim`:
//! the panic boundary, the check of the UI thread, handles, text in and out, out-parameters. The
//! generator emits a function only where it has a form for every part of the signature; the rest
//! keep their status in the model with the reason.

use crate::api::{DefKind, Receiver, Workspace};
use crate::code::ident_name;
use crate::items::{ApiItem, Status};
use crate::json::Json;
use crate::shape::{ClassUse, Shape};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use syn::{Fields, Item};

/// An area of the generated ABI: the crate of the framework it covers and the crate it is
/// generated into.
pub struct AreaSpec {
    /// The name of the area (`controls`): the feature `area-<name>` of `ferroui-capi-app`.
    pub name: &'static str,
    /// The crate of the framework (`ferroui_controls`).
    pub krate: &'static str,
    /// The package of the framework crate (`ferroui-controls`).
    pub framework_package: &'static str,
    /// The package of the generated crate (`ferroui-capi-controls`).
    pub package: &'static str,
    /// Its directory.
    pub dir: &'static str,
    /// The areas whose structs and enumerations its functions use.
    pub uses: &'static [&'static str],
}

/// The areas of the first wave (the vertical slice of #2096). The coverage waves add areas.
pub const AREAS: &[AreaSpec] = &[
    AreaSpec {
        name: "base",
        krate: "ferroui_base",
        framework_package: "ferroui-base",
        package: "ferroui-capi-base",
        dir: "src/FerroUI.CApi.Base",
        uses: &[],
    },
    AreaSpec {
        name: "controls",
        krate: "ferroui_controls",
        framework_package: "ferroui-controls",
        package: "ferroui-capi-controls",
        dir: "src/FerroUI.CApi.Controls",
        uses: &["base"],
    },
];

/// What the generator wrote: the files, and each generated function with its area.
#[derive(Default)]
pub struct Generated {
    pub files: Vec<(String, String)>,
    /// (area, C function, the path of the item).
    pub functions: Vec<(String, String, String)>,
    /// (area, C struct, the path of the struct).
    pub structs: Vec<(String, String, String)>,
    /// (area, the path of the enumeration).
    pub enums: Vec<(String, String)>,
}

/// A C type and its Rust form at the boundary.
#[derive(Clone, Debug)]
struct CType {
    rust: String,
    c: String,
}

fn ctype(rust: &str, c: &str) -> CType {
    CType {
        rust: rust.to_string(),
        c: c.to_string(),
    }
}

/// A parameter of a generated function.
#[derive(Clone, Debug)]
struct CParam {
    name: String,
    ty: CType,
    /// What a test passes for it.
    zero: String,
}

fn words(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = name.chars().collect();
    for (index, &ch) in chars.iter().enumerate() {
        if ch == '_' || ch == '.' {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            continue;
        }
        let boundary = ch.is_uppercase()
            && index > 0
            && (chars[index - 1].is_lowercase()
                || chars[index - 1].is_ascii_digit()
                || (chars[index - 1].is_uppercase()
                    && chars.get(index + 1).is_some_and(|next| next.is_lowercase())));
        if boundary && !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
        current.extend(ch.to_lowercase());
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn snake(name: &str) -> String {
    words(name).join("_")
}

fn pascal(name: &str) -> String {
    words(name)
        .iter()
        .map(|word| word[..1].to_uppercase() + &word[1..])
        .collect()
}

/// The words a C name may not use, and those Rust reserves.
const RESERVED: &[&str] = &[
    "auto",
    "break",
    "case",
    "char",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extern",
    "float",
    "for",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "register",
    "restrict",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "struct",
    "switch",
    "typedef",
    "union",
    "unsigned",
    "void",
    "volatile",
    "while",
    "bool",
    "true",
    "false",
    "as",
    "async",
    "await",
    "crate",
    "dyn",
    "fn",
    "impl",
    "in",
    "let",
    "loop",
    "match",
    "mod",
    "move",
    "mut",
    "pub",
    "ref",
    "self",
    "Self",
    "super",
    "trait",
    "type",
    "unsafe",
    "use",
    "where",
    "abstract",
    "become",
    "box",
    "final",
    "macro",
    "override",
    "priv",
    "typeof",
    "unsized",
    "virtual",
    "yield",
    "try",
    "gen",
    "object",
    "out",
    "buffer",
    "capacity",
    "length",
    "present",
    "result",
    "this",
    "shim",
    "receiver",
    "target",
    "error",
    "value_length",
];

fn safe_name(name: &str, used: &mut HashSet<String>) -> String {
    let mut name = snake(name.trim_start_matches('_'));
    if name.is_empty() {
        name = "value".to_string();
    }
    if RESERVED.contains(&name.as_str()) || name.starts_with(|ch: char| ch.is_ascii_digit()) {
        name.push('_');
    }
    while !used.insert(name.clone()) {
        name.push('_');
    }
    name
}

/// The name of an out-parameter (`out`, `buffer`, `present`, ...): the names a parameter of the
/// framework may not take, so they are free unless a second out-parameter took them.
fn out_name(name: &str, used: &mut HashSet<String>) -> String {
    let mut name = name.to_string();
    while !used.insert(name.clone()) {
        name.push('_');
    }
    name
}

/// A primitive whose Rust and C forms are the same bytes in a sequence (not `usize`, `isize` or
/// `char`, which cross converted).
fn plain_prim(kind: &str) -> bool {
    !matches!(kind, "usize" | "isize" | "char") && prim(kind).is_some()
}

/// The C form of a primitive.
fn prim(name: &str) -> Option<CType> {
    Some(match name {
        "bool" => ctype("bool", "bool"),
        "i8" => ctype("i8", "int8_t"),
        "i16" => ctype("i16", "int16_t"),
        "i32" => ctype("i32", "int32_t"),
        "i64" | "isize" | "usize" => ctype("i64", "int64_t"),
        "u8" => ctype("u8", "uint8_t"),
        "u16" => ctype("u16", "uint16_t"),
        "u32" | "char" => ctype("u32", "uint32_t"),
        "u64" => ctype("u64", "uint64_t"),
        "f32" => ctype("f32", "float"),
        "f64" => ctype("f64", "double"),
        _ => return None,
    })
}

fn zero_of(ty: &CType) -> String {
    match ty.rust.as_str() {
        text if text.starts_with("Option<")
            || text.ends_with("FerroReleaseFn")
            || text.ends_with("FerroEventDataFn") =>
        {
            "None".to_string()
        }
        "bool" => "false".to_string(),
        "f32" | "f64" => "0.0".to_string(),
        text if text.starts_with("*const") => "std::ptr::null()".to_string(),
        text if text.starts_with("*mut") => "std::ptr::null_mut()".to_string(),
        text if text != "FerroHandle"
            && (text.starts_with("Ferro") || text.contains("::Ferro")) =>
        {
            "zeroed()".to_string()
        }
        _ => "0".to_string(),
    }
}

/// The value structs and unit enumerations the areas generate, by path.
struct Types {
    /// path -> (area, C name of the mirror)
    structs: BTreeMap<String, (String, String)>,
    /// path -> (area, snake name of the conversions, upper-case prefix of the constants)
    enums: BTreeMap<String, (String, String, String)>,
}

/// The generator of the areas.
struct Generator<'a> {
    workspace: &'a Workspace,
    /// public path -> (crate, definition)
    defs: HashMap<String, (usize, usize)>,
    types: Types,
    hand_written: &'a HashSet<String>,
    /// Whether the function being planned is the `_view` form of a function that returns a
    /// sequence.
    view_form: std::cell::Cell<bool>,
    /// The argument types of routed events, by path: their members become accessors of the event
    /// being handled.
    event_args: HashSet<String>,
}

/// One planned parameter: its C parameters, the statements before the call and the argument.
struct ParamPlan {
    params: Vec<CParam>,
    prelude: Vec<String>,
    argument: String,
}

/// The plan of the result: the out-parameters, their checks before the call and the writes.
struct OutPlan {
    params: Vec<CParam>,
    checks: Vec<String>,
    writes: Vec<String>,
}

type Plan<T> = Result<T, String>;

impl<'a> Generator<'a> {
    /// The path of the area crate of `area`, as generated code of `from` names it.
    fn area_path(&self, area: &str, from: &str) -> String {
        if area == from {
            "crate".to_string()
        } else {
            format!("::ferroui_capi_{area}")
        }
    }

    fn enum_conversion(&self, path: &str, from: &str) -> Plan<(String, String)> {
        let (area, name, _) = self
            .types
            .enums
            .get(path)
            .ok_or_else(|| format!("the enumeration {path} has no conversion yet"))?;
        let module = self.area_path(area, from);
        Ok((
            format!("{module}::enums::{name}_from"),
            format!("{module}::enums::{name}_to"),
        ))
    }

    fn mirror(&self, path: &str, from: &str) -> Plan<(String, String)> {
        let (area, name) = self
            .types
            .structs
            .get(path)
            .ok_or_else(|| format!("{path} has no C struct yet"))?;
        Ok((
            format!("{}::{name}", self.area_path(area, from)),
            name.clone(),
        ))
    }

    /// How a text parameter written as `ty` is made from a `&str` named `name`.
    fn text_argument(ty: &str, name: &str) -> Option<String> {
        let compact: String = ty.chars().filter(|ch| !ch.is_whitespace()).collect();
        Some(match compact.as_str() {
            "&str" | "&'staticstr" | "implInto<String>" | "implAsRef<str>" => name.to_string(),
            "String" => format!("{name}.to_owned()"),
            "&String" => format!("&{name}.to_owned()"),
            "Rc<str>" | "std::rc::Rc<str>" => format!("std::rc::Rc::<str>::from({name})"),
            "Arc<str>" | "std::sync::Arc<str>" => format!("std::sync::Arc::<str>::from({name})"),
            "Box<str>" => format!("Box::<str>::from({name})"),
            text if text.starts_with("Cow<") && text.ends_with("str>") => {
                format!("std::borrow::Cow::Borrowed({name})")
            }
            text if text.len() == 1 && text.chars().all(|ch| ch.is_ascii_uppercase()) => {
                name.to_string()
            }
            _ => return None,
        })
    }

    fn param(
        &self,
        name: &str,
        ty: &str,
        shape: &Shape,
        area: &str,
        used: &mut HashSet<String>,
    ) -> Plan<ParamPlan> {
        let c = safe_name(name, used);
        let plain = |ty: CType| CParam {
            zero: zero_of(&ty),
            name: c.clone(),
            ty,
        };
        match shape {
            Shape::Prim(kind) => {
                let ty = prim(kind).ok_or_else(|| format!("a {kind} has no C form"))?;
                let argument = match *kind {
                    "usize" => format!("shim::index({c})?"),
                    "isize" => format!("shim::signed_index({c})?"),
                    "char" => format!("shim::character({c})?"),
                    _ => c.clone(),
                };
                Ok(ParamPlan {
                    params: vec![plain(ty)],
                    prelude: Vec::new(),
                    argument,
                })
            }
            Shape::Duration => Ok(ParamPlan {
                params: vec![plain(ctype("i64", "int64_t"))],
                prelude: Vec::new(),
                argument: format!("shim::duration({c})?"),
            }),
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Str) => self.text_param(&c, ty, used),
            Shape::String => self.text_param(&c, ty, used),
            Shape::Enum(path) => {
                let (from, _) = self.enum_conversion(path, area)?;
                Ok(ParamPlan {
                    params: vec![plain(ctype("i32", "int32_t"))],
                    prelude: Vec::new(),
                    argument: format!("{from}({c})?"),
                })
            }
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Enum(_)) => {
                let Shape::Enum(path) = &**inner else {
                    unreachable!()
                };
                let (from, _) = self.enum_conversion(path, area)?;
                Ok(ParamPlan {
                    params: vec![plain(ctype("i32", "int32_t"))],
                    prelude: vec![format!("let {c} = {from}({c})?;")],
                    argument: format!("&{c}"),
                })
            }
            Shape::Class {
                path,
                by: ClassUse::Ref,
            } => Ok(ParamPlan {
                params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                prelude: vec![format!("let {c} = shim::object::<::{path}>({c})?;")],
                argument: c.clone(),
            }),
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Class { .. }) => {
                let Shape::Class { path, by } = &**inner else {
                    unreachable!()
                };
                if *by == ClassUse::Weak {
                    return Err("a weak reference".to_string());
                }
                Ok(ParamPlan {
                    params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                    prelude: vec![format!("let {c} = shim::object::<::{path}>({c})?;")],
                    argument: format!("&{c}"),
                })
            }
            Shape::Struct(path) => {
                let (mirror, c_name) = self.mirror(path, area)?;
                Ok(ParamPlan {
                    params: vec![plain(CType {
                        rust: mirror,
                        c: c_name,
                    })],
                    prelude: Vec::new(),
                    argument: format!("{c}.into_rust()?"),
                })
            }
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Struct(_)) => {
                let Shape::Struct(path) = &**inner else {
                    unreachable!()
                };
                let (mirror, c_name) = self.mirror(path, area)?;
                Ok(ParamPlan {
                    params: vec![plain(CType {
                        rust: format!("*const {mirror}"),
                        c: format!("const {c_name}*"),
                    })],
                    prelude: vec![format!(
                        "let {c} = unsafe {{ shim::value({c}) }}?.into_rust()?;"
                    )],
                    argument: format!("&{c}"),
                })
            }
            Shape::Option(inner) => {
                let has = safe_name(&format!("has_{name}"), used);
                let has_param = CParam {
                    name: has.clone(),
                    ty: ctype("bool", "bool"),
                    zero: "false".to_string(),
                };
                match &**inner {
                    Shape::Prim(kind) if !matches!(*kind, "usize" | "isize" | "char") => {
                        let ty = prim(kind).ok_or_else(|| format!("a {kind} has no C form"))?;
                        Ok(ParamPlan {
                            params: vec![has_param, plain(ty)],
                            prelude: Vec::new(),
                            argument: format!("{has}.then_some({c})"),
                        })
                    }
                    Shape::Enum(path) => {
                        let (from, _) = self.enum_conversion(path, area)?;
                        Ok(ParamPlan {
                            params: vec![has_param, plain(ctype("i32", "int32_t"))],
                            prelude: vec![format!(
                                "let {c} = if {has} {{ Some({from}({c})?) }} else {{ None }};"
                            )],
                            argument: c.clone(),
                        })
                    }
                    Shape::Class {
                        path,
                        by: ClassUse::Ref,
                    } => Ok(ParamPlan {
                        params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                        prelude: vec![format!(
                            "let {c} = shim::optional_object::<::{path}>({c})?;"
                        )],
                        argument: c.clone(),
                    }),
                    Shape::Ref {
                        inner: class,
                        mutable: false,
                    } if matches!(
                        **class,
                        Shape::Class {
                            by: ClassUse::Object,
                            ..
                        }
                    ) =>
                    {
                        let Shape::Class { path, .. } = &**class else {
                            unreachable!()
                        };
                        Ok(ParamPlan {
                            params: vec![plain(ctype("FerroHandle", "FerroHandle"))],
                            prelude: vec![format!(
                                "let {c} = shim::optional_object::<::{path}>({c})?;"
                            )],
                            argument: format!("{c}.as_deref()"),
                        })
                    }
                    text if is_text(text) => {
                        let inner_ty = option_inner(ty);
                        let compact: String =
                            inner_ty.chars().filter(|ch| !ch.is_whitespace()).collect();
                        let convert = match compact.as_str() {
                            "&str" | "&'staticstr" => "",
                            "String" => ".map(str::to_owned)",
                            _ => return Err(format!("optional text written as `{ty}`")),
                        };
                        let length = safe_name(&format!("{c}_length"), used);
                        Ok(ParamPlan {
                            params: vec![
                                has_param,
                                CParam { name: c.clone(), ty: ctype("*const c_char", "const char*"), zero: "std::ptr::null()".to_string() },
                                CParam { name: length.clone(), ty: ctype("i64", "int64_t"), zero: "0".to_string() },
                            ],
                            prelude: vec![format!(
                                "let {c} = if {has} {{ Some(unsafe {{ shim::text({c}, {length}) }}?) }} else {{ None }};"
                            )],
                            argument: format!("{c}{convert}"),
                        })
                    }
                    other => Err(format!("an optional {} is not in this wave", other.text())),
                }
            }
            Shape::Callback {
                kind,
                params: inputs,
                output,
            } => self.callback_param(&c, ty, kind, inputs, output, area, used),
            Shape::Ref { inner, mutable } if matches!(**inner, Shape::Slice(_)) => {
                let Shape::Slice(item) = &**inner else {
                    unreachable!()
                };
                self.sequence_param(&c, name, item, *mutable, false, area, used)
            }
            Shape::Vec(item) if ty.trim_start().starts_with("Vec<") => {
                self.sequence_param(&c, name, item, false, true, area, used)
            }
            Shape::Array(item, length) => self.array_param(&c, item, length, false),
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Array(..)) => {
                let Shape::Array(item, length) = &**inner else {
                    unreachable!()
                };
                self.array_param(&c, item, length, true)
            }
            other => Err(format!(
                "a parameter of the shape {} is not in this wave",
                other.text()
            )),
        }
    }

    fn text_param(&self, c: &str, ty: &str, used: &mut HashSet<String>) -> Plan<ParamPlan> {
        let argument = Self::text_argument(ty, c)
            .ok_or_else(|| format!("text written as `{ty}` is not in this wave"))?;
        let length = safe_name(&format!("{c}_length"), used);
        Ok(ParamPlan {
            params: vec![
                CParam {
                    name: c.to_string(),
                    ty: ctype("*const c_char", "const char*"),
                    zero: "std::ptr::null()".to_string(),
                },
                CParam {
                    name: length.clone(),
                    ty: ctype("i64", "int64_t"),
                    zero: "1".to_string(),
                },
            ],
            prelude: vec![format!(
                "let {c} = unsafe {{ shim::text({c}, {length}) }}?;"
            )],
            argument,
        })
    }

    /// A closure parameter: a C function pointer with user data and a release function (#2098).
    /// The closure calls the function with the user data; the framework drops the closure when it
    /// is done with it, which releases the user data.
    #[allow(clippy::too_many_arguments)]
    fn callback_param(
        &self,
        c: &str,
        ty: &str,
        kind: &str,
        inputs: &[Shape],
        output: &Shape,
        area: &str,
        used: &mut HashSet<String>,
    ) -> Plan<ParamPlan> {
        let compact: String = ty.chars().filter(|ch| !ch.is_whitespace()).collect();
        if kind == "fn" || compact.contains("Send") || compact.contains("Sync") {
            return Err(format!("a closure written as `{ty}`"));
        }
        let wrap = if compact.starts_with("Box<dyn") {
            "Box::new"
        } else if compact.starts_with("Rc<dyn") || compact.starts_with("std::rc::Rc<dyn") {
            "std::rc::Rc::new"
        } else if compact.starts_with("&dyn") {
            "&"
        } else if compact.starts_with("impl")
            || (compact.len() == 1 && compact.chars().all(|ch| ch.is_ascii_uppercase()))
        {
            ""
        } else {
            return Err(format!("a closure written as `{ty}`"));
        };
        let mut c_args = vec![("*mut std::ffi::c_void".to_string(), "void*".to_string())];
        let mut closure_params = Vec::new();
        let mut call_args = vec![format!("{c}.user_data()")];
        for (index, input) in inputs.iter().enumerate() {
            let arg = format!("a{index}");
            match input {
                Shape::Prim(prim_kind) => {
                    let form = prim(prim_kind).ok_or("no C form")?;
                    c_args.push((form.rust.clone(), form.c.clone()));
                    closure_params.push(format!("{arg}: {prim_kind}"));
                    call_args.push(match *prim_kind {
                        "usize" => format!("shim::count({arg})"),
                        "isize" => format!("{arg} as i64"),
                        "char" => format!("u32::from({arg})"),
                        _ => arg.clone(),
                    });
                }
                text if is_text(text) => {
                    c_args.push((
                        "*const std::ffi::c_char".to_string(),
                        "const char*".to_string(),
                    ));
                    c_args.push(("i64".to_string(), "int64_t".to_string()));
                    closure_params.push(format!(
                        "{arg}: {}",
                        if matches!(text, Shape::String) {
                            "String"
                        } else {
                            "&str"
                        }
                    ));
                    call_args.push(format!("{arg}.as_ptr().cast::<std::ffi::c_char>()"));
                    call_args.push(format!("{arg}.len() as i64"));
                }
                Shape::Enum(path) => {
                    let (_, to) = self.enum_conversion(path, area)?;
                    c_args.push(("i32".to_string(), "int32_t".to_string()));
                    closure_params.push(format!("{arg}: ::{path}"));
                    call_args.push(format!("{to}({arg})"));
                }
                Shape::Ref {
                    inner,
                    mutable: false,
                } if matches!(**inner, Shape::Enum(_)) => {
                    let Shape::Enum(path) = &**inner else {
                        unreachable!()
                    };
                    let (_, to) = self.enum_conversion(path, area)?;
                    c_args.push(("i32".to_string(), "int32_t".to_string()));
                    closure_params.push(format!("{arg}: &::{path}"));
                    call_args.push(format!("{to}(*{arg})"));
                }
                other => return Err(format!("a closure that takes {}", other.text())),
            }
        }
        let (return_rust, return_c) = match output {
            Shape::Unit => (String::new(), "void".to_string()),
            Shape::Prim(prim_kind) if plain_prim(prim_kind) => {
                let form = prim(prim_kind).ok_or("no C form")?;
                (format!(" -> {}", form.rust), form.c)
            }
            other => return Err(format!("a closure that returns {}", other.text())),
        };
        let data = safe_name(&format!("{c}_data"), used);
        let release = safe_name(&format!("{c}_release"), used);
        let pointer = format!(
            "Option<unsafe extern \"C\" fn({}){return_rust}>",
            c_args
                .iter()
                .map(|(rust, _)| rust.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        let c_pointer = format!(
            "{return_c} (*)({})",
            c_args
                .iter()
                .map(|(_, c)| c.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        Ok(ParamPlan {
            params: vec![
                CParam { name: c.to_string(), ty: CType { rust: pointer, c: c_pointer }, zero: "None".to_string() },
                CParam {
                    name: data.clone(),
                    ty: ctype("*mut std::ffi::c_void", "void*"),
                    zero: "std::ptr::null_mut()".to_string(),
                },
                CParam { name: release.clone(), ty: ctype("shim::FerroReleaseFn", "FerroReleaseFn"), zero: "None".to_string() },
            ],
            prelude: vec![
                format!("let {c} = unsafe {{ shim::callback({c}, {data}, {release}) }}?;"),
                format!(
                    "let {c} = move |{}| {{\n            let function = {c}.function();\n            unsafe {{ function({}) }}\n        }};",
                    closure_params.join(", "),
                    call_args.join(", ")
                ),
            ],
            argument: if wrap.is_empty() {
                c.to_string()
            } else if wrap == "&" {
                format!("&{c}")
            } else {
                format!("{wrap}({c})")
            },
        })
    }

    /// A sequence in: a pointer and a count, borrowed with no copy (`&[T]`, `&mut [T]` changed in
    /// place), or copied once where the framework takes ownership (`Vec<T>`) or the items are C
    /// structs.
    #[allow(clippy::too_many_arguments)]
    fn sequence_param(
        &self,
        c: &str,
        name: &str,
        item: &Shape,
        mutable: bool,
        owned: bool,
        area: &str,
        used: &mut HashSet<String>,
    ) -> Plan<ParamPlan> {
        let count = safe_name(&format!("{name}_count"), used);
        let count_param = CParam {
            name: count.clone(),
            ty: ctype("i64", "int64_t"),
            zero: "0".to_string(),
        };
        match item {
            Shape::Prim(kind) if plain_prim(kind) => {
                let ty = prim(kind).ok_or("no C form")?;
                let (rust, c_ty, call) = if mutable {
                    (
                        format!("*mut {}", ty.rust),
                        format!("{}*", ty.c),
                        "slice_mut",
                    )
                } else {
                    (
                        format!("*const {}", ty.rust),
                        format!("const {}*", ty.c),
                        "slice",
                    )
                };
                Ok(ParamPlan {
                    params: vec![
                        CParam {
                            name: c.to_string(),
                            zero: zero_of(&ctype(&rust, "")),
                            ty: CType { rust, c: c_ty },
                        },
                        count_param,
                    ],
                    prelude: vec![format!(
                        "let {c} = unsafe {{ shim::{call}({c}, {count}) }}?;"
                    )],
                    argument: if owned {
                        format!("{c}.to_vec()")
                    } else {
                        c.to_string()
                    },
                })
            }
            Shape::Struct(path) if !mutable => {
                let (mirror, c_name) = self.mirror(path, area)?;
                Ok(ParamPlan {
                    params: vec![
                        CParam {
                            name: c.to_string(),
                            ty: CType { rust: format!("*const {mirror}"), c: format!("const {c_name}*") },
                            zero: "std::ptr::null()".to_string(),
                        },
                        count_param,
                    ],
                    prelude: vec![format!(
                        "let {c} = unsafe {{ shim::slice({c}, {count}) }}?.iter().map(|item| item.into_rust()).collect::<shim::Outcome<Vec<_>>>()?;"
                    )],
                    argument: if owned { c.to_string() } else { format!("&{c}") },
                })
            }
            other => Err(format!(
                "a sequence of {} is not in this wave",
                other.text()
            )),
        }
    }

    /// An array of numbers in, by pointer (`const float* name` for a `[f32; 4]`).
    fn array_param(
        &self,
        c: &str,
        item: &Shape,
        length: &str,
        by_reference: bool,
    ) -> Plan<ParamPlan> {
        let Shape::Prim(kind) = item else {
            return Err("an array of values that are not numbers".to_string());
        };
        let ty = prim(kind)
            .filter(|_| plain_prim(kind))
            .ok_or("an array of values that are not numbers")?;
        let length = crate::items::integer_of(length)
            .ok_or_else(|| format!("an array of {length} items"))?;
        Ok(ParamPlan {
            params: vec![CParam {
                name: c.to_string(),
                ty: CType {
                    rust: format!("*const [{}; {length}]", ty.rust),
                    c: format!("const {}*", ty.c),
                },
                zero: "std::ptr::null()".to_string(),
            }],
            prelude: vec![format!("let {c} = *unsafe {{ shim::value({c}) }}?;")],
            argument: if by_reference {
                format!("&{c}")
            } else {
                c.to_string()
            },
        })
    }

    /// A sequence out: the caller's buffer (the two-call form), or a view the result is moved
    /// into (`FerroSlice`, the `_view` form).
    fn sequence_output(
        &self,
        ty: &str,
        item: &Shape,
        area: &str,
        used: &mut HashSet<String>,
    ) -> Plan<OutPlan> {
        let (item_rust, item_c, convert) = match item {
            Shape::Prim(kind) if plain_prim(kind) => {
                let ty = prim(kind).ok_or("no C form")?;
                (ty.rust, ty.c, None)
            }
            Shape::Struct(path) => {
                let (mirror, c_name) = self.mirror(path, area)?;
                (mirror.clone(), c_name, Some(mirror))
            }
            other => {
                return Err(format!(
                    "a sequence of {} is not in this wave",
                    other.text()
                ))
            }
        };
        if self.view_form.get() {
            let out = out_name("out", used);
            let memory = format!("{}::memory", self.area_path("base", area));
            let slice = if area == "base" {
                "crate::FerroSlice".to_string()
            } else {
                "::ferroui_capi_base::FerroSlice".to_string()
            };
            let moved = ty.trim_start().starts_with("Vec<");
            let items = match &convert {
                Some(mirror) => {
                    format!("result.iter().map({mirror}::from_rust).collect::<Vec<_>>()")
                }
                None if moved => "result".to_string(),
                None => "result.to_vec()".to_string(),
            };
            return Ok(OutPlan {
                params: vec![CParam {
                    name: out.clone(),
                    ty: CType {
                        rust: format!("*mut {slice}"),
                        c: "FerroSlice*".to_string(),
                    },
                    zero: "std::ptr::null_mut()".to_string(),
                }],
                checks: vec![format!("let {out} = unsafe {{ shim::out({out}) }}?;")],
                writes: vec![format!("{memory}::view({items}, {out})?;")],
            });
        }
        let buffer = out_name("buffer", used);
        let capacity = out_name("capacity", used);
        let count = out_name("count", used);
        let write = match &convert {
            Some(mirror) => format!("{buffer}.set(result.iter().map({mirror}::from_rust))?;"),
            None => format!("{buffer}.copy(&result[..])?;"),
        };
        Ok(OutPlan {
            params: vec![
                CParam {
                    name: buffer.clone(),
                    ty: CType {
                        rust: format!("*mut {item_rust}"),
                        c: format!("{item_c}*"),
                    },
                    zero: "std::ptr::null_mut()".to_string(),
                },
                CParam {
                    name: capacity.clone(),
                    ty: ctype("i64", "int64_t"),
                    zero: "-1".to_string(),
                },
                CParam {
                    name: count.clone(),
                    ty: ctype("*mut i64", "int64_t*"),
                    zero: "std::ptr::null_mut()".to_string(),
                },
            ],
            checks: vec![format!(
                "let {buffer} = unsafe {{ shim::slice_out({buffer}, {capacity}, {count}) }}?;"
            )],
            writes: vec![write],
        })
    }

    /// The out-parameters of a result of the shape `shape` (written as `ty`).
    fn output(
        &self,
        ty: &str,
        shape: &Shape,
        area: &str,
        used: &mut HashSet<String>,
    ) -> Plan<OutPlan> {
        let out_param = |ty: CType, used: &mut HashSet<String>| {
            let name = out_name("out", used);
            let param = CParam {
                name: name.clone(),
                ty: CType {
                    rust: format!("*mut {}", ty.rust),
                    c: format!("{}*", ty.c),
                },
                zero: "std::ptr::null_mut()".to_string(),
            };
            (name, param)
        };
        match shape {
            Shape::Unit => Ok(OutPlan {
                params: Vec::new(),
                checks: Vec::new(),
                writes: Vec::new(),
            }),
            Shape::Prim(kind) => {
                let ty = prim(kind).ok_or_else(|| format!("a {kind} has no C form"))?;
                let (name, param) = out_param(ty, used);
                let value = match *kind {
                    "usize" => "shim::count(result)".to_string(),
                    "isize" => "result as i64".to_string(),
                    "char" => "u32::from(result)".to_string(),
                    _ => "result".to_string(),
                };
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set({value});")],
                })
            }
            Shape::Duration => {
                let (name, param) = out_param(ctype("i64", "int64_t"), used);
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set(shim::microseconds(result));")],
                })
            }
            Shape::String | Shape::Ref { .. } if is_text(shape) => {
                let compact: String = ty.chars().filter(|ch| !ch.is_whitespace()).collect();
                if !matches!(
                    compact.as_str(),
                    "String"
                        | "&str"
                        | "&'staticstr"
                        | "Rc<str>"
                        | "Arc<str>"
                        | "Box<str>"
                        | "&String"
                ) && !compact.starts_with("Cow<")
                {
                    return Err(format!("text written as `{ty}` is not in this wave"));
                }
                let buffer = out_name("buffer", used);
                let capacity = out_name("capacity", used);
                let length = out_name("length", used);
                Ok(OutPlan {
                    params: vec![
                        CParam { name: buffer.clone(), ty: ctype("*mut c_char", "char*"), zero: "std::ptr::null_mut()".to_string() },
                        CParam { name: capacity.clone(), ty: ctype("i64", "int64_t"), zero: "-1".to_string() },
                        CParam { name: length.clone(), ty: ctype("*mut i64", "int64_t*"), zero: "std::ptr::null_mut()".to_string() },
                    ],
                    checks: vec![format!("let {buffer} = unsafe {{ shim::text_out({buffer}, {capacity}, {length}) }}?;")],
                    // A borrowed result is passed as it is; an owned one is borrowed.
                    writes: vec![if compact.starts_with('&') {
                        format!("{buffer}.set(result)?;")
                    } else {
                        format!("{buffer}.set(&result)?;")
                    }],
                })
            }
            Shape::Enum(path) => {
                let (_, to) = self.enum_conversion(path, area)?;
                let (name, param) = out_param(ctype("i32", "int32_t"), used);
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set({to}(result));")],
                })
            }
            Shape::Class {
                by: ClassUse::Ref, ..
            } => {
                let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set(shim::handle(&result)?);")],
                })
            }
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(
                **inner,
                Shape::Class {
                    by: ClassUse::Ref,
                    ..
                }
            ) =>
            {
                let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set(shim::handle(result)?);")],
                })
            }
            Shape::Struct(path) => {
                let (mirror, c_name) = self.mirror(path, area)?;
                let (name, param) = out_param(
                    CType {
                        rust: mirror.clone(),
                        c: c_name,
                    },
                    used,
                );
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set({mirror}::from_rust(&result));")],
                })
            }
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Struct(_)) => {
                let Shape::Struct(path) = &**inner else {
                    unreachable!()
                };
                let (mirror, c_name) = self.mirror(path, area)?;
                let (name, param) = out_param(
                    CType {
                        rust: mirror.clone(),
                        c: c_name,
                    },
                    used,
                );
                Ok(OutPlan {
                    params: vec![param],
                    checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                    writes: vec![format!("{name}.set({mirror}::from_rust(result));")],
                })
            }
            Shape::Option(inner) => {
                let inner_ty = option_inner(ty);
                match &**inner {
                    Shape::Class {
                        by: ClassUse::Ref, ..
                    } => {
                        let (name, param) = out_param(ctype("FerroHandle", "FerroHandle"), used);
                        Ok(OutPlan {
                            params: vec![param],
                            checks: vec![format!("let {name} = unsafe {{ shim::out({name}) }}?;")],
                            writes: vec![format!(
                                "{name}.set(shim::optional_handle(result.as_ref())?);"
                            )],
                        })
                    }
                    shape if is_text(shape) => {
                        let mut plan = self.output(&inner_ty, shape, area, used)?;
                        let present = out_name("present", used);
                        plan.params.push(CParam {
                            name: present.clone(),
                            ty: ctype("*mut bool", "bool*"),
                            zero: "std::ptr::null_mut()".to_string(),
                        });
                        let buffer = plan.params[0].name.clone();
                        plan.checks.push(format!(
                            "let {present} = unsafe {{ shim::optional_out({present}) }};"
                        ));
                        // `Option<&str>` is passed as it is; an owned text is borrowed.
                        let text = if inner_ty.trim_start().starts_with('&') {
                            "result"
                        } else {
                            "result.as_deref()"
                        };
                        plan.writes = vec![format!("{buffer}.set_optional({text}, {present})?;")];
                        Ok(plan)
                    }
                    shape @ (Shape::Prim(_)
                    | Shape::Enum(_)
                    | Shape::Struct(_)
                    | Shape::Duration) => {
                        let plan = self.output(&inner_ty, shape, area, used)?;
                        let present = out_name("present", used);
                        let mut params = plan.params;
                        params.push(CParam {
                            name: present.clone(),
                            ty: ctype("*mut bool", "bool*"),
                            zero: "std::ptr::null_mut()".to_string(),
                        });
                        let mut checks = plan.checks;
                        checks.push(format!(
                            "let {present} = unsafe {{ shim::out({present}) }}?;"
                        ));
                        let writes = vec![format!(
                            "match result {{ Some(result) => {{ {present}.set(true); {} }} None => {present}.set(false), }}",
                            plan.writes.join(" ")
                        )];
                        Ok(OutPlan {
                            params,
                            checks,
                            writes,
                        })
                    }
                    other => Err(format!(
                        "an optional result of the shape {} is not in this wave",
                        other.text()
                    )),
                }
            }
            Shape::Future(_) => Err(
                "a future: an operation of the completion pattern of #2073 (`ferro_operation_*`), generated once that pattern is on main"
                    .to_string(),
            ),
            Shape::Vec(item) | Shape::Array(item, _) => self.sequence_output(ty, item, area, used),
            Shape::Ref {
                inner,
                mutable: false,
            } if matches!(**inner, Shape::Slice(_) | Shape::Array(..)) => {
                let (Shape::Slice(item) | Shape::Array(item, _)) = &**inner else {
                    unreachable!()
                };
                self.sequence_output(ty, item, area, used)
            }
            other => Err(format!(
                "a result of the shape {} is not in this wave",
                other.text()
            )),
        }
    }

    /// How a failed `Result` of the error shape `error` becomes a status.
    fn error_conversion(&self, error: &Shape) -> Plan<&'static str> {
        match error {
            Shape::String | Shape::Str => Ok("shim::failed_display"),
            Shape::Ref { inner, .. } if matches!(**inner, Shape::Str) => Ok("shim::failed_display"),
            Shape::Struct(path) | Shape::Enum(path) | Shape::DataEnum(path) => {
                let &(krate, def) = self
                    .defs
                    .get(path)
                    .ok_or_else(|| format!("the error {path} is not found"))?;
                let implements = self.workspace.crates[krate].implements.get(&def);
                if implements
                    .is_some_and(|traits| traits.iter().any(|name| name.ends_with("Display")))
                {
                    return Ok("shim::failed_display");
                }
                let found = self.workspace.def(krate, def);
                let module = &self.workspace.crates[krate].code.modules[found.module];
                let debug = match module.items.get(found.item) {
                    Some(Item::Struct(item)) => derives(&item.attrs, "Debug"),
                    Some(Item::Enum(item)) => derives(&item.attrs, "Debug"),
                    _ => false,
                };
                if debug {
                    Ok("shim::failed_debug")
                } else {
                    Err(format!("the error {path} has no text"))
                }
            }
            other => Err(format!(
                "an error of the shape {} is not in this wave",
                other.text()
            )),
        }
    }
}

/// Whether a result is a sequence of items (through a `Result`).
fn returns_sequence(shape: &Shape) -> bool {
    match shape {
        Shape::Result(ok, _) => returns_sequence(ok),
        Shape::Vec(_) | Shape::Array(..) => true,
        Shape::Ref { inner, .. } => matches!(**inner, Shape::Slice(_) | Shape::Array(..)),
        _ => false,
    }
}

fn is_text(shape: &Shape) -> bool {
    match shape {
        Shape::String | Shape::Str => true,
        Shape::Ref {
            inner,
            mutable: false,
        } => matches!(**inner, Shape::Str | Shape::String),
        _ => false,
    }
}

/// The type inside `Option<...>` as written.
fn option_inner(ty: &str) -> String {
    let compact = ty.trim();
    compact
        .strip_prefix("Option<")
        .and_then(|rest| rest.strip_suffix('>'))
        .map(|inner| inner.trim().to_string())
        .unwrap_or_else(|| compact.to_string())
}

fn derives(attrs: &[syn::Attribute], name: &str) -> bool {
    attrs.iter().any(|attr| match &attr.meta {
        syn::Meta::List(list) if list.path.is_ident("derive") => list
            .tokens
            .to_string()
            .split(|ch: char| ch == ',' || ch.is_whitespace())
            .any(|word| word.ends_with(name)),
        _ => false,
    })
}

fn has_attribute(attrs: &[syn::Attribute], name: &str) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident(name))
}

fn has_cfg(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident("cfg"))
}

/// A generated function.
struct Shim {
    item: usize,
    c_name: String,
    params: Vec<CParam>,
    body: Vec<String>,
    doc: String,
    rust_path: String,
    is_unsafe: bool,
    /// Whether a test can expect a failure (a handle, the UI thread, or an out-parameter).
    fails_without_arguments: bool,
    /// The `_view` form of a function that returns a sequence.
    view: bool,
    /// The thread rule the header states.
    thread: &'static str,
}

/// Generates the areas: their files, and the status `generated` of what they cover.
pub fn generate(
    workspace: &Workspace,
    items: &mut [Vec<(i64, ApiItem)>],
    values: &HashSet<String>,
    hand_written: &HashSet<String>,
    events: &[(String, String, String, String)],
    event_ids: &HashMap<String, i64>,
) -> Generated {
    let mut defs = HashMap::new();
    for (krate, api) in workspace.crates.iter().enumerate() {
        for (index, def) in api.defs.iter().enumerate() {
            if def.is_public() {
                defs.entry(def.path().to_string()).or_insert((krate, index));
            }
        }
    }
    let types = collect_types(workspace, values, hand_written);
    // The argument types of the routed events of the areas.
    let mut event_args = HashSet::new();
    for (_, _, _, args) in events {
        let found: Vec<&String> = defs
            .iter()
            .filter(|(path, &(krate, def))| {
                path.rsplit("::").next() == Some(args.as_str())
                    && workspace.def(krate, def).kind == DefKind::Struct
                    && AREAS
                        .iter()
                        .any(|area| path.starts_with(&format!("{}::", area.krate)))
            })
            .map(|(path, _)| path)
            .collect();
        if let [path] = found.as_slice() {
            event_args.insert((*path).clone());
        }
    }
    let generator = Generator {
        workspace,
        defs,
        types,
        hand_written,
        view_form: std::cell::Cell::new(false),
        event_args,
    };
    let mut generated = Generated::default();
    let mut used_names: HashSet<String> = hand_written.clone();
    for area in AREAS {
        let Some(krate) = workspace.crate_index(area.krate) else {
            continue;
        };
        let mut shims = Vec::new();
        let mut not_generated = Vec::new();
        for (position, (_, item)) in items[krate].iter().enumerate() {
            if item.status != Status::Exportable || item.deprecated || !item.cfg.is_empty() {
                continue;
            }
            if !matches!(
                item.kind,
                "method" | "constructor" | "static_method" | "function"
            ) {
                continue;
            }
            match generator.plan(item, position, area, &mut used_names, false) {
                Ok(shim) => {
                    shims.push(shim);
                    // A sequence out has a view form too, with no copy of an owned result.
                    if let Ok(view) = generator.plan(item, position, area, &mut used_names, true) {
                        shims.push(view);
                    }
                }
                Err(why) => not_generated.push((position, why)),
            }
        }
        // Why an exportable item of the area has no function yet: what the coverage waves do.
        for (position, why) in not_generated {
            items[krate][position].1.reason = format!("not generated yet: {why}");
        }
        // The typed subscriptions of the routed events of the classes of the area.
        for (event_crate, owner, name, _) in events {
            if event_crate != area.krate {
                continue;
            }
            let Some(&id) = event_ids.get(name) else {
                continue;
            };
            let owner_path = generator
                .defs
                .iter()
                .find_map(|(path, &(krate_index, def))| {
                    let found = workspace.def(krate_index, def);
                    (found.kind == DefKind::Class
                        && found.name == *owner
                        && workspace.crates[krate_index].info.ident == area.krate)
                        .then(|| path.clone())
                });
            let Some(owner_path) = owner_path else {
                continue;
            };
            let c_name = format!("ferro_{}_subscribe_{}", snake(owner), snake(name));
            if used_names.contains(&c_name) {
                continue;
            }
            used_names.insert(c_name.clone());
            shims.push(subscription_shim(c_name, &owner_path, owner, name, id));
        }
        for shim in &shims {
            if shim.item == usize::MAX {
                generated.functions.push((
                    area.name.to_string(),
                    shim.c_name.clone(),
                    shim.rust_path.clone(),
                ));
                continue;
            }
            let (_, item) = &mut items[krate][shim.item];
            item.status = Status::Generated;
            item.reason = String::new();
            item.detail.set(
                if shim.view { "c_view" } else { "c_function" },
                shim.c_name.as_str(),
            );
            item.detail.set("area", area.name);
            generated.functions.push((
                area.name.to_string(),
                shim.c_name.clone(),
                item.path.clone(),
            ));
        }
        for (path, (owner, name)) in &generator.types.structs {
            if owner == area.name {
                generated
                    .structs
                    .push((area.name.to_string(), name.clone(), path.clone()));
            }
        }
        for (path, (owner, _, _)) in &generator.types.enums {
            if owner == area.name {
                generated.enums.push((area.name.to_string(), path.clone()));
            }
        }
        // The value structs and enumerations of the area are generated too.
        for (_, item) in items[krate].iter_mut() {
            let mirror = generator
                .types
                .structs
                .get(&item.path)
                .filter(|(owner, _)| owner == area.name)
                .map(|(_, name)| name.clone());
            if let Some(name) = mirror {
                item.status = Status::Generated;
                item.reason = String::new();
                item.detail.set("c_struct", name.as_str());
                item.detail.set("area", area.name);
            }
            let constants = generator
                .types
                .enums
                .get(&item.path)
                .filter(|(owner, _, _)| owner == area.name)
                .map(|(_, _, prefix)| prefix.clone());
            if let Some(prefix) = constants {
                item.status = Status::Generated;
                item.reason = String::new();
                item.detail.set("c_constants", format!("{prefix}_*"));
                item.detail.set("area", area.name);
            }
        }
        generated.files.extend(generator.area_files(area, &shims));
    }
    generated
}

/// The typed subscription of a routed event: `ferro_subscribe_data` with the ID of the event,
/// with no name looked up (#2098).
fn subscription_shim(c_name: String, owner_path: &str, owner: &str, name: &str, id: i64) -> Shim {
    let body = vec![
        "let subscription = match unsafe { shim::out(subscription) } {".to_string(),
        "            Ok(out) => out,".to_string(),
        "            Err(fault) => {".to_string(),
        "                if let Some(release) = release {".to_string(),
        "                    unsafe { release(user_data) };".to_string(),
        "                }".to_string(),
        "                return Err(fault);".to_string(),
        "            }".to_string(),
        "        };".to_string(),
        format!("let token = ::ferroui_capi::ferro_subscribe_data(object, {id}, function, user_data, release);"),
        "if token < 0 {".to_string(),
        "            return Err(shim::reported(token));".to_string(),
        "        }".to_string(),
        "subscription.set(token);".to_string(),
    ];
    Shim {
        item: usize::MAX,
        c_name,
        params: vec![
            CParam { name: "object".to_string(), ty: ctype("FerroHandle", "FerroHandle"), zero: "0".to_string() },
            CParam { name: "function".to_string(), ty: ctype("shim::FerroEventDataFn", "FerroEventDataFn"), zero: "None".to_string() },
            CParam { name: "user_data".to_string(), ty: ctype("*mut std::ffi::c_void", "void*"), zero: "std::ptr::null_mut()".to_string() },
            CParam { name: "release".to_string(), ty: ctype("shim::FerroReleaseFn", "FerroReleaseFn"), zero: "None".to_string() },
            CParam { name: "subscription".to_string(), ty: ctype("*mut i64", "int64_t*"), zero: "std::ptr::null_mut()".to_string() },
        ],
        body,
        doc: format!(
            "Subscribes `function` to the routed event `{name}` of a `{owner}` (event ID {id}, no name is looked up): it is called on the UI thread with `user_data`, the sender (borrowed for the call) and 0, and a result of 1 marks the event handled. `release` (may be NULL) is called with `user_data` when the subscription ends (`ferro_unsubscribe` with the subscription written to `subscription`, or the object goes away), and at once when the call fails."
        ),
        rust_path: format!("{owner_path}::{}_event", snake(name)),
        is_unsafe: true,
        fails_without_arguments: true,
        view: false,
        thread: "UI thread only.",
    }
}

/// The value structs and unit enumerations of the areas that have a C form.
fn collect_types(
    workspace: &Workspace,
    values: &HashSet<String>,
    hand_written: &HashSet<String>,
) -> Types {
    let mut structs = BTreeMap::new();
    let mut enums = BTreeMap::new();
    for area in AREAS {
        let Some(krate) = workspace.crate_index(area.krate) else {
            continue;
        };
        let api = &workspace.crates[krate];
        let mut struct_names: HashMap<String, usize> = HashMap::new();
        let mut enum_names: HashMap<String, usize> = HashMap::new();
        let mut candidates_structs = Vec::new();
        let mut candidates_enums = Vec::new();
        for (index, def) in api.defs.iter().enumerate() {
            if !def.is_public()
                || !api.code.modules[def.module].cfg.is_empty()
                || !def.path_cfg.is_empty()
            {
                continue;
            }
            let item = api.code.modules[def.module].items.get(def.item);
            match (def.kind, item) {
                (DefKind::Struct, Some(Item::Struct(declared)))
                    if values.contains(def.path())
                        && !has_attribute(&declared.attrs, "non_exhaustive")
                        && !has_cfg(&declared.attrs)
                        && !has_attribute(&declared.attrs, "deprecated")
                        && declared.fields.iter().all(|field| !has_cfg(&field.attrs)) =>
                {
                    *struct_names.entry(def.name.clone()).or_default() += 1;
                    candidates_structs.push(index);
                }
                (DefKind::Enum, Some(Item::Enum(declared)))
                    if workspace.unit_only(krate, index)
                        && !has_cfg(&declared.attrs)
                        && !has_attribute(&declared.attrs, "deprecated")
                        && declared.variants.iter().all(|variant| {
                            !has_cfg(&variant.attrs) && !has_attribute(&variant.attrs, "deprecated")
                        })
                        && enum_values(declared).is_some() =>
                {
                    *enum_names.entry(def.name.clone()).or_default() += 1;
                    candidates_enums.push(index);
                }
                _ => {}
            }
        }
        let qualified = |index: usize| -> String {
            let def = &api.defs[index];
            let module = &api.code.modules[def.module].path;
            module
                .iter()
                .map(|part| pascal(part))
                .chain([def.name.clone()])
                .collect()
        };
        for index in candidates_structs {
            let def = &api.defs[index];
            let base = if struct_names[&def.name] > 1 {
                qualified(index)
            } else {
                def.name.clone()
            };
            let name = format!("Ferro{}{}", pascal(area.name), base);
            if !hand_written.contains(&name) {
                structs.insert(def.path().to_string(), (area.name.to_string(), name));
            }
        }
        for index in candidates_enums {
            let def = &api.defs[index];
            let base = if enum_names[&def.name] > 1 {
                qualified(index)
            } else {
                def.name.clone()
            };
            let prefix = format!(
                "FERRO_{}_{}",
                area.name.to_uppercase(),
                snake(&base).to_uppercase()
            );
            enums.insert(
                def.path().to_string(),
                (area.name.to_string(), snake(&base), prefix),
            );
        }
    }
    // A struct whose fields have no C form yet (an enumeration without constants, a struct of
    // another crate) is left out, and so are the structs that hold it.
    loop {
        let before = structs.len();
        let known = structs.clone();
        structs.retain(|path, _| {
            struct_fields(workspace, path).is_some_and(|fields| {
                fields
                    .iter()
                    .all(|(_, shape)| field_supported(shape, &known, &enums))
            })
        });
        if structs.len() == before {
            break;
        }
    }
    Types { structs, enums }
}

fn field_supported(
    shape: &Shape,
    structs: &BTreeMap<String, (String, String)>,
    enums: &BTreeMap<String, (String, String, String)>,
) -> bool {
    match shape {
        Shape::Prim(kind) => prim(kind).is_some(),
        Shape::Enum(path) => enums.contains_key(path),
        Shape::Struct(path) => structs.contains_key(path),
        Shape::Array(..) => array_form(shape).is_some(),
        _ => false,
    }
}

/// The Rust type, the C element type and the C dimensions of an array of numbers, or of arrays
/// of numbers (`[[f32; 4]; 5]`: `float name[5][4]`).
fn array_form(shape: &Shape) -> Option<(String, String, String)> {
    let Shape::Array(inner, length) = shape else {
        return None;
    };
    let length = crate::items::integer_of(length)?;
    match &**inner {
        Shape::Prim(kind) if plain_prim(kind) => {
            let ty = prim(kind)?;
            Some((
                format!("[{}; {length}]", ty.rust),
                ty.c,
                format!("[{length}]"),
            ))
        }
        array @ Shape::Array(..) => {
            let (rust, c, dimensions) = array_form(array)?;
            matches!(**inner, Shape::Array(ref item, _) if matches!(**item, Shape::Prim(_))).then(
                || {
                    (
                        format!("[{rust}; {length}]"),
                        c,
                        format!("[{length}]{dimensions}"),
                    )
                },
            )
        }
        _ => None,
    }
}

/// The fields of a value struct: (name, shape); a tuple struct's are `0`, `1`, ...
fn struct_fields(workspace: &Workspace, path: &str) -> Option<Vec<(String, Shape)>> {
    for (krate, api) in workspace.crates.iter().enumerate() {
        for def in &api.defs {
            if def.kind != DefKind::Struct || def.path() != path {
                continue;
            }
            let Some(Item::Struct(declared)) = api.code.modules[def.module].items.get(def.item)
            else {
                return None;
            };
            let context = crate::api::TypeContext::new(krate, def.module);
            return Some(
                declared
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(index, field)| {
                        (
                            field
                                .ident
                                .as_ref()
                                .map(ident_name)
                                .unwrap_or_else(|| index.to_string()),
                            workspace.shape(&context, &field.ty),
                        )
                    })
                    .collect(),
            );
        }
    }
    None
}

/// The values of the members of a unit enumeration, when every one is known.
fn enum_values(declared: &syn::ItemEnum) -> Option<Vec<(String, i64)>> {
    let mut next = 0i64;
    let mut values = Vec::new();
    for variant in &declared.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return None;
        }
        let value = match &variant.discriminant {
            Some((_, expr)) => crate::items::integer_of(&crate::code::plain_text(
                &quote::ToTokens::to_token_stream(expr),
            ))?,
            None => next,
        };
        if i32::try_from(value).is_err() {
            return None;
        }
        values.push((ident_name(&variant.ident), value));
        next = value + 1;
    }
    (!values.is_empty()).then_some(values)
}

impl Generator<'_> {
    /// The generated function of an item, or why there is none.
    fn plan(
        &self,
        item: &ApiItem,
        position: usize,
        area: &AreaSpec,
        names: &mut HashSet<String>,
        view: bool,
    ) -> Plan<Shim> {
        self.view_form.set(view);
        let signature = item.signature.as_ref().ok_or("no signature")?;
        if view && !returns_sequence(&signature.output.shape) {
            return Err("no sequence to view".to_string());
        }
        if signature.is_async || matches!(signature.output.shape, Shape::Never) {
            return Err(if signature.is_async {
                "asynchronous: an operation of the completion pattern of #2073 (`ferro_operation_*`), generated once that pattern is on main".to_string()
            } else {
                "it never returns".to_string()
            });
        }
        let parent = item.parent.as_deref();
        let parent_def = parent.and_then(|path| self.defs.get(path).copied());
        let parent_kind = parent_def.map(|(krate, def)| self.workspace.def(krate, def).kind);
        let parent_name =
            parent_def.map(|(krate, def)| self.workspace.def(krate, def).name.clone());
        let mut used = HashSet::new();
        let mut params = Vec::new();
        let mut prelude = Vec::new();
        let mut arguments = Vec::new();
        let mut writes_back = Vec::new();
        let mut fails = item.thread == "ui";
        // The receiver; the arguments of a routed event are those of the event being handled.
        let event_form = signature.receiver == Receiver::Shared
            && parent.is_some_and(|path| self.event_args.contains(path));
        match (&signature.receiver, parent_kind) {
            (Receiver::None, _) => {}
            (Receiver::Shared, _) if event_form => {
                arguments.push("receiver".to_string());
                fails = true;
            }
            (Receiver::Shared, Some(DefKind::Class)) => {
                used.insert("object".to_string());
                params.push(CParam {
                    name: "object".to_string(),
                    ty: ctype("FerroHandle", "FerroHandle"),
                    zero: "0".to_string(),
                });
                prelude.push(format!(
                    "let receiver = shim::object::<::{}>(object)?;",
                    parent.unwrap_or_default()
                ));
                arguments.push("&receiver".to_string());
                fails = true;
            }
            (Receiver::Shared | Receiver::Value | Receiver::Exclusive, Some(DefKind::Struct)) => {
                let (mirror, c_name) = self.mirror(parent.unwrap_or_default(), area.name)?;
                used.insert("this".to_string());
                let mutable = signature.receiver == Receiver::Exclusive;
                params.push(CParam {
                    name: "this".to_string(),
                    ty: if mutable {
                        CType {
                            rust: format!("*mut {mirror}"),
                            c: format!("{c_name}*"),
                        }
                    } else {
                        CType {
                            rust: format!("*const {mirror}"),
                            c: format!("const {c_name}*"),
                        }
                    },
                    zero: if mutable {
                        "std::ptr::null_mut()"
                    } else {
                        "std::ptr::null()"
                    }
                    .to_string(),
                });
                if mutable {
                    prelude.push("let target = unsafe { shim::out(this) }?;".to_string());
                    prelude.push("let mut receiver = unsafe { shim::value(this.cast_const()) }?.into_rust()?;".to_string());
                    arguments.push("&mut receiver".to_string());
                    writes_back.push(format!("target.set({mirror}::from_rust(&receiver));"));
                } else {
                    prelude.push(
                        "let receiver = unsafe { shim::value(this) }?.into_rust()?;".to_string(),
                    );
                    arguments.push(
                        if signature.receiver == Receiver::Shared {
                            "&receiver"
                        } else {
                            "receiver"
                        }
                        .to_string(),
                    );
                }
                fails = true;
            }
            (Receiver::Shared | Receiver::Value, Some(DefKind::Enum)) => {
                let (from, _) = self.enum_conversion(parent.unwrap_or_default(), area.name)?;
                used.insert("this".to_string());
                params.push(CParam {
                    name: "this".to_string(),
                    ty: ctype("i32", "int32_t"),
                    zero: "-1".to_string(),
                });
                prelude.push(format!("let receiver = {from}(this)?;"));
                arguments.push(
                    if signature.receiver == Receiver::Shared {
                        "&receiver"
                    } else {
                        "receiver"
                    }
                    .to_string(),
                );
                fails = true;
            }
            (receiver, kind) => {
                return Err(format!("the receiver {} of a {kind:?}", receiver.name()))
            }
        }
        // A sequence changed in place is an in-out parameter: after the other inputs, before the
        // out-parameters (the convention of the header, #2109).
        let mut in_place = Vec::new();
        for param in &signature.params {
            let plan = self.param(&param.name, &param.ty, &param.shape, area.name, &mut used)?;
            let late = matches!(&param.shape, Shape::Ref { inner, mutable: true } if matches!(**inner, Shape::Slice(_)));
            if late {
                in_place.extend(plan.params);
            } else {
                params.extend(plan.params);
            }
            prelude.extend(plan.prelude);
            arguments.push(plan.argument);
        }
        params.extend(in_place);
        // The result: unwrapped from a `Result`, then written to out-parameters.
        let (result_ty, result_shape, error) = match &signature.output.shape {
            Shape::Result(ok, error) => {
                let ok_ty = signature
                    .output
                    .ty
                    .trim()
                    .strip_prefix("Result<")
                    .and_then(|rest| rest.rsplit_once(',').map(|(ok, _)| ok.trim().to_string()))
                    .unwrap_or_default();
                (ok_ty, (**ok).clone(), Some(self.error_conversion(error)?))
            }
            other => (signature.output.ty.clone(), other.clone(), None),
        };
        let out = self.output(&result_ty, &result_shape, area.name, &mut used)?;
        if !out.params.is_empty() {
            fails = true;
        }
        // Functions the framework keeps to itself on purpose, with a check of its own that only
        // the code it names calls them.
        if KEPT_BY_THE_FRAMEWORK
            .iter()
            .any(|(name, _)| item.path.ends_with(name))
        {
            let (_, why) = KEPT_BY_THE_FRAMEWORK
                .iter()
                .find(|(name, _)| item.path.ends_with(name))
                .copied()
                .unwrap_or_default();
            return Err(why.to_string());
        }
        let call_path = match (item.kind, parent) {
            ("function", _) => format!("::{}", item.path),
            (_, Some(parent)) => format!("::{parent}::{}", item.name),
            _ => return Err("a member without its type".to_string()),
        };
        // The name: `ferro_<type>_<member>`, `ferro_<area>_<function>`. A name of the hand-written
        // core (`bindings/model/hand-written.json`) is never generated: the item is left out, so a
        // hand-written function that takes a name replaces the generated one, and no generated
        // function changes its name. A name another generated function took gets the area in
        // front.
        let suffix = if view { "_view" } else { "" };
        let parent_name = if event_form {
            parent_name.map(|name| format!("Event{name}"))
        } else {
            parent_name
        };
        let base_name = match (item.kind, &parent_name) {
            ("function", _) => format!("ferro_{}_{}{suffix}", area.name, snake(&item.name)),
            (_, Some(name)) => format!("ferro_{}_{}{suffix}", snake(name), snake(&item.name)),
            _ => return Err("a member without its type".to_string()),
        };
        if self.hand_written.contains(&base_name) {
            return Err(format!(
                "the name {base_name} is a hand-written function of the core (bindings/model/hand-written.json)"
            ));
        }
        let c_name = if names.contains(&base_name) {
            let longer = format!(
                "ferro_{}_{}",
                area.name,
                base_name.trim_start_matches("ferro_")
            );
            if names.contains(&longer) || self.hand_written.contains(&longer) {
                return Err(format!("the name {base_name} is taken"));
            }
            longer
        } else {
            base_name
        };
        names.insert(c_name.clone());
        let mut body = Vec::new();
        // A callback takes its user data first: every later failure drops it, which releases it.
        let (callbacks, prelude): (Vec<String>, Vec<String>) = prelude
            .into_iter()
            .partition(|line| line.contains("shim::callback("));
        body.extend(callbacks);
        body.extend(out.checks);
        // A member of a class checks the thread with its handle; the rest of the UI thread here.
        let checked_by_handle = matches!(
            (&signature.receiver, parent_kind),
            (Receiver::Shared, Some(DefKind::Class))
        );
        if item.thread == "ui" && !checked_by_handle {
            body.push("shim::ui()?;".to_string());
        }
        body.extend(prelude);
        // The arguments of an accessor of the event being handled are worked out before the
        // closure that reads the event (a failure returns from the function, not the closure).
        if event_form {
            for (position, argument) in arguments.iter_mut().enumerate().skip(1) {
                body.push(format!("let argument{position} = {argument};"));
                *argument = format!("argument{position}");
            }
        }
        let call = format!("{call_path}({})", arguments.join(", "));
        let bind = if matches!(result_shape, Shape::Unit) && error.is_none() {
            String::new()
        } else {
            "let result = ".to_string()
        };
        // The call, its result and the writes; for an accessor of the event being handled, all
        // inside the closure that reads the event (a borrowed result does not outlive it).
        let mut tail = Vec::new();
        match error {
            Some(convert) if matches!(result_shape, Shape::Unit) => {
                tail.push(format!("if let Err(error) = {call} {{\n            return Err({convert}(&error));\n        }}"));
            }
            Some(convert) => {
                tail.push(format!("let result = match {call} {{\n            Ok(result) => result,\n            Err(error) => return Err({convert}(&error)),\n        }};"));
            }
            None if bind.is_empty() => tail.push(format!("{call};")),
            None => tail.push(format!("{bind}{call};")),
        }
        tail.extend(out.writes);
        tail.extend(writes_back);
        if event_form {
            body.push(format!(
                "shim::event_args(|receiver: &::{}| -> shim::Outcome<()> {{\n            {}\n            Ok(())\n        }})??;",
                parent.unwrap_or_default(),
                tail.join("\n            ")
            ));
        } else {
            body.extend(tail);
        }
        params.extend(out.params);
        let is_unsafe = params.iter().any(|param| param.ty.rust.starts_with('*'));
        Ok(Shim {
            item: position,
            c_name,
            params,
            body,
            // The documentation of the item is in the reference documentation (#2106), not in the
            // committed header: an edit of a doc comment does not change the generated ABI.
            doc: String::new(),
            rust_path: item.path.clone(),
            is_unsafe,
            fails_without_arguments: fails,
            view,
            thread: if event_form {
                "UI thread only. In a handler of the event."
            } else if item.thread == "ui" {
                "UI thread only."
            } else {
                "Any thread."
            },
        })
    }

    /// The files of an area crate: `generated.rs`, `generated_tests.rs` and the header.
    fn area_files(&self, area: &AreaSpec, shims: &[Shim]) -> Vec<(String, String)> {
        let mut rust = String::new();
        let mut header = String::new();
        let guard = format!("FERROUI_{}_H", area.name.to_uppercase());
        let _ = writeln!(
            header,
            "/* The generated C ABI of `{}` (docs/c-abi-generator.md, section 7).\n *\n * Generated by ferroui-capi-gen from the API model: do not edit. Write it again with\n * python3 scripts/generate_api_model.py\n */\n\n#ifndef {guard}\n#define {guard}\n\n#include <stdbool.h>\n#include <stdint.h>\n#include \"ferroui.h\"",
            area.krate
        );
        for used in area.uses {
            let _ = writeln!(header, "#include \"ferroui_{used}.h\"");
        }
        let _ = writeln!(header);
        if area.name == "base" {
            // The views of sequences, shared by every area (memory.rs, #2097).
            header.push_str(
                "/* A sequence owned by the ABI until ferro_slice_release: the result of a `_view`\n * function, moved into the view with no copy (docs/c-abi-generator.md, section 8). */\ntypedef struct FerroSlice {\n    const void* data;\n    int64_t count;\n    int64_t item_size;\n    int64_t token;\n} FerroSlice;\n\n#ifdef __cplusplus\nextern \"C\" {\n#endif\n\n// Releases a view: its memory is freed and its token is no longer valid (FERRO_NOT_FOUND for a\n// token that was released or never issued). UI thread only.\nFerroStatus ferro_slice_release(int64_t token);\n\n#ifdef __cplusplus\n}\n#endif\n\n",
            );
        }
        let _ = writeln!(
            rust,
            "// @generated by ferroui-capi-gen from the API model (python3 scripts/generate_api_model.py): do not edit.\n//! The generated functions, C structs and enumeration conversions of `{}`.\n\n#[allow(unused_imports)]\nuse ferroui_capi::shim::{{self, FerroHandle, FerroStatus}};\n#[allow(unused_imports)]\nuse std::ffi::c_char;\n",
            area.krate
        );
        // The enumerations: constants in the header, conversions in Rust.
        let _ = writeln!(rust, "/// The conversions of the enumerations of the area between their members and `int32_t`.\npub mod enums {{\n    use ferroui_capi::shim::{{self, Outcome}};\n");
        for (path, (owner, name, prefix)) in &self.types.enums {
            if owner != area.name {
                continue;
            }
            let Some(&(krate, def)) = self.defs.get(path) else {
                continue;
            };
            let found = self.workspace.def(krate, def);
            let Some(Item::Enum(declared)) = self.workspace.crates[krate].code.modules
                [found.module]
                .items
                .get(found.item)
            else {
                continue;
            };
            let Some(values) = enum_values(declared) else {
                continue;
            };
            let non_exhaustive = has_attribute(&declared.attrs, "non_exhaustive");
            let _ = writeln!(header, "/* The members of `{path}`. */");
            for (variant, value) in &values {
                let _ = writeln!(
                    header,
                    "#define {prefix}_{} {value}",
                    snake(variant).to_uppercase()
                );
            }
            let _ = writeln!(header);
            let _ = writeln!(rust, "    /// The member of `{path}` with the value `value`.\n    pub fn {name}_from(value: i32) -> Outcome<::{path}> {{\n        match value {{");
            for (variant, value) in &values {
                let _ = writeln!(
                    rust,
                    "            {value} => Ok(::{path}::{}),",
                    rust_ident(variant)
                );
            }
            let _ = writeln!(
                rust,
                "            _ => Err(shim::fault(shim::FERRO_INVALID_ARGUMENT, \"the value is not a member of the enumeration\")),\n        }}\n    }}\n"
            );
            let _ = writeln!(rust, "    /// The value of a member of `{path}`.\n    pub fn {name}_to(value: ::{path}) -> i32 {{\n        match value {{");
            for (variant, value) in &values {
                let _ = writeln!(
                    rust,
                    "            ::{path}::{} => {value},",
                    rust_ident(variant)
                );
            }
            if non_exhaustive {
                let _ = writeln!(rust, "            _ => -1,");
            }
            let _ = writeln!(rust, "        }}\n    }}\n");
        }
        let _ = writeln!(rust, "}}\n");
        // The C structs, each after the structs it holds.
        let mut order: Vec<String> = Vec::new();
        let mut pending: Vec<String> = self
            .types
            .structs
            .iter()
            .filter(|(_, (owner, _))| owner == area.name)
            .map(|(path, _)| path.clone())
            .collect();
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|path| {
                let ready = struct_fields(self.workspace, path).is_some_and(|fields| {
                    fields.iter().all(|(_, shape)| match shape {
                        Shape::Struct(inner) => {
                            order.contains(inner)
                                || self
                                    .types
                                    .structs
                                    .get(inner)
                                    .is_some_and(|(owner, _)| owner != area.name)
                        }
                        _ => true,
                    })
                });
                if ready {
                    order.push(path.clone());
                }
                !ready
            });
            if pending.len() == before {
                break;
            }
        }
        for path in &order {
            let (_, name) = &self.types.structs[path];
            let Some(fields) = struct_fields(self.workspace, path) else {
                continue;
            };
            let tuple = fields
                .first()
                .is_some_and(|(field, _)| field.chars().all(|ch| ch.is_ascii_digit()));
            let _ = writeln!(
                header,
                "/* `{path}` as a C struct. */\ntypedef struct {name} {{"
            );
            let _ = writeln!(rust, "/// `{path}` as a C struct.\n#[repr(C)]\n#[derive(Clone, Copy, Debug, PartialEq)]\npub struct {name} {{");
            let mut into = Vec::new();
            let mut from = Vec::new();
            for (field, shape) in &fields {
                let c_field = if tuple {
                    format!("field{field}")
                } else {
                    field_name(field)
                };
                let rust_field = if tuple {
                    field.clone()
                } else {
                    rust_ident(field)
                };
                let (rust_ty, c_ty, c_suffix, to_rust, to_c) = match shape {
                    Shape::Prim(kind) => {
                        let ty = prim(kind).unwrap_or_else(|| ctype("i64", "int64_t"));
                        let (to_rust, to_c) = match *kind {
                            "usize" => (
                                format!("shim::index(self.{c_field})?"),
                                format!("shim::count(value.{rust_field})"),
                            ),
                            "isize" => (
                                format!("shim::signed_index(self.{c_field})?"),
                                format!("value.{rust_field} as i64"),
                            ),
                            "char" => (
                                format!("shim::character(self.{c_field})?"),
                                format!("u32::from(value.{rust_field})"),
                            ),
                            _ => (format!("self.{c_field}"), format!("value.{rust_field}")),
                        };
                        (ty.rust, ty.c, String::new(), to_rust, to_c)
                    }
                    Shape::Enum(inner) => {
                        let (from_fn, to_fn) =
                            self.enum_conversion(inner, area.name).unwrap_or_default();
                        (
                            "i32".to_string(),
                            "int32_t".to_string(),
                            String::new(),
                            format!("{from_fn}(self.{c_field})?"),
                            format!("{to_fn}(value.{rust_field})"),
                        )
                    }
                    Shape::Struct(inner) => {
                        let (mirror, c_name) = self.mirror(inner, area.name).unwrap_or_default();
                        (
                            mirror.clone(),
                            c_name,
                            String::new(),
                            format!("self.{c_field}.into_rust()?"),
                            format!("{mirror}::from_rust(&value.{rust_field})"),
                        )
                    }
                    array @ Shape::Array(..) => {
                        let Some((rust_ty, c_ty, dimensions)) = array_form(array) else {
                            continue;
                        };
                        (
                            rust_ty,
                            c_ty,
                            dimensions,
                            format!("self.{c_field}"),
                            format!("value.{rust_field}"),
                        )
                    }
                    _ => continue,
                };
                let _ = writeln!(header, "    {c_ty} {c_field}{c_suffix};");
                let _ = writeln!(rust, "    pub {c_field}: {rust_ty},");
                into.push((rust_field.clone(), to_rust));
                from.push((c_field.clone(), to_c));
            }
            let _ = writeln!(header, "}} {name};\n");
            let _ = writeln!(rust, "}}\n");
            let construct = if tuple {
                format!(
                    "::{path}({})",
                    into.iter()
                        .map(|(_, value)| value.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            } else {
                format!(
                    "::{path} {{ {} }}",
                    into.iter()
                        .map(|(field, value)| format!("{field}: {value}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            let _ = writeln!(
                rust,
                "impl {name} {{\n    /// The struct of the framework.\n    pub fn into_rust(self) -> shim::Outcome<::{path}> {{\n        Ok({construct})\n    }}\n\n    /// The C struct of a struct of the framework.\n    pub fn from_rust(value: &::{path}) -> Self {{\n        Self {{ {} }}\n    }}\n}}\n",
                from.iter().map(|(field, value)| format!("{field}: {value}")).collect::<Vec<_>>().join(", ")
            );
        }
        // The functions.
        let _ = writeln!(header, "#ifdef __cplusplus\nextern \"C\" {{\n#endif\n");
        for shim in shims {
            let doc = doc_lines(&shim.doc);
            let thread = shim.thread;
            for line in &doc {
                let _ = writeln!(header, "// {line}");
            }
            if !doc.is_empty() {
                let _ = writeln!(header, "//");
            }
            let _ = writeln!(
                header,
                "// Calls `{}`. Returns FERRO_OK, or a negative status with the message in\n// ferro_last_error(). {thread}",
                shim.rust_path
            );
            let params: Vec<String> = shim.params.iter().map(c_declaration).collect();
            let _ = writeln!(
                header,
                "FerroStatus {}({});\n",
                shim.c_name,
                if params.is_empty() {
                    "void".to_string()
                } else {
                    params.join(", ")
                }
            );
            let _ = writeln!(
                rust,
                "/// Calls `{}` (generated; see `include/ferroui_{}.h`). {thread}",
                shim.rust_path, area.name
            );
            let _ = writeln!(rust, "#[no_mangle]");
            let rust_params: Vec<String> = shim
                .params
                .iter()
                .map(|param| format!("{}: {}", param.name, param.ty.rust))
                .collect();
            let _ = writeln!(
                rust,
                "pub {}extern \"C\" fn {}({}) -> FerroStatus {{\n    shim::run(|| {{",
                if shim.is_unsafe { "unsafe " } else { "" },
                shim.c_name,
                rust_params.join(", ")
            );
            for line in &shim.body {
                let _ = writeln!(rust, "        {line}");
            }
            let _ = writeln!(rust, "        Ok(())\n    }})\n}}\n");
        }
        let _ = writeln!(
            header,
            "#ifdef __cplusplus\n}}\n#endif\n\n#endif /* {guard} */"
        );
        // The tests: every function, called without valid arguments, fails with a status and
        // never unwinds.
        let mut tests = String::new();
        let _ = writeln!(
            tests,
            "// @generated by ferroui-capi-gen from the API model: do not edit.\n//! Every generated function, called with zeros, NULL and the handle 0, returns a status and\n//! never unwinds: a function that needs a handle, the UI thread or an out-parameter fails.\n\n#[allow(unused_imports)]\nuse crate::*;\n#[allow(unused_imports)]\nuse ferroui_capi::shim::FerroStatus;\n\n/// A C struct with every field zero: a valid value of every C struct the area generates.\n#[allow(dead_code)]\nfn zeroed<T: Copy>() -> T {{\n    // SAFETY: the C structs of the area hold numbers, booleans and C structs of numbers, for\n    // which zero bytes are a value.\n    unsafe {{ std::mem::zeroed() }}\n}}\n"
        );
        for (chunk, group) in shims.chunks(64).enumerate() {
            let _ = writeln!(tests, "#[test]\nfn generated_functions_{chunk}() {{");
            for shim in group {
                let arguments: Vec<String> =
                    shim.params.iter().map(|param| param.zero.clone()).collect();
                let call = format!("{}({})", shim.c_name, arguments.join(", "));
                let call = if shim.is_unsafe {
                    format!("unsafe {{ {call} }}")
                } else {
                    call
                };
                if shim.fails_without_arguments {
                    let _ = writeln!(tests, "    assert!({call} < 0, \"{}\");", shim.c_name);
                } else {
                    let _ = writeln!(
                        tests,
                        "    let status: FerroStatus = {call};\n    assert!(status <= 0, \"{}\");",
                        shim.c_name
                    );
                }
            }
            let _ = writeln!(tests, "}}\n");
        }
        vec![
            (format!("{}/generated.rs", area.dir), rust),
            (format!("{}/generated_tests.rs", area.dir), tests),
            (
                format!("{}/include/ferroui_{}.h", area.dir, area.name),
                header,
            ),
        ]
    }
}

/// The C declaration of a parameter: `type name`, or `ret (*name)(args)` for a function pointer.
fn c_declaration(param: &CParam) -> String {
    if param.ty.c.contains("(*)") {
        param.ty.c.replacen("(*)", &format!("(*{})", param.name), 1)
    } else {
        format!("{} {}", param.ty.c, param.name)
    }
}

/// A Rust identifier for a name (`r#type` for a keyword).
fn rust_ident(name: &str) -> String {
    const KEYWORDS: &[&str] = &[
        "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn",
        "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
        "return", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
        "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final", "macro",
        "override", "priv", "typeof", "unsized", "virtual", "yield", "try", "gen",
    ];
    if KEYWORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

/// Functions the generator never calls, with the reason: the framework checks that only the code
/// it names calls them.
const KEPT_BY_THE_FRAMEWORK: &[(&str, &str)] = &[
    ("::PopupRoot::new", "popup hosts are created only by the popups that own them (the CREATES table of popup_hosts.rs)"),
    (
        "::PopupRoot::new_with_resolver",
        "popup hosts are created only by the popups that own them (the CREATES table of popup_hosts.rs)",
    ),
    ("::OverlayPopupHost::new", "popup hosts are created only by the popups that own them (the CREATES table of popup_hosts.rs)"),
    ("::create_popup_host", "popup hosts are created only by the popups that own them (the CREATES table of popup_hosts.rs)"),
];

/// The keywords of C.
const C_KEYWORDS: &[&str] = &[
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else",
    "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "register",
    "restrict", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef",
    "union", "unsigned", "void", "volatile", "while", "bool", "true", "false",
];

/// The name of a field of a C struct (a keyword of C or Rust gets an underscore).
fn field_name(name: &str) -> String {
    if C_KEYWORDS.contains(&name) || rust_ident(name) != name {
        format!("{name}_")
    } else {
        name.to_string()
    }
}

/// The documentation as comment lines (Markdown kept, blank lines between paragraphs).
fn doc_lines(doc: &str) -> Vec<String> {
    doc.lines()
        .map(|line| line.trim_end().replace("*/", "* /"))
        .collect()
}

/// The generated functions as JSON for the main file of the model (`areas`).
pub fn areas_json(generated: &Generated) -> Json {
    Json::Array(
        AREAS
            .iter()
            .map(|area| {
                let functions: Vec<String> = generated
                    .functions
                    .iter()
                    .filter(|(owner, _, _)| owner == area.name)
                    .map(|(_, name, _)| name.clone())
                    .collect();
                let structs: Vec<String> = generated
                    .structs
                    .iter()
                    .filter(|(owner, _, _)| owner == area.name)
                    .map(|(_, name, _)| name.clone())
                    .collect();
                Json::object()
                    .with("name", area.name)
                    .with("crate", area.package)
                    .with("framework_crate", area.krate)
                    .with("feature", format!("area-{}", area.name))
                    .with("header", format!("ferroui_{}.h", area.name))
                    .with(
                        "uses",
                        area.uses
                            .iter()
                            .map(|used| used.to_string())
                            .collect::<Vec<_>>(),
                    )
                    .with("structs", structs)
                    .with("functions", functions)
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_snake_case_words() {
        assert_eq!(snake("AutoCompleteBox"), "auto_complete_box");
        assert_eq!(snake("UTF8Text"), "utf8_text");
        assert_eq!(snake("is_pressed"), "is_pressed");
        assert_eq!(pascal("controls"), "Controls");
    }

    #[test]
    fn reserved_names_get_an_underscore() {
        let mut used = HashSet::new();
        assert_eq!(safe_name("default", &mut used), "default_");
        assert_eq!(safe_name("value", &mut used), "value");
        assert_eq!(safe_name("value", &mut used), "value_");
        assert_eq!(safe_name("_unused", &mut used), "unused");
    }

    #[test]
    fn text_arguments_keep_one_copy_at_most() {
        assert_eq!(Generator::text_argument("&str", "name").unwrap(), "name");
        assert_eq!(
            Generator::text_argument("String", "name").unwrap(),
            "name.to_owned()"
        );
        assert_eq!(
            Generator::text_argument("impl Into<String>", "name").unwrap(),
            "name"
        );
        assert!(Generator::text_argument("PathBuf", "name").is_none());
    }
}
