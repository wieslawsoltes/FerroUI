//! The models of several crates read together: the model of a crate and the
//! models of the crates it is built on (docs/porting/xaml.md, 9.5.1 and
//! 9.6.3).
//!
//! One crate's model names the types of another by the paths its own sources
//! spell (`::ferroui_base::Ref`, a re-export), the other crate's model by the
//! module that declares them (`::ferroui_base::type_system::Ref`). The export
//! tables of the models ([`AssemblyModel::exports`]) make the two one text
//! ([`ModelSet::canonical`]), so that a type, a handle or the accessor of a
//! property is found whichever crate names it.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{AssemblyModel, RegisteredModel, RegistrationModel, TypeModel};

/// What [`ModelSet::read_with_direct`] reads: the models, every file that was read, and the
/// names of the crates of the files it was given (the direct dependencies).
pub type ModelsRead = (Vec<AssemblyModel>, Vec<PathBuf>, Vec<String>);

/// How many times a path is followed through export tables (a crate exports a type of
/// another crate again) and an accessor through the accessors it is an owner or an alias of.
const MAX_HOPS: usize = 8;

/// The models of a set of crates, with what is looked up across them.
pub struct ModelSet {
    models: Vec<AssemblyModel>,
    /// Every public path with the declaration it names and whether the spelling is an alias.
    exports: HashMap<String, (String, bool)>,
    /// Preferred exported spellings for types mentioned inside generated signatures,
    /// including generic collection types with no XAML declaration of their own. A `OnceLock`
    /// keeps the set `Sync` and `RefUnwindSafe`, as it was in 0.5.0.
    public_names: std::sync::OnceLock<HashMap<String, String>>,
    /// The types by the text of their Rust type, the first of a text.
    types: HashMap<String, (usize, usize)>,
    /// The accessors of registered properties that are functions of another type than the
    /// one they are listed under, by their path (`Other::name_property`): the model, the
    /// type and the position among its registered properties.
    functions: HashMap<String, (usize, usize, usize)>,
    /// The type aliases of the models, by their path, with the text of their type.
    aliases: HashMap<String, String>,
}

impl ModelSet {
    /// The set of `models`. Of two types with one Rust type the first is the type.
    pub fn new(models: Vec<AssemblyModel>) -> Self {
        let mut exports = HashMap::new();
        for model in &models {
            for export in &model.exports {
                exports.entry(export.path.clone()).or_insert_with(|| (export.declared.clone(), export.explicit_alias));
            }
        }
        let mut set = Self {
            models,
            exports,
            public_names: Default::default(),
            types: HashMap::new(),
            functions: HashMap::new(),
            aliases: HashMap::new(),
        };
        let mut types = HashMap::new();
        let mut functions = HashMap::new();
        let mut aliases = HashMap::new();
        for (model_index, model) in set.models.iter().enumerate() {
            for (type_index, type_) in model.types.iter().enumerate() {
                types.entry(set.canonical(&type_.rust_path.text)).or_insert((model_index, type_index));
                for (position, registered) in type_.registered.iter().enumerate() {
                    if let Some(function_of) = &registered.function_of {
                        let path = format!("{}::{}", set.canonical_path(function_of), registered.accessor);
                        functions.entry(path).or_insert((model_index, type_index, position));
                    }
                }
            }
            // An alias whose type has a path the scanner did not resolve stays a name.
            for alias in model.aliases.iter().filter(|alias| alias.target.is_resolved()) {
                aliases.entry(set.canonical_path(&alias.path)).or_insert_with(|| set.canonical(&alias.target.text));
            }
        }
        set.types = types;
        set.functions = functions;
        set.aliases = aliases;
        set
    }

    pub fn models(&self) -> &[AssemblyModel] {
        &self.models
    }

    /// The shortest exported path in the defining crate for a canonical type name.
    pub fn exported_path(&self, declared: &str) -> Option<&str> {
        let names = self.public_names.get_or_init(|| {
            let mut names: HashMap<String, String> = HashMap::new();
            for (path, (target, _)) in &self.exports {
                let target = self.canonical_path(target);
                if path.trim_start_matches("::").split("::").next() != target.trim_start_matches("::").split("::").next() {
                    continue;
                }
                let best = names.entry(target).or_insert_with(|| path.clone());
                if (path.matches("::").count(), path.as_str()) < (best.matches("::").count(), best.as_str()) {
                    *best = path.clone();
                }
            }
            names
        });
        names.get(declared).map(String::as_str)
    }

    /// The shortest exported path across all loaded models for `declared` that does not
    /// live under `hidden_prefix` (such as a `#[doc(hidden)]` orphan-rule bridge module).
    pub fn reexported_public_path(&self, declared: &str, hidden_prefix: &str) -> Option<String> {
        let target = self.canonical_path(declared);
        let mut best: Option<&str> = None;
        for (path, (exp_target, _)) in &self.exports {
            if path.starts_with(hidden_prefix) {
                continue;
            }
            if self.canonical_path(exp_target) != target {
                continue;
            }
            if best.is_none_or(|b| (path.matches("::").count(), path.as_str()) < (b.matches("::").count(), b)) {
                best = Some(path.as_str());
            }
        }
        best.map(str::to_owned)
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }

    /// The type at the position `(model, type)` of the set.
    pub fn type_at(&self, position: (usize, usize)) -> &TypeModel {
        &self.models[position.0].types[position.1]
    }

    /// The path `path` (`::ferroui_base::Border::child_property`) with its longest prefix
    /// that a model exports replaced by the path of the declaring module; `path` itself
    /// when no model exports a prefix of it.
    pub fn canonical_path(&self, path: &str) -> String {
        let mut current = path.to_string();
        for _ in 0..MAX_HOPS {
            match self.declared(&current) {
                Some(next) if next != current => current = next,
                _ => break,
            }
        }
        current
    }

    /// Whether a re-export gives the item an explicit spelling independent of its declaration.
    pub fn is_explicit_export_alias(&self, path: &str) -> bool {
        self.exports.get(path).is_some_and(|(_, alias)| *alias)
    }

    fn declared(&self, path: &str) -> Option<String> {
        let mut end = path.len();
        while end > 0 {
            if let Some((declared, _)) = self.exports.get(&path[..end]) {
                return Some(format!("{declared}{}", &path[end..]));
            }
            end = path[..end].rfind("::")?;
        }
        None
    }

    /// The public spelling of a canonical value handle. Paths of crates in the set
    /// must be exported; external paths retain the spelling explicitly stated by the
    /// metadata (and are checked when the independent generated consumer compiles).
    pub fn public_type_name(&self, text: &str) -> Option<String> {
        let missing = std::cell::Cell::new(false);
        let result = self.map_paths(text, &|path| {
            let mut candidates: Vec<_> = self.exports.iter().filter_map(|(public, (declared, _))| {
                let suffix = path.strip_prefix(declared)?;
                let hidden = public.starts_with("::ferroui_base::contract_types::");
                (suffix.is_empty() || suffix.starts_with("::")).then_some((hidden, declared.len(), public, suffix))
            }).collect();
            candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)).then_with(|| a.2.len().cmp(&b.2.len())).then_with(|| a.2.cmp(b.2)));
            if let Some((_, _, public, suffix)) = candidates.first() {
                return format!("{public}{suffix}");
            }
            if self.models.iter().any(|model| path.starts_with(&format!("::{}::", model.crate_name))) {
                // A type of an audited crate without an export cannot be named downstream.
                missing.set(true);
            }
            path.to_string()
        });
        (!missing.get()).then_some(result)
    }

    /// The normalised type text `text` with every absolute path made canonical
    /// ([`canonical_path`](Self::canonical_path)): the text the model of the declaring
    /// crate has for the same type.
    pub fn canonical(&self, text: &str) -> String {
        if self.exports.is_empty() {
            return text.to_string();
        }
        self.map_paths(text, &|path| self.canonical_path(path))
    }

    /// Spell a build-model type from authored Rust in `crate_name`. Prefer exported
    /// paths for dependencies and use `crate` for types declared in the application.
    pub fn source_type(&self, text: &str, crate_name: &str) -> String {
        let local = format!("::{crate_name}::");
        self.map_paths(&self.expanded(text), &|path| {
            if let Some(relative) = path.strip_prefix(&local) {
                format!("crate::{relative}")
            } else {
                self.exported_path(path).unwrap_or(path).to_owned()
            }
        })
    }

    /// The normalised type text `text` as the one text of its Rust type: canonical
    /// ([`canonical`](Self::canonical)), with every type alias of the models replaced by
    /// the type it stands for (`PageList` by `FerroList<Ref<Page>>`). Two spellings of one
    /// type have one expanded text, which is what a handle is looked up by.
    pub fn expanded(&self, text: &str) -> String {
        let mut current = self.canonical(text);
        if self.aliases.is_empty() {
            return current;
        }
        for _ in 0..MAX_HOPS {
            let next = self.map_paths(&current, &|path| self.aliases.get(path).cloned().unwrap_or_else(|| path.to_string()));
            if next == current {
                break;
            }
            current = next;
        }
        current
    }

    /// `text` with every absolute path of it (`::a::b::C`) replaced by what `map` gives.
    fn map_paths(&self, text: &str, map: &dyn Fn(&str) -> String) -> String {
        let is_word = |character: char| character.is_alphanumeric() || character == '_';
        let mut result = String::with_capacity(text.len());
        let mut rest = text;
        // The last character written: a path starts at `::` only where nothing it could
        // continue stands before it (`Vec<T>::Item`, `a::B`).
        let mut before: Option<char> = None;
        while !rest.is_empty() {
            let starts = rest.starts_with("::") && !before.is_some_and(|character| is_word(character) || character == '>');
            if starts {
                let mut end = 0;
                loop {
                    let tail = &rest[end..];
                    let Some(name) = tail.strip_prefix("::") else { break };
                    let length: usize = name.chars().take_while(|character| is_word(*character)).map(char::len_utf8).sum();
                    if length == 0 {
                        break;
                    }
                    end += 2 + length;
                }
                if end > 0 {
                    result.push_str(&map(&rest[..end]));
                    before = rest[..end].chars().next_back();
                    rest = &rest[end..];
                    continue;
                }
            }
            let Some(character) = rest.chars().next() else { break };
            result.push(character);
            before = Some(character);
            rest = &rest[character.len_utf8()..];
        }
        result
    }

    /// The type with the Rust type text `rust_path`, in any spelling of its paths: its
    /// position in the set.
    pub fn position_of_rust_type(&self, rust_path: &str) -> Option<(usize, usize)> {
        if let Some(found) = self.types.get(rust_path) {
            return Some(*found);
        }
        self.types.get(&self.canonical(rust_path)).copied()
    }

    /// The type with the Rust type text `rust_path` (its path, for a type a crate
    /// declares), in whichever model has it, with that model.
    pub fn find_rust_type(&self, rust_path: &str) -> Option<(&AssemblyModel, &TypeModel)> {
        let (model, type_) = self.position_of_rust_type(rust_path)?;
        Some((&self.models[model], &self.models[model].types[type_]))
    }

    /// The first type with the namespace-qualified name `full_name`, with its model.
    pub fn find_type(&self, full_name: &str) -> Option<(&AssemblyModel, &TypeModel)> {
        self.models.iter().find_map(|model| model.find_type(full_name).map(|type_| (model, type_)))
    }

    /// The accessor of a registered property with the absolute path `path`
    /// (`::ferroui_base::Decorator::child_property`, in any spelling), with its type.
    ///
    /// The path names the type the accessor is a function of, which is the type the
    /// property is listed under unless the model states another
    /// ([`RegisteredModel::function_of`]): `ThemeVariant::actual_theme_variant_property` is
    /// found with `StyledElement`, the type that has the property.
    pub fn find_accessor(&self, path: &str) -> Option<(&TypeModel, &RegisteredModel)> {
        let path = self.canonical_path(path);
        if let Some((model, type_, position)) = self.functions.get(&path) {
            let type_ = self.type_at((*model, *type_));
            return Some((type_, &type_.registered[*position]));
        }
        let (type_path, accessor) = path.rsplit_once("::")?;
        let type_ = self.type_at(*self.types.get(type_path)?);
        type_.registered.iter().find(|registered| registered.accessor == accessor && registered.function_of.is_none()).map(|registered| (type_, registered))
    }

    /// The path generated code names the type by whose function the accessor `registered`
    /// of the type `listed` is: the type itself, or the one the model states.
    pub fn accessor_type_path<'a>(&'a self, listed: &'a TypeModel, registered: &'a RegisteredModel) -> &'a str {
        match &registered.function_of {
            Some(function_of) => self.find_rust_type(function_of).map_or(function_of.as_str(), |(_, type_)| type_.named_path()),
            None => listed.named_path(),
        }
    }

    /// The declaration of the property `registered` is an accessor of: itself when it
    /// declares the property, else the accessor its body calls, followed to the
    /// declaration through the models. Nothing when an accessor on the way is in no model.
    pub fn declaration_of<'a>(&'a self, registered: &'a RegisteredModel) -> Option<&'a RegisteredModel> {
        let mut current = registered;
        for _ in 0..MAX_HOPS {
            if current.registration == RegistrationModel::Declared {
                return Some(current);
            }
            let source = current.source.as_ref()?.resolved.as_deref()?;
            current = self.find_accessor(source)?.1;
        }
        None
    }

    /// The name of the property `registered` is an accessor of: its own, else the one of
    /// its declaration.
    pub fn name_of<'a>(&'a self, registered: &'a RegisteredModel) -> Option<&'a str> {
        match &registered.name {
            Some(name) => Some(name.as_str()),
            None => self.declaration_of(registered)?.name.as_deref(),
        }
    }

    /// The names the module `module` of a crate of the set gives another crate
    /// (`::ferroui_base`, `::ferroui_base::media`), each with the path of the declaring
    /// module: what a glob import of the module brings.
    pub fn exported_names<'a>(&'a self, module: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        self.exports.iter().filter_map(move |(path, (declared, _))| {
            let name = path.strip_prefix(module)?.strip_prefix("::")?;
            (!name.contains("::")).then_some((name, declared.as_str()))
        })
    }

    /// The models of the `.xamlmeta` files `paths` and, transitively, of the files they
    /// name (relative to the naming file; `DEP_*` metadata exists for direct dependencies
    /// only), each assembly once, in the order of `paths`, with every file that was read.
    /// A file of format 1 is a model without types.
    pub fn read(paths: &[PathBuf]) -> Result<(Vec<AssemblyModel>, Vec<PathBuf>), String> {
        Self::read_with_direct(paths).map(|(models, files, _)| (models, files))
    }

    /// [`read`](Self::read), with the names of the crates (`crate_name`) of the files of `paths`
    /// themselves (#846): the direct dependencies, which the Rust code of the crate can name.
    pub fn read_with_direct(paths: &[PathBuf]) -> Result<ModelsRead, String> {
        // Each model comes after the models it depends on, as each crate registers its
        // dependencies before itself at run time: the two type systems then list the assemblies,
        // and the namespaces of an XML namespace, in the same order (the compiled markup of the
        // build is the text the run-time emitter writes).
        fn visit(
            path: PathBuf,
            paths: &[PathBuf],
            models: &mut Vec<AssemblyModel>,
            files: &mut Vec<PathBuf>,
            direct: &mut Vec<String>,
        ) -> Result<(), String> {
            if files.contains(&path) {
                return Ok(());
            }
            let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            let model = AssemblyModel::parse(&text).map_err(|error| format!("{}: {error}", path.display()))?;
            let directory = path.parent().map(Path::to_path_buf).unwrap_or_default();
            if paths.contains(&path) && !direct.contains(&model.crate_name) {
                direct.push(model.crate_name.clone());
            }
            files.push(path);
            if models.iter().any(|known| known.name == model.name) {
                return Ok(());
            }
            for dependency in &model.dependencies {
                visit(directory.join(dependency), paths, models, files, direct)?;
            }
            if !models.iter().any(|known| known.name == model.name) {
                models.push(model);
            }
            Ok(())
        }
        let mut models: Vec<AssemblyModel> = Vec::new();
        let mut files = Vec::new();
        let mut direct = Vec::new();
        for path in paths {
            visit(path.clone(), paths, &mut models, &mut files, &mut direct)?;
        }
        Ok((models, files, direct))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AliasModel, CallableModel, ExportModel, RegisteredKind, RustType, TypeKind};

    fn export(path: &str, declared: &str) -> ExportModel {
        ExportModel { path: path.to_string(), declared: declared.to_string(), explicit_alias: false }
    }

    fn registered(name: Option<&str>, accessor: &str, registration: RegistrationModel, source: Option<&str>) -> RegisteredModel {
        RegisteredModel {
            name: name.map(str::to_string),
            kind: RegisteredKind::Styled,
            value_type: RustType::resolved("f64"),
            owner: None,
            host: None,
            accessor: accessor.to_string(),
            function_of: None,
            visibility: "pub".to_string(),
            registration,
            source: source.map(|path| CallableModel { path: Some(path.to_string()), resolved: Some(path.to_string()), dereferenced: None }),
            assign_binding: false,
            inherits: false,
            read_only: false,
            added_owners: Vec::new(),
        }
    }

    /// `base` declares `Shape` (re-exported at its root, with the property `Fill`) and
    /// exports `Rc` of another crate again; `controls` declares `Path`, an owner of `Fill`.
    fn set() -> ModelSet {
        let mut base = AssemblyModel::new("Base", "base");
        base.exports = vec![
            export("::base::Shape", "::base::shapes::shape::Shape"),
            export("::base::shapes::Shape", "::base::shapes::shape::Shape"),
            export("::base::Handle", "::other::rc::Rc"),
            export("::base::media::Brush", "::base::media::Brush"),
            export("::base::Pen", "::base::media::pen::Pen"),
            export("::base::Shapes", "::base::shapes::shape::Shapes"),
        ];
        let mut shape = TypeModel::new("Shape", TypeKind::Class, RustType::resolved("::base::shapes::shape::Shape"), "base::shapes::shape");
        shape.namespace = "Base.Shapes".to_string();
        // `stroke_property` is a function of `Pen`, a type without a declaration of its own.
        let mut stroke = registered(Some("Stroke"), "stroke_property", RegistrationModel::Declared, None);
        stroke.function_of = Some("::base::media::pen::Pen".to_string());
        shape.registered = vec![registered(Some("Fill"), "fill_property", RegistrationModel::Declared, None), stroke];
        base.types = vec![shape];
        base.aliases = vec![
            AliasModel { path: "::base::shapes::shape::Shapes".to_string(), target: RustType::resolved("Vec<::base::Shape>") },
            AliasModel { path: "::base::shapes::shape::Figures".to_string(), target: RustType::resolved("Option<::base::shapes::shape::Shapes>") },
            AliasModel { path: "::base::Lost".to_string(), target: RustType { text: "Vec<Missing>".to_string(), unresolved: vec!["Missing".to_string()] } },
        ];

        let mut other = AssemblyModel::new("Other", "other");
        other.exports = vec![export("::other::rc::Rc", "::other::alloc::Rc")];

        let mut controls = AssemblyModel::new("Controls", "controls");
        let mut path = TypeModel::new("Path", TypeKind::Class, RustType::resolved("::controls::path::Path"), "controls::path");
        path.registered = vec![
            registered(None, "fill_property", RegistrationModel::AddedOwner, Some("::base::Shape::fill_property")),
            registered(None, "paint_property", RegistrationModel::Alias, Some("::controls::path::Path::fill_property")),
            registered(None, "lost_property", RegistrationModel::AddedOwner, Some("::missing::Type::lost_property")),
            registered(None, "stroke_property", RegistrationModel::AddedOwner, Some("::base::Pen::stroke_property")),
        ];
        controls.types = vec![path];
        ModelSet::new(vec![base, other, controls])
    }

    #[test]
    fn value_handle_names_use_public_exports_and_reject_private_owned_paths() {
        let set = set();
        assert_eq!(set.public_type_name("::base::shapes::shape::Shape"), Some("::base::Shape".into()));
        assert_eq!(set.public_type_name("Option<::base::media::pen::Pen>"), Some("Option<::base::Pen>".into()));
        assert_eq!(set.public_type_name("::base::private::Value"), None);
        assert_eq!(set.public_type_name("::core_models::values::Size"), Some("::core_models::values::Size".into()));
        assert_eq!(set.public_type_name("Option<::base::private::Value>"), None);
    }

    /// Not from upstream: a path is canonical by the longest exported prefix, through the
    /// crates that export it again; a path nothing exports stays as it is.
    #[test]
    fn paths_are_made_canonical_through_the_export_tables() {
        let set = set();
        assert_eq!(set.canonical_path("::base::Shape"), "::base::shapes::shape::Shape");
        assert_eq!(set.canonical_path("::base::shapes::Shape::fill_property"), "::base::shapes::shape::Shape::fill_property");
        assert_eq!(set.canonical_path("::base::Handle"), "::other::alloc::Rc");
        assert_eq!(set.exported_path("::base::media::pen::Pen"), Some("::base::Pen"));
        assert_eq!(set.exported_path("::base::shapes::shape::Shape"), Some("::base::Shape"));
        assert_eq!(set.exported_path("::other::alloc::Rc"), Some("::other::rc::Rc"));
        assert_eq!(set.canonical_path("::base::media::Brush"), "::base::media::Brush");
        assert_eq!(set.canonical_path("::base::Unknown"), "::base::Unknown");
        assert_eq!(set.canonical_path("::std::rc::Rc"), "::std::rc::Rc");
        assert_eq!(
            set.canonical("Option<::base::Handle<dyn ::base::Shape>>"),
            "Option<::other::alloc::Rc<dyn ::base::shapes::shape::Shape>>"
        );
        assert_eq!(set.canonical("&'static ::base::Shape"), "&'static ::base::shapes::shape::Shape");
        assert_eq!(set.canonical("(f64, ::base::shapes::Shape)"), "(f64, ::base::shapes::shape::Shape)");
        // `::` after a name or `>` continues what is before it.
        assert_eq!(set.canonical("Vec<f64>::base::Shape"), "Vec<f64>::base::Shape");
        assert_eq!(set.canonical("String"), "String");
        assert_eq!(ModelSet::new(Vec::new()).canonical("::base::Shape"), "::base::Shape");
    }

    /// Not from upstream: a type and the accessor of a property are found by any spelling,
    /// and an owner added in another crate has the name of the declaration.
    #[test]
    fn types_and_accessors_are_found_across_models() {
        let set = set();
        let found = set.find_rust_type("::base::Shape").map(|(model, type_)| (model.name.as_str(), type_.name.as_str()));
        assert_eq!(found, Some(("Base", "Shape")));
        assert_eq!(set.position_of_rust_type("::base::shapes::shape::Shape"), Some((0, 0)));
        assert_eq!(set.position_of_rust_type("::controls::path::Path"), Some((2, 0)));
        assert_eq!(set.position_of_rust_type("::base::Missing"), None);
        assert_eq!(set.find_type("Base.Shapes.Shape").map(|(_, type_)| type_.name.as_str()), Some("Shape"));

        let path = set.type_at((2, 0));
        assert_eq!(set.name_of(&path.registered[0]), Some("Fill"));
        assert_eq!(set.name_of(&path.registered[1]), Some("Fill"));
        assert_eq!(set.name_of(&path.registered[2]), None);
        assert_eq!(set.declaration_of(&path.registered[1]).map(|declared| declared.accessor.as_str()), Some("fill_property"));
        assert_eq!(set.find_accessor("::base::Shape::fill_property").map(|(type_, _)| type_.name.as_str()), Some("Shape"));
        // An accessor that is a function of another type is found by the path of that type,
        // and not by the path of the type it is listed under.
        assert_eq!(set.name_of(&path.registered[3]), Some("Stroke"));
        let stroke = set.find_accessor("::base::Pen::stroke_property").map(|(type_, registered)| (type_.name.as_str(), registered.accessor.as_str()));
        assert_eq!(stroke, Some(("Shape", "stroke_property")));
        assert!(set.find_accessor("::base::Shape::stroke_property").is_none());
        let shape = set.type_at((0, 0));
        assert_eq!(set.accessor_type_path(shape, &shape.registered[0]), "::base::shapes::shape::Shape");
        assert_eq!(set.accessor_type_path(shape, &shape.registered[1]), "::base::media::pen::Pen");

        let mut names: Vec<(&str, &str)> = set.exported_names("::base").collect();
        names.sort();
        assert_eq!(names, vec![("Handle", "::other::rc::Rc"), ("Pen", "::base::media::pen::Pen"), ("Shape", "::base::shapes::shape::Shape"), ("Shapes", "::base::shapes::shape::Shapes")]);
    }

    /// Not from upstream: an alias is replaced by its type, in any spelling of its path
    /// and through other aliases; an alias the scanner did not resolve stays a name.
    #[test]
    fn aliases_are_expanded_to_the_type_they_stand_for() {
        let set = set();
        const SHAPE: &str = "::base::shapes::shape::Shape";
        assert_eq!(set.expanded("::base::Shapes"), format!("Vec<{SHAPE}>"));
        assert_eq!(set.expanded("Option<::base::shapes::shape::Shapes>"), format!("Option<Vec<{SHAPE}>>"));
        assert_eq!(set.expanded("::base::shapes::shape::Figures"), format!("Option<Vec<{SHAPE}>>"));
        assert_eq!(set.expanded("::base::Shape"), SHAPE);
        assert_eq!(set.expanded("::base::Lost"), "::base::Lost");
        assert_eq!(set.expanded("f64"), "f64");
        assert_eq!(set.canonical("::base::Shapes"), "::base::shapes::shape::Shapes");
    }
}
