//! Looks for a function, and asks for its arguments.

use super::super::SpreadsheetEditor;
use super::Question;
use crate::forms::{chosen, index_of, set_items, text_of, Form};
use crate::grid::CellEditMode;
use ferroui_base::Ref;
use ferroui_controls::TextBox;
use ferroui_spreadsheet_core::address::RangeRef;
use ferroui_spreadsheet_core::calc::{function_categories, function_help, FunctionHelp};
use ferroui_spreadsheet_core::formula::parse_formula;
use ferroui_spreadsheet_core::formula::tokens::{tokens, TokenKind};
use std::cell::RefCell;
use std::rc::Rc;

/// The inputs that a function gets at most.
const MOST_ARGUMENTS: usize = 12;

/// The functions of a category that have a text in their name or description.
fn found(category: Option<&str>, text: &str) -> Vec<&'static FunctionHelp> {
    let text = text.trim().to_lowercase();
    let is_named = |help: &&FunctionHelp| help.name.to_lowercase().contains(&text);
    let about = |help: &&FunctionHelp| text.len() > 2 && help.description.to_lowercase().contains(&text);
    let of_category = function_help().iter().filter(|help| category.is_none_or(|category| help.category == category));
    let mut found: Vec<_> = of_category.filter(|help| is_named(help) || about(help)).collect();
    // Names that begin with the text come first.
    found.sort_by_key(|help| (!help.name.to_lowercase().starts_with(&text), !is_named(help), help.name));
    found
}

impl SpreadsheetEditor {
    /// Opens the list of functions. The one that is chosen asks for its arguments next.
    pub fn show_functions(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        // A formula that is typed gets the function at its caret; it is kept while a dialog is open.
        let typed = self.grid().edit_text();
        if self.grid().edit_mode().is_some() {
            self.grid().cancel_edit();
        }
        let form = Form::new();
        let search = form.text("Search for", "");
        let categories = function_categories();
        let names: Vec<&str> = std::iter::once("All").chain(categories.iter().copied()).collect();
        let category = form.choice("Category", &names, 0);
        let first = found(None, "");
        let list = form.list(&first.iter().map(|help| help.name).collect::<Vec<_>>(), Some(0), 220.0);
        let syntax = form.note("");
        syntax.set_font_weight(ferroui_base::media::FontWeight::SemiBold);
        let about = form.note("");
        about.set_min_height(40.0);
        let shown = Rc::new(RefCell::new(first));
        let tell = {
            let (shown, list) = (Rc::clone(&shown), list.downgrade());
            move || {
                let index = list.upgrade().and_then(|list| chosen(&list));
                let help = index.and_then(|index| shown.borrow().get(index).copied());
                syntax.set_text(Some(&help.map(|help| format!("{}({})", help.name, help.arguments)).unwrap_or_default()));
                about.set_text(Some(help.map_or("", |help| help.description)));
            }
        };
        tell();
        list.selection_changed(move |_, _| tell());
        let fill = {
            let (shown, list, search, category) = (Rc::clone(&shown), list.clone(), search.clone(), category.clone());
            move || {
                let chosen = index_of(&category).checked_sub(1).and_then(|index| categories.get(index).copied());
                let new = found(chosen, &text_of(&search));
                let names: Vec<&str> = new.iter().map(|help| help.name).collect();
                *shown.borrow_mut() = new;
                set_items(&list, &names, (!names.is_empty()).then_some(0));
            }
        };
        let fill = Rc::new(fill);
        let filling = Rc::clone(&fill);
        search.text_changed(move |_, _| filling());
        category.selection_changed(move |_, _| fill());
        drop(session);
        let first = search.clone();
        self.ask(Question::new("Insert Function", form).first(&first).answer("OK", move |this| {
            let help = chosen(&list).and_then(|index| shown.borrow().get(index).copied());
            if let Some(help) = help {
                this.show_arguments(help, typed.as_deref());
            }
            false
        }))
    }

    /// Asks for the arguments of a function, and writes it into the active cell.
    pub(crate) fn show_arguments(&self, help: &'static FunctionHelp, typed: Option<&str>) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let (sheet, cell) = (session.active_sheet(), session.active_cell());
        let names: Vec<&str> = help.argument_names().collect();
        let form = self.picking_form();
        form.note(help.description);
        let mut inputs: Vec<(Ref<TextBox>, bool)> = Vec::new();
        for (index, name) in names.iter().enumerate() {
            if *name == "…" {
                // The last arguments go on with further numbers.
                let stem = names.get(index - 1).map_or("value", |name| name.trim_matches(['[', ']']));
                let stem = stem.trim_end_matches(|letter: char| letter.is_ascii_digit());
                for number in inputs.len() + 1..=(inputs.len() + 3).min(MOST_ARGUMENTS) {
                    inputs.push((form.range(&format!("{stem}{number}"), ""), false));
                }
                break;
            }
            let is_needed = !name.starts_with('[');
            inputs.push((form.range(name.trim_matches(['[', ']']), ""), is_needed));
        }
        // Totals begin with the numbers beside the cell.
        if matches!(help.name, "SUM" | "AVERAGE" | "COUNT" | "MAX" | "MIN" | "PRODUCT") {
            let beside: Option<RangeRef> = session.read_workbook(|workbook| workbook.range_to_sum(sheet, cell));
            if let (Some(range), Some((input, _))) = (beside, inputs.first()) {
                input.set_text(Some(&range.to_string()));
            }
        }
        let result = form.note("Formula result =");
        let inputs = Rc::new(inputs);
        let build = {
            let inputs = Rc::clone(&inputs);
            let weak = Rc::downgrade(&session);
            move || {
                let is_name = |name: &str| {
                    weak.upgrade().is_some_and(|session| {
                        session.read_workbook(|workbook| {
                            workbook.name_at(name, Some(sheet)).is_some() || workbook.table_named(name).is_some()
                        })
                    })
                };
                call_of(help.name, &inputs.iter().map(|(input, _)| text_of(input)).collect::<Vec<_>>(), &is_name)
            }
        };
        let build = Rc::new(build);
        let show = {
            let (build, result, weak) = (Rc::clone(&build), result.downgrade(), Rc::downgrade(&session));
            move || {
                let (Some(result), Some(session)) = (result.upgrade(), weak.upgrade()) else {
                    return;
                };
                let value = parse_formula(&build()).ok().map(|expression| {
                    let environment = session.environment();
                    session.read_workbook(|workbook| {
                        ferroui_spreadsheet_core::calc::evaluate(workbook, &environment, &expression, sheet, cell, cell)
                    })
                });
                let text = value.map(|value| value.to_string()).unwrap_or_default();
                result.set_text(Some(&format!("Formula result = {text}")));
            }
        };
        let show = Rc::new(show);
        show();
        for (input, _) in &*inputs {
            let show = Rc::clone(&show);
            input.text_changed(move |_, _| show());
        }
        // A function in a formula that was begun takes the place after it.
        let before = typed.filter(|text| text.starts_with('=') && text.len() > 1).map(str::to_owned);
        let mut question = Question::new("Function Arguments", form).answer("OK", move |this| {
            let formula = build();
            if let Err(error) = parse_formula(&formula) {
                this.tell("Function Arguments", &error.to_string());
                return false;
            }
            let text = before.as_ref().map_or_else(|| format!("={formula}"), |before| format!("{before}{formula}"));
            this.close_dialog();
            this.remember_function(help.name);
            if this.grid().begin_edit(CellEditMode::Enter, Some(&text)) {
                this.grid().finish_edit();
            }
            this.focus_cells();
            false
        });
        if let Some((first, _)) = inputs.first() {
            question = question.first(first);
        }
        self.ask(question)
    }
}

/// A call with its arguments. Those at the end that are empty are left out, and a text that is no
/// formula gets its quotes.
fn call_of(name: &str, arguments: &[String], is_name: &dyn Fn(&str) -> bool) -> String {
    let count = arguments.iter().rposition(|text| !text.trim().is_empty()).map_or(0, |last| last + 1);
    let arguments = arguments[..count].iter().map(|text| {
        let text = text.trim().trim_start_matches('=');
        // Words that name nothing are a text.
        let is_words = || {
            let formula = format!("={text}");
            let known = |word: &str| is_name(word) || ["TRUE", "FALSE"].iter().any(|known| word.eq_ignore_ascii_case(known));
            let words = tokens(&formula);
            words.iter().all(|word| word.kind == TokenKind::Name) && !words.iter().all(|word| known(&formula[word.range.clone()]))
        };
        let is_formula = text.is_empty() || (parse_formula(text).is_ok() && !is_words());
        if is_formula {
            text.to_owned()
        } else {
            format!("\"{}\"", text.replace('"', "\"\""))
        }
    });
    format!("{name}({})", arguments.collect::<Vec<_>>().join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn functions_are_found_by_name_and_purpose() {
        let names = |category, text: &str| found(category, text).iter().map(|help| help.name).collect::<Vec<_>>();
        assert_eq!(names(None, "vlook")[0], "VLOOKUP");
        assert_eq!(names(None, "sum")[0], "SUM");
        assert!(names(None, "interest").contains(&"ACCRINT"));
        assert!(names(Some("Financial"), "").contains(&"PMT") && !names(Some("Financial"), "").contains(&"SUM"));
    }

    #[test]
    fn calls_are_written_from_their_arguments() {
        let call = |arguments: &[&str]| {
            call_of("IF", &arguments.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>(), &|name| name == "Rate")
        };
        assert_eq!(call(&["A1>2", "", "", ""]), "IF(A1>2)");
        assert_eq!(call(&["=A1", "", "2"]), "IF(A1,,2)");
        assert_eq!(call(&["A1", "not yet done", "\"b\""]), "IF(A1,\"not yet done\",\"b\")");
        assert_eq!(call(&["Rate", "TRUE", "Rate apples"]), "IF(Rate,TRUE,\"Rate apples\")");
        assert_eq!(call(&[]), "IF()");
    }
}
