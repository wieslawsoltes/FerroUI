//! The functions of the value types that only compute: `Rect::right` is `x + width`. A call of the
//! C ABI costs more than such a function does, so the model has its body, and a binding writes it
//! in its own language where it is used (docs/c-abi-generator.md, section 10). The code of FerroUI
//! stays the only source: nothing is written twice by hand.
//!
//! A body is a list of statements, each path of which ends with `return`:
//!
//! | statement | meaning |
//! |---|---|
//! | `["let", name, e]`, `["set", name, e]` | a local, and a new value of it |
//! | `["if", c, [..]]`, `["if", c, [..], [..]]` | the statements of one side |
//! | `["match", o, name, [..], [..]]` | the value of an option under a name, or the other side |
//! | `["return", e]`, `["fail", text]` | the result, or the failure of the call |
//! | `["refuse"]` | the function refuses what it was given: its call of the ABI says how |
//!
//! | expression | meaning |
//! |---|---|
//! | `"name"`, `true`, `3`, `["f64", "0.5"]` | a parameter or local; a boolean, an `i32`, another number |
//! | `[".", e, field]`, `["new", type, [field, e]..]` | a field, and a struct from all of its fields |
//! | `["call", function, e..]`, `["default", type]` | another function of the table; the struct of zeros |
//! | `["enum", type, member]`, `["as", number, e]` | a member of an enumeration; a conversion of a number |
//! | `["?", c, a, b]`, `["some", e]`, `["none"]`, `["tuple", e..]` | a choice; an option; several results |
//! | `[op, a, b]`, `["!", a]`, `["neg", a]` | the operators; `==` of a struct compares its fields |
//! | `[f, e..]` | a function of numbers by its name in Rust; `min` and `max` have no number for no number |
//!
//! What does not fit (a loop, text, an object) has no body: it stays a call of the ABI.
//!
//! A struct with private fields that crosses by value is one of the table too, where its fields are what the
//! ABI writes for it ([`Reader::keeps_its_fields`]): `GridLength::is_star` is a comparison of one.

use crate::api::{DefKind, Target, TypeContext, Workspace};
use crate::code::{cfgs_of, ident_name, is_test_only};
use crate::json::Json;
use crate::shape::Shape;
use crate::shims::Access;
use std::collections::{BTreeMap, HashMap, HashSet};
use syn::{BinOp, Expr, FnArg, ImplItem, Item, Lit, Member, Pat, Stmt, Type, UnOp};

/// How many nodes a body has at most: a larger function is worth its call.
const NODES: usize = 700;

/// The functions of numbers a body calls by their names in Rust.
const OF_FLOATS: &[&str] = &[
    "abs", "sqrt", "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "ceil", "floor", "trunc",
    "round_ties_even", "is_nan", "is_finite", "is_infinite", "is_sign_negative",
];

/// Functions that are one instruction where a binding has a name for it: the smaller and the larger
/// of two numbers, with no number when one of them is none.
const KNOWN: &[(&str, &str)] = &[
    ("math_utilities::min", "min"),
    ("math_utilities::max", "max"),
    ("math_utilities::min_f32", "min"),
    ("math_utilities::max_f32", "max"),
];

/// A function of the table.
#[derive(Clone, Debug)]
pub struct PureFunction {
    pub path: String,
    pub params: Vec<(String, Shape)>,
    pub output: Shape,
    pub body: Vec<Json>,
}

impl PureFunction {
    fn to_json(&self) -> Json {
        let params = self
            .params
            .iter()
            .map(|(name, shape)| Json::Array(vec![name.as_str().into(), shape.text().into()]))
            .collect();
        Json::object()
            .with("path", &self.path)
            .with_some("params", Json::Array(params))
            .with("returns", self.output.text())
            .with("body", Json::Array(self.body.clone()))
    }
}

/// Whether the body of a function can be one of the table, by the look of it: the reader of the code
/// keeps these bodies and drops the others.
pub fn may_fit(block: &syn::Block) -> bool {
    block.stmts.len() <= 32
        && block.stmts.iter().all(|stmt| match stmt {
            Stmt::Local(local) => local
                .init
                .as_ref()
                .is_some_and(|init| init.diverge.is_none() && plain(&init.expr)),
            Stmt::Item(item) => matches!(item, Item::Const(_)),
            Stmt::Expr(expr, _) => plain(expr),
            Stmt::Macro(invocation) => ends(&invocation.mac),
        })
}

/// Whether a macro ends the function, with a failure or a refusal (`refuse!` of `ferroui_base::refusal`).
fn ends(invocation: &syn::Macro) -> bool {
    invocation.path.is_ident("panic") || is_refusal(invocation)
}

fn is_refusal(invocation: &syn::Macro) -> bool {
    invocation.path.segments.last().is_some_and(|last| last.ident == "refuse")
}

fn plain(expr: &Expr) -> bool {
    match expr {
        Expr::Lit(lit) => !matches!(lit.lit, Lit::Str(_) | Lit::ByteStr(_) | Lit::CStr(_)),
        Expr::Path(path) => path.qself.is_none(),
        Expr::Field(field) => plain(&field.base),
        Expr::Paren(inner) => plain(&inner.expr),
        Expr::Group(inner) => plain(&inner.expr),
        Expr::Reference(inner) => plain(&inner.expr),
        Expr::Unary(unary) => plain(&unary.expr),
        Expr::Cast(cast) => plain(&cast.expr),
        Expr::Binary(binary) => plain(&binary.left) && plain(&binary.right),
        Expr::Assign(assign) => plain(&assign.left) && plain(&assign.right),
        Expr::Call(call) => plain(&call.func) && call.args.iter().all(plain),
        Expr::MethodCall(call) => plain(&call.receiver) && call.args.iter().all(plain),
        Expr::Index(index) => plain(&index.expr) && plain(&index.index),
        Expr::Array(array) => array.elems.iter().all(plain),
        Expr::Tuple(tuple) => tuple.elems.iter().all(plain),
        Expr::Struct(made) => made.rest.is_none() && made.fields.iter().all(|f| plain(&f.expr)),
        Expr::Let(tested) => plain(&tested.expr),
        Expr::Return(done) => done.expr.as_deref().is_some_and(plain),
        Expr::Block(block) => block.label.is_none() && may_fit(&block.block),
        Expr::If(chosen) => {
            plain(&chosen.cond)
                && may_fit(&chosen.then_branch)
                && chosen.else_branch.as_ref().is_none_or(|(_, other)| plain(other))
        }
        Expr::Match(chosen) => {
            plain(&chosen.expr)
                && chosen.arms.iter().all(|arm| arm.guard.is_none() && plain(&arm.body))
        }
        Expr::ForLoop(each) => plain(&each.expr) && may_fit(&each.body),
        Expr::Macro(invocation) => ends(&invocation.mac),
        _ => false,
    }
}

/// Where the code of a function or a constant is.
#[derive(Clone, Copy)]
struct Source<'a> {
    krate: usize,
    module: usize,
    owner: Option<(usize, usize)>,
    code: Code<'a>,
}

#[derive(Clone, Copy)]
enum Code<'a> {
    Function(&'a syn::Signature, &'a syn::Block),
    Constant(&'a Type, &'a Expr),
}

/// The table of the functions of `values` (the structs of the C ABI) and of `by_value` (those that
/// cross by value alone, and how one with private fields is made and read) that only compute, by
/// their paths: those of `exported`, the paths of what the ABI has a function for, with those they
/// call.
pub fn read(
    workspace: &Workspace,
    values: &HashSet<String>,
    by_value: &BTreeMap<String, Option<Access>>,
    exported: &HashSet<&str>,
) -> Vec<PureFunction> {
    let mut plain: HashSet<String> = values.iter().chain(by_value.keys()).cloned().collect();
    loop {
        let mut reader = read_with(workspace, &plain, exported);
        // A field another code knows only as the ABI writes it has to be what is read here.
        let others: Vec<&String> = by_value
            .iter()
            .filter(|(path, access)| {
                plain.contains(*path)
                    && access.as_ref().is_some_and(|access| !reader.keeps_its_fields(path, access))
            })
            .map(|(path, _)| path)
            .collect();
        if others.is_empty() {
            return reader.found.into_values().flatten().collect();
        }
        drop(reader);
        for path in others {
            plain.remove(path);
        }
    }
}

fn read_with<'a>(workspace: &'a Workspace, values: &'a HashSet<String>, exported: &HashSet<&str>) -> Reader<'a> {
    let mut reader = Reader {
        workspace,
        values,
        sources: sources(workspace),
        structs: HashMap::new(),
        found: BTreeMap::new(),
    };
    for (krate, api) in workspace.crates.iter().enumerate() {
        for (index, def) in api.defs.iter().enumerate() {
            if def.kind == DefKind::Struct && values.contains(def.path()) {
                reader.structs.insert(def.path().to_string(), (krate, index));
            }
        }
    }
    let mut wanted: Vec<String> = reader
        .sources
        .iter()
        .map(|(path, _)| path)
        .filter(|path| exported.contains(path.as_str()))
        .cloned()
        .collect();
    wanted.sort();
    for path in wanted {
        reader.function(&path);
    }
    reader
}

/// The table for the summary (`pure` of the model).
pub fn to_json(functions: &[PureFunction]) -> Json {
    Json::Array(functions.iter().map(PureFunction::to_json).collect())
}

/// Every function and constant of the workspace whose code was kept.
fn sources(workspace: &Workspace) -> HashMap<String, Source<'_>> {
    let mut sources = HashMap::new();
    for (krate, api) in workspace.crates.iter().enumerate() {
        for def in &api.defs {
            let module = &api.code.modules[def.module];
            let code = match module.items.get(def.item) {
                Some(Item::Fn(function)) if def.kind == DefKind::Function => {
                    Code::Function(&function.sig, &function.block)
                }
                Some(Item::Const(constant)) if def.kind == DefKind::Const => {
                    Code::Constant(&constant.ty, &constant.expr)
                }
                _ => continue,
            };
            let source = Source {
                krate,
                module: def.module,
                owner: None,
                code,
            };
            sources.insert(def.path().to_string(), source);
        }
        for (module_index, module) in api.code.modules.iter().enumerate() {
            let file = &api.code.files[module.file];
            for item in &module.items {
                let Item::Impl(block) = item else { continue };
                if is_test_only(&block.attrs)
                    || !block.generics.params.is_empty()
                    || !cfgs_of(file, &block.attrs).is_empty()
                {
                    continue;
                }
                let Type::Path(own) = &*block.self_ty else { continue };
                let Some(Target::Def(k, d)) =
                    workspace.resolve_type_path(krate, module_index, &own.path)
                else {
                    continue;
                };
                if k != krate {
                    continue;
                }
                let path = api.defs[d].path();
                // An operator goes by the name the ABI has for it.
                let operator = match &block.trait_ {
                    None => None,
                    Some(_) => match crate::api::trait_function(block) {
                        Some(function) if function.sig.ident != "to_string" => {
                            Some(ident_name(&function.sig.ident))
                        }
                        _ => continue,
                    },
                };
                for member in &block.items {
                    let (name, code) = match member {
                        ImplItem::Fn(function)
                            if function.sig.generics.type_params().next().is_none()
                                && cfgs_of(file, &function.attrs).is_empty() =>
                        {
                            (
                                operator
                                    .clone()
                                    .unwrap_or_else(|| ident_name(&function.sig.ident)),
                                Code::Function(&function.sig, &function.block),
                            )
                        }
                        ImplItem::Const(constant) if operator.is_none() => (
                            ident_name(&constant.ident),
                            Code::Constant(&constant.ty, &constant.expr),
                        ),
                        _ => continue,
                    };
                    sources.entry(format!("{path}::{name}")).or_insert(Source {
                        krate,
                        module: module_index,
                        owner: Some((k, d)),
                        code,
                    });
                }
            }
        }
    }
    sources
}

struct Reader<'a> {
    workspace: &'a Workspace,
    values: &'a HashSet<String>,
    sources: HashMap<String, Source<'a>>,
    structs: HashMap<String, (usize, usize)>,
    /// The functions read so far; `None` for one that has no body here, or is being read.
    found: BTreeMap<String, Option<PureFunction>>,
}

impl Reader<'_> {
    /// The parameters and the result of a function that can be one of the table.
    fn function(&mut self, path: &str) -> Option<(Vec<(String, Shape)>, Shape)> {
        if let Some(known) = self.found.get(path) {
            return known.as_ref().map(|f| (f.params.clone(), f.output.clone()));
        }
        let source = *self.sources.get(path)?;
        self.found.insert(path.to_string(), None);
        let read = self.read(path, source)?;
        let known = (read.params.clone(), read.output.clone());
        self.found.insert(path.to_string(), Some(read));
        Some(known)
    }

    fn read(&mut self, path: &str, source: Source<'_>) -> Option<PureFunction> {
        let mut context = TypeContext::new(source.krate, source.module);
        context.self_def = source.owner;
        let mut writer = Writer {
            reader: self,
            context,
            names: HashSet::new(),
            locals: Vec::new(),
            output: Shape::Unit,
            nodes: 0,
        };
        let mut params = Vec::new();
        let body = match source.code {
            Code::Constant(ty, expr) => {
                writer.output = writer.shape(ty)?;
                let output = writer.output.clone();
                let (value, _) = writer.expr(expr, Some(&output))?;
                vec![node("return", [value])]
            }
            Code::Function(sig, block) => {
                if block.stmts.is_empty() || sig.asyncness.is_some() || sig.unsafety.is_some() {
                    return None;
                }
                for input in &sig.inputs {
                    let (name, shape, mutable) = match input {
                        FnArg::Receiver(receiver) => {
                            if receiver.colon_token.is_some()
                                || receiver.reference.is_some() && receiver.mutability.is_some()
                            {
                                return None;
                            }
                            let (k, d) = source.owner?;
                            let own = writer.reader.workspace.def(k, d).path().to_string();
                            // An object is a handle for a language, and what it answers may be another's.
                            if !writer.reader.values.contains(&own) {
                                return None;
                            }
                            ("self".to_string(), Shape::Struct(own), receiver.mutability.is_some())
                        }
                        FnArg::Typed(typed) => {
                            let Pat::Ident(pat) = &*typed.pat else { return None };
                            let name = ident_name(&pat.ident);
                            (name, writer.shape(&typed.ty)?, pat.mutability.is_some())
                        }
                    };
                    // What a function changes of its parameters is a local.
                    if mutable {
                        return None;
                    }
                    writer.names.insert(name.clone());
                    writer.locals.push((name.clone(), Local::Value(name.clone(), shape.clone())));
                    params.push((name, shape));
                }
                writer.output = match &sig.output {
                    syn::ReturnType::Default => return None,
                    syn::ReturnType::Type(_, ty) => writer.shape(ty)?,
                };
                writer.block(block, true)?
            }
        };
        if writer.nodes > NODES {
            return None;
        }
        let output = writer.output.clone();
        Some(PureFunction { path: path.to_string(), params, output, body })
    }

    /// Whether the fields of a struct that crosses by value are what the ABI writes for it, although they are
    /// private: each method it is read with returns the field alone, and the constructor it is made with keeps each
    /// parameter as it is, or refuses it. Any other struct may have other numbers in its fields than those that cross.
    fn keeps_its_fields(&mut self, path: &str, access: &Access) -> bool {
        let Some(fields) = self.fields(path) else { return false };
        let is_read = fields.len() == access.read.len()
            && fields.iter().zip(&access.read).all(|((field, _), method)| {
                let read = node("return", [node(".", ["self".into(), field.as_str().into()])]);
                self.body(&format!("{path}::{method}")).is_some_and(|(_, body)| body == [read])
            });
        is_read
            && self.body(&format!("{path}::{}", access.make)).is_some_and(|(params, body)| {
                let made = access.order.iter().zip(&params).map(|(&place, (param, _))| (place, param));
                let mut parts: Vec<(usize, Json)> = made
                    .map(|(place, param)| (place, Json::Array(vec![fields[place].0.as_str().into(), param.as_str().into()])))
                    .collect();
                parts.sort_by_key(|(place, _)| *place);
                let parts = std::iter::once(path.into()).chain(parts.into_iter().map(|(_, part)| part));
                let kept = node("return", [node("new", parts)]);
                body.last() == Some(&kept) && body.iter().map(returns).sum::<usize>() == 1
            })
    }

    /// The parameters and the statements of a function of the table.
    fn body(&mut self, path: &str) -> Option<(Vec<(String, Shape)>, Vec<Json>)> {
        self.function(path)?;
        self.found.get(path)?.as_ref().map(|function| (function.params.clone(), function.body.clone()))
    }

    /// The fields of a struct of the C ABI, with their shapes.
    fn fields(&self, path: &str) -> Option<Vec<(String, Shape)>> {
        let &(krate, index) = self.structs.get(path)?;
        let def = self.workspace.def(krate, index);
        let module = &self.workspace.crates[krate].code.modules[def.module];
        let Some(Item::Struct(declared)) = module.items.get(def.item) else {
            return None;
        };
        let context = TypeContext::new(krate, def.module);
        declared
            .fields
            .iter()
            .map(|field| {
                Some((ident_name(field.ident.as_ref()?), self.workspace.shape(&context, &field.ty)))
            })
            .collect()
    }

    /// Whether a struct has the trait of the standard library the compiler writes for it.
    fn derives(&self, path: &str, name: &str) -> bool {
        let Some(&(krate, index)) = self.structs.get(path) else {
            return false;
        };
        let def = self.workspace.def(krate, index);
        let module = &self.workspace.crates[krate].code.modules[def.module];
        let Some(Item::Struct(declared)) = module.items.get(def.item) else {
            return false;
        };
        let mut found = false;
        for attribute in declared.attrs.iter().filter(|a| a.path().is_ident("derive")) {
            let _ = attribute.parse_nested_meta(|meta| {
                found |= meta.path.segments.last().is_some_and(|last| last.ident == name);
                Ok(())
            });
        }
        found
    }

    /// The members of an enumeration without data, and which of them has the value 0 as the default.
    fn members(&self, path: &str) -> Option<(Vec<String>, bool)> {
        self.workspace.crates.iter().find_map(|api| {
            let def = api
                .defs
                .iter()
                .find(|def| def.kind == DefKind::Enum && def.path() == path)?;
            let Some(Item::Enum(declared)) = api.code.modules[def.module].items.get(def.item) else {
                return None;
            };
            let zero = declared.variants.first().is_some_and(|first| {
                first.discriminant.is_none() && first.attrs.iter().any(|a| a.path().is_ident("default"))
            });
            Some((declared.variants.iter().map(|v| ident_name(&v.ident)).collect(), zero))
        })
    }

    /// Whether the default of a struct is all zeros.
    fn is_zero_by_default(&self, shape: &Shape) -> bool {
        match shape {
            Shape::Prim(_) => true,
            Shape::Enum(path) => self.members(path).is_some_and(|(_, zero)| zero),
            Shape::Struct(path) => {
                self.derives(path, "Default")
                    && self
                        .fields(path)
                        .is_some_and(|fields| fields.iter().all(|(_, field)| self.is_zero_by_default(field)))
            }
            _ => false,
        }
    }

    /// Whether `==` compares a value field by field.
    fn is_compared_by_fields(&self, shape: &Shape) -> bool {
        match shape {
            Shape::Prim(_) | Shape::Enum(_) => true,
            Shape::Struct(path) => {
                self.derives(path, "PartialEq")
                    && self
                        .fields(path)
                        .is_some_and(|fields| fields.iter().all(|(_, field)| self.is_compared_by_fields(field)))
            }
            _ => false,
        }
    }
}

/// What a name stands for in the code.
#[derive(Clone)]
enum Local {
    /// A value under its name in the body.
    Value(String, Shape),
    /// The elements of a fixed array, each a local of its own.
    Array(Vec<String>, Shape),
}

struct Writer<'r, 'a> {
    reader: &'r mut Reader<'a>,
    context: TypeContext,
    /// The names of the body: each is used once, for languages where a local hides no other.
    names: HashSet<String>,
    locals: Vec<(String, Local)>,
    output: Shape,
    nodes: usize,
}

fn node(name: &str, parts: impl IntoIterator<Item = Json>) -> Json {
    Json::Array(std::iter::once(Json::from(name)).chain(parts).collect())
}

/// How many of the statements in a statement return something.
fn returns(statement: &Json) -> usize {
    let Json::Array(parts) = statement else { return 0 };
    usize::from(parts.first() == Some(&Json::from("return"))) + parts.iter().map(returns).sum::<usize>()
}

fn is_float(shape: &Shape) -> bool {
    matches!(shape, Shape::Prim("f64" | "f32"))
}

/// The integers that other languages compute with as they are: a smaller one becomes an `i32` there.
fn is_integer(shape: &Shape) -> bool {
    matches!(shape, Shape::Prim("i32" | "u32" | "i64" | "u64"))
}

fn operator(op: &BinOp) -> Option<(&'static str, bool)> {
    Some(match op {
        BinOp::Add(_) => ("+", false),
        BinOp::Sub(_) => ("-", false),
        BinOp::Mul(_) => ("*", false),
        BinOp::Div(_) => ("/", false),
        BinOp::Rem(_) => ("%", false),
        BinOp::BitAnd(_) => ("&", false),
        BinOp::BitOr(_) => ("|", false),
        BinOp::BitXor(_) => ("^", false),
        BinOp::AddAssign(_) => ("+", true),
        BinOp::SubAssign(_) => ("-", true),
        BinOp::MulAssign(_) => ("*", true),
        BinOp::DivAssign(_) => ("/", true),
        BinOp::And(_) => ("&&", false),
        BinOp::Or(_) => ("||", false),
        BinOp::Eq(_) => ("==", false),
        BinOp::Ne(_) => ("!=", false),
        BinOp::Lt(_) => ("<", false),
        BinOp::Le(_) => ("<=", false),
        BinOp::Gt(_) => (">", false),
        BinOp::Ge(_) => (">=", false),
        _ => return None,
    })
}

/// The one expression a block is, if it is one.
fn only(block: &syn::Block) -> Option<&Expr> {
    match block.stmts.as_slice() {
        [Stmt::Expr(expr, None)] => Some(expr),
        _ => None,
    }
}

/// An expression without its parentheses, references and `*`.
fn bare(expr: &Expr) -> &Expr {
    match expr {
        Expr::Paren(inner) => bare(&inner.expr),
        Expr::Group(inner) => bare(&inner.expr),
        Expr::Reference(inner) => bare(&inner.expr),
        Expr::Unary(unary) if matches!(unary.op, UnOp::Deref(_)) => bare(&unary.expr),
        other => other,
    }
}

/// The name of an option's value: `Some(name)`.
fn some_name(pat: &Pat) -> Option<String> {
    match pat {
        Pat::TupleStruct(tuple) if tuple.path.is_ident("Some") => match tuple.elems.first()? {
            Pat::Ident(name) if tuple.elems.len() == 1 => Some(ident_name(&name.ident)),
            _ => None,
        },
        _ => None,
    }
}

impl Writer<'_, '_> {
    fn shape(&self, ty: &Type) -> Option<Shape> {
        let shape = self.reader.workspace.shape(&self.context, ty);
        let shape = match shape {
            Shape::Ref { mutable: false, inner } => *inner,
            other => other,
        };
        self.fits(&shape).then_some(shape)
    }

    fn fits(&self, shape: &Shape) -> bool {
        match shape {
            Shape::Prim(name) => !matches!(*name, "char" | "i128" | "u128" | "isize" | "usize"),
            Shape::Enum(_) => true,
            Shape::Struct(path) => self.reader.values.contains(path),
            Shape::Option(inner) => !matches!(**inner, Shape::Option(_)) && self.fits(inner),
            Shape::Tuple(items) => items.iter().all(|item| self.fits(item)),
            _ => false,
        }
    }

    /// A name no other local of the body has.
    fn fresh(&mut self, name: &str) -> String {
        let mut unique = name.to_string();
        let mut number = 2;
        while !self.names.insert(unique.clone()) {
            unique = format!("{name}_{number}");
            number += 1;
        }
        unique
    }

    fn bind(&mut self, name: &str, shape: &Shape) -> String {
        let unique = self.fresh(name);
        self.locals.push((name.to_string(), Local::Value(unique.clone(), shape.clone())));
        unique
    }

    fn local(&self, name: &str) -> Option<&Local> {
        self.locals.iter().rev().find(|(known, _)| known == name).map(|(_, local)| local)
    }

    /// The place an assignment changes: a local, or an element of an array.
    fn place(&self, expr: &Expr) -> Option<(String, Shape)> {
        match bare(expr) {
            Expr::Path(path) => match self.local(&path.path.get_ident()?.to_string())? {
                Local::Value(name, shape) => Some((name.clone(), shape.clone())),
                Local::Array(..) => None,
            },
            Expr::Index(index) => self.element(index),
            _ => None,
        }
    }

    fn element(&self, index: &syn::ExprIndex) -> Option<(String, Shape)> {
        let Expr::Path(path) = bare(&index.expr) else { return None };
        let Expr::Lit(syn::ExprLit { lit: Lit::Int(at), .. }) = &*index.index else { return None };
        match self.local(&path.path.get_ident()?.to_string())? {
            Local::Array(names, shape) => {
                Some((names.get(at.base10_parse::<usize>().ok()?)?.clone(), shape.clone()))
            }
            Local::Value(..) => None,
        }
    }

    // ---- statements ------------------------------------------------------------------------------

    /// The statements of a block; with `returns` its value is the result of the function.
    fn block(&mut self, block: &syn::Block, returns: bool) -> Option<Vec<Json>> {
        let scope = self.locals.len();
        let mut out = Vec::new();
        for (index, stmt) in block.stmts.iter().enumerate() {
            let last = index + 1 == block.stmts.len();
            match stmt {
                Stmt::Local(local) => {
                    let init = local.init.as_ref()?;
                    let (pat, ty) = match &local.pat {
                        Pat::Type(typed) => (&*typed.pat, Some(self.shape(&typed.ty)?)),
                        other => (other, None),
                    };
                    self.declare(pat, ty.as_ref(), &init.expr, &mut out)?;
                }
                Stmt::Item(Item::Const(constant)) => {
                    let shape = self.shape(&constant.ty)?;
                    let (value, _) = self.expr(&constant.expr, Some(&shape))?;
                    let name = self.bind(&ident_name(&constant.ident), &shape);
                    out.push(node("let", [name.into(), value]));
                }
                Stmt::Item(_) => return None,
                Stmt::Expr(expr, end) if last && returns && (end.is_none() || matches!(expr, Expr::Return(_))) => {
                    self.result(expr, &mut out)?;
                }
                Stmt::Expr(expr, _) => self.statement(expr, &mut out)?,
                Stmt::Macro(invocation) => out.push(self.failure(&invocation.mac)?),
            }
        }
        self.locals.truncate(scope);
        Some(out)
    }

    fn declare(&mut self, pat: &Pat, ty: Option<&Shape>, value: &Expr, out: &mut Vec<Json>) -> Option<()> {
        match (pat, bare(value)) {
            (Pat::Ident(name), Expr::Array(array)) => {
                let mut names = Vec::new();
                let mut shape = None;
                let own = ident_name(&name.ident);
                for element in &array.elems {
                    let (value, of) = self.expr(element, shape.as_ref())?;
                    let unique = self.fresh(&own);
                    out.push(node("let", [unique.as_str().into(), value]));
                    names.push(unique);
                    shape = Some(of);
                }
                self.locals.push((own, Local::Array(names, shape?)));
            }
            (Pat::Ident(name), _) if name.by_ref.is_none() && name.subpat.is_none() => {
                let (value, shape) = self.expr(value, ty)?;
                let name = self.bind(&ident_name(&name.ident), &shape);
                out.push(node("let", [name.into(), value]));
            }
            (Pat::Tuple(names), Expr::Tuple(values)) if names.elems.len() == values.elems.len() => {
                let mut read = Vec::new();
                for (name, value) in names.elems.iter().zip(&values.elems) {
                    let Pat::Ident(name) = name else { return None };
                    read.push((ident_name(&name.ident), self.expr(value, None)?));
                }
                for (name, (value, shape)) in read {
                    let name = self.bind(&name, &shape);
                    out.push(node("let", [name.into(), value]));
                }
            }
            _ => return None,
        }
        Some(())
    }

    fn failure(&mut self, invocation: &syn::Macro) -> Option<Json> {
        if is_refusal(invocation) {
            // One that goes on with a value is not the end of the function.
            let back = |input: syn::parse::ParseStream| -> syn::Result<Expr> {
                input.parse::<syn::Ident>()?;
                input.parse::<syn::Token![,]>()?;
                let back = input.parse::<Expr>()?;
                input.parse::<proc_macro2::TokenStream>()?;
                Ok(back)
            };
            return matches!(invocation.parse_body_with(back), Ok(Expr::Return(_))).then(|| node("refuse", []));
        }
        if !invocation.path.is_ident("panic") {
            return None;
        }
        let text: syn::LitStr = invocation.parse_body().ok()?;
        let text = text.value();
        (!text.contains('{')).then(|| node("fail", [text.into()]))
    }

    fn statement(&mut self, expr: &Expr, out: &mut Vec<Json>) -> Option<()> {
        match expr {
            Expr::Return(done) => self.result(done.expr.as_deref()?, out),
            Expr::Block(block) => {
                out.extend(self.block(&block.block, false)?);
                Some(())
            }
            Expr::Assign(assign) => {
                if let Expr::Field(field) = bare(&assign.left) {
                    // A field that changes makes another struct of the same other fields.
                    let (name, shape) = self.place(&field.base)?;
                    let Shape::Struct(path) = &shape else { return None };
                    let Member::Named(changed) = &field.member else { return None };
                    let changed = ident_name(changed);
                    let fields = self.reader.fields(path)?;
                    let (_, of) = fields.iter().find(|(field, _)| *field == changed)?;
                    let (value, _) = self.expr(&assign.right, Some(of))?;
                    let parts = fields.iter().map(|(field, _)| {
                        let part = if *field == changed {
                            value.clone()
                        } else {
                            node(".", [name.as_str().into(), field.as_str().into()])
                        };
                        Json::Array(vec![field.as_str().into(), part])
                    });
                    let made = node("new", std::iter::once(path.as_str().into()).chain(parts));
                    out.push(node("set", [name.as_str().into(), made]));
                    return Some(());
                }
                let (name, shape) = self.place(&assign.left)?;
                let (value, _) = self.expr(&assign.right, Some(&shape))?;
                out.push(node("set", [name.into(), value]));
                Some(())
            }
            Expr::Binary(binary) => {
                let (op, true) = operator(&binary.op)? else { return None };
                let (name, shape) = self.place(&binary.left)?;
                let right = self.expr(&binary.right, Some(&shape))?;
                let (value, made) = self.binary(op, (name.as_str().into(), shape.clone()), right)?;
                if made != shape {
                    return None;
                }
                out.push(node("set", [name.into(), value]));
                Some(())
            }
            Expr::If(_) | Expr::Match(_) => self.choice(expr, false, out),
            Expr::ForLoop(each) => {
                let (Pat::Ident(name), Expr::Path(path)) = (&*each.pat, bare(&each.expr)) else {
                    return None;
                };
                let Local::Array(names, shape) = self.local(&path.path.get_ident()?.to_string())?.clone() else {
                    return None;
                };
                // A fixed array has few elements: the statements for each of them.
                for element in names {
                    let scope = self.locals.len();
                    self.locals.push((ident_name(&name.ident), Local::Value(element, shape.clone())));
                    out.extend(self.block(&each.body, false)?);
                    self.locals.truncate(scope);
                }
                Some(())
            }
            Expr::Macro(invocation) => {
                out.push(self.failure(&invocation.mac)?);
                Some(())
            }
            _ => None,
        }
    }

    /// The result of the function: an expression, or the statements of a choice that end with one.
    fn result(&mut self, expr: &Expr, out: &mut Vec<Json>) -> Option<()> {
        match expr {
            Expr::Return(done) => return self.result(done.expr.as_deref()?, out),
            Expr::Block(block) => {
                out.extend(self.block(&block.block, true)?);
                return Some(());
            }
            Expr::Macro(invocation) => {
                out.push(self.failure(&invocation.mac)?);
                return Some(());
            }
            Expr::If(_) | Expr::Match(_) if !self.is_simple(expr) => return self.choice(expr, true, out),
            _ => {}
        }
        let output = self.output.clone();
        let (value, shape) = self.expr(expr, Some(&output))?;
        if shape != output {
            return None;
        }
        out.push(node("return", [value]));
        Some(())
    }

    /// Whether a choice is one between expressions.
    fn is_simple(&self, expr: &Expr) -> bool {
        match expr {
            Expr::If(chosen) => {
                !matches!(&*chosen.cond, Expr::Let(_))
                    && only(&chosen.then_branch).is_some_and(|then| self.is_simple(then))
                    && chosen.else_branch.as_ref().is_some_and(|(_, other)| match &**other {
                        Expr::Block(block) => only(&block.block).is_some_and(|other| self.is_simple(other)),
                        other => self.is_simple(other),
                    })
            }
            Expr::Match(_) | Expr::Block(_) | Expr::Return(_) | Expr::Macro(_) => false,
            _ => true,
        }
    }

    fn side(&mut self, expr: &Expr, returns: bool) -> Option<Vec<Json>> {
        let mut out = Vec::new();
        let scope = self.locals.len();
        match expr {
            Expr::Block(block) => out = self.block(&block.block, returns)?,
            other if returns => self.result(other, &mut out)?,
            other => self.statement(other, &mut out)?,
        }
        self.locals.truncate(scope);
        Some(out)
    }

    /// `if`, `if let Some(name)`, and a `match` of an option or an enumeration.
    fn choice(&mut self, expr: &Expr, returns: bool, out: &mut Vec<Json>) -> Option<()> {
        match expr {
            Expr::If(chosen) => {
                if returns && chosen.else_branch.is_none() {
                    return None;
                }
                if let Expr::Let(tested) = &*chosen.cond {
                    let name = some_name(&tested.pat)?;
                    let (value, shape) = self.expr(&tested.expr, None)?;
                    let Shape::Option(inner) = shape else { return None };
                    let scope = self.locals.len();
                    let unique = self.bind(&name, &inner);
                    let then = self.block(&chosen.then_branch, returns)?;
                    self.locals.truncate(scope);
                    let other = match &chosen.else_branch {
                        Some((_, other)) => self.side(other, returns)?,
                        None => Vec::new(),
                    };
                    out.push(node("match", [value, unique.into(), Json::Array(then), Json::Array(other)]));
                    return Some(());
                }
                let (test, _) = self.expr(&chosen.cond, Some(&Shape::Prim("bool")))?;
                let then = Json::Array(self.block(&chosen.then_branch, returns)?);
                out.push(match &chosen.else_branch {
                    Some((_, other)) => {
                        let other = Json::Array(self.side(other, returns)?);
                        node("if", [test, then, other])
                    }
                    None => node("if", [test, then]),
                });
                Some(())
            }
            Expr::Match(chosen) => {
                let (value, shape) = self.expr(&chosen.expr, None)?;
                if let Shape::Option(inner) = shape {
                    let some = chosen.arms.iter().find(|arm| some_name(&arm.pat).is_some())?;
                    let none = chosen.arms.iter().find(|arm| some_name(&arm.pat).is_none())?;
                    if chosen.arms.len() != 2 {
                        return None;
                    }
                    let scope = self.locals.len();
                    let unique = self.bind(&some_name(&some.pat)?, &inner);
                    let then = self.side(&some.body, returns)?;
                    self.locals.truncate(scope);
                    let other = self.side(&none.body, returns)?;
                    out.push(node("match", [value, unique.into(), Json::Array(then), Json::Array(other)]));
                    return Some(());
                }
                let Shape::Enum(path) = shape else { return None };
                // One `if` for each arm; the last one is what is left.
                let mut sides = Vec::new();
                for (index, arm) in chosen.arms.iter().enumerate() {
                    let test = if index + 1 == chosen.arms.len() {
                        None
                    } else {
                        Some(self.is_one_of(&value, &path, &arm.pat)?)
                    };
                    sides.push((test, self.side(&arm.body, returns)?));
                }
                let (_, mut rest) = sides.pop()?;
                for (test, side) in sides.into_iter().rev() {
                    rest = vec![node("if", [test?, Json::Array(side), Json::Array(rest)])];
                }
                out.extend(rest);
                Some(())
            }
            _ => None,
        }
    }

    /// The test whether an enumeration has one of the members a pattern names.
    fn is_one_of(&mut self, value: &Json, path: &str, pat: &Pat) -> Option<Json> {
        match pat {
            Pat::Or(cases) => {
                let mut tests = Vec::new();
                for case in &cases.cases {
                    tests.push(self.is_one_of(value, path, case)?);
                }
                tests.into_iter().reduce(|all, test| node("||", [all, test]))
            }
            Pat::Path(member) => {
                let name = ident_name(&member.path.segments.last()?.ident);
                self.reader.members(path)?.0.contains(&name).then(|| {
                    node("==", [value.clone(), node("enum", [path.into(), name.into()])])
                })
            }
            _ => None,
        }
    }

    // ---- expressions -----------------------------------------------------------------------------

    fn expr(&mut self, expr: &Expr, want: Option<&Shape>) -> Option<(Json, Shape)> {
        self.nodes += 1;
        match expr {
            Expr::Paren(inner) => self.expr(&inner.expr, want),
            Expr::Group(inner) => self.expr(&inner.expr, want),
            Expr::Reference(inner) if inner.mutability.is_none() => self.expr(&inner.expr, want),
            Expr::Lit(lit) => self.literal(&lit.lit, want),
            Expr::Path(path) => self.path(&path.path, want),
            Expr::Index(index) => {
                let (name, shape) = self.element(index)?;
                Some((name.into(), shape))
            }
            Expr::Field(field) => {
                let (base, shape) = self.expr(&field.base, None)?;
                let (Shape::Struct(path), Member::Named(name)) = (&shape, &field.member) else {
                    return None;
                };
                let name = ident_name(name);
                let (_, of) = self.reader.fields(path)?.into_iter().find(|(field, _)| *field == name)?;
                Some((node(".", [base, name.into()]), of))
            }
            Expr::Unary(unary) => match unary.op {
                UnOp::Deref(_) => self.expr(&unary.expr, want),
                UnOp::Not(_) => {
                    let (value, shape) = self.expr(&unary.expr, want)?;
                    (shape == Shape::Prim("bool")).then(|| (node("!", [value]), shape))
                }
                UnOp::Neg(_) => {
                    let (value, shape) = self.expr(&unary.expr, want)?;
                    match &shape {
                        Shape::Prim("f64" | "f32" | "i32" | "i64") => Some((node("neg", [value]), shape)),
                        Shape::Struct(path) => {
                            let called = format!("{path}::operator_neg");
                            self.call(&called, vec![(value, shape.clone())])
                        }
                        _ => None,
                    }
                }
                _ => None,
            },
            Expr::Cast(cast) => {
                let to = self.shape(&cast.ty)?;
                let (value, from) = self.expr(&cast.expr, None)?;
                let Shape::Prim(name) = to else { return None };
                // The conversions that other languages have too. A number that does not fit is the
                // caller's: the values of a layout are far from the ends of an `i32`.
                let same = match (&from, name) {
                    (Shape::Prim("bool"), _) => false,
                    (Shape::Prim(_) | Shape::Enum(_), "f64" | "f32" | "i32" | "i64") => true,
                    (from, "u32" | "u64") => !is_float(from),
                    _ => false,
                };
                same.then(|| (node("as", [name.into(), value]), to.clone()))
            }
            Expr::Binary(binary) => {
                let (op, false) = operator(&binary.op)? else { return None };
                // A number that is written has the type of the other side.
                let number = |expr: &Expr| matches!(bare(expr), Expr::Lit(_)) || matches!(bare(expr), Expr::Unary(u) if matches!(&*u.expr, Expr::Lit(_)));
                let (left, right) = if number(&binary.left) && !number(&binary.right) {
                    let right = self.expr(&binary.right, None)?;
                    (self.expr(&binary.left, Some(&right.1))?, right)
                } else {
                    let left = self.expr(&binary.left, None)?;
                    let right = self.expr(&binary.right, Some(&left.1))?;
                    (left, right)
                };
                self.binary(op, left, right)
            }
            Expr::If(chosen) if self.is_simple(expr) => {
                let (test, _) = self.expr(&chosen.cond, Some(&Shape::Prim("bool")))?;
                let (then, shape) = self.expr(only(&chosen.then_branch)?, want)?;
                let (_, other) = chosen.else_branch.as_ref()?;
                let other = match &**other {
                    Expr::Block(block) => only(&block.block)?,
                    other => other,
                };
                let (other, second) = self.expr(other, Some(&shape))?;
                (shape == second).then(|| (node("?", [test, then, other]), shape))
            }
            Expr::Struct(made) => {
                let Some(Target::Def(k, d)) = self.target(&made.path) else { return None };
                let path = self.reader.workspace.def(k, d).path().to_string();
                let fields = self.reader.fields(&path)?;
                let mut parts = vec![Json::from(path.as_str())];
                for (name, shape) in &fields {
                    let given = made.fields.iter().find(|field| {
                        matches!(&field.member, Member::Named(member) if ident_name(member) == *name)
                    })?;
                    let (value, of) = self.expr(&given.expr, Some(shape))?;
                    if of != *shape {
                        return None;
                    }
                    parts.push(Json::Array(vec![name.as_str().into(), value]));
                }
                Some((node("new", parts), Shape::Struct(path)))
            }
            Expr::Tuple(tuple) => {
                let wanted = match want {
                    Some(Shape::Tuple(items)) if items.len() == tuple.elems.len() => Some(items.clone()),
                    _ => None,
                };
                let (mut parts, mut shapes) = (Vec::new(), Vec::new());
                for (index, element) in tuple.elems.iter().enumerate() {
                    let (value, shape) = self.expr(element, wanted.as_ref().map(|items| &items[index]))?;
                    parts.push(value);
                    shapes.push(shape);
                }
                Some((node("tuple", parts), Shape::Tuple(shapes)))
            }
            Expr::Call(call) => {
                let Expr::Path(function) = bare(&call.func) else { return None };
                if function.path.is_ident("Some") {
                    let inner = match want {
                        Some(Shape::Option(inner)) => Some((**inner).clone()),
                        _ => None,
                    };
                    let (value, shape) = self.expr(call.args.first()?, inner.as_ref())?;
                    return Some((node("some", [value]), Shape::Option(Box::new(shape))));
                }
                let path = self.member_path(&function.path, want)?;
                if call.args.is_empty() {
                    if let Some(owner) = path.strip_suffix("::default") {
                        return self.zeros(owner);
                    }
                }
                self.arguments(&path, None, call.args.iter())
            }
            Expr::MethodCall(call) => {
                let name = ident_name(&call.method);
                let (receiver, shape) = self.expr(&call.receiver, None)?;
                match &shape {
                    Shape::Struct(_) if name == "clone" && call.args.is_empty() => Some((receiver, shape)),
                    Shape::Struct(path) => {
                        self.arguments(&format!("{path}::{name}"), Some((receiver, shape.clone())), call.args.iter())
                    }
                    Shape::Option(_) if call.args.is_empty() && name == "is_some" => {
                        Some((node("is_some", [receiver]), Shape::Prim("bool")))
                    }
                    Shape::Option(_) if call.args.is_empty() && name == "is_none" => {
                        Some((node("!", [node("is_some", [receiver])]), Shape::Prim("bool")))
                    }
                    Shape::Prim(_) => {
                        let mut parts = vec![receiver];
                        for argument in &call.args {
                            let (value, of) = self.expr(argument, Some(&shape))?;
                            if of != shape {
                                return None;
                            }
                            parts.push(value);
                        }
                        self.of_numbers(&name, parts, shape)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn of_numbers(&mut self, name: &str, parts: Vec<Json>, shape: Shape) -> Option<(Json, Shape)> {
        if is_float(&shape) {
            if !OF_FLOATS.contains(&name) {
                return None;
            }
            let output = if name.starts_with("is_") { Shape::Prim("bool") } else { shape };
            return Some((node(name, parts), output));
        }
        if !is_integer(&shape) {
            return None;
        }
        let name = match (name, parts.len()) {
            ("wrapping_add", 2) => "+",
            ("wrapping_sub", 2) => "-",
            ("wrapping_mul", 2) => "*",
            ("wrapping_neg", 1) => "neg",
            ("min", 2) => "min",
            ("max", 2) => "max",
            _ => return None,
        };
        Some((node(name, parts), shape))
    }

    fn binary(&mut self, op: &str, left: (Json, Shape), right: (Json, Shape)) -> Option<(Json, Shape)> {
        let boolean = Shape::Prim("bool");
        match op {
            "&&" | "||" => (left.1 == boolean && right.1 == boolean).then(|| (node(op, [left.0, right.0]), boolean)),
            "==" | "!=" | "<" | "<=" | ">" | ">=" => {
                let compared = left.1 == right.1
                    && match &left.1 {
                        Shape::Prim(_) => true,
                        shape => matches!(op, "==" | "!=") && self.reader.is_compared_by_fields(shape),
                    };
                compared.then(|| (node(op, [left.0, right.0]), boolean))
            }
            _ => match (&left.1, &right.1) {
                (Shape::Prim(_), Shape::Prim(_)) => {
                    let bits = matches!(op, "&" | "|" | "^");
                    let fits = left.1 == right.1 && (is_integer(&left.1) || is_float(&left.1) && !bits);
                    fits.then(|| (node(op, [left.0, right.0]), left.1))
                }
                (Shape::Struct(own), other) => {
                    let name = match op {
                        "+" => "add",
                        "-" => "sub",
                        "*" => "mul",
                        "/" => "div",
                        _ => return None,
                    };
                    let suffix = match other {
                        same if *same == left.1 => String::new(),
                        Shape::Struct(path) => {
                            format!("_{}", crate::shims::snake(path.rsplit("::").next()?))
                        }
                        Shape::Prim(name) => format!("_{name}"),
                        _ => return None,
                    };
                    self.call(&format!("{own}::operator_{name}{suffix}"), vec![left, right])
                }
                _ => None,
            },
        }
    }

    fn literal(&mut self, lit: &Lit, want: Option<&Shape>) -> Option<(Json, Shape)> {
        match lit {
            Lit::Bool(value) => Some((Json::Bool(value.value), Shape::Prim("bool"))),
            Lit::Float(value) => {
                let single = value.suffix() == "f32" || value.suffix().is_empty() && want == Some(&Shape::Prim("f32"));
                let name = if single { "f32" } else { "f64" };
                Some((node(name, [value.base10_digits().into()]), Shape::Prim(name)))
            }
            Lit::Int(value) => {
                let shape = match (value.suffix(), want) {
                    ("", Some(Shape::Prim(name))) if !is_float(&Shape::Prim(name)) && *name != "bool" => Shape::Prim(name),
                    ("" | "i32", _) => Shape::Prim("i32"),
                    ("f64", _) => Shape::Prim("f64"),
                    ("u32", _) => Shape::Prim("u32"),
                    ("i64", _) => Shape::Prim("i64"),
                    ("u64", _) => Shape::Prim("u64"),
                    ("u8", _) => Shape::Prim("u8"),
                    _ => return None,
                };
                let Shape::Prim(name) = shape else { return None };
                if name == "i32" {
                    return Some((Json::Int(value.base10_parse().ok()?), shape));
                }
                Some((node(name, [value.base10_digits().into()]), shape))
            }
            _ => None,
        }
    }

    fn target(&self, path: &syn::Path) -> Option<Target> {
        if path.is_ident("Self") {
            return self.context.self_def.map(|(k, d)| Target::Def(k, d));
        }
        self.reader.workspace.resolve_type_path(self.context.krate, self.context.module, path)
    }

    /// The path of a function, a constant or a member that is written as `Type::name`,
    /// `module::name` or `name`.
    fn member_path(&self, path: &syn::Path, want: Option<&Shape>) -> Option<String> {
        let last = ident_name(&path.segments.last()?.ident);
        if path.segments.len() == 1 {
            return match self.target(path)? {
                Target::Def(k, d) => Some(self.reader.workspace.def(k, d).path().to_string()),
                _ => None,
            };
        }
        let mut owner = path.clone();
        owner.segments.pop();
        if let Some(pair) = owner.segments.pop() {
            owner.segments.push(pair.into_value());
        }
        if owner.is_ident("Default") {
            return match want? {
                Shape::Struct(path) => Some(format!("{path}::{last}")),
                _ => None,
            };
        }
        match self.target(&owner)? {
            Target::Def(k, d) => Some(format!("{}::{last}", self.reader.workspace.def(k, d).path())),
            Target::Module(..) => match self.target(path)? {
                Target::Def(k, d) => Some(self.reader.workspace.def(k, d).path().to_string()),
                _ => None,
            },
            Target::Std(_) => None,
        }
    }

    fn path(&mut self, path: &syn::Path, want: Option<&Shape>) -> Option<(Json, Shape)> {
        if let Some(name) = path.get_ident() {
            if let Some(local) = self.local(&name.to_string()) {
                return match local {
                    Local::Value(name, shape) => Some((name.as_str().into(), shape.clone())),
                    Local::Array(..) => None,
                };
            }
            if name == "None" {
                return match want {
                    Some(shape @ Shape::Option(_)) => Some((node("none", []), shape.clone())),
                    _ => None,
                };
            }
        }
        // The constants of the numbers.
        let words: Vec<String> = path.segments.iter().map(|segment| ident_name(&segment.ident)).collect();
        if let [.., number @ ("f64" | "f32"), name] = words.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            let name = match *name {
                "INFINITY" => "inf",
                "NEG_INFINITY" => "-inf",
                "NAN" => "nan",
                "MAX" => "max",
                "MIN" => "min",
                "EPSILON" if *number == "f64" => "2.220446049250313e-16",
                "EPSILON" => "1.1920929e-7",
                _ => return None,
            };
            let number = if *number == "f64" { "f64" } else { "f32" };
            return Some((node(number, [name.into()]), Shape::Prim(number)));
        }
        if words.ends_with(&["f64".into(), "consts".into(), "PI".into()]) {
            return Some((node("f64", ["3.141592653589793".into()]), Shape::Prim("f64")));
        }
        let member = self.member_path(path, want)?;
        if let Some((owner, name)) = member.rsplit_once("::") {
            if let Some((members, _)) = self.reader.members(owner) {
                return members.iter().any(|known| known == name).then(|| {
                    (node("enum", [owner.into(), name.into()]), Shape::Enum(owner.to_string()))
                });
            }
        }
        if !matches!(self.reader.sources.get(&member)?.code, Code::Constant(..)) {
            return None;
        }
        self.call(&member, Vec::new())
    }

    fn zeros(&mut self, path: &str) -> Option<(Json, Shape)> {
        let shape = Shape::Struct(path.to_string());
        self.reader.is_zero_by_default(&shape).then(|| (node("default", [path.into()]), shape))
    }

    fn arguments<'e>(
        &mut self,
        path: &str,
        receiver: Option<(Json, Shape)>,
        arguments: impl Iterator<Item = &'e Expr>,
    ) -> Option<(Json, Shape)> {
        let (params, _) = match KNOWN.iter().any(|(known, _)| path.ends_with(known)) {
            true => {
                let number = if path.ends_with("_f32") { "f32" } else { "f64" };
                let side = |name: &str| (name.to_string(), Shape::Prim(number));
                (vec![side("a"), side("b")], Shape::Prim(number))
            }
            false => self.reader.function(path)?,
        };
        let mut values: Vec<(Json, Shape)> = receiver.into_iter().collect();
        for argument in arguments {
            let (_, want) = params.get(values.len())?;
            let value = self.expr(argument, Some(want))?;
            values.push(value);
        }
        self.call(path, values)
    }

    fn call(&mut self, path: &str, arguments: Vec<(Json, Shape)>) -> Option<(Json, Shape)> {
        if let Some((_, name)) = KNOWN.iter().find(|(known, _)| path.ends_with(known)) {
            let shape = arguments.first()?.1.clone();
            return Some((node(name, arguments.into_iter().map(|(value, _)| value)), shape));
        }
        let (params, output) = self.reader.function(path)?;
        if params.len() != arguments.len()
            || params.iter().zip(&arguments).any(|((_, want), (_, given))| want != given)
        {
            return None;
        }
        let parts = std::iter::once(path.into()).chain(arguments.into_iter().map(|(value, _)| value));
        Some((node("call", parts), output))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fits(code: &str) -> bool {
        may_fit(&syn::parse_str(code).expect("a block"))
    }

    #[test]
    fn a_body_of_numbers_is_kept() {
        assert!(fits("{ self.x + self.width }"));
        assert!(fits("{ let d = a.x - b.x; if d < 0.0 { return None; } Some(d.sqrt()) }"));
        assert!(fits("{ for p in points { if p.x < left { left = p.x; } } left }"));
    }

    #[test]
    fn text_closures_and_open_loops_are_not() {
        assert!(!fits("{ \"text\" }"));
        assert!(!fits("{ items.iter().map(|item| item.x) }"));
        assert!(!fits("{ while x > 0.0 { x -= 1.0; } x }"));
        assert!(!fits("{ write!(f, \"{}\", self.x) }"));
    }

    /// The table of a crate that has nothing but `code`, whose struct `Length` crosses by value.
    fn table(name: &str, code: &str) -> Vec<(String, String)> {
        let dir = std::env::temp_dir().join(format!("ferroui-capi-gen-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let lib = dir.join("lib.rs");
        std::fs::write(&lib, code).expect("a file");
        let info = crate::workspace::CrateInfo {
            package: "of-a-test".to_string(),
            ident: "of_a_test".to_string(),
            dir: String::new(),
            lib: Some(lib),
            features: Vec::new(),
            skipped: None,
        };
        let workspace = Workspace::load(&[info]);
        std::fs::remove_dir_all(&dir).expect("the folder of this test");
        let access = Access { make: "new".to_string(), order: vec![1, 0], read: vec!["unit".to_string(), "value".to_string()] };
        let by_value = BTreeMap::from([("of_a_test::Length".to_string(), Some(access))]);
        let names = ["new", "unit", "value", "is_star", "from_pixels"].map(|name| format!("of_a_test::Length::{name}"));
        let exported = names.iter().map(String::as_str).collect();
        let functions = read(&workspace, &HashSet::new(), &by_value, &exported);
        functions.iter().map(|f| (f.path["of_a_test::Length::".len()..].to_string(), Json::Array(f.body.clone()).compact())).collect()
    }

    const LENGTH: &str = "
        #[derive(Clone, Copy, PartialEq)]
        pub enum Unit { Auto, Pixel, Star }
        #[derive(Clone, Copy)]
        pub struct Length { unit_: Unit, value: f64 }
        impl Length {
            pub fn new(value: f64, unit_: Unit) -> Self {
                if value < 0.0 { ferroui_base::refuse!(Argument, return Self { unit_, value: 0.0 }, \"Invalid value\"); }
                Self { unit_, value }
            }
            pub fn from_pixels(value: f64) -> Self { Self::new(value, Unit::Pixel) }
            pub fn unit(&self) -> Unit { self.unit_ }
            pub fn value(&self) -> f64 { self.value }
            pub fn is_star(&self) -> bool { self.unit_ == Unit::Star }
        }";

    #[test]
    fn a_struct_that_crosses_by_value_has_bodies_although_its_fields_are_private() {
        let found = table("plain", LENGTH);
        let of = |name: &str| found.iter().find(|(path, _)| path == name).map(|(_, body)| body.as_str());
        assert_eq!(of("is_star"), Some(r#"[["return",["==",[".","self","unit_"],["enum","of_a_test::Unit","Star"]]]]"#));
        assert_eq!(
            of("new"),
            Some(r#"[["if",["<","value",["f64","0.0"]],[["refuse"]]],["return",["new","of_a_test::Length",["unit_","unit_"],["value","value"]]]]"#),
        );
        assert_eq!(found.len(), 5);
    }

    #[test]
    fn a_struct_whose_fields_are_not_what_crosses_has_none() {
        for (name, from, to) in [
            ("read", "-> f64 { self.value }", "-> f64 { self.value * 2.0 }"),
            ("made", "Self { unit_, value }\n", "Self { unit_, value: value * 0.5 }\n"),
            ("chosen", "if value < 0.0 { ferroui_base::refuse!(Argument, return Self { unit_, value: 0.0 }, \"Invalid value\"); }", "if value < 0.0 { return Self { unit_, value: 0.0 }; }"),
        ] {
            assert_eq!(LENGTH.matches(from).count(), 1, "{name}");
            assert!(table(name, &LENGTH.replace(from, to)).is_empty(), "{name}");
        }
    }

    #[test]
    fn a_refusal_that_goes_on_is_no_end() {
        let on = LENGTH.replace("return Self { unit_, value: 0.0 }", "()");
        assert!(table("goes-on", &on).is_empty());
    }
}
