//! What the functions are for and what their arguments are called, for those who type formulas.

use std::sync::OnceLock;

/// A function as a user gets to know it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FunctionHelp {
    pub name: &'static str,
    pub category: &'static str,
    /// The names of the arguments with commas between them; those in brackets may be left out.
    pub arguments: &'static str,
    pub description: &'static str,
}

impl FunctionHelp {
    /// The names of the arguments one by one. A last one of `…` says that they go on.
    pub fn argument_names(&self) -> impl Iterator<Item = &'static str> {
        self.arguments.split(", ").filter(|name| !name.is_empty())
    }

    /// Which of the [`argument_names`](Self::argument_names) belongs to the argument at a place.
    pub fn argument_at(&self, place: usize) -> Option<usize> {
        let names: Vec<_> = self.argument_names().collect();
        match names.iter().position(|name| *name == "…") {
            Some(more) if place >= more => Some(more),
            _ => (place < names.len()).then_some(place),
        }
    }
}

/// The functions by category, in the order of their names.
pub fn function_help() -> &'static [FunctionHelp] {
    static LIST: OnceLock<Vec<FunctionHelp>> = OnceLock::new();
    LIST.get_or_init(|| {
        let mut category = "";
        let lines = include_str!("catalog.txt").lines();
        let read = lines.filter_map(|line| {
            if let Some(name) = line.strip_prefix('[') {
                category = name.trim_end_matches(']');
                return None;
            }
            let (name, rest) = line.split_once('(')?;
            let (arguments, description) = rest.split_once("): ")?;
            Some(FunctionHelp { name, category, arguments, description })
        });
        read.collect()
    })
}

/// The help for the function with a name in upper case.
pub fn help_of(name: &str) -> Option<&'static FunctionHelp> {
    function_help().iter().find(|help| help.name == name)
}

/// The categories in the order of the ribbon of Excel.
pub fn function_categories() -> Vec<&'static str> {
    let mut categories: Vec<&str> = function_help().iter().map(|help| help.category).collect();
    categories.dedup();
    categories
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_function_has_help() {
        let names = crate::calc::function_names();
        for name in &names {
            let help = help_of(name).unwrap_or_else(|| panic!("{name} has no help"));
            let function = super::super::find(name).unwrap();
            let arguments: Vec<_> = help.argument_names().collect();
            let required = arguments.iter().filter(|name| !name.starts_with('[') && **name != "…").count();
            assert_eq!(arguments.contains(&"…"), function.parameters.contains('|'), "{name}");
            if !function.parameters.contains('|') {
                assert_eq!(arguments.len(), function.parameters.len(), "{name}");
                // Some that are asked for have a value when they are left out.
                assert!(required >= usize::from(function.minimum), "{name}");
            }
        }
        assert_eq!(function_help().len(), names.len());
        assert_eq!(function_categories().len(), 12);
        assert_eq!(help_of("SUM").unwrap().argument_at(7), Some(2));
        assert_eq!(help_of("IF").unwrap().argument_at(3), None);
    }
}
