//! Compares objects through the object model: the properties that a macro would set are read in both
//! states of the workbook, and those that differ become statements.

use super::text::{constant, flag, number, office_constant, quoted};
use super::{Scene, Shadow, Statement};
use ferroui_spreadsheet_core::Workbook;
use ferroui_visualbasic_host::Macros;
use ferroui_visualbasic_runtime::Value;
use std::fmt::Write;

/// How the value of a property is written.
#[derive(Clone, Copy)]
pub(super) enum As {
    /// `True` or `False`
    Flag,
    /// `msoTrue` or `msoFalse`
    State,
    Number,
    Text,
    /// A constant of Excel, or of Office.
    Excel(&'static str),
    Office(&'static str),
    /// A `ColorFormat`: of the theme with a brightness, or its red, green and blue.
    Color,
}

pub(super) type Member = (&'static str, As);

/// An object of a shape or a chart, and the properties of it that are recorded.
pub(super) type Group = (&'static str, &'static [Member]);

/// A color takes three places of the values that are read.
const COLOR: [&str; 3] = [".ObjectThemeColor", ".Brightness", ".RGB"];

/// The module of the shadow's project, with the place for the values that are read.
pub(super) const MODULE: &str = "Public Found(0 To 255) As Variant\n";
const MOST: usize = 256;

impl Shadow {
    /// Reads members of an object of a workbook. One that cannot be read is empty.
    pub(super) fn read(&self, workbook: &Workbook, object: &str, members: &[String]) -> Vec<Value> {
        let mut text = format!("Erase Found\nOn Error Resume Next\nWith {object}\n");
        for (at, member) in members.iter().take(MOST).enumerate() {
            _ = writeln!(text, "Found({at}) = {member}");
        }
        text += "End With\n";
        self.run(workbook, &[text]);
        values_of(self.macros(), members.len())
    }
}

fn values_of(macros: &Macros, count: usize) -> Vec<Value> {
    let globals = macros.with_machine(|machine| machine.globals_of(0)).unwrap_or_default();
    let found = globals.into_iter().next().map(|variable| variable.value);
    let mut values = match found {
        Some(Value::Array(list)) => list.iter().take(count).collect(),
        _ => Vec::new(),
    };
    values.resize(count, Value::Empty);
    values
}

fn is_same(old: &Value, new: &Value) -> bool {
    match (old.to_f64(), new.to_f64()) {
        (Ok(old), Ok(new)) if old.is_finite() && new.is_finite() => (old - new).abs() < 1e-6,
        _ => old.to_str().ok() == new.to_str().ok() && old.is_empty() == new.is_empty(),
    }
}

/// The text of a value as a statement gives it. `None` for what a property cannot be set to.
fn text_of(value: &Value, kind: As) -> Option<String> {
    Some(match kind {
        _ if value.is_empty() || value.is_null() => return None,
        As::Text => quoted(&value.to_str().ok()?),
        As::Flag => flag(value.to_bool().ok()?).to_owned(),
        As::State => match value.to_i32().ok()? {
            0 => "msoFalse".to_owned(),
            -1 => "msoTrue".to_owned(),
            _ => return None,
        },
        As::Number => match value {
            Value::String(text) => quoted(&text.to_str()),
            _ => number(rounded(value.to_f64().ok()?)),
        },
        As::Excel(name) => constant(name, value.to_i32().ok()?),
        As::Office(name) => match value.to_i32().ok()? {
            // What differs between parts has no value.
            -2 => return None,
            value => office_constant(name, value),
        },
        As::Color => return None,
    })
}

/// Numbers of objects are of single precision.
fn rounded(value: f64) -> f64 {
    (value * 1e4).round() / 1e4
}

fn color(name: &str, values: &[Value]) -> Vec<(String, String)> {
    let [theme, brightness, rgb] = values else { return Vec::new() };
    match theme.to_i32() {
        Ok(theme @ 1..) => vec![
            (format!("{name}.ObjectThemeColor"), office_constant("MsoThemeColorIndex", theme)),
            (format!("{name}.TintAndShade"), "0".to_owned()),
            (format!("{name}.Brightness"), number(rounded(brightness.to_f64().unwrap_or_default()))),
        ],
        _ => {
            let Ok(rgb) = rgb.to_i32() else { return Vec::new() };
            let [red, green, blue, _] = rgb.to_le_bytes();
            vec![(format!("{name}.RGB"), format!("RGB({red}, {green}, {blue})"))]
        }
    }
}

/// Reads one value in the workbook that has to be reached.
pub(super) fn value_in_goal(scene: &Scene<'_>, object: &str, member: &str) -> Value {
    scene.shadow.read(scene.goal, object, &[format!(".{member}")]).into_iter().next().unwrap_or_default()
}

/// The properties of some members that are not the same, with their new values.
fn differences(scene: &Scene<'_>, (old, new): (&str, &str), members: &[(String, As)]) -> Vec<(usize, String, String)> {
    let mut found = Vec::new();
    for (part, members) in members.chunks(64).enumerate() {
        let names: Vec<String> = members
            .iter()
            .flat_map(|(name, kind)| match kind {
                As::Color => COLOR.iter().map(|part| format!(".{name}{part}")).collect(),
                _ => vec![format!(".{name}")],
            })
            .collect();
        let was = scene.shadow.read(scene.state, old, &names);
        let is = scene.shadow.read(scene.goal, new, &names);
        let mut at = 0;
        for (place, (name, kind)) in members.iter().enumerate() {
            let count = if matches!(kind, As::Color) { COLOR.len() } else { 1 };
            let (was, is) = (&was[at..at + count], &is[at..at + count]);
            at += count;
            if was.iter().zip(is).all(|(was, is)| is_same(was, is)) {
                continue;
            }
            let place = part * 64 + place;
            match kind {
                As::Color => found.extend(color(name, is).into_iter().map(|(name, value)| (place, name, value))),
                kind => found.extend(text_of(&is[0], *kind).map(|value| (place, name.clone(), value))),
            }
        }
    }
    found
}

/// Statements for the properties in some groups that are not the same: an object as the state and as
/// the goal name it, and as the statements do.
pub(super) fn changes(scene: &Scene<'_>, places: (&str, &str), object: &str, groups: &[Group]) -> Vec<Statement> {
    let mut members = Vec::new();
    let mut of = Vec::new();
    for (group, (path, list)) in groups.iter().enumerate() {
        for (name, kind) in *list {
            members.push((if path.is_empty() { (*name).to_owned() } else { format!("{path}.{name}") }, *kind));
            of.push(group);
        }
    }
    let found = differences(scene, places, &members);
    let mut statements = Vec::new();
    for (group, (path, _)) in groups.iter().enumerate() {
        let own: Vec<(String, String)> = found
            .iter()
            .filter(|(place, ..)| of[*place] == group)
            .map(|(_, name, value)| {
                let name = name.strip_prefix(path).map_or(&**name, |rest| rest.trim_start_matches('.'));
                (name.to_owned(), value.clone())
            })
            .collect();
        let object = if path.is_empty() { object.to_owned() } else { format!("{object}.{path}") };
        match &*own {
            [] => {}
            [(name, value)] => statements.push(vec![line(&object, name, value)]),
            _ => {
                // The object itself is a local of the block, so that each line can fail alone.
                let mut lines = vec![format!("With {object}")];
                lines.extend(own.iter().map(|(name, value)| format!("    {}", line("", name, value))));
                lines.push("End With".to_owned());
                statements.push(lines);
            }
        }
    }
    statements
}

fn line(object: &str, name: &str, value: &str) -> String {
    match name {
        // Solid paint is a method.
        "Type" if value == "msoFillSolid" => format!("{object}.Solid"),
        _ => format!("{object}.{name} = {value}"),
    }
}
