//! The object model the generic calls of the ABI reach (format 1 of the model): the classes of
//! `ferro_class!` with their bases, which classes can be created (`ferro_class_info!`), the
//! properties and routed events their accessors register (`pub fn x_property() ->
//! StyledProperty<T>` and `pub fn x_event() -> RoutedEvent<Args>`, also inside `ferro_property!`
//! and `ferro_properties!` blocks), their registered names, defaults and documentation, the paths
//! of `rust_paths.rs`, the documentation of the classes and the unit enumerations.
//!
//! The code are read as tokens, in the order they are written, so that a declaration is found
//! wherever the macros of the framework put it. `scripts/generate_api_model.py` composes the
//! classes, properties, events and enumerations of the model from these facts; their IDs come
//! from the append-only tables of `bindings/model/ids/`.

use crate::code::CodeFile;
use crate::json::Json;
use proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree};
use std::path::{Path, PathBuf};

/// The crates the generic calls know: (directory, crate).
pub const FACT_CRATES: &[(&str, &str)] = &[
    ("src/FerroUI.Base", "ferroui_base"),
    ("src/FerroUI.Geometry", "ferroui_base"),
    ("src/FerroUI.Platform.Core", "ferroui_base"),
    ("src/FerroUI.Graphics.Contracts", "ferroui_base"),
    ("src/FerroUI.Rendering.Contracts", "ferroui_base"),
    ("src/FerroUI.Windowing.Contracts", "ferroui_base"),
    ("src/FerroUI.Compositor", "ferroui_base"),
    ("src/FerroUI.Controls", "ferroui_controls"),
    ("src/FerroUI.Accessibility.Contracts", "ferroui_controls"),
];

/// Public types whose simple name another public type of the crate has: the name the model gives
/// each.
const SCOPED_PATHS: &[(&str, &str)] = &[(
    "ferroui_controls::navigation::NavigationEventArgs",
    "FrameNavigationEventArgs",
)];

/// The facts of the object model, in the order the code state them.
#[derive(Default)]
pub struct Facts {
    paths: Vec<(String, String)>,
    ambiguous: Vec<String>,
    bases: Vec<(String, String)>,
    crate_of: Vec<(String, String)>,
    creatable: Vec<String>,
    /// owner -> (kind, snake, type, target, holder)
    properties: Vec<(String, Vec<Json>)>,
    /// owner -> (kind, snake, type, holder)
    read_only: Vec<(String, Vec<Json>)>,
    /// owner -> (snake, args)
    events: Vec<(String, Vec<Json>)>,
    property_details: Vec<Json>,
    event_details: Vec<Json>,
    class_docs: Vec<(String, String)>,
    enums: Vec<(String, Json)>,
    left_out: Vec<String>,
}

fn push_to(list: &mut Vec<(String, Vec<Json>)>, owner: &str, value: Json) {
    match list.iter_mut().find(|(name, _)| name == owner) {
        Some((_, values)) => values.push(value),
        None => list.push((owner.to_string(), vec![value])),
    }
}

impl Facts {
    /// Reads the facts of the crates the generic calls know, under `root`.
    pub fn read(root: &Path) -> Result<Facts, String> {
        let mut facts = Facts::default();
        for (directory, krate) in FACT_CRATES {
            let paths_file = root.join(directory).join("rust_paths.rs");
            if paths_file.is_file() {
                facts.read_paths(&paths_file, krate)?;
            }
        }
        for (directory, krate) in FACT_CRATES {
            let base = root.join(directory);
            for path in rust_files(&base) {
                let text = std::fs::read_to_string(&path)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                facts.read_docs_and_enums(&text, krate);
                let relative = path.strip_prefix(&base).unwrap_or(&path).to_path_buf();
                facts.read_file(&path, &relative, text, krate)?;
            }
        }
        Ok(facts)
    }

    fn add_path(&mut self, name: &str, path: &str) {
        if let Some(entry) = self.paths.iter_mut().find(|(known, _)| known == name) {
            if entry.1 != path && !self.ambiguous.iter().any(|known| known == name) {
                self.ambiguous.push(name.to_string());
            }
            entry.1 = path.to_string();
        } else {
            self.paths.push((name.to_string(), path.to_string()));
        }
    }

    /// The paths of `rust_paths.rs`: every `crate::a::B` it names.
    fn read_paths(&mut self, path: &Path, krate: &str) -> Result<(), String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let stream: TokenStream = text
            .parse()
            .map_err(|error| format!("{}: {error:?}", path.display()))?;
        let mut found = Vec::new();
        crate_paths(&stream, &mut found);
        for relative in found {
            if relative.starts_with("ferro_rust_paths") {
                continue;
            }
            let name = relative
                .rsplit("::")
                .next()
                .unwrap_or(&relative)
                .to_string();
            let public = format!("{krate}::{relative}");
            let model_name = SCOPED_PATHS
                .iter()
                .find(|(scoped, _)| *scoped == public)
                .map(|(_, alias)| alias.to_string())
                .unwrap_or(name);
            self.add_path(&model_name, &public);
        }
        Ok(())
    }

    /// The documentation of the public structs at the start of a line, and the public
    /// enumerations whose members are all units, read line by line.
    fn read_docs_and_enums(&mut self, raw: &str, krate: &str) {
        let lines: Vec<&str> = raw.split('\n').collect();
        for (index, line) in lines.iter().enumerate() {
            if let Some(name) = line.strip_prefix("pub struct ").and_then(type_name) {
                if !self.class_docs.iter().any(|(known, _)| known == &name) {
                    self.class_docs.push((name, doc_before(&lines, index)));
                }
                continue;
            }
            let Some(rest) = line.strip_prefix("pub enum ") else {
                continue;
            };
            let Some(name) = type_name(rest) else {
                continue;
            };
            if !rest[name.len()..].trim_start().starts_with('{') {
                continue;
            }
            let Some(start) = raw.find(line) else {
                continue;
            };
            let Some(brace) = raw[start..].find('{').map(|offset| start + offset) else {
                continue;
            };
            let end = matching_char(raw, brace, '{', '}');
            let block = &raw[brace + 1..end.min(raw.len())];
            let block_lines: Vec<&str> = block.split('\n').collect();
            let mut members = Vec::new();
            let mut value: i64 = 0;
            let mut unit_only = true;
            for (position, member_line) in block_lines.iter().enumerate() {
                let stripped = member_line.trim();
                if stripped.is_empty() || stripped.starts_with("//") || stripped.starts_with('#') {
                    continue;
                }
                match enum_member(stripped) {
                    Some((member, explicit)) => {
                        if let Some(explicit) = explicit {
                            value = explicit;
                        }
                        members.push(Json::Array(vec![
                            Json::from(member),
                            Json::Int(value),
                            Json::from(doc_before(&block_lines, position)),
                        ]));
                        value += 1;
                    }
                    None => {
                        unit_only = false;
                        break;
                    }
                }
            }
            if unit_only
                && !members.is_empty()
                && !self.enums.iter().any(|(known, _)| known == &name)
            {
                let doc = doc_before(&lines, index);
                let effective_krate = self
                    .paths
                    .iter()
                    .find(|(known, _)| known == &name)
                    .and_then(|(_, path)| path.split("::").next())
                    .unwrap_or(krate);
                self.enums.push((
                    name,
                    Json::object()
                        .with("crate", effective_krate)
                        .with("members", Json::Array(members))
                        .with("doc", doc),
                ));
            }
        }
    }

    fn read_file(
        &mut self,
        path: &Path,
        relative: &Path,
        text: String,
        krate: &str,
    ) -> Result<(), String> {
        let stream: TokenStream = match text.parse() {
            Ok(stream) => stream,
            Err(error) => return Err(format!("{}: {error:?}", path.display())),
        };
        let file = CodeFile::new(path.to_path_buf(), text);
        let lines: Vec<&str> = file.text.split('\n').collect();
        let aliases = scoped_aliases(&file.text, krate, relative);
        let mut scan = Scan {
            facts: self,
            file: &file,
            lines: &lines,
            krate,
            aliases,
            last_impl: None,
            last_property_for: None,
        };
        scan.walk(&stream);
        Ok(())
    }

    /// The facts as JSON, for `scripts/generate_api_model.py`.
    pub fn to_json(&self) -> Json {
        let pairs = |list: &Vec<(String, String)>| {
            Json::Object(
                list.iter()
                    .map(|(k, v)| (k.clone(), Json::from(v)))
                    .collect(),
            )
        };
        let lists = |list: &Vec<(String, Vec<Json>)>| {
            Json::Object(
                list.iter()
                    .map(|(k, v)| (k.clone(), Json::Array(v.clone())))
                    .collect(),
            )
        };
        Json::object()
            .with("paths", pairs(&self.paths))
            .with("ambiguous", self.ambiguous.clone())
            .with("bases", pairs(&self.bases))
            .with("crate_of", pairs(&self.crate_of))
            .with("creatable", self.creatable.clone())
            .with("properties", lists(&self.properties))
            .with("read_only", lists(&self.read_only))
            .with("events", lists(&self.events))
            .with(
                "property_details",
                Json::Array(self.property_details.clone()),
            )
            .with("event_details", Json::Array(self.event_details.clone()))
            .with("class_docs", pairs(&self.class_docs))
            .with("enums", Json::Object(self.enums.clone()))
            .with("left_out", self.left_out.clone())
    }

    /// The routed events of the classes: (crate, owner class, registered name, argument type).
    pub fn routed_events(&self) -> Vec<(String, String, String, String)> {
        let mut out = Vec::new();
        for (owner, events) in &self.events {
            let krate = self
                .crate_of
                .iter()
                .find(|(name, _)| name == owner)
                .map(|(_, krate)| krate.clone());
            let Some(krate) = krate else { continue };
            for event in events {
                let Json::Array(parts) = event else { continue };
                let (Some(Json::Str(snake)), Some(Json::Str(args))) = (parts.first(), parts.get(1))
                else {
                    continue;
                };
                let name = self
                    .event_details
                    .iter()
                    .find_map(|detail| match detail {
                        Json::Array(parts)
                            if parts.first() == Some(&Json::Str(owner.clone()))
                                && parts.get(1) == Some(&Json::Str(snake.clone())) =>
                        {
                            match parts.get(2) {
                                Some(Json::Object(entries)) => entries
                                    .iter()
                                    .find(|(key, _)| key == "name")
                                    .and_then(|(_, value)| match value {
                                        Json::Str(name) => Some(name.clone()),
                                        _ => None,
                                    }),
                                _ => None,
                            }
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| {
                        snake
                            .split('_')
                            .filter(|word| !word.is_empty())
                            .map(|word| word[..1].to_uppercase() + &word[1..])
                            .collect()
                    });
                out.push((krate.clone(), owner.clone(), name, args.clone()));
            }
        }
        out
    }

    /// The number of classes, properties and events found.
    pub fn counts(&self) -> (usize, usize, usize) {
        (
            self.bases.len(),
            self.properties
                .iter()
                .map(|(_, list)| list.len())
                .sum::<usize>()
                + self
                    .read_only
                    .iter()
                    .map(|(_, list)| list.len())
                    .sum::<usize>(),
            self.events.iter().map(|(_, list)| list.len()).sum(),
        )
    }
}

/// The token scan of one file.
struct Scan<'a> {
    facts: &'a mut Facts,
    file: &'a CodeFile,
    lines: &'a [&'a str],
    krate: &'a str,
    aliases: Vec<(String, String)>,
    /// The type of the last `impl Type {` (or `impl Type, also [...] {`) seen.
    last_impl: Option<String>,
    /// The class of the last `ferro_property!(for Class; ...` seen; `None` after a
    /// `ferro_property!(` without `for`.
    last_property_for: Option<String>,
}

fn is_ident(tree: Option<&TokenTree>, name: &str) -> bool {
    matches!(tree, Some(TokenTree::Ident(ident)) if ident == name)
}

fn is_punct(tree: Option<&TokenTree>, ch: char) -> bool {
    matches!(tree, Some(TokenTree::Punct(punct)) if punct.as_char() == ch)
}

fn ident_of(tree: Option<&TokenTree>) -> Option<String> {
    match tree {
        Some(TokenTree::Ident(ident)) => Some(ident.to_string()),
        _ => None,
    }
}

fn group_of(tree: Option<&TokenTree>, delimiter: Delimiter) -> Option<&proc_macro2::Group> {
    match tree {
        Some(TokenTree::Group(group)) if group.delimiter() == delimiter => Some(group),
        _ => None,
    }
}

fn starts_upper(name: &str) -> bool {
    name.starts_with(|ch: char| ch.is_ascii_uppercase())
}

impl Scan<'_> {
    fn walk(&mut self, stream: &TokenStream) {
        let trees: Vec<TokenTree> = stream.clone().into_iter().collect();
        let mut index = 0;
        while index < trees.len() {
            let tree = &trees[index];
            if let TokenTree::Ident(ident) = tree {
                let word = ident.to_string();
                match word.as_str() {
                    "impl" => {
                        if let Some(name) =
                            ident_of(trees.get(index + 1)).filter(|name| starts_upper(name))
                        {
                            let plain = group_of(trees.get(index + 2), Delimiter::Brace).is_some();
                            let also = is_punct(trees.get(index + 2), ',')
                                && is_ident(trees.get(index + 3), "also")
                                && group_of(trees.get(index + 4), Delimiter::Bracket).is_some()
                                && group_of(trees.get(index + 5), Delimiter::Brace).is_some();
                            if plain || also {
                                self.last_impl = Some(name);
                            }
                        }
                    }
                    "ferro_property" if is_punct(trees.get(index + 1), '!') => {
                        if let Some(group) = group_of(trees.get(index + 2), Delimiter::Parenthesis)
                        {
                            let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                            self.last_property_for =
                                if is_ident(inner.first(), "for") && is_punct(inner.get(2), ';') {
                                    ident_of(inner.get(1)).filter(|name| starts_upper(name))
                                } else {
                                    None
                                };
                        }
                    }
                    "ferro_class" if is_punct(trees.get(index + 1), '!') => {
                        let group = group_of(trees.get(index + 2), Delimiter::Parenthesis)
                            .or_else(|| group_of(trees.get(index + 2), Delimiter::Brace));
                        if let Some(group) = group {
                            let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                            let colon = matches!(inner.get(1), Some(TokenTree::Punct(punct)) if punct.as_char() == ':' && punct.spacing() == Spacing::Alone);
                            if let (Some(name), true, Some(base)) =
                                (ident_of(inner.first()), colon, ident_of(inner.get(2)))
                            {
                                if starts_upper(&name) && starts_upper(&base) {
                                    match self
                                        .facts
                                        .bases
                                        .iter_mut()
                                        .find(|(known, _)| *known == name)
                                    {
                                        Some(entry) => entry.1 = base,
                                        None => self.facts.bases.push((name.clone(), base)),
                                    }
                                    match self
                                        .facts
                                        .crate_of
                                        .iter_mut()
                                        .find(|(known, _)| *known == name)
                                    {
                                        Some(entry) => entry.1 = self.krate.to_string(),
                                        None => {
                                            self.facts.crate_of.push((name, self.krate.to_string()))
                                        }
                                    }
                                }
                            }
                        }
                    }
                    "ferro_class_info" if is_punct(trees.get(index + 1), '!') => {
                        if let Some(group) = group_of(trees.get(index + 2), Delimiter::Parenthesis)
                        {
                            let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                            if let (Some(name), Some(body)) = (
                                ident_of(inner.first()),
                                group_of(inner.get(1), Delimiter::Brace),
                            ) {
                                let body: Vec<TokenTree> = body.stream().into_iter().collect();
                                if starts_upper(&name)
                                    && is_ident(body.first(), "new")
                                    && is_punct(body.get(1), ':')
                                    && !self.facts.creatable.contains(&name)
                                {
                                    self.facts.creatable.push(name);
                                }
                            }
                        }
                    }
                    "pub" => {
                        if let Some(skip) = self.accessor(&trees, index) {
                            index = skip;
                            continue;
                        }
                    }
                    _ => {}
                }
            }
            if let TokenTree::Group(group) = tree {
                self.walk(&group.stream());
            }
            index += 1;
        }
    }

    /// `pub fn x_property() -> StyledProperty<T> { body }` (or an event) at `index`: records it
    /// and returns the index to go on from (the body is walked as well).
    fn accessor(&mut self, trees: &[TokenTree], index: usize) -> Option<usize> {
        if !is_ident(trees.get(index + 1), "fn") {
            return None;
        }
        let name = ident_of(trees.get(index + 2))?;
        let params = group_of(trees.get(index + 3), Delimiter::Parenthesis)?;
        if !params.stream().is_empty()
            || !is_punct(trees.get(index + 4), '-')
            || !is_punct(trees.get(index + 5), '>')
        {
            return None;
        }
        let kind = ident_of(trees.get(index + 6))?;
        if !is_punct(trees.get(index + 7), '<') {
            return None;
        }
        let (snake, is_event) = if let Some(snake) = name.strip_suffix("_property") {
            if !matches!(
                kind.as_str(),
                "StyledProperty" | "DirectProperty" | "AttachedProperty"
            ) {
                return None;
            }
            (snake.to_string(), false)
        } else if let Some(snake) = name.strip_suffix("_event") {
            if kind != "RoutedEvent" {
                return None;
            }
            (snake.to_string(), true)
        } else {
            return None;
        };
        if snake.is_empty() {
            return None;
        }
        // The type arguments: up to the `>` that closes the `<` (every `>` counts, as in `->`).
        let open = index + 7;
        let mut depth = 0usize;
        let mut close = None;
        for (position, tree) in trees.iter().enumerate().skip(open) {
            if is_punct(Some(tree), '<') {
                depth += 1;
            } else if is_punct(Some(tree), '>') {
                depth -= 1;
                if depth == 0 {
                    close = Some(position);
                    break;
                }
            }
        }
        let close = close?;
        let arguments = self
            .file
            .between(trees[open].span().end(), trees[close].span().start())
            .to_string();
        let arguments = self.qualify(&arguments);
        let argument_trees = &trees[open + 1..close];
        let body = trees[close + 1..]
            .iter()
            .find_map(|tree| group_of(Some(tree), Delimiter::Brace));
        let body_trees: Vec<TokenTree> = body
            .map(|body| body.stream().into_iter().collect())
            .unwrap_or_default();
        let line = trees[index].span().start().line;
        let doc = doc_before(self.lines, line.saturating_sub(1));
        let holder = self.last_impl.clone();
        let owner = self.last_property_for.clone().or_else(|| holder.clone());
        let registered = registered_name(&body_trees);
        if is_event {
            if let Some(owner) = owner {
                let args = squash_keep(&arguments);
                push_to(
                    &mut self.facts.events,
                    &owner,
                    Json::Array(vec![Json::from(&snake), Json::from(args)]),
                );
                self.facts.event_details.push(Json::Array(vec![
                    Json::from(&owner),
                    Json::from(&snake),
                    Json::object().with("name", registered).with("doc", doc),
                ]));
            }
        } else if let (Some(owner), Some(holder)) = (owner, holder) {
            let default = self.registered_default(&body_trees);
            self.facts.property_details.push(Json::Array(vec![
                Json::from(&owner),
                Json::from(&snake),
                Json::object()
                    .with("name", registered)
                    .with("default", default)
                    .with("doc", doc),
            ]));
            let mut value_type = arguments.clone();
            let mut read_only = false;
            if kind == "DirectProperty" {
                let parts = split_top_level(argument_trees);
                if parts.len() != 2 {
                    return Some(close + 1);
                }
                value_type = self.qualify(&self.text_of_trees(parts[1]));
                if direct_without_setter(&body_trees) {
                    read_only = true;
                }
            }
            if read_only {
                self.facts.left_out.push(format!(
                    "{owner}.{snake}: a direct property without a setter"
                ));
                push_to(
                    &mut self.facts.read_only,
                    &owner,
                    Json::Array(vec![
                        Json::from(&kind),
                        Json::from(&snake),
                        Json::from(value_type),
                        Json::from(holder),
                    ]),
                );
            } else {
                let target = (kind == "AttachedProperty")
                    .then(|| attached_target(&body_trees).unwrap_or_else(|| "Control".to_string()));
                push_to(
                    &mut self.facts.properties,
                    &owner,
                    Json::Array(vec![
                        Json::from(&kind),
                        Json::from(&snake),
                        Json::from(value_type),
                        Json::from(target),
                        Json::from(holder),
                    ]),
                );
            }
        }
        Some(close + 1)
    }

    /// The text of tokens as written, trimmed.
    fn text_of_trees(&self, trees: &[TokenTree]) -> String {
        match (trees.first(), trees.last()) {
            (Some(first), Some(last)) => self
                .file
                .between(first.span().start(), last.span().end())
                .trim()
                .to_string(),
            _ => String::new(),
        }
    }

    /// Names a type of the file by the name the model gives it (`SCOPED_PATHS`).
    fn qualify(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (from, to) in &self.aliases {
            out = replace_word(&out, from, to);
        }
        out
    }

    /// The default value a registration names: the argument after the name (or the argument of
    /// `StyledPropertyOptions::new(...)`), as written.
    fn registered_default(&self, body: &[TokenTree]) -> Option<String> {
        let (level, start) = find_in_order(body, &mut |level, index| {
            (name_literal(&level[index]).is_some() && is_punct(level.get(index + 1), ','))
                .then(|| (level.to_vec(), index + 2))
        })?;
        let rest = &level[start..];
        if is_ident(rest.first(), "StyledPropertyOptions")
            && is_punct(rest.get(1), ':')
            && is_punct(rest.get(2), ':')
            && is_ident(rest.get(3), "new")
        {
            let group = group_of(rest.get(4), Delimiter::Parenthesis)?;
            let inner: Vec<TokenTree> = group.stream().into_iter().collect();
            let value = crate::code::squash(&self.text_of_trees(&inner));
            return (!value.is_empty()).then_some(value);
        }
        let mut depth = 0usize;
        let mut end = rest.len();
        for (index, tree) in rest.iter().enumerate() {
            if is_punct(Some(tree), '<') {
                depth += 1;
            } else if is_punct(Some(tree), '>') {
                if depth == 0 {
                    end = index;
                    break;
                }
                depth -= 1;
            } else if is_punct(Some(tree), ',') && depth == 0 {
                end = index;
                break;
            }
        }
        let value = crate::code::squash(&self.text_of_trees(&rest[..end]));
        (!value.is_empty()).then_some(value)
    }
}

/// The first answer of `find` for a token, visiting the tokens in the order they are written
/// (a group before what follows it); documentation attributes are left out. `find` gets the
/// tokens of the token's level and its index there.
fn find_in_order<T>(
    trees: &[TokenTree],
    find: &mut impl FnMut(&[TokenTree], usize) -> Option<T>,
) -> Option<T> {
    let kept = without_doc_attributes(trees);
    for index in 0..kept.len() {
        if let Some(found) = find(&kept, index) {
            return Some(found);
        }
        if let TokenTree::Group(group) = &kept[index] {
            let inner: Vec<TokenTree> = group.stream().into_iter().collect();
            if let Some(found) = find_in_order(&inner, find) {
                return Some(found);
            }
        }
    }
    None
}

/// The trees without `#[doc = ...]` (what `///` comments are as tokens).
fn without_doc_attributes(trees: &[TokenTree]) -> Vec<TokenTree> {
    let mut kept = Vec::with_capacity(trees.len());
    let mut index = 0;
    while index < trees.len() {
        if is_punct(trees.get(index), '#') {
            let bang = usize::from(is_punct(trees.get(index + 1), '!'));
            if let Some(group) = group_of(trees.get(index + 1 + bang), Delimiter::Bracket) {
                if is_ident(group.stream().into_iter().next().as_ref(), "doc") {
                    index += 2 + bang;
                    continue;
                }
            }
        }
        kept.push(trees[index].clone());
        index += 1;
    }
    kept
}

/// The text of a string literal that is a name (`"ClickMode"`, `"Grid.Row"`).
fn name_literal(tree: &TokenTree) -> Option<String> {
    let TokenTree::Literal(literal) = tree else {
        return None;
    };
    let text = literal.to_string();
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    let mut chars = inner.chars();
    let first = chars.next()?;
    ((first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.'))
    .then(|| inner.to_string())
}

/// The name a registration gives: the first string literal of the body that is a name.
fn registered_name(body: &[TokenTree]) -> Option<String> {
    find_in_order(body, &mut |level, index| name_literal(&level[index]))
}

/// Whether `register_direct::<..>(name, getter, None, ..)` registers no setter.
fn direct_without_setter(body: &[TokenTree]) -> bool {
    find_in_order(body, &mut |level, index| {
        let TokenTree::Ident(ident) = &level[index] else {
            return None;
        };
        if ident != "register_direct" && ident != "register_direct_with" {
            return None;
        }
        if !(is_punct(level.get(index + 1), ':')
            && is_punct(level.get(index + 2), ':')
            && is_punct(level.get(index + 3), '<'))
        {
            return None;
        }
        // The call's arguments: the first parenthesis after the type arguments.
        let call = level[index + 4..]
            .iter()
            .find_map(|tree| group_of(Some(tree), Delimiter::Parenthesis))?;
        let inner: Vec<TokenTree> = call.stream().into_iter().collect();
        let parts = split_top_level(&inner);
        Some(parts.len() >= 3 && parts[2].len() == 1 && is_ident(parts[2].first(), "None"))
    })
    .unwrap_or(false)
}

/// The target class of `register_attached::<Owner, Target, ..>`.
fn attached_target(body: &[TokenTree]) -> Option<String> {
    find_in_order(body, &mut |level, index| {
        let TokenTree::Ident(ident) = &level[index] else {
            return None;
        };
        if (ident == "register_attached" || ident == "register_attached_with")
            && is_punct(level.get(index + 1), ':')
            && is_punct(level.get(index + 2), ':')
            && is_punct(level.get(index + 3), '<')
            && ident_of(level.get(index + 4)).is_some()
            && is_punct(level.get(index + 5), ',')
        {
            return ident_of(level.get(index + 6));
        }
        None
    })
}

/// The parts of a list of tokens between its commas at the top level (`<` and `>` count).
fn split_top_level(trees: &[TokenTree]) -> Vec<&[TokenTree]> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (index, tree) in trees.iter().enumerate() {
        if is_punct(Some(tree), '<') {
            depth += 1;
        } else if is_punct(Some(tree), '>') {
            depth -= 1;
        } else if is_punct(Some(tree), ',') && depth == 0 {
            parts.push(&trees[start..index]);
            start = index + 1;
        }
    }
    if start < trees.len() {
        parts.push(&trees[start..]);
    }
    parts
}

/// Every path that starts with `crate::` in a token stream, without its `crate::`.
fn crate_paths(stream: &TokenStream, out: &mut Vec<String>) {
    let trees: Vec<TokenTree> = stream.clone().into_iter().collect();
    let mut index = 0;
    while index < trees.len() {
        if let TokenTree::Group(group) = &trees[index] {
            crate_paths(&group.stream(), out);
            index += 1;
            continue;
        }
        if is_ident(trees.get(index), "crate")
            && is_punct(trees.get(index + 1), ':')
            && is_punct(trees.get(index + 2), ':')
        {
            let mut segments = Vec::new();
            let mut at = index + 3;
            while let Some(segment) = ident_of(trees.get(at)) {
                segments.push(segment);
                if is_punct(trees.get(at + 1), ':') && is_punct(trees.get(at + 2), ':') {
                    at += 3;
                } else {
                    at += 1;
                    break;
                }
            }
            if !segments.is_empty() {
                out.push(segments.join("::"));
            }
            index = at;
            continue;
        }
        index += 1;
    }
}

/// The aliases of `SCOPED_PATHS` a file names: the module of the type itself, and files that
/// import it.
fn scoped_aliases(text: &str, krate: &str, relative: &Path) -> Vec<(String, String)> {
    let module: Vec<String> = relative
        .with_extension("")
        .iter()
        .map(|part| part.to_string_lossy().to_string())
        .filter(|part| part != "lib" && part != "mod")
        .collect();
    let mut aliases = Vec::new();
    for (path, alias) in SCOPED_PATHS {
        let segments: Vec<&str> = path.split("::").collect();
        let (name, parent) = segments.split_last().unwrap_or((&"", &[]));
        let parent: Vec<String> = parent.iter().map(|part| part.to_string()).collect();
        let mut own = vec![krate.to_string()];
        own.extend(module.iter().cloned());
        let module_tail = parent
            .iter()
            .skip(1)
            .cloned()
            .collect::<Vec<_>>()
            .join("::");
        let imported = !module_tail.is_empty()
            && (text.contains(&format!("{module_tail}::{name}"))
                || text.contains(&format!("{module_tail}::{{")) && text.contains(name));
        if parent == own || (parent.first().map(String::as_str) == Some(krate) && imported) {
            aliases.push((name.to_string(), alias.to_string()));
        }
    }
    aliases
}

/// Replaces `from` with `to` where it is a whole word.
fn replace_word(text: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(from) {
        let before_ok = rest[..at]
            .chars()
            .last()
            .is_none_or(|ch| !(ch.is_alphanumeric() || ch == '_'));
        let after = &rest[at + from.len()..];
        let after_ok = after
            .chars()
            .next()
            .is_none_or(|ch| !(ch.is_alphanumeric() || ch == '_'));
        out.push_str(&rest[..at]);
        out.push_str(if before_ok && after_ok { to } else { from });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The event argument text with its white space made single spaces (as format 1 has it).
fn squash_keep(text: &str) -> String {
    crate::code::squash(text)
}

/// The `.rs` files of a directory in the order the model reads them: the files of a directory
/// (sorted) before its subdirectories (sorted), without tests and build outputs.
pub fn rust_files(directory: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(directory) else {
        return out;
    };
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if name != "tests" && name != "target" && !name.ends_with("_tests") {
                dirs.push(name);
            }
        } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") && name != "tests.rs" {
            files.push(name);
        }
    }
    files.sort();
    dirs.sort();
    out.extend(files.into_iter().map(|name| directory.join(name)));
    for name in dirs {
        out.extend(rust_files(&directory.join(name)));
    }
    out
}

/// The `///` documentation above line `index` (0-based), attributes skipped, as one paragraph.
pub fn doc_before(lines: &[&str], index: usize) -> String {
    let mut collected = Vec::new();
    let mut at = index;
    while at > 0 {
        at -= 1;
        let line = lines[at].trim_start();
        if let Some(doc) = line.strip_prefix("///") {
            collected.push(doc.trim());
        } else if line.starts_with("#[") {
            continue;
        } else {
            break;
        }
    }
    collected.reverse();
    collected
        .into_iter()
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

/// The name a declaration line starts with (an identifier that starts with an upper-case letter).
fn type_name(rest: &str) -> Option<String> {
    let name: String = rest
        .chars()
        .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
        .collect();
    starts_upper(&name).then_some(name)
}

/// The index of the character that closes the one at `start`.
fn matching_char(text: &str, start: usize, open: char, close: char) -> usize {
    let mut depth = 0i32;
    for (index, ch) in text[start..].char_indices() {
        if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth == 0 {
                return start + index;
            }
        }
    }
    text.len()
}

/// A member line of a unit enumeration: `Name`, `Name,`, `Name = 3,`, `Name = -0x10, // note`.
fn enum_member(line: &str) -> Option<(String, Option<i64>)> {
    let name = type_name(line)?;
    let mut rest = line[name.len()..].trim_start();
    let mut value = None;
    if let Some(after) = rest.strip_prefix('=') {
        let after = after.trim_start();
        let (negative, digits) = match after.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, after),
        };
        let (number, remaining) = if let Some(hex) = digits.strip_prefix("0x") {
            let length = hex
                .chars()
                .take_while(|ch| ch.is_ascii_hexdigit() || *ch == '_')
                .count();
            if length == 0 {
                return None;
            }
            (
                i64::from_str_radix(&hex[..length].replace('_', ""), 16).ok()?,
                &hex[length..],
            )
        } else {
            let length = digits
                .chars()
                .take_while(|ch| ch.is_ascii_digit() || *ch == '_')
                .count();
            if length == 0 {
                return None;
            }
            (
                digits[..length].replace('_', "").parse::<i64>().ok()?,
                &digits[length..],
            )
        };
        value = Some(if negative { -number } else { number });
        rest = remaining.trim_start();
    }
    let rest = rest.strip_prefix(',').unwrap_or(rest).trim_start();
    (rest.is_empty() || rest.starts_with("//")).then_some((name, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(text: &str) -> Facts {
        let mut facts = Facts::default();
        facts
            .read_file(
                Path::new("x.rs"),
                Path::new("x.rs"),
                text.to_string(),
                "ferroui_controls",
            )
            .unwrap();
        facts
    }

    #[test]
    fn classes_properties_and_events_are_found_in_macro_blocks() {
        let facts = scan(
            r#"
ferro_class! { Button: ContentControl, virtuals ButtonImpl: ContentControlImpl { } }
ferro_class_info!(Button { new: Button::new });
impl Button {
    /// Raised on a click.
    pub fn click_event() -> RoutedEvent<RoutedEventArgs> {
        RoutedEvent::register::<Button, RoutedEventArgs>("Click", RoutingStrategies::BUBBLE)
    }
}
ferroui_base::ferro_properties! { impl Button, also [
    Button::is_pressed_property,
] {
    ferro_property!(
        /// Defines the `ClickMode` property.
        pub fn click_mode_property() -> StyledProperty<ClickMode> {
            FerroProperty::register::<Button, _>("ClickMode", ClickMode::Release)
        }
    );
    ferro_property!(for Design;
        /// The height.
        pub fn height_property() -> AttachedProperty<f64> {
            FerroProperty::register_attached::<Design, Control, _>("Height", 0.0)
        }
    );
}}
"#,
        );
        let json = facts.to_json().compact();
        assert!(
            json.contains(r#""bases":{"Button":"ContentControl"}"#),
            "{json}"
        );
        assert!(json.contains(r#""creatable":["Button"]"#), "{json}");
        assert!(
            json.contains(r#"["StyledProperty","click_mode","ClickMode",null,"Button"]"#),
            "{json}"
        );
        assert!(
            json.contains(r#""Design":[["AttachedProperty","height","f64","Control","Button"]]"#),
            "{json}"
        );
        assert!(json.contains(r#"["Button","click_mode",{"name":"ClickMode","default":"ClickMode::Release","doc":"Defines the `ClickMode` property."}]"#), "{json}");
        assert!(
            json.contains(r#""events":{"Button":[["click","RoutedEventArgs"]]}"#),
            "{json}"
        );
        assert!(
            json.contains(r#"{"name":"Click","doc":"Raised on a click."}"#),
            "{json}"
        );
    }

    #[test]
    fn direct_properties_without_a_setter_are_read_only() {
        let facts = scan(
            r#"
impl Slider {
    pub fn is_dragging_property() -> DirectProperty<Slider, bool> {
        FerroProperty::register_direct::<Slider, bool>("IsDragging", |s| s.is_dragging(), None, false)
    }
}
"#,
        );
        let json = facts.to_json().compact();
        assert!(
            json.contains(
                r#""read_only":{"Slider":[["DirectProperty","is_dragging","bool","Slider"]]}"#
            ),
            "{json}"
        );
    }

    #[test]
    fn enumerations_and_docs_are_read_by_line() {
        let mut facts = Facts::default();
        facts.read_docs_and_enums(
            "/// A mode.\npub enum Mode {\n    /// First.\n    A,\n    B = 4,\n    C,\n}\n",
            "ferroui_base",
        );
        assert_eq!(
            facts
                .to_json()
                .compact()
                .split("\"enums\":")
                .nth(1)
                .unwrap()
                .split(",\"left_out\"")
                .next()
                .unwrap(),
            r#"{"Mode":{"crate":"ferroui_base","members":[["A",0,"First."],["B",4,""],["C",5,""]],"doc":"A mode."}}"#
        );
    }

    #[test]
    fn enum_member_lines() {
        assert_eq!(enum_member("A,"), Some(("A".to_string(), None)));
        assert_eq!(
            enum_member("B = -0x10, // x"),
            Some(("B".to_string(), Some(-16)))
        );
        assert_eq!(enum_member("C(u8),"), None);
    }
}
