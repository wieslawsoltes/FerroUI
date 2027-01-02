//! The attributes of a module. The editor does not show them, and a file has them between the lines
//! of the code.

use ferroui_visualbasic_syntax::{fold, parse, Attribute, Item, Literal, ParseOptions};

/// A literal as a source has it.
fn literal(value: &Literal) -> String {
    match value {
        Literal::Empty | Literal::Null | Literal::Nothing => "\"\"".to_owned(),
        Literal::Boolean(value) => if *value { "True" } else { "False" }.to_owned(),
        Literal::Integer(value) => value.to_string(),
        Literal::Long(value) => value.to_string(),
        Literal::LongLong(value) => value.to_string(),
        Literal::Single(value) => value.to_string(),
        Literal::Double(value) | Literal::Date(value) => value.to_string(),
        Literal::Currency(value) => (*value as f64 / 10_000.0).to_string(),
        Literal::String(text) => format!("\"{}\"", text.replace('"', "\"\"")),
    }
}

fn line(attribute: &Attribute) -> String {
    let of = attribute.of.as_ref().map_or_else(String::new, |of| format!("{of}."));
    let values: Vec<String> = attribute.values.iter().map(literal).collect();
    format!("Attribute {of}{} = {}", attribute.name, values.join(", "))
}

/// Reads a line with an attribute.
fn attribute(line: &str) -> Option<Attribute> {
    let begins = line.get(..10).is_some_and(|word| word.eq_ignore_ascii_case("Attribute "));
    if !begins {
        return None;
    }
    let module = parse(line, &ParseOptions::default());
    if !module.errors.is_empty() || !module.items.is_empty() {
        return None;
    }
    let mut attributes = module.attributes.into_iter();
    // A variable can have this name too.
    attributes.next().filter(|own| own.of.is_some() || own.name.get(..3).is_some_and(|start| start.eq_ignore_ascii_case("VB_")))
}

/// Takes a source apart: what the editor shows, and the attributes. The lines of the code end with
/// `\n`.
pub fn split(source: &str) -> (String, Vec<Attribute>) {
    let (mut code, mut attributes) = (String::with_capacity(source.len()), Vec::new());
    let source = source.replace("\r\n", "\n").replace('\r', "\n");
    for line in source.split_inclusive('\n') {
        match attribute(line.trim_end_matches('\n')) {
            Some(attribute) => attributes.push(attribute),
            None => code.push_str(line),
        }
    }
    (code, attributes)
}

/// Puts a source together, with `\n` at the ends of the lines. Attributes of members that the code
/// does not have any more are left out.
pub fn join(code: &str, attributes: &[Attribute]) -> String {
    let mut text = String::with_capacity(code.len() + attributes.len() * 40);
    for attribute in attributes.iter().filter(|attribute| attribute.of.is_none()) {
        text.push_str(&line(attribute));
        text.push('\n');
    }
    let mut places: Vec<(usize, &Attribute)> = Vec::new();
    if attributes.iter().any(|attribute| attribute.of.is_some()) {
        let module = parse(code, &ParseOptions::default());
        for attribute in attributes {
            let Some(of) = attribute.of.as_ref().map(|of| fold(of)) else { continue };
            let place = module.items.iter().find_map(|item| match item {
                Item::Procedure(procedure) if fold(&procedure.name.text) == of => Some(procedure.header.start),
                Item::Variables(own) if own.list.iter().any(|variable| fold(&variable.name.text) == of) => Some(own.span.start),
                _ => None,
            });
            places.extend(place.map(|place| (end_of_line(code, place as usize), attribute)));
        }
        places.sort_by_key(|(place, _)| *place);
    }
    let mut from = 0;
    for (place, attribute) in places {
        text.push_str(&code[from..place]);
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&line(attribute));
        text.push('\n');
        from = place;
    }
    text.push_str(&code[from..]);
    text
}

/// The place behind the line that a place is in, with the lines that continue it.
fn end_of_line(code: &str, place: usize) -> usize {
    let mut end = place;
    for line in code[place..].split_inclusive('\n') {
        end += line.len();
        if !line.trim_end().ends_with(" _") {
            break;
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attributes_leave_the_code_and_come_back() {
        let source =
            "Attribute VB_Name = \"Items\"\nAttribute VB_PredeclaredId = True\nAttribute VB_Description = \"a \"\"list\"\"\"\n\
            Option Explicit\nPublic WithEvents App As Application\nAttribute App.VB_VarHelpID = -1\n\
            Sub Macro1(a, _\n    b)\nAttribute Macro1.VB_ProcData.VB_Invoke_Func = \"m\\n14\"\n\
            Attribute = 5\n    Debug.Print 1\nEnd Sub\n\
            Property Get Item(i): Attribute Item.VB_UserMemId = 0\nEnd Property\n";
        let (code, attributes) = split(&source.replace('\n', "\r\n"));
        assert_eq!(attributes.len(), 5);
        assert!(code.starts_with("Option Explicit\nPublic WithEvents App As Application\nSub Macro1"), "{code}");
        assert!(code.contains("    b)\nAttribute = 5\n"));
        assert_eq!(join(&code, &attributes), source);
        // A member that is gone takes its attributes with it.
        let changed = code.replace("Macro1", "Macro2");
        assert!(!join(&changed, &attributes).contains("Macro1"));
        // The last line can have no end.
        assert_eq!(
            join("Public A", &[Attribute { of: Some("a".into()), name: "VB_X".into(), values: vec![Literal::Integer(-1)] }]),
            "Public A\nAttribute a.VB_X = -1\n"
        );
    }
}
