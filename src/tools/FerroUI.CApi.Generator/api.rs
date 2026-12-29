//! The public API of the crates of the workspace: the definitions of every crate, the names each
//! module sees (its items, its `use` declarations, its modules), the public paths of every
//! definition (through public modules and `pub use`), and the items of the API with their
//! signatures, whose types are resolved to the definitions they name.

use crate::code::{
    cfgs_of, doc_text, features_of, ident_name, is_deprecated, is_hidden, is_test_only, plain_text,
    CrateCode,
};
use crate::shape::{ClassUse, Shape};
use crate::workspace::CrateInfo;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use syn::{
    FnArg, GenericArgument, GenericParam, ImplItem, Item, Pat, PathArguments, ReturnType,
    TraitItem, Type, TypeParamBound, UseTree, Visibility, WherePredicate,
};

/// What a definition is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefKind {
    Struct,
    Enum,
    Union,
    Trait,
    TypeAlias,
    /// A class of the object model, declared by `ferro_class!`.
    Class,
    Function,
    Const,
    Static,
    Macro,
}

impl DefKind {
    pub fn name(self) -> &'static str {
        match self {
            DefKind::Struct => "struct",
            DefKind::Enum => "enum",
            DefKind::Union => "union",
            DefKind::Trait => "trait",
            DefKind::TypeAlias => "type_alias",
            DefKind::Class => "class",
            DefKind::Function => "function",
            DefKind::Const => "const",
            DefKind::Static => "static",
            DefKind::Macro => "macro",
        }
    }

    pub fn is_type(self) -> bool {
        matches!(
            self,
            DefKind::Struct
                | DefKind::Enum
                | DefKind::Union
                | DefKind::Trait
                | DefKind::TypeAlias
                | DefKind::Class
        )
    }
}

/// A definition of a crate: an item that has a name in a module.
#[derive(Clone, Debug)]
pub struct Def {
    pub kind: DefKind,
    pub name: String,
    pub module: usize,
    /// The index of the item in [`crate::code::Module::items`].
    pub item: usize,
    /// Declared `pub`.
    pub declared_pub: bool,
    pub hidden: bool,
    /// The path of the definition: the crate, its module and its name.
    pub def_path: String,
    /// The public paths it is reached by, shortest first.
    pub public_paths: Vec<String>,
    /// The base class of a class.
    pub base: Option<String>,
    /// The `cfg` conditions of the modules and `pub use` declarations its first public path
    /// goes through: the path exists only when they hold.
    pub path_cfg: Vec<String>,
}

impl Def {
    pub fn is_public(&self) -> bool {
        !self.public_paths.is_empty() && !self.hidden
    }

    /// The path an item of another crate names it by: its shortest public path.
    pub fn path(&self) -> &str {
        self.public_paths
            .first()
            .map(String::as_str)
            .unwrap_or(&self.def_path)
    }
}

/// A name bound in a module.
#[derive(Clone, Debug)]
enum Binding {
    Def(usize),
    Module(usize),
    /// A `use` declaration: the path it names, whether it is `pub`, and its `cfg` conditions.
    Use(Vec<String>, bool, Vec<String>),
}

#[derive(Default)]
struct Scope {
    names: HashMap<String, Vec<Binding>>,
    /// `use path::*` declarations, with whether they are `pub`.
    globs: Vec<(Vec<String>, bool)>,
}

/// What a path names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Def(usize, usize),
    Module(usize, usize),
    /// A path of the standard library (`std::rc::Rc`).
    Std(String),
}

/// A crate of the workspace with its code and definitions.
pub struct CrateApi {
    pub info: CrateInfo,
    pub code: CrateCode,
    pub defs: Vec<Def>,
    scopes: Vec<Scope>,
    /// `pub use` of items of other crates: (public path here, path of the target).
    pub reexports: Vec<(String, String)>,
    /// The traits each type implements, by definition.
    pub implements: HashMap<usize, Vec<String>>,
}

/// Every crate of the workspace.
pub struct Workspace {
    pub crates: Vec<CrateApi>,
    by_ident: HashMap<String, usize>,
    /// What a name means in a module, once it was resolved.
    resolved: RefCell<HashMap<(usize, usize, String), Option<Target>>>,
    /// The names being resolved: a cycle of glob imports ends here.
    resolving: RefCell<HashSet<(usize, usize, String)>>,
}

/// The names of the prelude and the standard library types the extractor knows by name.
const PRELUDE: &[(&str, &str)] = &[
    ("Option", "std::option::Option"),
    ("Result", "std::result::Result"),
    ("Vec", "std::vec::Vec"),
    ("String", "std::string::String"),
    ("Box", "std::boxed::Box"),
    ("ToString", "std::string::ToString"),
    ("Some", "std::option::Option::Some"),
    ("None", "std::option::Option::None"),
    ("Ok", "std::result::Result::Ok"),
    ("Err", "std::result::Result::Err"),
    ("Fn", "std::ops::Fn"),
    ("FnMut", "std::ops::FnMut"),
    ("FnOnce", "std::ops::FnOnce"),
    ("Iterator", "std::iter::Iterator"),
    ("IntoIterator", "std::iter::IntoIterator"),
    ("Into", "std::convert::Into"),
    ("From", "std::convert::From"),
    ("AsRef", "std::convert::AsRef"),
    ("Default", "std::default::Default"),
    ("Clone", "std::clone::Clone"),
    ("Send", "std::marker::Send"),
    ("Sync", "std::marker::Sync"),
    ("Sized", "std::marker::Sized"),
];

const PRIMITIVES: &[&str] = &[
    "bool", "char", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128",
    "usize", "f32", "f64",
];

/// How deep a resolution goes before it gives up (a cycle of glob imports).
const DEPTH: usize = 24;

impl Workspace {
    /// Reads the code of the public crates of `crates` and indexes their definitions.
    pub fn load(crates: &[CrateInfo]) -> Workspace {
        let mut loaded = Vec::new();
        for info in crates.iter().filter(|info| info.is_public()) {
            let Some(lib) = &info.lib else { continue };
            let mut code = CrateCode::load(&info.ident, lib);
            if info.ident == "ferroui_skia" {
                if let Some(core_lib) = crates
                    .iter()
                    .find(|candidate| candidate.ident == "ferroui_skia_core")
                    .and_then(|candidate| candidate.lib.as_deref())
                {
                    code.merge_facade_source(
                        "ferroui_skia_core",
                        core_lib,
                        &["platform_render_interface", "skia_platform", "gpu::i_skia_gpu_factory"],
                    );
                }
            }
            loaded.push(CrateApi {
                info: info.clone(),
                code,
                defs: Vec::new(),
                scopes: Vec::new(),
                reexports: Vec::new(),
                implements: HashMap::new(),
            });
        }
        let by_ident = loaded
            .iter()
            .enumerate()
            .map(|(index, api)| (api.info.ident.clone(), index))
            .collect();
        let mut workspace = Workspace {
            crates: loaded,
            by_ident,
            resolved: RefCell::new(HashMap::new()),
            resolving: RefCell::new(HashSet::new()),
        };
        for index in 0..workspace.crates.len() {
            index_crate(&mut workspace.crates[index]);
        }
        for index in 0..workspace.crates.len() {
            workspace.public_paths(index);
        }
        workspace.alias_extracted_reexports(&[
            // Propagate Layer 0-1 items re-exported through `ferroui_compositor` first so
            // 2-hop re-exports into `ferroui_base::rendering::composition::*` keep their
            // canonical `ferroui_base::` C ABI paths and stable IDs.
            ("ferroui_geometry", "ferroui_compositor"),
            ("ferroui_platform_core", "ferroui_compositor"),
            ("ferroui_graphics_contracts", "ferroui_compositor"),
            ("ferroui_rendering_contracts", "ferroui_compositor"),
            ("ferroui_windowing_contracts", "ferroui_compositor"),
            ("ferroui_geometry", "ferroui_base"),
            ("ferroui_platform_core", "ferroui_base"),
            ("ferroui_graphics_contracts", "ferroui_base"),
            ("ferroui_rendering_contracts", "ferroui_base"),
            ("ferroui_compositor", "ferroui_base"),
            ("ferroui_accessibility_contracts", "ferroui_controls"),
            // `ferroui_windowing_contracts` holds types extracted from both `ferroui_controls`
            // and `ferroui_base`. Run `ferroui_controls` first and `ferroui_base` second so
            // items re-exported by `ferroui_base` keep their canonical `ferroui_base::` path.
            ("ferroui_windowing_contracts", "ferroui_controls"),
            ("ferroui_windowing_contracts", "ferroui_base"),
        ]);
        workspace.collect_trait_impls();
        workspace
    }

    /// Maps public definitions extracted into a leaf contract crate (e.g. `ferroui_geometry`,
    /// `ferroui_platform_core`, `ferroui_rendering_contracts`) back to their canonical
    /// re-exported public paths in the parent crate (`ferroui_base` / `ferroui_controls`) so
    /// the generated C ABI keeps identical struct/function names and stable IDs across crate splits.
    fn alias_extracted_reexports(&mut self, pairs: &[(&str, &str)]) {
        for &(sub_ident, parent_ident) in pairs {
            let (Some(sub_idx), Some(parent_idx)) = (self.crate_index(sub_ident), self.crate_index(parent_ident)) else {
                continue;
            };
            let reexports = self.crates[parent_idx].reexports.clone();
            let mut extra_by_def: HashMap<usize, Vec<String>> = HashMap::new();
            let sub_defs_snapshot: Vec<(String, Vec<String>, bool)> = self.crates[sub_idx]
                .defs
                .iter()
                .map(|d| (d.def_path.clone(), d.public_paths.clone(), d.is_public()))
                .collect();
            for (parent_path, target_path) in &reexports {
                if parent_path.starts_with("ferroui_base::contract_types") {
                    continue;
                }
                if let Some(parent_prefix) = parent_path.strip_suffix("::*") {
                    let mod_prefix = format!("{target_path}::");
                    for (idx, (_, pub_paths, is_pub)) in sub_defs_snapshot.iter().enumerate() {
                        if !*is_pub {
                            continue;
                        }
                        for candidate in pub_paths {
                            if let Some(rest) = candidate.strip_prefix(&mod_prefix) {
                                extra_by_def
                                    .entry(idx)
                                    .or_default()
                                    .push(format!("{parent_prefix}::{rest}"));
                            }
                        }
                    }
                } else {
                    let mod_prefix = format!("{target_path}::");
                    for (idx, (def_path, pub_paths, is_pub)) in sub_defs_snapshot.iter().enumerate() {
                        if !*is_pub {
                            continue;
                        }
                        if def_path == target_path || pub_paths.iter().any(|p| p == target_path) {
                            extra_by_def.entry(idx).or_default().push(parent_path.clone());
                        }
                        // Module re-export (`pub use ferroui_geometry::utilities as span_string_tokenizer;`)
                        for candidate in pub_paths {
                            if let Some(rest) = candidate.strip_prefix(&mod_prefix) {
                                extra_by_def
                                    .entry(idx)
                                    .or_default()
                                    .push(format!("{parent_path}::{rest}"));
                            }
                        }
                    }
                }
            }
            let sub_api = &mut self.crates[sub_idx];
            for (idx, mut paths) in extra_by_def {
                paths.sort_by(|a, b| a.matches("::").count().cmp(&b.matches("::").count()).then_with(|| a.cmp(b)));
                paths.dedup();
                let entry = &mut sub_api.defs[idx];
                let existing = std::mem::take(&mut entry.public_paths);
                for p in existing {
                    if !paths.contains(&p) {
                        paths.push(p);
                    }
                }
                paths.truncate(8);
                entry.public_paths = paths;
            }
        }
    }

    pub fn crate_index(&self, ident: &str) -> Option<usize> {
        self.by_ident.get(ident).copied()
    }

    pub fn def(&self, krate: usize, def: usize) -> &Def {
        &self.crates[krate].defs[def]
    }

    // ---- resolution -------------------------------------------------------------------------

    /// What `name` names in a module.
    pub fn resolve_name(
        &self,
        krate: usize,
        module: usize,
        name: &str,
        depth: usize,
    ) -> Option<Target> {
        if depth > DEPTH {
            return None;
        }
        let key = (krate, module, name.to_string());
        if let Some(found) = self.resolved.borrow().get(&key) {
            return found.clone();
        }
        if !self.resolving.borrow_mut().insert(key.clone()) {
            return None;
        }
        let found = self.resolve_name_uncached(krate, module, name, depth);
        self.resolving.borrow_mut().remove(&key);
        self.resolved.borrow_mut().insert(key, found.clone());
        found
    }

    fn resolve_name_uncached(
        &self,
        krate: usize,
        module: usize,
        name: &str,
        depth: usize,
    ) -> Option<Target> {
        let api = &self.crates[krate];
        if let Some(bindings) = api
            .scopes
            .get(module)
            .and_then(|scope| scope.names.get(name))
        {
            // A type (or a module) before a function or a constant of the same name.
            let mut found = None;
            for binding in bindings {
                let target = match binding {
                    Binding::Def(def) => Some(Target::Def(krate, *def)),
                    Binding::Module(child) => Some(Target::Module(krate, *child)),
                    Binding::Use(path, _, _) => self.resolve_use(krate, module, path, depth + 1),
                };
                match target {
                    Some(Target::Def(k, d)) if !self.crates[k].defs[d].kind.is_type() => {
                        found = found.or(Some(Target::Def(k, d)));
                    }
                    Some(target) => return Some(target),
                    None => {}
                }
            }
            if found.is_some() {
                return found;
            }
        }
        for (path, _) in &api.scopes.get(module)?.globs {
            if let Some(Target::Module(k, m)) = self.resolve_use(krate, module, path, depth + 1) {
                if (k, m) != (krate, module) {
                    if let Some(target) = self.resolve_name(k, m, name, depth + 1) {
                        return Some(target);
                    }
                }
            }
        }
        if let Some(&other) = self.by_ident.get(name) {
            return Some(Target::Module(other, 0));
        }
        if matches!(name, "std" | "core" | "alloc") {
            return Some(Target::Std("std".to_string()));
        }
        PRELUDE
            .iter()
            .find(|(prelude, _)| *prelude == name)
            .map(|(_, path)| Target::Std(path.to_string()))
    }

    /// What a path of a `use` declaration (or of a type) names, seen from a module.
    pub fn resolve_use(
        &self,
        krate: usize,
        module: usize,
        path: &[String],
        depth: usize,
    ) -> Option<Target> {
        if depth > DEPTH || path.is_empty() {
            return None;
        }
        let api = &self.crates[krate];
        let first = path[0].as_str();
        let mut current = match first {
            "crate" => Target::Module(krate, 0),
            "self" => Target::Module(krate, module),
            "super" => Target::Module(krate, api.code.modules[module].parent.unwrap_or(0)),
            "std" | "core" | "alloc" => Target::Std(
                path.join("::")
                    .replacen("core::", "std::", 1)
                    .replacen("alloc::", "std::", 1),
            ),
            "" => match self.by_ident.get(path.get(1)?.as_str()) {
                Some(&other) => {
                    return self.walk(Target::Module(other, 0), &path[2..], depth);
                }
                None => return Some(Target::Std(path[1..].join("::"))),
            },
            _ => self.resolve_name(krate, module, first, depth + 1)?,
        };
        if let Target::Std(_) = current {
            if first != "crate" && first != "self" && first != "super" {
                return Some(match current {
                    Target::Std(base) if matches!(first, "std" | "core" | "alloc") => {
                        Target::Std(base)
                    }
                    Target::Std(base) => Target::Std(
                        std::iter::once(base)
                            .chain(path[1..].iter().cloned())
                            .collect::<Vec<_>>()
                            .join("::"),
                    ),
                    other => other,
                });
            }
        }
        // `super::super::x`
        let mut rest = &path[1..];
        while let (Some(next), Target::Module(k, m)) = (rest.first(), &current) {
            if next != "super" {
                break;
            }
            current = Target::Module(*k, self.crates[*k].code.modules[*m].parent.unwrap_or(0));
            rest = &rest[1..];
        }
        current = self.walk(current, rest, depth)?;
        Some(current)
    }

    fn walk(&self, mut current: Target, rest: &[String], depth: usize) -> Option<Target> {
        for (index, segment) in rest.iter().enumerate() {
            let last = index + 1 == rest.len();
            current = match current {
                Target::Module(k, m) => match self.crates[k].code.child(m, segment) {
                    Some(child)
                        if !last || self.crates[k].code.modules[child].declared_pub =>
                    {
                        Target::Module(k, child)
                    }
                    Some(child) => self
                        .resolve_public_item(k, m, segment, depth + 1)
                        .unwrap_or(Target::Module(k, child)),
                    None => self.resolve_name(k, m, segment, depth + 1)?,
                },
                Target::Std(base) => Target::Std(format!("{base}::{segment}")),
                // An associated item or a variant: the type is what a signature names.
                Target::Def(k, d) => return Some(Target::Def(k, d)),
            };
        }
        Some(current)
    }

    /// Resolves a `pub` item or `pub use` in `module` named `name`, preferring it over a private
    /// submodule that happens to share the same name (for example `mod foo; pub use foo::foo;`).
    fn resolve_public_item(
        &self,
        krate: usize,
        module: usize,
        name: &str,
        depth: usize,
    ) -> Option<Target> {
        if depth > DEPTH {
            return None;
        }
        let bindings = self.crates[krate]
            .scopes
            .get(module)?
            .names
            .get(name)?;
        for binding in bindings {
            match binding {
                Binding::Def(def) if self.crates[krate].defs[*def].declared_pub => {
                    return Some(Target::Def(krate, *def));
                }
                Binding::Use(path, true, _) => {
                    if let Some(target) = self.resolve_use(krate, module, path, depth + 1) {
                        return Some(target);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// The target of a type path written in a module.
    pub fn resolve_type_path(
        &self,
        krate: usize,
        module: usize,
        path: &syn::Path,
    ) -> Option<Target> {
        let segments: Vec<String> = path
            .segments
            .iter()
            .map(|segment| ident_name(&segment.ident))
            .collect();
        let mut segments = segments;
        if path.leading_colon.is_some() {
            segments.insert(0, String::new());
        }
        self.resolve_use(krate, module, &segments, 0)
    }

    // ---- public paths -----------------------------------------------------------------------

    fn public_paths(&mut self, krate: usize) {
        let ident = self.crates[krate].info.ident.clone();
        // (module, path prefix, the conditions of the way there)
        let mut queue: VecDeque<(usize, String, Vec<String>)> =
            VecDeque::from([(0usize, ident, Vec::new())]);
        let mut seen = HashSet::new();
        let mut found: Vec<(usize, String, Vec<String>)> = Vec::new();
        let mut reexports = Vec::new();
        let mut defs_by_module: Vec<Vec<usize>> =
            vec![Vec::new(); self.crates[krate].code.modules.len()];
        for (index, def) in self.crates[krate].defs.iter().enumerate() {
            if let Some(list) = defs_by_module.get_mut(def.module) {
                list.push(index);
            }
        }
        let with = |base: &[String], more: &[String]| -> Vec<String> {
            let mut all = base.to_vec();
            for condition in more {
                if !all.contains(condition) {
                    all.push(condition.clone());
                }
            }
            all
        };
        while let Some((module, prefix, conditions)) = queue.pop_front() {
            if prefix.matches("::").count() > 12 || !seen.insert((module, prefix.clone())) {
                continue;
            }
            let api = &self.crates[krate];
            let current = &api.code.modules[module];
            if current.hidden && module != 0 {
                continue;
            }
            let conditions = with(&conditions, &current.cfg);
            for (name, child) in &current.children {
                let child_module = &api.code.modules[*child];
                if child_module.declared_pub && !child_module.hidden {
                    queue.push_back((*child, format!("{prefix}::{name}"), conditions.clone()));
                }
            }
            for &index in defs_by_module
                .get(module)
                .map(Vec::as_slice)
                .unwrap_or_default()
            {
                let def = &api.defs[index];
                if def.declared_pub && !def.hidden && def.kind != DefKind::Macro {
                    found.push((index, format!("{prefix}::{}", def.name), conditions.clone()));
                }
            }
            let Some(scope) = api.scopes.get(module) else {
                continue;
            };
            for (name, bindings) in &scope.names {
                for binding in bindings {
                    let Binding::Use(path, true, use_cfg) = binding else {
                        continue;
                    };
                    let conditions = with(&conditions, use_cfg);
                    match self.resolve_use(krate, module, path, 0) {
                        Some(Target::Def(k, d)) if k == krate => {
                            found.push((d, format!("{prefix}::{name}"), conditions))
                        }
                        Some(Target::Def(k, d)) => {
                            if conditions.is_empty() {
                                reexports.push((
                                    format!("{prefix}::{name}"),
                                    self.crates[k].defs[d].def_path.clone(),
                                ));
                            }
                        }
                        Some(Target::Module(k, m)) if k == krate => {
                            queue.push_back((m, format!("{prefix}::{name}"), conditions))
                        }
                        Some(Target::Module(k, m)) => {
                            if conditions.is_empty() {
                                let target = &self.crates[k];
                                if !target.code.modules[m].hidden {
                                    let path = std::iter::once(target.info.ident.clone())
                                        .chain(target.code.modules[m].path.iter().cloned())
                                        .collect::<Vec<_>>()
                                        .join("::");
                                    reexports.push((format!("{prefix}::{name}"), path));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            for (path, public) in &scope.globs {
                if !public {
                    continue;
                }
                match self.resolve_use(krate, module, path, 0) {
                    Some(Target::Module(k, m)) if k == krate && m != module => {
                        queue.push_back((m, prefix.clone(), conditions.clone()))
                    }
                    Some(Target::Module(k, m)) if k != krate => {
                        let target = &self.crates[k];
                        let path = std::iter::once(target.info.ident.clone())
                            .chain(target.code.modules[m].path.iter().cloned())
                            .collect::<Vec<_>>()
                            .join("::");
                        reexports.push((format!("{prefix}::*"), path));
                    }
                    _ => {}
                }
            }
        }
        let api = &mut self.crates[krate];
        let mut by_def: HashMap<usize, Vec<(String, Vec<String>)>> = HashMap::new();
        for (def, path, conditions) in found {
            let paths = by_def.entry(def).or_default();
            if !paths.iter().any(|(known, _)| *known == path) {
                paths.push((path, conditions));
            }
        }
        for (def, mut paths) in by_def {
            // A path without conditions first, then the shortest.
            paths.sort_by(|a, b| {
                (!a.1.is_empty())
                    .cmp(&!b.1.is_empty())
                    .then_with(|| a.0.matches("::").count().cmp(&b.0.matches("::").count()))
                    .then_with(|| a.0.cmp(&b.0))
            });
            paths.truncate(8);
            let entry = &mut api.defs[def];
            entry.path_cfg = paths
                .first()
                .map(|(_, conditions)| conditions.clone())
                .unwrap_or_default();
            entry.public_paths = paths.into_iter().map(|(path, _)| path).collect();
        }
        reexports.sort();
        reexports.dedup();
        api.reexports = reexports;
    }

    fn collect_trait_impls(&mut self) {
        let mut per_crate: Vec<HashMap<usize, Vec<String>>> =
            (0..self.crates.len()).map(|_| HashMap::new()).collect();
        for krate in 0..self.crates.len() {
            let api = &self.crates[krate];
            for (module_index, module) in api.code.modules.iter().enumerate() {
                for item in &module.items {
                    let Item::Impl(block) = item else { continue };
                    let Some((_, trait_path, _)) = &block.trait_ else {
                        continue;
                    };
                    let Type::Path(self_type) = &*block.self_ty else {
                        continue;
                    };
                    let Some(Target::Def(k, d)) =
                        self.resolve_type_path(krate, module_index, &self_type.path)
                    else {
                        continue;
                    };
                    let name = match self.resolve_type_path(krate, module_index, trait_path) {
                        Some(Target::Def(tk, td)) => self.crates[tk].defs[td].path().to_string(),
                        Some(Target::Std(path)) => path,
                        _ => plain_text(&quote::ToTokens::to_token_stream(trait_path)),
                    };
                    per_crate[k].entry(d).or_default().push(name);
                }
            }
        }
        for (krate, mut implements) in per_crate.into_iter().enumerate() {
            for traits in implements.values_mut() {
                traits.sort();
                traits.dedup();
            }
            self.crates[krate].implements = implements;
        }
    }

    // ---- types ------------------------------------------------------------------------------

    /// The shape of a type written in a module.
    pub fn shape(&self, context: &TypeContext, ty: &Type) -> Shape {
        self.shape_depth(context, ty, 0)
    }

    fn shape_depth(&self, context: &TypeContext, ty: &Type, depth: usize) -> Shape {
        if depth > 16 {
            return Shape::Opaque("a type too deep to follow".to_string());
        }
        match ty {
            Type::Paren(inner) => self.shape_depth(context, &inner.elem, depth + 1),
            Type::Group(inner) => self.shape_depth(context, &inner.elem, depth + 1),
            Type::Never(_) => Shape::Never,
            Type::Tuple(tuple) if tuple.elems.is_empty() => Shape::Unit,
            Type::Tuple(tuple) => Shape::Tuple(
                tuple
                    .elems
                    .iter()
                    .map(|elem| self.shape_depth(context, elem, depth + 1))
                    .collect(),
            ),
            Type::Reference(reference) => {
                let inner = match &*reference.elem {
                    Type::Path(path) if path.qself.is_none() && path.path.is_ident("str") => {
                        Shape::Str
                    }
                    Type::Slice(slice) => {
                        Shape::Slice(Box::new(self.shape_depth(context, &slice.elem, depth + 1)))
                    }
                    other => self.shape_depth(context, other, depth + 1),
                };
                Shape::Ref {
                    mutable: reference.mutability.is_some(),
                    inner: Box::new(inner),
                }
            }
            Type::Slice(slice) => {
                Shape::Slice(Box::new(self.shape_depth(context, &slice.elem, depth + 1)))
            }
            Type::Array(array) => Shape::Array(
                Box::new(self.shape_depth(context, &array.elem, depth + 1)),
                plain_text(&quote::ToTokens::to_token_stream(&array.len)),
            ),
            Type::Ptr(_) => Shape::RawPointer,
            Type::BareFn(function) => Shape::Callback {
                kind: "fn",
                params: function
                    .inputs
                    .iter()
                    .map(|input| self.shape_depth(context, &input.ty, depth + 1))
                    .collect(),
                output: Box::new(self.output_shape(context, &function.output, depth + 1)),
            },
            Type::ImplTrait(bounds) => {
                self.bounds_shape(context, bounds.bounds.iter(), depth + 1, false)
            }
            Type::TraitObject(bounds) => {
                self.bounds_shape(context, bounds.bounds.iter(), depth + 1, true)
            }
            Type::Path(path) => {
                if path.qself.is_some() {
                    return Shape::Opaque(plain_text(&quote::ToTokens::to_token_stream(ty)));
                }
                self.path_shape(context, &path.path, depth)
            }
            _ => Shape::Opaque(plain_text(&quote::ToTokens::to_token_stream(ty))),
        }
    }

    fn output_shape(&self, context: &TypeContext, output: &ReturnType, depth: usize) -> Shape {
        match output {
            ReturnType::Default => Shape::Unit,
            ReturnType::Type(_, ty) => self.shape_depth(context, ty, depth),
        }
    }

    fn type_args<'a>(&self, segment: &'a syn::PathSegment) -> Vec<&'a Type> {
        match &segment.arguments {
            PathArguments::AngleBracketed(arguments) => arguments
                .args
                .iter()
                .filter_map(|argument| match argument {
                    GenericArgument::Type(ty) => Some(ty),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    fn arg_shape(
        &self,
        context: &TypeContext,
        segment: &syn::PathSegment,
        index: usize,
        depth: usize,
    ) -> Shape {
        match self.type_args(segment).get(index) {
            Some(ty) => self.shape_depth(context, ty, depth + 1),
            None => Shape::Opaque("a missing type argument".to_string()),
        }
    }

    /// The shape of `impl A + B` or `dyn A + B`.
    fn bounds_shape<'a>(
        &self,
        context: &TypeContext,
        bounds: impl Iterator<Item = &'a TypeParamBound>,
        depth: usize,
        object: bool,
    ) -> Shape {
        let mut fallback = None;
        for bound in bounds {
            let TypeParamBound::Trait(bound) = bound else {
                continue;
            };
            let Some(last) = bound.path.segments.last() else {
                continue;
            };
            let name = last.ident.to_string();
            match name.as_str() {
                "Fn" | "FnMut" | "FnOnce" => {
                    if let PathArguments::Parenthesized(arguments) = &last.arguments {
                        return Shape::Callback {
                            kind: match name.as_str() {
                                "Fn" => "Fn",
                                "FnMut" => "FnMut",
                                _ => "FnOnce",
                            },
                            params: arguments
                                .inputs
                                .iter()
                                .map(|input| self.shape_depth(context, input, depth + 1))
                                .collect(),
                            output: Box::new(self.output_shape(
                                context,
                                &arguments.output,
                                depth + 1,
                            )),
                        };
                    }
                }
                // What takes an object of any derived class takes one of the class itself.
                "IntoRef" if !object => {
                    return match self.arg_shape(context, last, 0, depth) {
                        Shape::Class { path, .. } => Shape::Class { path, by: ClassUse::Ref },
                        _ => Shape::Opaque(plain_text(&quote::ToTokens::to_token_stream(&bound.path))),
                    };
                }
                "Into" if !object => return self.arg_shape(context, last, 0, depth),
                "AsRef" if !object => {
                    let inner = self.arg_shape(context, last, 0, depth);
                    return Shape::Ref {
                        mutable: false,
                        inner: Box::new(if inner == Shape::Opaque("str".to_string()) {
                            Shape::Str
                        } else {
                            inner
                        }),
                    };
                }
                "ToString" | "Display" if !object => return Shape::String,
                "Iterator" | "IntoIterator" | "DoubleEndedIterator" | "ExactSizeIterator" => {
                    let item = assoc_type(last, "Item")
                        .map(|ty| self.shape_depth(context, ty, depth + 1))
                        .unwrap_or_else(|| {
                            Shape::Opaque("an iterator of unnamed items".to_string())
                        });
                    return Shape::Iter(Box::new(item));
                }
                "Future" => {
                    let output = assoc_type(last, "Output")
                        .map(|ty| self.shape_depth(context, ty, depth + 1))
                        .unwrap_or(Shape::Unit);
                    return Shape::Future(Box::new(output));
                }
                "Send" | "Sync" | "Sized" | "Unpin" | "Clone" | "Copy" | "Debug" | "'static" => {
                    continue
                }
                "Any" => return Shape::Opaque("std::any::Any".to_string()),
                _ => {}
            }
            if fallback.is_none() {
                fallback = Some(
                    match self.resolve_type_path(context.krate, context.module, &bound.path) {
                        Some(Target::Def(k, d))
                            if self.crates[k].defs[d].kind == DefKind::Trait =>
                        {
                            Shape::Interface(self.crates[k].defs[d].path().to_string())
                        }
                        Some(Target::Std(path)) => Shape::Opaque(path),
                        _ => Shape::Opaque(plain_text(&quote::ToTokens::to_token_stream(
                            &bound.path,
                        ))),
                    },
                );
            }
        }
        fallback.unwrap_or_else(|| Shape::Opaque("a trait object of marker traits".to_string()))
    }

    fn path_shape(&self, context: &TypeContext, path: &syn::Path, depth: usize) -> Shape {
        let Some(last) = path.segments.last() else {
            return Shape::Unit;
        };
        let name = last.ident.to_string();
        if path.segments.len() == 1 {
            if PRIMITIVES.contains(&name.as_str()) {
                return Shape::Prim(
                    PRIMITIVES
                        .iter()
                        .find(|prim| **prim == name)
                        .copied()
                        .unwrap_or("i64"),
                );
            }
            if name == "str" {
                return Shape::Opaque("str".to_string());
            }
            if name == "Self" {
                return match context.self_def {
                    Some((k, d)) => self.def_shape(k, d, last, context, depth),
                    None => Shape::Opaque("Self".to_string()),
                };
            }
            if let Some(bounds) = context.generics.get(&name) {
                return match bounds {
                    Some(bounds) => {
                        match self.bounds_shape(context, bounds.iter(), depth + 1, false) {
                            Shape::Opaque(_) | Shape::Interface(_) => Shape::Generic(name),
                            shape => shape,
                        }
                    }
                    None => Shape::Generic(name),
                };
            }
        }
        match self.resolve_type_path(context.krate, context.module, path) {
            Some(Target::Def(k, d)) => self.def_shape(k, d, last, context, depth),
            Some(Target::Std(std_path)) => self.std_shape(context, &std_path, last, depth),
            Some(Target::Module(..)) | None => match name.as_str() {
                // Names that reach the crate from a dependency outside the workspace.
                "Rc" | "Arc" | "Cow" | "Duration" | "PathBuf" | "Path" | "HashMap" | "BTreeMap"
                | "Cell" | "RefCell" => {
                    self.std_shape(context, &format!("std::{name}"), last, depth)
                }
                _ => Shape::Opaque(plain_text(&quote::ToTokens::to_token_stream(path))),
            },
        }
    }

    fn std_shape(
        &self,
        context: &TypeContext,
        path: &str,
        last: &syn::PathSegment,
        depth: usize,
    ) -> Shape {
        let name = path.rsplit("::").next().unwrap_or(path);
        match name {
            "String" => Shape::String,
            "Option" => Shape::Option(Box::new(self.arg_shape(context, last, 0, depth))),
            "Result" => {
                let error = match self.type_args(last).get(1) {
                    Some(ty) => self.shape_depth(context, ty, depth + 1),
                    None => Shape::Opaque("the error of the crate".to_string()),
                };
                Shape::Result(
                    Box::new(self.arg_shape(context, last, 0, depth)),
                    Box::new(error),
                )
            }
            "Vec" | "VecDeque" | "SmallVec" => {
                Shape::Vec(Box::new(self.arg_shape(context, last, 0, depth)))
            }
            "Box" | "Rc" | "Arc" => {
                let inner = self.type_args(last).first().copied();
                match inner {
                    Some(Type::Path(inner)) if inner.path.is_ident("str") => Shape::String,
                    Some(Type::Slice(slice)) => {
                        Shape::Vec(Box::new(self.shape_depth(context, &slice.elem, depth + 1)))
                    }
                    Some(ty) => match self.shape_depth(context, ty, depth + 1) {
                        // A shared or boxed object is reached as the object.
                        shape @ (Shape::Callback { .. }
                        | Shape::Interface(_)
                        | Shape::Future(_)) => shape,
                        shape => Shape::Shared(Box::new(shape)),
                    },
                    None => Shape::Opaque(path.to_string()),
                }
            }
            "Cow" => match self.type_args(last).first() {
                Some(Type::Path(inner)) if inner.path.is_ident("str") => Shape::String,
                Some(Type::Slice(slice)) => {
                    Shape::Vec(Box::new(self.shape_depth(context, &slice.elem, depth + 1)))
                }
                _ => Shape::Opaque(path.to_string()),
            },
            "Duration" => Shape::Duration,
            "PathBuf" | "Path" | "OsString" | "OsStr" => Shape::String,
            "HashMap" | "BTreeMap" | "IndexMap" => Shape::Map(
                Box::new(self.arg_shape(context, last, 0, depth)),
                Box::new(self.arg_shape(context, last, 1, depth)),
            ),
            "Pin" => self.arg_shape(context, last, 0, depth),
            "TypeId" | "Any" | "PhantomData" => Shape::Opaque(path.to_string()),
            _ => Shape::Opaque(path.to_string()),
        }
    }

    fn def_shape(
        &self,
        krate: usize,
        def: usize,
        last: &syn::PathSegment,
        context: &TypeContext,
        depth: usize,
    ) -> Shape {
        let found = &self.crates[krate].defs[def];
        let path = found.path().to_string();
        let base_crate = self.crates[krate].info.ident.as_str();
        // The handles of the object model and the keys of its properties and events.
        if base_crate == "ferroui_base" {
            match found.name.as_str() {
                "Ref" | "WeakRef" => {
                    let class = self
                        .type_args(last)
                        .first()
                        .map(|ty| self.shape_depth(context, ty, depth + 1));
                    return match class {
                        Some(Shape::Class { path, .. }) => Shape::Class {
                            path,
                            by: if found.name == "Ref" {
                                ClassUse::Ref
                            } else {
                                ClassUse::Weak
                            },
                        },
                        _ => Shape::Opaque(format!("{path}<..>")),
                    };
                }
                "StyledProperty" | "DirectProperty" | "AttachedProperty" => {
                    return Shape::PropertyKey(found.name.clone())
                }
                "RoutedEvent" => return Shape::EventKey(found.name.clone()),
                "SharedString" => return Shape::String,
                // The root of the object model, a struct of its own.
                "FerroObject" => {
                    return Shape::Class {
                        path,
                        by: ClassUse::Object,
                    }
                }
                _ => {}
            }
        }
        match found.kind {
            DefKind::Class => Shape::Class {
                path,
                by: ClassUse::Object,
            },
            DefKind::Enum => {
                if self.unit_only(krate, def) {
                    Shape::Enum(path)
                } else {
                    Shape::DataEnum(path)
                }
            }
            DefKind::Struct | DefKind::Union => {
                if self.type_args(last).is_empty() && !self.has_generics(krate, def) {
                    Shape::Struct(path)
                } else {
                    Shape::Opaque(format!("{path}<..>"))
                }
            }
            DefKind::Trait => Shape::Interface(path),
            DefKind::TypeAlias => self.alias_shape(krate, def, depth),
            _ => Shape::Opaque(path),
        }
    }

    fn alias_shape(&self, krate: usize, def: usize, depth: usize) -> Shape {
        let found = &self.crates[krate].defs[def];
        let module = &self.crates[krate].code.modules[found.module];
        match module.items.get(found.item) {
            Some(Item::Type(alias)) if alias.generics.params.is_empty() => {
                let context = TypeContext::new(krate, found.module);
                self.shape_depth(&context, &alias.ty, depth + 1)
            }
            _ => Shape::Opaque(found.path().to_string()),
        }
    }

    pub fn unit_only(&self, krate: usize, def: usize) -> bool {
        let found = &self.crates[krate].defs[def];
        match self.crates[krate].code.modules[found.module]
            .items
            .get(found.item)
        {
            Some(Item::Enum(declared)) => {
                declared.generics.params.is_empty()
                    && declared
                        .variants
                        .iter()
                        .all(|variant| matches!(variant.fields, syn::Fields::Unit))
            }
            _ => false,
        }
    }

    pub fn has_generics(&self, krate: usize, def: usize) -> bool {
        let found = &self.crates[krate].defs[def];
        let generics = match self.crates[krate].code.modules[found.module]
            .items
            .get(found.item)
        {
            Some(Item::Struct(item)) => &item.generics,
            Some(Item::Enum(item)) => &item.generics,
            Some(Item::Union(item)) => &item.generics,
            Some(Item::Trait(item)) => &item.generics,
            Some(Item::Type(item)) => &item.generics,
            _ => return false,
        };
        generics
            .params
            .iter()
            .any(|param| !matches!(param, GenericParam::Lifetime(_)))
    }

    /// Whether a definition has any generic parameter at all, including lifetimes (a type stored
    /// in an opaque handle must be concrete and `'static`).
    pub fn has_any_generics(&self, krate: usize, def: usize) -> bool {
        let found = &self.crates[krate].defs[def];
        let generics = match self.crates[krate].code.modules[found.module]
            .items
            .get(found.item)
        {
            Some(Item::Struct(item)) => &item.generics,
            Some(Item::Enum(item)) => &item.generics,
            Some(Item::Union(item)) => &item.generics,
            Some(Item::Trait(item)) => &item.generics,
            Some(Item::Type(item)) => &item.generics,
            _ => return false,
        };
        !generics.params.is_empty()
    }
}

/// Where a type is written: its crate and module, the type `Self` stands for, and the generic
/// parameters in scope with their bounds (`None` when the bounds say nothing the ABI can use).
pub struct TypeContext {
    pub krate: usize,
    pub module: usize,
    pub self_def: Option<(usize, usize)>,
    pub generics: HashMap<String, Option<Vec<TypeParamBound>>>,
}

impl TypeContext {
    pub fn new(krate: usize, module: usize) -> Self {
        TypeContext {
            krate,
            module,
            self_def: None,
            generics: HashMap::new(),
        }
    }

    /// Adds the type parameters of `generics` with their bounds.
    pub fn add_generics(&mut self, generics: &syn::Generics) {
        for param in &generics.params {
            if let GenericParam::Type(param) = param {
                let bounds: Vec<TypeParamBound> = param.bounds.iter().cloned().collect();
                self.generics.insert(ident_name(&param.ident), Some(bounds));
            } else if let GenericParam::Const(param) = param {
                self.generics.insert(ident_name(&param.ident), None);
            }
        }
        if let Some(clause) = &generics.where_clause {
            for predicate in &clause.predicates {
                if let WherePredicate::Type(predicate) = predicate {
                    if let Type::Path(path) = &predicate.bounded_ty {
                        if let Some(ident) = path.path.get_ident() {
                            let entry = self
                                .generics
                                .entry(ident_name(ident))
                                .or_insert_with(|| Some(Vec::new()));
                            if let Some(bounds) = entry {
                                bounds.extend(predicate.bounds.iter().cloned());
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Whether `text` names `word` as a whole word.
fn mentions_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().last();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
            && !after.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
    })
}

/// The type of an associated type binding (`Item = T`) of a trait bound.
fn assoc_type<'a>(segment: &'a syn::PathSegment, name: &str) -> Option<&'a Type> {
    match &segment.arguments {
        PathArguments::AngleBracketed(arguments) => {
            arguments.args.iter().find_map(|argument| match argument {
                GenericArgument::AssocType(assoc) if assoc.ident == name => Some(&assoc.ty),
                _ => None,
            })
        }
        _ => None,
    }
}

/// Flattens a `use` tree into (path, name it binds, glob).
pub fn flatten_use(
    tree: &UseTree,
    prefix: &mut Vec<String>,
    out: &mut Vec<(Vec<String>, Option<String>, bool)>,
) {
    match tree {
        UseTree::Path(path) => {
            prefix.push(ident_name(&path.ident));
            flatten_use(&path.tree, prefix, out);
            prefix.pop();
        }
        UseTree::Name(name) => {
            let ident = ident_name(&name.ident);
            if ident == "self" {
                out.push((prefix.clone(), prefix.last().cloned(), false));
            } else {
                let mut path = prefix.clone();
                path.push(ident.clone());
                out.push((path, Some(ident), false));
            }
        }
        UseTree::Rename(rename) => {
            let ident = ident_name(&rename.ident);
            let alias = ident_name(&rename.rename);
            let path = if ident == "self" {
                prefix.clone()
            } else {
                let mut path = prefix.clone();
                path.push(ident);
                path
            };
            out.push((path, (alias != "_").then_some(alias), false));
        }
        UseTree::Glob(_) => out.push((prefix.clone(), None, true)),
        UseTree::Group(group) => {
            for item in &group.items {
                flatten_use(item, prefix, out);
            }
        }
    }
}

/// The name of the macro an item invokes (`ferro_class` for `ferroui_base::ferro_class! { .. }`).
pub fn macro_name(mac: &syn::Macro) -> String {
    mac.path
        .segments
        .last()
        .map(|segment| segment.ident.to_string())
        .unwrap_or_default()
}

/// The class and base a `ferro_class!` declares (`Button: ContentControl, ...`).
pub fn class_declaration(tokens: &proc_macro2::TokenStream) -> Option<(String, String)> {
    let mut trees = tokens.clone().into_iter();
    let name = match trees.next()? {
        proc_macro2::TokenTree::Ident(ident) => ident.to_string(),
        _ => return None,
    };
    match trees.next()? {
        proc_macro2::TokenTree::Punct(punct) if punct.as_char() == ':' => {}
        _ => return None,
    }
    let base = match trees.next()? {
        proc_macro2::TokenTree::Ident(ident) => ident.to_string(),
        _ => return None,
    };
    (name.starts_with(|ch: char| ch.is_ascii_uppercase())
        && base.starts_with(|ch: char| ch.is_ascii_uppercase()))
    .then_some((name, base))
}

/// Indexes the definitions and scopes of a crate.
fn index_crate(api: &mut CrateApi) {
    let ident = api.info.ident.clone();
    let mut defs = Vec::new();
    let mut scopes = Vec::new();
    for (module_index, module) in api.code.modules.iter().enumerate() {
        let module_file = &api.code.files[module.file];
        let mut scope = Scope::default();
        for (name, child) in &module.children {
            scope
                .names
                .entry(name.clone())
                .or_default()
                .push(Binding::Module(*child));
        }
        let module_path = std::iter::once(ident.clone())
            .chain(module.path.iter().cloned())
            .collect::<Vec<_>>()
            .join("::");
        let first_def = defs.len();
        for (item_index, item) in module.items.iter().enumerate() {
            let (kind, name, vis, attrs) = match item {
                Item::Struct(item) => (DefKind::Struct, &item.ident, &item.vis, &item.attrs),
                Item::Enum(item) => (DefKind::Enum, &item.ident, &item.vis, &item.attrs),
                Item::Union(item) => (DefKind::Union, &item.ident, &item.vis, &item.attrs),
                Item::Trait(item) => (DefKind::Trait, &item.ident, &item.vis, &item.attrs),
                Item::Type(item) => (DefKind::TypeAlias, &item.ident, &item.vis, &item.attrs),
                Item::Fn(item) => (DefKind::Function, &item.sig.ident, &item.vis, &item.attrs),
                Item::Const(item) => (DefKind::Const, &item.ident, &item.vis, &item.attrs),
                Item::Static(item) => (DefKind::Static, &item.ident, &item.vis, &item.attrs),
                Item::Use(declared) => {
                    let public = matches!(declared.vis, Visibility::Public(_));
                    let use_cfg = cfgs_of(module_file, &declared.attrs);
                    let mut flat = Vec::new();
                    flatten_use(&declared.tree, &mut Vec::new(), &mut flat);
                    for (path, name, glob) in flat {
                        if glob {
                            scope.globs.push((path, public));
                        } else if let Some(name) = name {
                            scope.names.entry(name).or_default().push(Binding::Use(
                                path,
                                public,
                                use_cfg.clone(),
                            ));
                        }
                    }
                    continue;
                }
                Item::ExternCrate(declared) => {
                    let name = declared
                        .rename
                        .as_ref()
                        .map(|(_, rename)| ident_name(rename))
                        .unwrap_or_else(|| ident_name(&declared.ident));
                    let target = ident_name(&declared.ident);
                    if target != "self" {
                        scope.names.entry(name).or_default().push(Binding::Use(
                            vec![String::new(), target],
                            false,
                            Vec::new(),
                        ));
                    }
                    continue;
                }
                Item::Macro(invocation) => {
                    let macro_kind = macro_name(&invocation.mac);
                    if macro_kind == "macro_rules" {
                        if let Some(name) = &invocation.ident {
                            let exported = invocation
                                .attrs
                                .iter()
                                .any(|attr| attr.path().is_ident("macro_export"));
                            defs.push(Def {
                                kind: DefKind::Macro,
                                name: ident_name(name),
                                module: if exported { 0 } else { module_index },
                                item: item_index,
                                declared_pub: exported,
                                hidden: is_hidden(&invocation.attrs),
                                def_path: format!("{ident}::{}", ident_name(name)),
                                public_paths: if exported && !is_hidden(&invocation.attrs) {
                                    vec![format!("{ident}::{}", ident_name(name))]
                                } else {
                                    Vec::new()
                                },
                                base: None,
                                path_cfg: Vec::new(),
                            });
                        }
                    } else if macro_kind == "ferro_class" {
                        if let Some((name, base)) = class_declaration(&invocation.mac.tokens) {
                            scope
                                .names
                                .entry(name.clone())
                                .or_default()
                                .push(Binding::Def(defs.len()));
                            defs.push(Def {
                                kind: DefKind::Class,
                                def_path: format!("{module_path}::{name}"),
                                name,
                                module: module_index,
                                item: item_index,
                                declared_pub: true,
                                hidden: is_hidden(&invocation.attrs),
                                public_paths: Vec::new(),
                                base: Some(base),
                                path_cfg: Vec::new(),
                            });
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            if is_test_only(attrs) {
                continue;
            }
            let name = ident_name(name);
            scope
                .names
                .entry(name.clone())
                .or_default()
                .push(Binding::Def(defs.len()));
            defs.push(Def {
                kind,
                def_path: format!("{module_path}::{name}"),
                name,
                module: module_index,
                item: item_index,
                declared_pub: matches!(vis, Visibility::Public(_)),
                hidden: is_hidden(attrs),
                public_paths: Vec::new(),
                base: None,
                path_cfg: Vec::new(),
            });
        }
        // A class whose struct is written out (`pub struct Visual { .. }` beside
        // `ferro_class! { Visual: StyledElement, .. }`) is one definition: the struct, a class.
        let classes: Vec<usize> = (first_def..defs.len())
            .filter(|&index| defs[index].kind == DefKind::Class)
            .collect();
        for class in classes {
            let name = defs[class].name.clone();
            let twin = (first_def..defs.len()).find(|&index| {
                index != class && defs[index].name == name && defs[index].kind == DefKind::Struct
            });
            if let Some(twin) = twin {
                defs[twin].kind = DefKind::Class;
                defs[twin].base = defs[class].base.clone();
                defs[class].declared_pub = false;
                defs[class].hidden = true;
                if let Some(bindings) = scope.names.get_mut(&name) {
                    bindings.retain(
                        |binding| !matches!(binding, Binding::Def(index) if *index == class),
                    );
                }
            }
        }
        scopes.push(scope);
    }
    api.defs = defs;
    api.scopes = scopes;
}

// ---- signatures --------------------------------------------------------------------------------

/// The receiver of a method.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Receiver {
    None,
    /// `&self`
    Shared,
    /// `&'static self`
    SharedStatic,
    /// `&mut self`
    Exclusive,
    /// `self`
    Value,
    /// `self: Rc<Self>` and the other typed receivers, as written.
    Typed(String),
}

impl Receiver {
    pub fn name(&self) -> String {
        match self {
            Receiver::None => String::new(),
            Receiver::Shared => "&self".to_string(),
            Receiver::SharedStatic => "&'static self".to_string(),
            Receiver::Exclusive => "&mut self".to_string(),
            Receiver::Value => "self".to_string(),
            Receiver::Typed(text) => format!("self: {text}"),
        }
    }
}

/// A parameter of a function.
#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    /// The type as written.
    pub ty: String,
    pub shape: Shape,
}

/// A signature, with its types as written and their shapes.
#[derive(Clone, Debug)]
pub struct Signature {
    pub receiver: Receiver,
    pub params: Vec<Param>,
    pub output: Param,
    pub is_async: bool,
    pub is_unsafe: bool,
    pub is_const: bool,
    /// The type and const parameters of the function and of its `impl`.
    pub generics: Vec<String>,
    /// An `extern "C"` (or other) function of the crate itself.
    pub abi: Option<String>,
    pub variadic: bool,
}

impl Workspace {
    /// The signature of a function written in a module.
    pub fn signature(
        &self,
        krate: usize,
        module: usize,
        sig: &syn::Signature,
        self_def: Option<(usize, usize)>,
        impl_generics: Option<&syn::Generics>,
    ) -> Signature {
        let mut context = TypeContext::new(krate, module);
        context.self_def = self_def;
        let mut generics = Vec::new();
        for generics_of in impl_generics
            .into_iter()
            .chain(std::iter::once(&sig.generics))
        {
            context.add_generics(generics_of);
            for param in &generics_of.params {
                match param {
                    GenericParam::Type(param) => generics.push(ident_name(&param.ident)),
                    GenericParam::Const(param) => generics.push(ident_name(&param.ident)),
                    _ => {}
                }
            }
        }
        let code = &self.crates[krate].code;
        let receiver = match sig.receiver() {
            None => Receiver::None,
            Some(receiver) if receiver.colon_token.is_some() => {
                Receiver::Typed(code.text_in(module, &receiver.ty))
            }
            Some(receiver) => match (&receiver.reference, &receiver.mutability) {
                (Some(_), Some(_)) => Receiver::Exclusive,
                (Some((_, Some(lifetime))), None) if lifetime.ident == "static" => {
                    Receiver::SharedStatic
                }
                (Some(_), None) => Receiver::Shared,
                (None, _) => Receiver::Value,
            },
        };
        let mut params = Vec::new();
        for (index, input) in sig.inputs.iter().enumerate() {
            let FnArg::Typed(typed) = input else { continue };
            let name = match &*typed.pat {
                Pat::Ident(pat) => ident_name(&pat.ident),
                _ => format!("arg{index}"),
            };
            params.push(Param {
                name,
                ty: code.text_in(module, &typed.ty),
                shape: self.shape(&context, &typed.ty),
            });
        }
        let output = match &sig.output {
            ReturnType::Default => Param {
                name: String::new(),
                ty: String::new(),
                shape: Shape::Unit,
            },
            ReturnType::Type(_, ty) => Param {
                name: String::new(),
                ty: code.text_in(module, ty),
                shape: self.shape(&context, ty),
            },
        };
        // A type parameter that only stands for a closure or a conversion of a parameter (`T:
        // Into<String>`) is not generic at the boundary: the argument's type fixes it. Any other
        // (one only the result names, or one nothing names) stays generic.
        let generics = generics
            .into_iter()
            .filter(|name| {
                let erased = params.iter().any(|param| mentions_word(&param.ty, name))
                    && !params
                        .iter()
                        .chain(std::iter::once(&output))
                        .any(|param| param.shape.mentions_generic(name))
                    && !mentions_word(&output.ty, name);
                !erased
            })
            .collect();
        Signature {
            receiver,
            params,
            output,
            is_async: sig.asyncness.is_some(),
            is_unsafe: sig.unsafety.is_some(),
            is_const: sig.constness.is_some(),
            generics,
            abi: sig.abi.as_ref().map(|abi| {
                abi.name
                    .as_ref()
                    .map(|name| name.value())
                    .unwrap_or_else(|| "C".to_string())
            }),
            variadic: sig.variadic.is_some(),
        }
    }
}

// ---- the items of the API ----------------------------------------------------------------------

/// A member of an inherent `impl` (or of an `impl`-like macro block) of a definition.
pub struct Member<'a> {
    pub def: usize,
    pub module: usize,
    pub kind: MemberKind<'a>,
    pub impl_generics: Option<&'a syn::Generics>,
    pub impl_cfg: Vec<String>,
}

pub enum MemberKind<'a> {
    Fn(&'a syn::ImplItemFn),
    /// A function of an `impl`-like macro block (properties and events are declared this way).
    MacroFn(syn::ItemFn),
    Const(&'a syn::ImplItemConst),
    MacroConst(syn::ItemConst),
}

impl Workspace {
    /// The members of the inherent `impl` blocks of the definitions of a crate (in any module).
    pub fn members(&self, krate: usize) -> Vec<Member<'_>> {
        let api = &self.crates[krate];
        let mut members = Vec::new();
        for (module_index, module) in api.code.modules.iter().enumerate() {
            for item in &module.items {
                match item {
                    Item::Impl(block) if block.trait_.is_none() => {
                        if is_test_only(&block.attrs) {
                            continue;
                        }
                        let Type::Path(self_type) = &*block.self_ty else {
                            continue;
                        };
                        let Some(Target::Def(k, d)) =
                            self.resolve_type_path(krate, module_index, &self_type.path)
                        else {
                            continue;
                        };
                        if k != krate {
                            continue;
                        }
                        let impl_cfg = cfgs_of(&api.code.files[module.file], &block.attrs);
                        let generic = block
                            .generics
                            .params
                            .iter()
                            .any(|param| !matches!(param, GenericParam::Lifetime(_)));
                        for member in &block.items {
                            let kind = match member {
                                ImplItem::Fn(function) => MemberKind::Fn(function),
                                ImplItem::Const(constant) => MemberKind::Const(constant),
                                _ => continue,
                            };
                            members.push(Member {
                                def: d,
                                module: module_index,
                                kind,
                                impl_generics: generic.then_some(&block.generics),
                                impl_cfg: impl_cfg.clone(),
                            });
                        }
                    }
                    // The operators and the text of a type: a trait of the standard library that a
                    // language binding has no other way to call.
                    Item::Impl(block) => {
                        let Some(function) = trait_function(block) else {
                            continue;
                        };
                        let Type::Path(self_type) = &*block.self_ty else {
                            continue;
                        };
                        let Some(Target::Def(k, d)) =
                            self.resolve_type_path(krate, module_index, &self_type.path)
                        else {
                            continue;
                        };
                        if k != krate || is_test_only(&block.attrs) {
                            continue;
                        }
                        members.push(Member {
                            def: d,
                            module: module_index,
                            kind: MemberKind::MacroFn(function),
                            impl_generics: None,
                            impl_cfg: cfgs_of(&api.code.files[module.file], &block.attrs),
                        });
                    }
                    Item::Macro(invocation)
                        if macro_name(&invocation.mac) == "ferro_properties" =>
                    {
                        let Some((class, items)) = properties_block(&invocation.mac.tokens) else {
                            continue;
                        };
                        let Some(Target::Def(k, d)) =
                            self.resolve_name(krate, module_index, &class, 0)
                        else {
                            continue;
                        };
                        if k != krate {
                            continue;
                        }
                        for item in items {
                            let kind = match item {
                                Item::Fn(function) => MemberKind::MacroFn(function),
                                Item::Const(constant) => MemberKind::MacroConst(constant),
                                Item::Macro(inner)
                                    if macro_name(&inner.mac) == "ferro_property" =>
                                {
                                    match property_accessor(&inner.mac.tokens) {
                                        Some(function) => MemberKind::MacroFn(function),
                                        None => continue,
                                    }
                                }
                                _ => continue,
                            };
                            members.push(Member {
                                def: d,
                                module: module_index,
                                kind,
                                impl_generics: None,
                                impl_cfg: Vec::new(),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        for (d, def) in api.defs.iter().enumerate() {
            if def.kind != DefKind::Struct || self.has_any_generics(krate, d) {
                continue;
            }
            let Some(Item::Struct(declared)) = api.code.modules[def.module].items.get(def.item)
            else {
                continue;
            };
            for function in value_functions(&self.traits_of(krate, d, &declared.attrs)) {
                members.push(Member {
                    def: d,
                    module: def.module,
                    kind: MemberKind::MacroFn(function),
                    impl_generics: None,
                    impl_cfg: Vec::new(),
                });
            }
        }
        members
    }

    /// The traits a type derives or implements.
    fn traits_of(&self, krate: usize, def: usize, attrs: &[syn::Attribute]) -> Vec<String> {
        let mut traits = self.crates[krate].implements.get(&def).cloned().unwrap_or_default();
        for attribute in attrs.iter().filter(|attribute| attribute.path().is_ident("derive")) {
            let _ = attribute.parse_nested_meta(|meta| {
                traits.extend(meta.path.segments.last().map(|segment| segment.ident.to_string()));
                Ok(())
            });
        }
        traits
    }
}

/// What compares and makes the values of a type that properties and keys hold, as if the type had
/// these methods: `value_equals`, `value_hash` and `value_default` of its `PartialEq`, `Hash` and
/// `Default`.
fn value_functions(traits: &[String]) -> Vec<syn::ItemFn> {
    let has = |name: &str| traits.iter().any(|known| known.rsplit("::").next() == Some(name));
    if !has("PartialEq") || !(has("Hash") || has("ValueTypeRegistration")) {
        return Vec::new();
    }
    let mut functions = vec![syn::parse_quote!(
        /// Whether two values are equal.
        pub fn value_equals(&self, other: &Self) -> bool {}
    )];
    if has("Hash") {
        functions.push(syn::parse_quote!(
            /// A number that is the same for equal values.
            pub fn value_hash(&self) -> i32 {}
        ));
    }
    if has("Default") {
        functions.push(syn::parse_quote!(
            /// The value a type has before anything is set.
            pub fn value_default() -> Self {}
        ));
    }
    functions
}

/// The traits of `std::ops` whose implementations are functions of the ABI.
const OPERATORS: [(&str, &str); 6] = [
    ("Add", "add"),
    ("Sub", "sub"),
    ("Mul", "mul"),
    ("Div", "div"),
    ("Rem", "rem"),
    ("Neg", "neg"),
];

/// What a shim of the operator `name` (`operator_add_vector`) calls: `::std::ops::Add::add`.
pub fn operator_call(name: &str) -> Option<String> {
    match name {
        "value_equals" => return Some("::std::cmp::PartialEq::eq".to_string()),
        "value_hash" => return Some("shim::hash".to_string()),
        "value_default" => return Some("::std::default::Default::default".to_string()),
        _ => {}
    }
    let rest = name.strip_prefix("operator_")?;
    OPERATORS
        .iter()
        .find(|(_, function)| {
            rest.strip_prefix(function)
                .is_some_and(|after| after.is_empty() || after.starts_with('_'))
        })
        .map(|(name, function)| format!("::std::ops::{name}::{function}"))
}

/// The function an implementation of an operator or of `Display` stands for, as if the type had
/// it: `operator_add_vector(self, rhs: Vector) -> Point`, `to_string(&self) -> String`. The name
/// of an operator ends with the type of its right side when that is not the type itself.
pub(crate) fn trait_function(block: &syn::ItemImpl) -> Option<syn::ItemFn> {
    let (None, trait_path, _) = block.trait_.as_ref()? else {
        return None;
    };
    if !block.generics.params.is_empty() {
        return None;
    }
    let segment = trait_path.segments.last()?;
    if segment.ident == "Display" {
        return Some(syn::parse_quote!(
            /// The text of the value, as `Display` writes it.
            pub fn to_string(&self) -> String {}
        ));
    }
    let name = segment.ident.to_string();
    let &(_, function) = OPERATORS.iter().find(|(operator, _)| *operator == name)?;
    let output = block.items.iter().find_map(|item| match item {
        ImplItem::Type(ty) if ty.ident == "Output" => Some(&ty.ty),
        _ => None,
    })?;
    let right = match &segment.arguments {
        syn::PathArguments::AngleBracketed(arguments) => match arguments.args.first()? {
            syn::GenericArgument::Type(ty @ Type::Path(path)) => {
                Some((ty, path.path.segments.last()?.ident.to_string()))
            }
            _ => return None,
        },
        _ => None,
    };
    let suffix = right
        .as_ref()
        .filter(|(_, name)| !matches!(&*block.self_ty, Type::Path(own) if own.path.is_ident(name)))
        .map(|(_, name)| format!("_{}", crate::shims::snake(name)))
        .unwrap_or_default();
    let ident = syn::Ident::new(
        &format!("operator_{function}{suffix}"),
        proc_macro2::Span::call_site(),
    );
    let own = &*block.self_ty;
    let ty = right.map_or(own, |(ty, _)| ty);
    Some(if function == "neg" {
        syn::parse_quote!(
            /// The operator `-` of the type.
            pub fn #ident(self) -> #output {}
        )
    } else {
        syn::parse_quote!(
            /// The operator of the type with this name, as `std::ops` has it.
            pub fn #ident(self, rhs: #ty) -> #output {}
        )
    })
}

/// The class and the items of `ferro_properties! { impl Class [, also [...]] { items } }`.
pub fn properties_block(tokens: &proc_macro2::TokenStream) -> Option<(String, Vec<Item>)> {
    use proc_macro2::{Delimiter, TokenTree};
    let mut trees = tokens.clone().into_iter().peekable();
    match trees.next()? {
        TokenTree::Ident(ident) if ident == "impl" => {}
        _ => return None,
    }
    let class = match trees.next()? {
        TokenTree::Ident(ident) => ident.to_string(),
        _ => return None,
    };
    for tree in trees {
        if let TokenTree::Group(group) = tree {
            if group.delimiter() == Delimiter::Brace {
                let items = syn::parse::Parser::parse2(
                    |input: syn::parse::ParseStream| {
                        let mut items = Vec::new();
                        while !input.is_empty() {
                            items.push(input.parse::<Item>()?);
                        }
                        Ok(items)
                    },
                    group.stream(),
                )
                .ok()?;
                return Some((class, items));
            }
        }
    }
    None
}

/// The function of `ferro_property!( [for Class;] fn ... )`.
pub fn property_accessor(tokens: &proc_macro2::TokenStream) -> Option<syn::ItemFn> {
    use proc_macro2::TokenTree;
    let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
    let start = match trees.first() {
        Some(TokenTree::Ident(ident)) if ident == "for" => {
            trees.iter().position(
                |tree| matches!(tree, TokenTree::Punct(punct) if punct.as_char() == ';'),
            )? + 1
        }
        _ => 0,
    };
    let rest: proc_macro2::TokenStream = trees[start..].iter().cloned().collect();
    syn::parse2::<syn::ItemFn>(rest).ok()
}

/// The doc, `cfg` and deprecation of a member.
pub fn member_attrs<'a>(member: &'a Member<'_>) -> &'a [syn::Attribute] {
    match &member.kind {
        MemberKind::Fn(function) => &function.attrs,
        MemberKind::MacroFn(function) => &function.attrs,
        MemberKind::Const(constant) => &constant.attrs,
        MemberKind::MacroConst(constant) => &constant.attrs,
    }
}

/// Whether a member is `pub`.
pub fn member_is_pub(member: &Member<'_>) -> bool {
    let vis = match &member.kind {
        MemberKind::Fn(function) => &function.vis,
        MemberKind::MacroFn(function) => &function.vis,
        MemberKind::Const(constant) => &constant.vis,
        MemberKind::MacroConst(constant) => &constant.vis,
    };
    matches!(vis, Visibility::Public(_))
}

/// The signature of a member function.
pub fn member_sig<'a>(member: &'a Member<'_>) -> Option<&'a syn::Signature> {
    match &member.kind {
        MemberKind::Fn(function) => Some(&function.sig),
        MemberKind::MacroFn(function) => Some(&function.sig),
        _ => None,
    }
}

/// The documentation and conditions of an item of a trait.
pub fn trait_members(declared: &syn::ItemTrait) -> Vec<&syn::TraitItemFn> {
    declared
        .items
        .iter()
        .filter_map(|item| match item {
            TraitItem::Fn(function) if !is_test_only(&function.attrs) => Some(function),
            _ => None,
        })
        .collect()
}

/// The doc and conditions of attributes, read in the file of a module.
pub fn doc_and_cfg(
    code: &CrateCode,
    module: usize,
    attrs: &[syn::Attribute],
) -> (String, Vec<String>, bool) {
    let mut cfg = code.modules[module].cfg.clone();
    cfg.extend(cfgs_of(&code.files[code.modules[module].file], attrs));
    (doc_text(attrs), cfg, is_deprecated(attrs))
}

/// The features a list of conditions names.
pub fn features(cfg: &[String]) -> Vec<String> {
    features_of(cfg)
}
