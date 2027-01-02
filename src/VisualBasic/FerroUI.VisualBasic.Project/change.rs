//! Changes of the macros of a module that leave the rest of its text as it is.

use crate::{ModuleKind, ProjectModule, Reference, VisualBasicProject};
use ferroui_visualbasic_syntax::{fold, Item, Literal, ParseOptions, Procedure};

impl ProjectModule {
    fn procedure(&self, name: &str) -> Option<Procedure> {
        let source = self.to_compiler(&ParseOptions::default());
        let wanted = fold(name);
        source.module.items.iter().find_map(|item| match item {
            Item::Procedure(own) if fold(&own.name.text) == wanted => Some((**own).clone()),
            _ => None,
        })
    }

    /// Removes a procedure with its attributes and with the comments right above it, and says whether it was there.
    pub fn remove_procedure(&mut self, name: &str) -> bool {
        let Some(procedure) = self.procedure(name) else { return false };
        let line_end = |at: usize| self.code[at..].find('\n').map_or(self.code.len(), |found| at + found + 1);
        let line_start = |at: usize| self.code[..at].rfind('\n').map_or(0, |found| found + 1);
        let mut start = line_start(procedure.span.start as usize);
        while start > 0 && self.code[line_start(start - 1)..start].trim_start().starts_with('\'') {
            start = line_start(start - 1);
        }
        let mut end = line_end(procedure.span.end as usize);
        // One empty line between two procedures is enough.
        let before = &self.code[..start];
        if before.lines().next_back().is_none_or(|line| line.trim().is_empty()) {
            while end < self.code.len() && self.code[end..line_end(end)].trim().is_empty() {
                end = line_end(end);
            }
        }
        self.code.replace_range(start..end, "");
        let wanted = fold(name);
        self.attributes.retain(|own| own.of.as_ref().is_none_or(|of| fold(of) != wanted));
        true
    }

    /// Writes a procedure behind all others. Gives back where it begins.
    pub fn add_procedure(&mut self, text: &str) -> usize {
        let ends = self.code.trim_end_matches(['\r', '\n', ' ']).len();
        self.code.truncate(ends);
        if !self.code.is_empty() {
            self.code.push_str("\n\n");
        }
        let start = self.code.len();
        self.code.push_str(text.trim_end());
        self.code.push('\n');
        start
    }

    /// Sets the description of a macro and the key that runs it: `m` for Ctrl+m and `M` for
    /// Ctrl+Shift+M.
    pub fn set_macro_options(&mut self, name: &str, description: &str, key: Option<char>) {
        let text = |text: String| Literal::String(text.into());
        let description = (!description.is_empty()).then(|| text(description.to_owned()));
        self.set_attribute(Some(name), "VB_Description", description.clone());
        // Office writes both, with the number of the category behind the key.
        let has_any = description.is_some() || key.is_some();
        let value = has_any.then(|| text(format!("{}\\n14", key.unwrap_or(' '))));
        self.set_attribute(Some(name), "VB_ProcData.VB_Invoke_Func", value);
    }
}

impl VisualBasicProject {
    /// The standard module that has a procedure with a name.
    pub fn module_with(&self, procedure: &str) -> Option<&ProjectModule> {
        let mut modules = self.modules.iter().filter(|module| module.kind == ModuleKind::Standard);
        modules.find(|module| module.procedure(procedure).is_some())
    }

    /// A name for a new macro that no procedure has yet, such as `Macro1`.
    pub fn free_macro_name(&self) -> String {
        let options = self.parse_options();
        let mut names = Vec::new();
        for module in &self.modules {
            for item in &module.to_compiler(&options).module.items {
                if let Item::Procedure(own) = item {
                    names.push(fold(&own.name.text));
                }
            }
        }
        let is_free = |name: &String| !names.contains(&fold(name));
        (1..).map(|number| format!("Macro{number}")).find(is_free).unwrap_or_default()
    }

    /// Adds a macro without statements to a standard module of the project, which is made if there
    /// is none. Gives back the name of the module.
    pub fn add_macro(&mut self, name: &str) -> String {
        let text = format!("Sub {name}()\n\nEnd Sub");
        self.add_macro_text(&text)
    }

    /// Adds the text of a macro as [`Self::add_macro`] does.
    pub fn add_macro_text(&mut self, text: &str) -> String {
        let at = self.modules.iter().position(|module| module.kind == crate::ModuleKind::Standard);
        let at = at.unwrap_or_else(|| {
            let name = self.free_name("Module");
            self.modules.push(ProjectModule::standard(&name, ""));
            self.modules.len() - 1
        });
        self.modules[at].add_procedure(text);
        self.modules[at].name.clone()
    }
}

impl VisualBasicProject {
    /// Adds the module of a document or of a part of it behind those that are there, if the name is
    /// free.
    pub fn add_document(&mut self, name: &str, base: &str) {
        if self.module(name).is_none() {
            self.insert_document(ProjectModule::document(name, base, ""));
        }
    }

    /// Puts a module of a document behind the other ones of its kind.
    pub fn insert_document(&mut self, module: ProjectModule) {
        let at = self.modules.iter().take_while(|own| own.kind == ModuleKind::Document).count();
        self.modules.insert(at, module);
    }

    /// The references that a new project of an application has: the language, the application itself,
    /// which is `Excel`, `Word` or `PowerPoint`, and the types of the system and of Office.
    pub fn add_references(&mut self, application: &str) {
        const PATHS: &str = "C:\\Program Files\\Microsoft Office\\root\\Office16\\";
        let application = match application {
            "Excel" => Some((
                "Excel",
                "{00020813-0000-0000-C000-000000000046}",
                (1, 9),
                "EXCEL.EXE",
                "Microsoft Excel 16.0 Object Library",
            )),
            "Word" => Some((
                "Word",
                "{00020905-0000-0000-C000-000000000046}",
                (8, 7),
                "MSWORD.OLB",
                "Microsoft Word 16.0 Object Library",
            )),
            "PowerPoint" => Some((
                "PowerPoint",
                "{91493440-5A91-11CF-8700-00AA0060263B}",
                (2, 12),
                "MSPPT.OLB",
                "Microsoft PowerPoint 16.0 Object Library",
            )),
            _ => None,
        };
        let shared = "C:\\Program Files\\Common Files\\Microsoft Shared\\";
        let mut usual = vec![Reference::library(
            "VBA",
            "{000204EF-0000-0000-C000-000000000046}",
            (4, 2),
            &format!("{shared}VBA\\VBA7.1\\VBE7.DLL"),
            "Visual Basic For Applications",
        )];
        usual.extend(
            application.map(|(name, guid, version, file, text)| {
                Reference::library(name, guid, version, &format!("{PATHS}{file}"), text)
            }),
        );
        usual.push(Reference::library(
            "stdole",
            "{00020430-0000-0000-C000-000000000046}",
            (2, 0),
            "C:\\Windows\\System32\\stdole2.tlb",
            "OLE Automation",
        ));
        usual.push(Reference::library(
            "Office",
            "{2DF8D04C-5BFA-101B-BDE5-00AA0044DE52}",
            (2, 8),
            &format!("{shared}OFFICE16\\MSO.DLL"),
            "Microsoft Office 16.0 Object Library",
        ));
        for reference in usual {
            if !self.references.iter().any(|own| own.name.eq_ignore_ascii_case(&reference.name)) {
                self.references.push(reference);
            }
        }
    }
}
