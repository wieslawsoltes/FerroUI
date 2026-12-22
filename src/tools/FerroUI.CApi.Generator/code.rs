//! The code of a crate as a tree of modules: every file reached from the first file of the
//! library through `mod` declarations (with `#[path]`), each module with its items, its `cfg`
//! conditions and whether it is reached through public modules. Nothing is built: a `cfg` is
//! recorded with what it guards and never evaluated, so the tree is the same for every target.

use proc_macro2::{LineColumn, TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use syn::ext::IdentExt;
use syn::{Attribute, Expr, Item, Lit, Meta, Visibility};

/// A file of the code with the starts of its lines, so that a token's place gives its text.
pub struct CodeFile {
    pub path: PathBuf,
    pub text: String,
    line_starts: Vec<usize>,
}

impl CodeFile {
    pub fn new(path: PathBuf, text: String) -> Self {
        let mut line_starts = vec![0];
        line_starts.extend(text.match_indices('\n').map(|(index, _)| index + 1));
        CodeFile {
            path,
            text,
            line_starts,
        }
    }

    /// The byte offset of a place of a token (its column counts characters).
    fn offset(&self, place: LineColumn) -> usize {
        let Some(&start) = self.line_starts.get(place.line.saturating_sub(1)) else {
            return self.text.len();
        };
        self.text[start..]
            .char_indices()
            .nth(place.column)
            .map(|(index, _)| start + index)
            .unwrap_or(self.text.len())
            .min(self.text.len())
    }

    /// The text between two places, as written.
    pub fn between(&self, start: LineColumn, end: LineColumn) -> &str {
        let (from, to) = (self.offset(start), self.offset(end));
        if from <= to {
            &self.text[from..to]
        } else {
            ""
        }
    }

    /// The text of `tokens` as written in this file, with runs of white space made one space;
    /// `None` when the tokens have no place in it (made by a macro of this tool).
    pub fn text_of(&self, tokens: impl ToTokens) -> Option<String> {
        let stream = tokens.to_token_stream();
        let (start, end) = extent(&stream)?;
        if start.line == 0 {
            return None;
        }
        let text = self.between(start, end);
        (!text.is_empty()).then(|| squash(text))
    }
}

/// The first and the last place of a token stream.
pub fn extent(stream: &TokenStream) -> Option<(LineColumn, LineColumn)> {
    let mut trees = stream.clone().into_iter();
    let first = trees.next()?;
    let last = trees.last().unwrap_or_else(|| first.clone());
    Some((first.span().start(), last.span().end()))
}

/// The tokens as text when they have no place in a file: spaces only where Rust needs them.
pub fn plain_text(stream: &TokenStream) -> String {
    let mut out = String::new();
    write_plain(stream, &mut out);
    out
}

fn write_plain(stream: &TokenStream, out: &mut String) {
    let mut previous_word = false;
    for tree in stream.clone() {
        match tree {
            TokenTree::Ident(ident) => {
                if previous_word {
                    out.push(' ');
                }
                out.push_str(&ident.to_string());
                previous_word = true;
            }
            TokenTree::Literal(literal) => {
                if previous_word {
                    out.push(' ');
                }
                out.push_str(&literal.to_string());
                previous_word = true;
            }
            TokenTree::Punct(punct) => {
                let ch = punct.as_char();
                if ch == ',' {
                    out.push_str(", ");
                } else if ch == '='
                    && punct.spacing() == proc_macro2::Spacing::Alone
                    && !out.ends_with(['!', '<', '>', '='])
                {
                    out.push_str(" = ");
                } else {
                    out.push(ch);
                }
                previous_word = false;
            }
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    proc_macro2::Delimiter::Parenthesis => ("(", ")"),
                    proc_macro2::Delimiter::Brace => ("{", "}"),
                    proc_macro2::Delimiter::Bracket => ("[", "]"),
                    proc_macro2::Delimiter::None => ("", ""),
                };
                out.push_str(open);
                write_plain(&group.stream(), out);
                out.push_str(close);
                previous_word = false;
            }
        }
    }
    let trimmed = out.trim_end_matches(' ').len();
    out.truncate(trimmed);
}

/// Runs of white space made one space, trimmed.
pub fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A module of a crate.
pub struct Module {
    /// The path below the crate (`["layout", "thickness"]`); empty for the root.
    pub path: Vec<String>,
    /// The file the module's items are in (an index of [`CrateCode::files`]).
    pub file: usize,
    /// The items of the module, without its modules (those are [`Module::children`]).
    pub items: Vec<Item>,
    /// The `cfg` conditions of the module and of the modules above it.
    pub cfg: Vec<String>,
    /// Whether the module is reached through public modules from the root.
    pub public: bool,
    /// Whether the module is declared `pub` (the root is).
    pub declared_pub: bool,
    /// Whether the module or one above it is `#[doc(hidden)]`.
    pub hidden: bool,
    pub parent: Option<usize>,
    /// The modules declared in this one, by name.
    pub children: Vec<(String, usize)>,
    /// The documentation of the module.
    pub doc: String,
}

/// The code of a crate.
pub struct CrateCode {
    pub ident: String,
    pub files: Vec<CodeFile>,
    pub modules: Vec<Module>,
    /// Declarations of files that were not found, and files that did not parse.
    pub warnings: Vec<String>,
}

impl CrateCode {
    /// Reads the code of the crate whose library starts at `lib`.
    pub fn load(ident: &str, lib: &Path) -> CrateCode {
        let mut code = CrateCode {
            ident: ident.to_string(),
            files: Vec::new(),
            modules: Vec::new(),
            warnings: Vec::new(),
        };
        match code.parse(lib) {
            Some((file, parsed)) => {
                let child_dir = lib.parent().unwrap_or(Path::new(".")).to_path_buf();
                let doc = doc_text(&parsed.attrs);
                let root = code.add_module(
                    Vec::new(),
                    file,
                    parsed.items,
                    ModuleContext {
                        cfg: Vec::new(),
                        public: true,
                        declared_pub: true,
                        hidden: false,
                        parent: None,
                        child_dir,
                        inline: false,
                    },
                );
                code.modules[root].doc = doc;
            }
            None => code.warnings.push(format!(
                "{}: the first file of the library was not read",
                lib.display()
            )),
        }
        code
    }

    /// Merges a facade's backing core crate into this crate's module tree so cross-crate
    /// `pub use <source_ident>::...` re-exports resolve as public items of the facade crate with
    /// each source file retaining its original `CodeFile` and token spans (#2423).
    pub fn merge_facade_source(
        &mut self,
        source_ident: &str,
        source_lib: &Path,
        skip_modules: &[&str],
    ) {
        let mut source = CrateCode::load(&self.ident, source_lib);
        if source.modules.is_empty() {
            return;
        }
        let file_offset = self.files.len();
        let mod_offset = self.modules.len();

        // Rewrite `use <source_ident>::...` in the facade's own modules so they resolve through
        // the private `__facade_core` root module attached below.
        let alias = format!("__facade_{source_ident}");
        for module in &mut self.modules {
            for item in &mut module.items {
                if let Item::Use(use_item) = item {
                    rewrite_use_root(&mut use_item.tree, source_ident, &alias);
                }
            }
        }

        // Remap file and module indices in `source` and append them to `self`.
        for module in &mut source.modules {
            module.file += file_offset;
            if let Some(parent) = &mut module.parent {
                *parent += mod_offset;
            }
            for (_, child) in &mut module.children {
                *child += mod_offset;
            }
        }
        self.files.extend(source.files);
        self.warnings.extend(source.warnings);
        self.modules.extend(source.modules);

        // Attach the source crate root as a private hidden module under `self` root.
        let source_root = mod_offset;
        self.modules[source_root].public = false;
        self.modules[source_root].declared_pub = false;
        self.modules[source_root].hidden = true;
        self.modules[source_root].parent = Some(0);
        self.modules[0].children.push((alias, source_root));

        // Merge non-skipped child modules onto matching modules in `self` so `crate::...` paths
        // inside the backing core crate continue to resolve cleanly.
        let skipped: std::collections::HashSet<&str> = skip_modules.iter().copied().collect();
        self.merge_facade_children(0, source_root, "", &skipped);

        // Preserve stable module ordering across the split: keep root first, then public top-level
        // modules (`gpu`, `helpers`, `metal`), then all remaining modules ordered by their module
        // path so generated C ABI files stay deterministic and diff-free across facade splits.
        self.reorder_facade_modules(source_root);
    }

    fn reorder_facade_modules(&mut self, source_root: usize) {
        let len = self.modules.len();
        let mut order: Vec<usize> = (0..len).collect();
        order.sort_by(|&a, &b| {
            let key = |idx: usize| -> (u8, Vec<String>, usize) {
                if idx == 0 {
                    return (0, Vec::new(), idx);
                }
                if idx == source_root {
                    return (5, Vec::new(), idx);
                }
                let path = &self.modules[idx].path;
                let group = match path.first().map(String::as_str) {
                    Some("gpu") => 1,
                    Some("helpers") => 2,
                    Some("metal") => 3,
                    _ => 4,
                };
                if group <= 2 {
                    // Preserve original declaration order inside `gpu` and `helpers`.
                    (group, Vec::new(), idx)
                } else {
                    (group, path.clone(), idx)
                }
            };
            key(a).cmp(&key(b))
        });
        let mut inv = vec![0usize; len];
        for (new_idx, &old_idx) in order.iter().enumerate() {
            inv[old_idx] = new_idx;
        }
        let old_modules = std::mem::take(&mut self.modules);
        let mut slots: Vec<Option<Module>> = old_modules.into_iter().map(Some).collect();
        self.modules = order
            .into_iter()
            .map(|old_idx| {
                let mut module = slots[old_idx].take().expect("bijection");
                if let Some(parent) = &mut module.parent {
                    *parent = inv[*parent];
                }
                for (_, child) in &mut module.children {
                    *child = inv[*child];
                }
                module
            })
            .collect();
    }

    fn merge_facade_children(
        &mut self,
        target_mod: usize,
        source_mod: usize,
        prefix: &str,
        skipped: &std::collections::HashSet<&str>,
    ) {
        let source_children = self.modules[source_mod].children.clone();
        for (name, child_idx) in source_children {
            let full = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}::{name}")
            };
            if skipped.contains(full.as_str()) {
                continue;
            }
            let existing = self.modules[target_mod]
                .children
                .iter()
                .find(|(existing_name, _)| existing_name == &name)
                .map(|(_, idx)| *idx);
            if let Some(existing_idx) = existing {
                self.merge_facade_children(existing_idx, child_idx, &full, skipped);
            } else {
                self.modules[target_mod].children.push((name, child_idx));
            }
        }
    }

    fn parse(&mut self, path: &Path) -> Option<(usize, syn::File)> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                self.warnings.push(format!("{}: {error}", path.display()));
                return None;
            }
        };
        let parsed = match syn::parse_file(&text) {
            Ok(parsed) => parsed,
            Err(error) => {
                let place = error.span().start();
                self.warnings
                    .push(format!("{}:{}: {error}", path.display(), place.line));
                return None;
            }
        };
        self.files.push(CodeFile::new(path.to_path_buf(), text));
        Some((self.files.len() - 1, parsed))
    }

    fn add_module(
        &mut self,
        path: Vec<String>,
        file: usize,
        items: Vec<Item>,
        context: ModuleContext,
    ) -> usize {
        let index = self.modules.len();
        self.modules.push(Module {
            path: path.clone(),
            file,
            items: Vec::new(),
            cfg: context.cfg.clone(),
            public: context.public,
            declared_pub: context.declared_pub,
            hidden: context.hidden,
            parent: context.parent,
            children: Vec::new(),
            doc: String::new(),
        });
        let mut kept = Vec::new();
        for item in items.into_iter().flat_map(read_flags).flat_map(read_collection) {
            let Item::Mod(declared) = item else {
                if let Some(item) = prune(item) {
                    kept.push(item);
                }
                continue;
            };
            if is_test_only(&declared.attrs) {
                continue;
            }
            let name = ident_name(&declared.ident);
            let mut cfg = context.cfg.clone();
            cfg.extend(cfgs_of(&self.files[file], &declared.attrs));
            let child_path: Vec<String> = path.iter().cloned().chain([name.clone()]).collect();
            let declared_pub = matches!(declared.vis, Visibility::Public(_));
            let public = context.public && declared_pub;
            let hidden = context.hidden || is_hidden(&declared.attrs);
            let doc = doc_text(&declared.attrs);
            let child = match declared.content {
                Some((_, inner)) => {
                    let child_dir = context.child_dir.join(&name);
                    Some(self.add_module(
                        child_path,
                        file,
                        inner,
                        ModuleContext {
                            cfg,
                            public,
                            declared_pub,
                            hidden,
                            parent: Some(index),
                            child_dir,
                            inline: true,
                        },
                    ))
                }
                None => {
                    let explicit = path_attribute(&declared.attrs);
                    let candidates: Vec<PathBuf> = match &explicit {
                        Some(relative) => {
                            let base = if context.inline {
                                context.child_dir.clone()
                            } else {
                                self.files[file]
                                    .path
                                    .parent()
                                    .unwrap_or(Path::new("."))
                                    .to_path_buf()
                            };
                            vec![base.join(relative)]
                        }
                        None => vec![
                            context.child_dir.join(format!("{name}.rs")),
                            context.child_dir.join(&name).join("mod.rs"),
                        ],
                    };
                    match candidates.iter().find(|candidate| candidate.is_file()) {
                        Some(found) => {
                            let mod_rs = explicit.is_some()
                                || found.file_name().is_some_and(|file| file == "mod.rs");
                            let child_dir = if mod_rs {
                                found.parent().unwrap_or(Path::new(".")).to_path_buf()
                            } else {
                                found.with_extension("")
                            };
                            match self.parse(found) {
                                Some((child_file, parsed)) => {
                                    let mut doc = doc;
                                    let inner_doc = doc_text(&parsed.attrs);
                                    if !inner_doc.is_empty() {
                                        doc = if doc.is_empty() {
                                            inner_doc
                                        } else {
                                            format!("{doc}\n{inner_doc}")
                                        };
                                    }
                                    let child = self.add_module(
                                        child_path,
                                        child_file,
                                        parsed.items,
                                        ModuleContext {
                                            cfg,
                                            public,
                                            declared_pub,
                                            hidden,
                                            parent: Some(index),
                                            child_dir,
                                            inline: false,
                                        },
                                    );
                                    self.modules[child].doc = doc;
                                    Some(child)
                                }
                                None => None,
                            }
                        }
                        None => {
                            self.warnings.push(format!(
                                "{}: no file for `mod {name}` (looked for {})",
                                self.files[file].path.display(),
                                candidates
                                    .iter()
                                    .map(|candidate| candidate.display().to_string())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ));
                            None
                        }
                    }
                }
            };
            if let Some(child) = child {
                if self.modules[child].doc.is_empty() {
                    self.modules[child].doc = doc_text(&declared.attrs);
                }
                self.modules[index].children.push((name, child));
            }
        }
        self.modules[index].items = kept;
        index
    }

    /// The module at `path` below the root, if any (the first of modules with the same path).
    pub fn module_at(&self, path: &[String]) -> Option<usize> {
        let mut current = 0usize;
        for segment in path {
            current = self.child(current, segment)?;
        }
        (!self.modules.is_empty()).then_some(current)
    }

    /// The module `name` declared in `module`.
    pub fn child(&self, module: usize, name: &str) -> Option<usize> {
        self.modules
            .get(module)?
            .children
            .iter()
            .find(|(child, _)| child == name)
            .map(|(_, index)| *index)
    }

    /// The text of `tokens` as written in the file of `module`.
    pub fn text_in(&self, module: usize, tokens: impl ToTokens) -> String {
        let tokens = tokens.to_token_stream();
        self.files[self.modules[module].file]
            .text_of(&tokens)
            .unwrap_or_else(|| plain_text(&tokens))
    }
}

/// The macros whose bodies the extractor reads: the declarations of classes and the blocks of
/// properties, whose bodies hold items.
pub const READ_MACROS: &[&str] = &["ferro_class", "ferro_properties", "ferro_property"];

/// An item without what the extractor never reads (the bodies of functions that cannot be ones of
/// the table of [`crate::pure`], the values of statics, the bodies of other macros), so that the
/// items of every crate fit in memory; `None` for an item that exists in tests only.
fn prune(item: Item) -> Option<Item> {
    let empty_block = |block: &mut syn::Block| {
        if !crate::pure::may_fit(block) {
            block.stmts.clear();
        }
    };
    Some(match item {
        Item::Fn(mut function) => {
            if is_test_only(&function.attrs) {
                return None;
            }
            empty_block(&mut function.block);
            Item::Fn(function)
        }
        Item::Impl(mut block) => {
            if is_test_only(&block.attrs) {
                return None;
            }
            for member in &mut block.items {
                if let syn::ImplItem::Fn(function) = member {
                    empty_block(&mut function.block);
                }
            }
            Item::Impl(block)
        }
        Item::Trait(mut declared) => {
            for member in &mut declared.items {
                if let syn::TraitItem::Fn(function) = member {
                    if let Some(block) = &mut function.default {
                        empty_block(block);
                    }
                }
            }
            Item::Trait(declared)
        }
        Item::Static(mut declared) => {
            declared.expr = Box::new(Expr::Verbatim(TokenStream::new()));
            Item::Static(declared)
        }
        Item::Macro(mut invocation) => {
            let name = invocation
                .mac
                .path
                .segments
                .last()
                .map(|segment| segment.ident.to_string())
                .unwrap_or_default();
            if !READ_MACROS.contains(&name.as_str()) {
                invocation.mac.tokens = TokenStream::new();
            }
            Item::Macro(invocation)
        }
        other => {
            if is_test_only(item_attrs(&other)) {
                return None;
            }
            other
        }
    })
}

/// The attributes of an item.
pub fn item_attrs(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(item) => &item.attrs,
        Item::Enum(item) => &item.attrs,
        Item::ExternCrate(item) => &item.attrs,
        Item::Fn(item) => &item.attrs,
        Item::ForeignMod(item) => &item.attrs,
        Item::Impl(item) => &item.attrs,
        Item::Macro(item) => &item.attrs,
        Item::Mod(item) => &item.attrs,
        Item::Static(item) => &item.attrs,
        Item::Struct(item) => &item.attrs,
        Item::Trait(item) => &item.attrs,
        Item::TraitAlias(item) => &item.attrs,
        Item::Type(item) => &item.attrs,
        Item::Union(item) => &item.attrs,
        Item::Use(item) => &item.attrs,
        _ => &[],
    }
}

struct ModuleContext {
    cfg: Vec<String>,
    public: bool,
    declared_pub: bool,
    hidden: bool,
    parent: Option<usize>,
    child_dir: PathBuf,
    inline: bool,
}

/// The name of an identifier without its `r#`.
pub fn ident_name(ident: &syn::Ident) -> String {
    let name = ident.to_string();
    name.strip_prefix("r#").map(str::to_string).unwrap_or(name)
}

/// The `#[path = "..."]` of a module declaration.
fn path_attribute(attrs: &[Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| match &attr.meta {
        Meta::NameValue(value) if value.path.is_ident("path") => match &value.value {
            Expr::Lit(literal) => match &literal.lit {
                Lit::Str(text) => Some(text.value()),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    })
}

/// The conditions of the `#[cfg(...)]` attributes, as written.
pub fn cfgs_of(file: &CodeFile, attrs: &[Attribute]) -> Vec<String> {
    attrs
        .iter()
        .filter_map(|attr| match &attr.meta {
            Meta::List(list) if list.path.is_ident("cfg") => Some(
                file.text_of(&list.tokens)
                    .unwrap_or_else(|| plain_text(&list.tokens)),
            ),
            _ => None,
        })
        .collect()
}

/// Whether the attributes make an item exist in tests only (`#[cfg(test)]`, `#[cfg(all(test, ...))]`).
pub fn is_test_only(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| match &attr.meta {
        Meta::List(list) if list.path.is_ident("cfg") => {
            let text = plain_text(&list.tokens);
            text == "test" || text.starts_with("all(test,") || text.starts_with("all(test ,")
        }
        _ => false,
    })
}

/// Whether the attributes hold `#[doc(hidden)]`.
pub fn is_hidden(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| match &attr.meta {
        Meta::List(list) if list.path.is_ident("doc") => plain_text(&list.tokens) == "hidden",
        _ => false,
    })
}

/// Whether the attributes hold `#[deprecated]`.
pub fn is_deprecated(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident("deprecated"))
}

/// The lines of the documentation attributes (`///` and `#[doc = "..."]`), as written after
/// the comment marker.
pub fn doc_lines(attrs: &[Attribute]) -> Vec<String> {
    let mut lines = Vec::new();
    for attr in attrs {
        if let Meta::NameValue(value) = &attr.meta {
            if value.path.is_ident("doc") {
                if let Expr::Lit(literal) = &value.value {
                    if let Lit::Str(text) = &literal.lit {
                        lines.extend(text.value().split('\n').map(str::to_string));
                    }
                }
            }
        }
    }
    lines
}

/// The documentation as Markdown: the lines without the one space after the marker, trimmed at
/// both ends.
pub fn doc_text(attrs: &[Attribute]) -> String {
    let lines: Vec<String> = doc_lines(attrs)
        .into_iter()
        .map(|line| {
            line.strip_prefix(' ')
                .map(str::to_string)
                .unwrap_or(line)
                .trim_end()
                .to_string()
        })
        .collect();
    lines.join("\n").trim().to_string()
}

/// The documentation as one paragraph: every line trimmed, the empty ones left out, joined by
/// one space (the form the classes, properties and events of format 1 have).
pub fn doc_paragraph(attrs: &[Attribute]) -> String {
    doc_lines(attrs)
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The features a set of `cfg` conditions names (`feature = "x"`), sorted, without repeats.
pub fn features_of(cfgs: &[String]) -> Vec<String> {
    let mut features = Vec::new();
    for cfg in cfgs {
        let mut rest = cfg.as_str();
        while let Some(at) = rest.find("feature") {
            rest = &rest[at + "feature".len()..];
            let trimmed = rest.trim_start();
            if let Some(value) = trimmed.strip_prefix('=') {
                let value = value.trim_start();
                if let Some(quoted) = value.strip_prefix('"') {
                    if let Some(end) = quoted.find('"') {
                        features.push(quoted[..end].to_string());
                    }
                }
            }
        }
    }
    features.sort();
    features.dedup();
    features
}

/// The attribute of an enumeration that stands for a set of flags: `#[ferro_flags(i32)]`.
const FLAGS: &str = "ferro_flags";

/// The type of the bits of an enumeration that stands for a set of flags ([`read_flags`]).
pub fn flags_bits(declared: &syn::ItemEnum) -> Option<String> {
    declared
        .attrs
        .iter()
        .find(|attribute| attribute.path().is_ident(FLAGS))
        .and_then(|attribute| attribute.parse_args::<syn::Ident>().ok())
        .map(|bits| bits.to_string())
}

/// The types a `bitflags!` declares, as enumerations of their flags: what they are at the C
/// boundary, with a value that may be several flags at once. Any other item is kept.
fn read_flags(item: Item) -> Vec<Item> {
    struct Flags(Vec<syn::ItemEnum>);
    impl syn::parse::Parse for Flags {
        fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
            let mut found = Vec::new();
            while !input.is_empty() {
                let attrs = input.call(syn::Attribute::parse_outer)?;
                let vis: Visibility = input.parse()?;
                input.parse::<syn::Token![struct]>()?;
                let name: syn::Ident = input.parse()?;
                input.parse::<syn::Token![:]>()?;
                let bits: syn::Ident = input.parse()?;
                let body;
                syn::braced!(body in input);
                let mut values: HashMap<String, i64> = HashMap::new();
                let mut variants: Vec<syn::Variant> = Vec::new();
                while !body.is_empty() {
                    let docs = body.call(syn::Attribute::parse_outer)?;
                    body.parse::<syn::Token![const]>()?;
                    let flag = body.call(syn::Ident::parse_any)?;
                    body.parse::<syn::Token![=]>()?;
                    let value: syn::Expr = body.parse()?;
                    body.parse::<syn::Token![;]>()?;
                    let Some(value) = flags_value(&value, &values) else {
                        continue;
                    };
                    values.insert(flag.to_string(), value);
                    let literal = proc_macro2::Literal::i64_unsuffixed(value);
                    variants.push(syn::parse_quote!(#(#docs)* #flag = #literal));
                }
                if matches!(bits.to_string().as_str(), "i32" | "u32" | "i16" | "u16" | "i8" | "u8") {
                    let marker = syn::Ident::new(FLAGS, name.span());
                    found.push(syn::parse_quote!(#(#attrs)* #[#marker(#bits)] #vis enum #name { #(#variants),* }));
                }
            }
            Ok(Flags(found))
        }
    }
    match &item {
        Item::Macro(invocation)
            if invocation.mac.path.segments.last().is_some_and(|last| last.ident == "bitflags") =>
        {
            match invocation.mac.parse_body::<Flags>() {
                Ok(Flags(found)) if !found.is_empty() => found.into_iter().map(Item::Enum).collect(),
                _ => vec![item],
            }
        }
        _ => vec![item],
    }
}

/// The type a `media_collection_type!` declares, as the struct it is: a shared handle to a list. Any
/// other item is kept.
fn read_collection(item: Item) -> Vec<Item> {
    struct Collection(syn::ItemStruct);
    impl syn::parse::Parse for Collection {
        fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
            let attrs = input.call(syn::Attribute::parse_outer)?;
            let name: syn::Ident = input.parse()?;
            input.parse::<syn::Token![,]>()?;
            let item: syn::Type = input.parse()?;
            Ok(Collection(syn::parse_quote!(#(#attrs)* #[derive(Clone, PartialEq)] pub struct #name(MediaCollection<#item>);)))
        }
    }
    match &item {
        Item::Macro(invocation)
            if invocation.mac.path.segments.last().is_some_and(|last| last.ident == "media_collection_type") =>
        {
            match invocation.mac.parse_body::<Collection>() {
                Ok(Collection(declared)) => vec![Item::Struct(declared)],
                Err(_) => vec![item],
            }
        }
        _ => vec![item],
    }
}

/// The value of a flag: a number, a shift, or the bits of flags before it.
fn flags_value(value: &syn::Expr, known: &HashMap<String, i64>) -> Option<i64> {
    match value {
        syn::Expr::Paren(inner) => flags_value(&inner.expr, known),
        syn::Expr::Binary(both) if matches!(both.op, syn::BinOp::BitOr(_)) => {
            Some(flags_value(&both.left, known)? | flags_value(&both.right, known)?)
        }
        syn::Expr::MethodCall(call) if call.method == "bits" => match &*call.receiver {
            syn::Expr::Path(path) => known.get(&path.path.segments.last()?.ident.to_string()).copied(),
            _ => None,
        },
        other => crate::items::integer_of(&plain_text(&quote::ToTokens::to_token_stream(other))),
    }
}

fn rewrite_use_root(tree: &mut syn::UseTree, from: &str, alias: &str) {
    match tree {
        syn::UseTree::Path(path) if path.ident == from => {
            let span = path.ident.span();
            let inner = syn::UsePath {
                ident: syn::Ident::new(alias, span),
                colon2_token: path.colon2_token,
                tree: path.tree.clone(),
            };
            path.ident = syn::Ident::new("crate", span);
            path.tree = Box::new(syn::UseTree::Path(inner));
        }
        syn::UseTree::Group(group) => {
            for item in &mut group.items {
                rewrite_use_root(item, from, alias);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_are_read_from_conditions() {
        let cfgs = vec![
            "all(feature = \"a\", not(feature=\"b\"))".to_string(),
            "target_os = \"macos\"".to_string(),
        ];
        assert_eq!(features_of(&cfgs), vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn text_comes_from_the_file_as_written() {
        let text = "pub fn f(value: Option< Vec<u8> >) {}\n";
        let parsed: syn::File = syn::parse_file(text).unwrap();
        let file = CodeFile::new(PathBuf::from("x.rs"), text.to_string());
        let Item::Fn(function) = &parsed.items[0] else {
            panic!()
        };
        let syn::FnArg::Typed(argument) = &function.sig.inputs[0] else {
            panic!()
        };
        assert_eq!(file.text_of(&argument.ty).unwrap(), "Option< Vec<u8> >");
    }

    #[test]
    fn plain_text_spaces_only_between_words() {
        let tokens: TokenStream = "all(feature = \"a\", not(test))".parse().unwrap();
        assert_eq!(plain_text(&tokens), "all(feature = \"a\", not(test))");
    }
}
