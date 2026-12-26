//! The items of the API of a crate, each with its signature or its fields, and what the C ABI
//! does with it: generated, covered by the generic calls, exportable (the generator has a form
//! for it), pending (a form is planned) or excluded (it cannot cross a C boundary), with the
//! reason.

use crate::api::{
    doc_and_cfg, member_attrs, member_is_pub, member_sig, trait_members, DefKind, MemberKind,
    Receiver, Signature, Workspace,
};
use crate::code::{ident_name, is_hidden, plain_text};
use crate::json::Json;
use crate::shape::{ClassUse, Shape};
use std::collections::{HashMap, HashSet};
use syn::{Fields, Item, Visibility};

/// The crates whose classes the generic calls know (format 1 of the model: classes, properties,
/// events and enumerations by ID).
pub const GENERIC_CALL_CRATES: &[&str] = &["ferroui_base", "ferroui_controls"];

/// The crate of the hand-written C ABI: its `extern "C"` functions are the ABI.
pub const HAND_WRITTEN_CRATE: &str = "ferroui_capi";

/// What the C ABI does with an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    /// A typed function of the generated ABI exists for it.
    Generated,
    /// The generic calls of the ABI reach it (a class by type ID, a property key by property ID).
    Covered,
    /// The generator has a form for every part of it; it is generated in a coverage wave.
    Exportable,
    /// A form for a part of it is planned.
    Pending,
    /// It cannot cross a C boundary.
    Excluded,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Generated => "generated",
            Status::Covered => "covered",
            Status::Exportable => "exportable",
            Status::Pending => "pending",
            Status::Excluded => "excluded",
        }
    }

    pub const ALL: [Status; 5] = [
        Status::Generated,
        Status::Covered,
        Status::Exportable,
        Status::Pending,
        Status::Excluded,
    ];
}

/// An item of the public API.
#[derive(Clone, Debug)]
pub struct ApiItem {
    /// `function`, `method`, `constructor`, `static_method`, `assoc_const`, `trait_method`, or the
    /// kind of a definition.
    pub kind: &'static str,
    pub name: String,
    /// The shortest public path (`ferroui_base::layout::Thickness`, `ferroui_controls::Button::click`).
    pub path: String,
    /// The other public paths.
    pub other_paths: Vec<String>,
    /// The path of the type or trait of a member.
    pub parent: Option<String>,
    /// The module it is written in.
    pub module: String,
    pub doc: String,
    pub cfg: Vec<String>,
    pub features: Vec<String>,
    pub deprecated: bool,
    pub signature: Option<Signature>,
    /// For `const` and `assoc_const`: the written type and its resolved shape (#2099).
    pub const_type: Option<(String, Shape)>,
    /// For `trait_method`: whether the method carries a `where Self: Sized` bound (not callable on `dyn Trait`).
    pub self_sized: bool,
    /// Fields, members, a base class, a value: what the kind has.
    pub detail: Json,
    /// `ui` when it belongs to the UI thread, `any` otherwise.
    pub thread: &'static str,
    pub status: Status,
    pub reason: String,
    /// The file and line it is written at, relative to the crate.
    pub location: String,
}

impl ApiItem {
    /// The module, when it is not the one of the path (a member's type, or a re-export).
    fn module_if_not_parent(&self) -> String {
        let parent = self
            .path
            .rsplit_once("::")
            .map(|(parent, _)| parent)
            .unwrap_or_default();
        if self.parent.is_some() || parent == self.module {
            String::new()
        } else {
            self.module.clone()
        }
    }

    /// The key of the item in the ID table: its kind and path.
    pub fn key(&self) -> String {
        format!("{} {}", self.kind, self.path)
    }
}

/// The structs that cross as C structs: no type parameters, every field public and itself a
/// number, a boolean, a character, a unit enumeration or such a struct.
pub fn value_structs(workspace: &Workspace) -> HashSet<String> {
    let mut candidates: HashMap<String, Vec<Shape>> = HashMap::new();
    for (krate, api) in workspace.crates.iter().enumerate() {
        for (index, def) in api.defs.iter().enumerate() {
            if def.kind != DefKind::Struct
                || !def.is_public()
                || workspace.has_generics(krate, index)
            {
                continue;
            }
            let Some(Item::Struct(declared)) = api.code.modules[def.module].items.get(def.item)
            else {
                continue;
            };
            if declared.fields.is_empty()
                || !declared
                    .fields
                    .iter()
                    .all(|field| matches!(field.vis, Visibility::Public(_)))
            {
                continue;
            }
            let context = crate::api::TypeContext::new(krate, def.module);
            let shapes = declared
                .fields
                .iter()
                .map(|field| workspace.shape(&context, &field.ty))
                .collect();
            candidates.insert(def.path().to_string(), shapes);
        }
    }
    // A set of flags keeps its struct opaque, as it was before flags crossed as numbers.
    let is_flags = |path: &str| {
        workspace.crates.iter().any(|api| {
            api.defs.iter().any(|def| {
                def.path() == path
                    && matches!(
                        api.code.modules[def.module].items.get(def.item),
                        Some(Item::Enum(declared)) if crate::code::flags_bits(declared).is_some()
                    )
            })
        })
    };
    candidates.retain(|_, shapes| {
        !shapes.iter().any(|shape| matches!(shape, Shape::Enum(path) if is_flags(path)))
    });
    let mut values: HashSet<String> = HashSet::new();
    loop {
        let before = values.len();
        for (path, shapes) in &candidates {
            if values.contains(path) {
                continue;
            }
            let plain = shapes.iter().all(|shape| match shape {
                Shape::Prim(_) | Shape::Enum(_) => true,
                Shape::Struct(inner) => values.contains(inner),
                Shape::Array(inner, _) => match &**inner {
                    Shape::Prim(_) => true,
                    Shape::Array(item, _) => matches!(**item, Shape::Prim(_)),
                    _ => false,
                },
                _ => false,
            });
            if plain {
                values.insert(path.clone());
            }
        }
        if values.len() == before {
            return values;
        }
    }
}

/// Public concrete (`'static`, non-generic, unconditional) non-value structs and data enums that
/// cross the C ABI as opaque generational `FerroHandle`s (#2099).
pub fn opaque_types(workspace: &Workspace, values: &HashSet<String>) -> HashSet<String> {
    let mut opaques = HashSet::new();
    for (krate, api) in workspace.crates.iter().enumerate() {
        for (index, def) in api.defs.iter().enumerate() {
            if !def.is_public()
                || !api.code.modules[def.module].cfg.is_empty()
                || !def.path_cfg.is_empty()
                || workspace.has_any_generics(krate, index)
            {
                continue;
            }
            let item = api.code.modules[def.module].items.get(def.item);
            match (def.kind, item) {
                (DefKind::Struct, Some(Item::Struct(declared)))
                    if !values.contains(def.path())
                        && !declared.attrs.iter().any(|a| {
                            a.path().is_ident("cfg") || a.path().is_ident("deprecated")
                        }) =>
                {
                    opaques.insert(def.path().to_string());
                }
                (DefKind::Enum, Some(Item::Enum(declared)))
                    if !workspace.unit_only(krate, index)
                        && !declared.attrs.iter().any(|a| {
                            a.path().is_ident("cfg") || a.path().is_ident("deprecated")
                        }) =>
                {
                    opaques.insert(def.path().to_string());
                }
                _ => {}
            }
        }
    }
    opaques
}

/// Whether a path names the `Url` of the `url` crate, which crosses as its text.
pub fn names_url(path: &str) -> bool {
    matches!(path, "Url" | "url::Url")
}

/// Whether a path names the `Locale` of `icu_locale_core`, which crosses as its BCP 47 tag.
pub fn names_locale(path: &str) -> bool {
    path.rsplit("::").next() == Some("Locale")
}

/// Whether a path names the characters of a text as UTF-16 (`ReadOnlyMemory<u16>`).
pub fn names_memory(path: &str) -> bool {
    path.rsplit("::").next().is_some_and(|last| last.starts_with("ReadOnlyMemory<")) || path.ends_with("utilities::ReadOnlyMemory<..>")
}

/// The support of a shape at the boundary: `Ok` when the generator has a form for it.
pub fn support(
    shape: &Shape,
    values: &HashSet<String>,
    opaques: &HashSet<String>,
) -> Result<(), (Status, String)> {
    let pending = |reason: String| Err((Status::Pending, reason));
    let excluded = |reason: &str| Err((Status::Excluded, reason.to_string()));
    match shape {
        Shape::Unit
        | Shape::Never
        | Shape::Prim(_)
        | Shape::Str
        | Shape::String
        | Shape::Duration
        | Shape::Enum(_) => Ok(()),
        Shape::Class { .. } | Shape::Interface(_) | Shape::PropertyKey(_) | Shape::EventKey(_) => {
            Ok(())
        }
        Shape::Struct(path) => {
            if values.contains(path) || opaques.contains(path) {
                Ok(())
            } else {
                pending(format!(
                    "{path} is an opaque struct: it needs a handle of its own"
                ))
            }
        }
        Shape::Ref { inner, .. } | Shape::Shared(inner) | Shape::Option(inner) => {
            support(inner, values, opaques)
        }
        Shape::Slice(item) | Shape::Vec(item) | Shape::Array(item, _) => match &**item {
            Shape::Prim(_) | Shape::Enum(_) | Shape::String | Shape::Str | Shape::Class { .. } => {
                Ok(())
            }
            Shape::Ref { inner, .. } if matches!(**inner, Shape::Str) => Ok(()),
            Shape::Struct(path) if values.contains(path) || opaques.contains(path) => Ok(()),
            Shape::Interface(_) => Ok(()),
            Shape::DataEnum(path) if opaques.contains(path) => Ok(()),
            other => support(other, values, opaques)
                .and_then(|()| pending("a sequence of values that are not plain".to_string())),
        },
        Shape::Result(ok, _) => support(ok, values, opaques),
        Shape::Callback { params, output, .. } => {
            for param in params {
                support(param, values, opaques)?;
            }
            support(output, values, opaques)
        }
        Shape::Future(output) => support(output, values, opaques),
        Shape::Iter(item) => match &**item {
            Shape::Ref { .. } => excluded("a borrowed iterator without an owned form"),
            other => support(other, values, opaques),
        },
        Shape::Tuple(items) => {
            if !items.is_empty() && items.len() <= 4 {
                for item in items {
                    support(item, values, opaques)?;
                }
                Ok(())
            } else {
                pending("a tuple".to_string())
            }
        }
        Shape::Map(..) => pending("a map".to_string()),
        Shape::DataEnum(path) => {
            if opaques.contains(path) {
                Ok(())
            } else {
                pending(format!(
                    "{path} is an enumeration with data (a tagged union)"
                ))
            }
        }
        Shape::Generic(name) => excluded(&format!(
            "generic over {name}: no concrete instantiation is listed"
        )),
        Shape::Opaque(path) if names_url(path) || names_locale(path) || names_memory(path) => Ok(()),
        Shape::RawPointer => excluded("a raw pointer: a Rust-only contract"),
        Shape::Opaque(path) => {
            if [
                "Any",
                "TypeId",
                "PhantomData",
                "Formatter",
                "Hasher",
                "Context",
                "Waker",
                "Poll",
            ]
            .iter()
            .any(|name| {
                path.rsplit("::")
                    .next()
                    .is_some_and(|last| last.starts_with(name))
            }) {
                Err((Status::Excluded, format!("{path} exists only for Rust")))
            } else {
                pending(format!("no form for {path} yet"))
            }
        }
    }
}

/// What the ABI does with a function or a method.
pub fn plan_signature(
    signature: &Signature,
    on_class: bool,
    values: &HashSet<String>,
    opaques: &HashSet<String>,
) -> (Status, String) {
    if signature.is_unsafe {
        return (
            Status::Excluded,
            "unsafe: its contract cannot be checked at the boundary".to_string(),
        );
    }
    if signature.variadic {
        return (Status::Excluded, "variadic".to_string());
    }
    if let Some(abi) = &signature.abi {
        return (
            Status::Excluded,
            format!("an extern \"{abi}\" function: callable from C as it is"),
        );
    }
    if let Some(name) = signature.generics.first() {
        return (
            Status::Excluded,
            format!("generic over {name}: no concrete instantiation is listed"),
        );
    }
    match &signature.receiver {
        Receiver::Typed(text) => {
            let compact: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
            if !matches!(
                compact.as_str(),
                "Rc<Self>" | "std::rc::Rc<Self>" | "Arc<Self>" | "std::sync::Arc<Self>"
            ) {
                return (Status::Pending, format!("the receiver `self: {text}`"));
            }
        }
        Receiver::Exclusive if on_class => {
            return (
                Status::Excluded,
                "`&mut self` of a class: an object of the UI thread is shared".to_string(),
            )
        }
        _ => {}
    }
    if matches!(signature.output.shape, Shape::PropertyKey(_)) {
        return (
            Status::Covered,
            "the property ID of the generic calls".to_string(),
        );
    }
    if matches!(signature.output.shape, Shape::EventKey(_)) {
        return (
            Status::Covered,
            "the event ID of the generic calls".to_string(),
        );
    }
    let mut worst: Option<(Status, String)> = None;
    for (index, shape) in signature
        .params
        .iter()
        .map(|param| &param.shape)
        .chain([&signature.output.shape])
        .enumerate()
    {
        if let Err((status, reason)) = support(shape, values, opaques) {
            let reason = match signature.params.get(index) {
                Some(param) => format!("parameter `{}`: {reason}", param.name),
                None => format!("result: {reason}"),
            };
            if worst.as_ref().is_none_or(|(current, _)| status > *current) {
                worst = Some((status, reason));
            }
        }
    }
    worst.unwrap_or((Status::Exportable, String::new()))
}

fn signature_json(signature: &Signature) -> Json {
    // The shape is left out where it reads as the type (`f64`, `bool`, `str`).
    let param = |name: &str, ty: &str, shape: &Shape| {
        let text = shape.text();
        Json::object()
            .with_some("name", name)
            .with_some("type", ty)
            .with_some("shape", if text == ty { String::new() } else { text })
    };
    Json::object()
        .with_some("receiver", signature.receiver.name())
        .with(
            "params",
            Json::Array(
                signature
                    .params
                    .iter()
                    .map(|p| param(&p.name, &p.ty, &p.shape))
                    .collect(),
            ),
        )
        .with(
            "output",
            param("", &signature.output.ty, &signature.output.shape),
        )
        .with_some("async", signature.is_async)
        .with_some("const", signature.is_const)
        .with_some("unsafe", signature.is_unsafe)
        .with_some("generics", signature.generics.clone())
        .with_some("abi", signature.abi.clone())
}

impl ApiItem {
    /// The item as one JSON object of a crate file of the model.
    pub fn to_json(&self, id: i64) -> Json {
        let mut value = Json::object()
            .with_some("id", (id != 0).then_some(id))
            .with("kind", self.kind)
            .with("name", &self.name)
            .with("path", &self.path)
            .with_some("paths", self.other_paths.clone())
            .with_some("module", self.module_if_not_parent())
            .with("thread", self.thread)
            .with("abi", self.status.name())
            .with_some("reason", &self.reason)
            .with_some("cfg", self.cfg.clone())
            .with_some("features", self.features.clone())
            .with_some("deprecated", self.deprecated);
        if let Some(signature) = &self.signature {
            value.set("signature", signature_json(signature));
        }
        if let Json::Object(entries) = &self.detail {
            for (key, detail) in entries {
                value.set(key, detail.clone());
            }
        }
        value
            .with("location", &self.location)
            .with_some("doc", &self.doc)
    }
}

/// The items of the API of a crate, in the order of their modules and definitions.
pub fn crate_items(
    workspace: &Workspace,
    krate: usize,
    values: &HashSet<String>,
    opaques: &HashSet<String>,
) -> Vec<ApiItem> {
    let api = &workspace.crates[krate];
    let code = &api.code;
    let ident = api.info.ident.as_str();
    let crate_dir = api
        .info
        .lib
        .as_ref()
        .and_then(|lib| lib.parent())
        .map(|dir| dir.to_path_buf());
    // The file only: a line number would change the model with every edit above the item.
    let root = crate_dir.clone();
    let location = |module: usize, _tokens: &dyn quote::ToTokens| -> String {
        let file = &code.files[code.modules[module].file];
        let relative = root
            .as_ref()
            .and_then(|dir| file.path.strip_prefix(dir).ok());
        match relative {
            Some(path) => path.to_string_lossy().replace('\\', "/"),
            // A file outside the crate's directory (`#[path]`): its name, never a machine path.
            None => file
                .path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default(),
        }
    };
    let module_path = |module: usize| {
        std::iter::once(ident.to_string())
            .chain(code.modules[module].path.iter().cloned())
            .collect::<Vec<_>>()
            .join("::")
    };
    let mut items = Vec::new();
    for (index, def) in api.defs.iter().enumerate() {
        if !def.is_public() {
            continue;
        }
        let module = &code.modules[def.module];
        let item = module.items.get(def.item);
        let attrs: &[syn::Attribute] = item.map(crate::code::item_attrs).unwrap_or(&[]);
        let (doc, mut cfg, deprecated) = doc_and_cfg(code, def.module, attrs);
        for condition in &def.path_cfg {
            if !cfg.contains(condition) {
                cfg.push(condition.clone());
            }
        }
        let features = crate::api::features(&cfg);
        let path = def.path().to_string();
        let other_paths = def.public_paths.iter().skip(1).cloned().collect();
        let mut entry = ApiItem {
            kind: def.kind.name(),
            name: def.name.clone(),
            path: path.clone(),
            other_paths,
            parent: None,
            module: module_path(def.module),
            doc,
            cfg,
            features,
            deprecated,
            signature: None,
            const_type: None,
            self_sized: false,
            detail: Json::object(),
            thread: "any",
            status: Status::Exportable,
            reason: String::new(),
            location: item
                .map(|item| location(def.module, item))
                .unwrap_or_default(),
        };
        let context = crate::api::TypeContext::new(krate, def.module);
        match (def.kind, item) {
            (DefKind::Function, Some(Item::Fn(function))) => {
                let signature = workspace.signature(krate, def.module, &function.sig, None, None);
                let (status, reason) =
                    if signature.abi.as_deref() == Some("C") && ident == HAND_WRITTEN_CRATE {
                        (
                            Status::Covered,
                            "a function of the hand-written C ABI".to_string(),
                        )
                    } else {
                        plan_signature(&signature, false, values, opaques)
                    };
                entry.thread = "ui";
                entry.status = status;
                entry.reason = reason;
                entry.signature = Some(signature);
            }
            (DefKind::Struct, Some(Item::Struct(declared))) => {
                let fields: Vec<Json> = declared
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(position, field)| {
                        Json::object()
                            .with(
                                "name",
                                field
                                    .ident
                                    .as_ref()
                                    .map(ident_name)
                                    .unwrap_or_else(|| position.to_string()),
                            )
                            .with("type", code.text_in(def.module, &field.ty))
                            .with("shape", workspace.shape(&context, &field.ty).to_json())
                            .with_some("public", matches!(field.vis, Visibility::Public(_)))
                            .with_some("doc", crate::code::doc_text(&field.attrs))
                    })
                    .collect();
                entry.detail = Json::object()
                    .with_some("tuple", matches!(declared.fields, Fields::Unnamed(_)))
                    .with_some("generics", generic_names(&declared.generics))
                    .with_some(
                        "repr",
                        attribute_text(code, def.module, &declared.attrs, "repr"),
                    )
                    .with_some(
                        "derives",
                        attribute_text(code, def.module, &declared.attrs, "derive"),
                    )
                    .with_some("fields", Json::Array(fields));
                if workspace.has_generics(krate, index) {
                    entry.status = Status::Excluded;
                    entry.reason =
                        "a generic struct: no concrete instantiation is listed".to_string();
                } else if values.contains(&path) {
                    entry.reason = "a C struct".to_string();
                } else if opaques.contains(&path) {
                    entry.status = Status::Exportable;
                    entry.reason = "an opaque handle".to_string();
                } else {
                    entry.status = Status::Pending;
                    entry.reason = "an opaque struct: it needs a handle of its own".to_string();
                }
            }
            (DefKind::Enum, Some(Item::Enum(declared))) => {
                let mut next = 0i64;
                let mut variants = Vec::new();
                for variant in &declared.variants {
                    let value = variant.discriminant.as_ref().and_then(|(_, expr)| {
                        integer_of(&plain_text(&quote::ToTokens::to_token_stream(expr)))
                    });
                    let value = value.unwrap_or(next);
                    next = value.wrapping_add(1);
                    let unit = matches!(variant.fields, Fields::Unit);
                    variants.push(
                        Json::object()
                            .with("name", ident_name(&variant.ident))
                            .with("value", value)
                            .with_some(
                                "data",
                                (!unit).then(|| code.text_in(def.module, &variant.fields)),
                            )
                            .with_some("doc", crate::code::doc_text(&variant.attrs)),
                    );
                }
                entry.detail = Json::object()
                    .with_some("generics", generic_names(&declared.generics))
                    .with_some(
                        "repr",
                        attribute_text(code, def.module, &declared.attrs, "repr"),
                    )
                    .with("variants", Json::Array(variants));
                if workspace.has_generics(krate, index) {
                    entry.status = Status::Excluded;
                    entry.reason =
                        "a generic enumeration: no concrete instantiation is listed".to_string();
                } else if workspace.unit_only(krate, index) {
                    entry.reason = "integer constants".to_string();
                } else if opaques.contains(&path) {
                    entry.status = Status::Exportable;
                    entry.reason = "an opaque handle".to_string();
                } else {
                    entry.status = Status::Pending;
                    entry.reason = "an enumeration with data (a tagged union)".to_string();
                }
            }
            (DefKind::Union, _) => {
                entry.status = Status::Excluded;
                entry.reason = "a union: its active field is a Rust-only contract".to_string();
            }
            (DefKind::Trait, Some(Item::Trait(declared))) => {
                let mut trait_context = crate::api::TypeContext::new(krate, def.module);
                trait_context.add_generics(&declared.generics);
                let mut methods = Vec::new();
                let mut worst = (Status::Exportable, String::new());
                for function in trait_members(declared) {
                    let signature = workspace.signature(
                        krate,
                        def.module,
                        &function.sig,
                        Some((krate, index)),
                        Some(&declared.generics),
                    );
                    let (status, reason) = plan_signature(&signature, false, values, opaques);
                    if status > worst.0 && status != Status::Covered {
                        worst = (
                            status,
                            format!("`{}`: {reason}", ident_name(&function.sig.ident)),
                        );
                    }
                    let (doc, cfg, deprecated) = doc_and_cfg(code, def.module, &function.attrs);
                    let self_sized = has_self_sized_bound(&function.sig.generics);
                    methods.push(ApiItem {
                        kind: "trait_method",
                        name: ident_name(&function.sig.ident),
                        path: format!("{path}::{}", ident_name(&function.sig.ident)),
                        other_paths: Vec::new(),
                        parent: Some(path.clone()),
                        module: module_path(def.module),
                        doc,
                        features: crate::api::features(&cfg),
                        cfg,
                        deprecated,
                        signature: Some(signature),
                        const_type: None,
                        self_sized,
                        detail: Json::object().with_some("provided", function.default.is_some()),
                        thread: "ui",
                        status,
                        reason,
                        location: location(def.module, function),
                    });
                }
                entry.detail = Json::object()
                    .with_some("generics", generic_names(&declared.generics))
                    .with_some(
                        "supertraits",
                        declared
                            .supertraits
                            .iter()
                            .map(|bound| code.text_in(def.module, bound))
                            .collect::<Vec<_>>(),
                    );
                entry.thread = "ui";
                if workspace.has_generics(krate, index) {
                    entry.status = Status::Excluded;
                    entry.reason =
                        "a generic trait: no concrete instantiation is listed".to_string();
                } else {
                    entry.status = worst.0;
                    entry.reason = if worst.0 == Status::Exportable {
                        "a callback table".to_string()
                    } else {
                        worst.1
                    };
                }
                items.push(entry);
                items.extend(methods);
                continue;
            }
            (DefKind::TypeAlias, Some(Item::Type(alias))) => {
                entry.detail = Json::object()
                    .with("target", code.text_in(def.module, &alias.ty))
                    .with_some("generics", generic_names(&alias.generics));
                entry.status = Status::Covered;
                entry.reason = "an alias: the ABI names its target".to_string();
            }
            (DefKind::Class, _) => {
                entry.detail = Json::object().with_some("base", def.base.clone());
                entry.thread = "ui";
                if GENERIC_CALL_CRATES.contains(&ident) {
                    entry.status = Status::Covered;
                    entry.reason = "a class of the generic calls (its type ID)".to_string();
                } else {
                    entry.reason = "a class: needs its type entry".to_string();
                }
            }
            (DefKind::Const, Some(Item::Const(constant))) => {
                let shape = workspace.shape(&context, &constant.ty);
                let ty_text = code.text_in(def.module, &constant.ty);
                entry.const_type = Some((ty_text.clone(), shape.clone()));
                entry.detail = Json::object()
                    .with("type", ty_text)
                    .with("shape", shape.to_json())
                    .with("value", code.text_in(def.module, &constant.expr));
                if let Err((status, reason)) = support(&shape, values, opaques) {
                    entry.status = status;
                    entry.reason = reason;
                }
            }
            (DefKind::Static, Some(Item::Static(declared))) => {
                entry.detail = Json::object().with("type", code.text_in(def.module, &declared.ty));
                entry.status = Status::Pending;
                entry.reason = "a static: read through a getter".to_string();
            }
            (DefKind::Macro, _) => {
                entry.status = Status::Excluded;
                entry.reason = "a macro: it expands in the compiler".to_string();
            }
            _ => continue,
        }
        if let Some(traits) = api.implements.get(&index) {
            entry.detail.set("implements", traits.clone());
        }
        items.push(entry);
    }
    // The members of the inherent `impl` blocks of public definitions.
    for member in workspace.members(krate) {
        let def = &api.defs[member.def];
        if !def.is_public() || !member_is_pub(&member) || is_hidden(member_attrs(&member)) {
            continue;
        }
        let attrs = member_attrs(&member);
        if crate::code::is_test_only(attrs) {
            continue;
        }
        let (doc, mut cfg, deprecated) = doc_and_cfg(code, member.module, attrs);
        cfg.extend(member.impl_cfg.iter().cloned());
        for condition in def.path_cfg.iter().chain(&code.modules[def.module].cfg) {
            if !cfg.contains(condition) {
                cfg.push(condition.clone());
            }
        }
        let parent = def.path().to_string();
        let on_class = def.kind == DefKind::Class;
        // A C struct is compared and made where it is.
        if values.contains(&parent)
            && member_sig(&member).is_some_and(|sig| sig.ident.to_string().starts_with("value_"))
            && matches!(member.kind, MemberKind::MacroFn(_))
        {
            continue;
        }
        let thread = if on_class { "ui" } else { "any" };
        let (kind, name, signature, const_type, detail, status, reason, place) = match &member.kind {
            MemberKind::Const(constant) => {
                let mut context = crate::api::TypeContext::new(krate, member.module);
                context.self_def = Some((krate, member.def));
                let shape = workspace.shape(&context, &constant.ty);
                let ty_text = code.text_in(member.module, &constant.ty);
                let (status, reason) = match support(&shape, values, opaques) {
                    Ok(()) => (Status::Exportable, String::new()),
                    Err(found) => found,
                };
                (
                    "assoc_const",
                    ident_name(&constant.ident),
                    None,
                    Some((ty_text.clone(), shape.clone())),
                    Json::object()
                        .with("type", ty_text)
                        .with("shape", shape.to_json())
                        .with("value", code.text_in(member.module, &constant.expr)),
                    status,
                    reason,
                    location(member.module, *constant),
                )
            }
            MemberKind::MacroConst(constant) => {
                let mut context = crate::api::TypeContext::new(krate, member.module);
                context.self_def = Some((krate, member.def));
                let shape = workspace.shape(&context, &constant.ty);
                let ty_text = code.text_in(member.module, &constant.ty);
                let (status, reason) = match support(&shape, values, opaques) {
                    Ok(()) => (Status::Exportable, String::new()),
                    Err(found) => found,
                };
                (
                    "assoc_const",
                    ident_name(&constant.ident),
                    None,
                    Some((ty_text.clone(), shape.clone())),
                    Json::object()
                        .with("type", ty_text)
                        .with("shape", shape.to_json())
                        .with("value", code.text_in(member.module, &constant.expr)),
                    status,
                    reason,
                    location(member.module, constant),
                )
            }
            MemberKind::Fn(_) | MemberKind::MacroFn(_) => {
                let Some(sig) = member_sig(&member) else {
                    continue;
                };
                let signature = workspace.signature(
                    krate,
                    member.module,
                    sig,
                    Some((krate, member.def)),
                    member.impl_generics,
                );
                let (status, reason) = plan_signature(&signature, on_class, values, opaques);
                let kind = if signature.receiver != Receiver::None {
                    "method"
                } else if returns_self(&signature, &parent) {
                    "constructor"
                } else {
                    "static_method"
                };
                let place = match &member.kind {
                    MemberKind::Fn(function) => location(member.module, *function),
                    MemberKind::MacroFn(function) => location(member.module, function),
                    _ => String::new(),
                };
                (
                    kind,
                    ident_name(&sig.ident),
                    Some(signature),
                    None,
                    Json::object(),
                    status,
                    reason,
                    place,
                )
            }
        };
        items.push(ApiItem {
            kind,
            path: format!("{parent}::{name}"),
            name,
            other_paths: Vec::new(),
            parent: Some(parent),
            module: module_path(member.module),
            doc,
            features: crate::api::features(&cfg),
            cfg,
            deprecated,
            signature,
            const_type,
            self_sized: false,
            detail,
            thread: if kind == "assoc_const" { "any" } else { thread },
            status,
            reason,
            location: place,
        });
    }
    // One item per key: a definition repeated under other conditions keeps its first form.
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.key()));
    items
}

/// Whether a function returns the type it is declared on (directly, or in an `Option` or a
/// `Result`): a constructor.
fn returns_self(signature: &Signature, parent: &str) -> bool {
    let matches = |shape: &Shape| match shape {
        Shape::Struct(path) | Shape::Enum(path) | Shape::DataEnum(path) => path == parent,
        Shape::Class { path, by } => path == parent && *by != ClassUse::Weak,
        _ => false,
    };
    match &signature.output.shape {
        Shape::Option(inner) | Shape::Result(inner, _) | Shape::Shared(inner) => matches(inner),
        other => matches(other),
    }
}

pub fn has_self_sized_bound(generics: &syn::Generics) -> bool {
    let Some(clause) = &generics.where_clause else {
        return false;
    };
    clause.predicates.iter().any(|predicate| {
        let syn::WherePredicate::Type(ty_pred) = predicate else {
            return false;
        };
        let syn::Type::Path(path) = &ty_pred.bounded_ty else {
            return false;
        };
        path.path.is_ident("Self")
            && ty_pred.bounds.iter().any(|bound| {
                matches!(
                    bound,
                    syn::TypeParamBound::Trait(trait_bound)
                        if trait_bound
                            .path
                            .segments
                            .last()
                            .is_some_and(|seg| seg.ident == "Sized")
                )
            })
    })
}

fn generic_names(generics: &syn::Generics) -> Vec<String> {
    generics
        .params
        .iter()
        .filter_map(|param| match param {
            syn::GenericParam::Type(param) => Some(ident_name(&param.ident)),
            syn::GenericParam::Const(param) => Some(ident_name(&param.ident)),
            _ => None,
        })
        .collect()
}

/// The arguments of the attribute `name` (`repr`, `derive`), joined with `, `.
fn attribute_text(
    code: &crate::code::CrateCode,
    module: usize,
    attrs: &[syn::Attribute],
    name: &str,
) -> String {
    attrs
        .iter()
        .filter_map(|attr| match &attr.meta {
            syn::Meta::List(list) if list.path.is_ident(name) => {
                Some(code.text_in(module, &list.tokens))
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The value of an integer literal expression (`3`, `-1`, `0x10`, `1 << 4`, `7u8`), if it is one.
pub fn integer_of(text: &str) -> Option<i64> {
    let text = text.replace('_', "");
    let text = text.trim();
    if let Some((left, right)) = text.split_once("<<") {
        return integer_of(left)?.checked_shl(u32::try_from(integer_of(right)?).ok()?);
    }
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest.trim()),
        None => (false, text),
    };
    let mut digits = digits;
    for suffix in [
        "usize", "isize", "u128", "i128", "u64", "i64", "u32", "i32", "u16", "i16", "u8", "i8",
    ] {
        if let Some(stripped) = digits.strip_suffix(suffix) {
            digits = stripped;
            break;
        }
    }
    let value = if let Some(hex) = digits.strip_prefix("0x") {
        i64::from_str_radix(hex, 16).ok()?
    } else if let Some(binary) = digits.strip_prefix("0b") {
        i64::from_str_radix(binary, 2).ok()?
    } else {
        digits.parse::<i64>().ok()?
    };
    Some(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_literals_are_read() {
        assert_eq!(integer_of("3"), Some(3));
        assert_eq!(integer_of("-1"), Some(-1));
        assert_eq!(integer_of("0x10"), Some(16));
        assert_eq!(integer_of("1 << 4"), Some(16));
        assert_eq!(integer_of("1_000"), Some(1000));
        assert_eq!(integer_of("7u8"), Some(7));
        assert_eq!(integer_of("Self::X"), None);
    }

    #[test]
    fn shapes_are_supported_or_say_why_not() {
        let values = HashSet::from(["a::Point".to_string()]);
        let opaques = HashSet::from(["a::Handle".to_string()]);
        assert!(support(&Shape::Struct("a::Point".to_string()), &values, &opaques).is_ok());
        assert!(support(&Shape::Struct("a::Handle".to_string()), &values, &opaques).is_ok());
        assert_eq!(
            support(&Shape::Struct("a::Opaque".to_string()), &values, &opaques)
                .unwrap_err()
                .0,
            Status::Pending
        );
        assert_eq!(
            support(&Shape::Generic("T".to_string()), &values, &opaques)
                .unwrap_err()
                .0,
            Status::Excluded
        );
        let borrowed = Shape::Iter(Box::new(Shape::Ref {
            mutable: false,
            inner: Box::new(Shape::Prim("u8")),
        }));
        assert_eq!(
            support(&borrowed, &values, &opaques).unwrap_err().0,
            Status::Excluded
        );
    }
}
