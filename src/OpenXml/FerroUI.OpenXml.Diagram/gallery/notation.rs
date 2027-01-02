//! A short way to write layout definitions. The layouts of the gallery are written in it, and it is
//! turned into the elements of `dgm:layoutDef`.
//!
//! Every line is one item, and what is in an item is indented by two more spaces:
//!
//! ```text
//! node NAME [style=LABEL] [order=t] [with=NAME]    a layout node
//! vars [dir] [exact] [chPref=3] ...                its variables
//! alg TYPE [NAME=VALUE ...]                        its algorithm
//! shape [TYPE] [rot=90] [z=-1] [hidden] [pic] [adj=0.1,0.2]
//! of AXIS KIND [AXIS KIND ...]                     the points whose texts it shows
//! - TARGET.MEASURE = TARGET.MEASURE * 0.5          a constraint (also ==, <= and >=); `marg` is
//!                                                  for all four margins
//! ! TARGET.MEASURE 5                               a rule (also INF, and x1 for a factor)
//! each AXIS KIND [st=1] [cnt=1] [step=2] [last]    items for each of some points
//! if FUNCTION AXIS KIND = 3                        items under a condition (`if var NAME = VALUE`)
//! elif ..., else
//! ```
//!
//! A target is the name of a child, `*NAME` for a descendant, and `#KIND` for the nodes of a kind of
//! points; without one the measure is that of the node itself. Of `this|that` the first one counts
//! when the diagram goes from left to right, and the second one when it is reversed.

use ferroui_openxml::{Element, Ns};

/// A line with the lines that are in it.
struct Item<'a> {
    text: &'a str,
    items: Vec<Item<'a>>,
}

/// The lines from `at` on that are indented by `indent` spaces.
fn read<'a>(lines: &[&'a str], at: &mut usize, indent: usize) -> Vec<Item<'a>> {
    let mut items = Vec::new();
    while let Some(line) = lines.get(*at) {
        let own = line.len() - line.trim_start().len();
        if own < indent {
            break;
        }
        *at += 1;
        items.push(Item {
            text: line.trim(),
            items: read(lines, at, own + 1),
        });
    }
    items
}

/// The root layout node that a text in the notation describes.
pub(super) fn layout_node(text: &str) -> Option<Element> {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let items = read(&lines, &mut 0, 0);
    let root = items.first()?;
    let mut holder = Element::new(Ns::DGM, "holder");
    write(std::slice::from_ref(root), &mut holder);
    let node = holder.elements().next().cloned();
    node
}

/// What counts of `this|that` in one of the directions.
fn in_direction(text: &str, is_reversed: bool) -> String {
    let one = |value: &str| match value.split_once('|') {
        Some((forward, backward)) => if is_reversed { backward } else { forward }.to_owned(),
        None => value.to_owned(),
    };
    let all = |values: &str| values.split(',').map(one).collect::<Vec<_>>().join(",");
    let choose = |word: &str| match word.split_once('=') {
        Some((name, values)) => format!("{name}={}", all(values)),
        None => all(word),
    };
    text.split(' ').map(choose).collect::<Vec<_>>().join(" ")
}

/// Adds what lines say to an element, once for each direction when they are not the same.
fn in_directions(lines: &[&str], parent: &mut Element, add: fn(&[String], &mut Element)) {
    let lines_in = |is_reversed| -> Vec<String> {
        lines
            .iter()
            .map(|line| in_direction(line, is_reversed))
            .collect()
    };
    if lines.iter().all(|line| !line.contains('|')) {
        add(&lines_in(false), parent);
        return;
    }
    let mut first = Element::new(Ns::DGM, "if")
        .with_attr("func", "var")
        .with_attr("arg", "dir")
        .with_attr("op", "equ")
        .with_attr("val", "norm");
    let mut second = Element::new(Ns::DGM, "else");
    add(&lines_in(false), &mut first);
    add(&lines_in(true), &mut second);
    parent.push(
        Element::new(Ns::DGM, "choose")
            .with_child(first)
            .with_child(second),
    );
}

/// The `name=value` words of a line.
fn settings(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.split_whitespace()
        .filter_map(|word| word.split_once('='))
}

fn has(text: &str, flag: &str) -> bool {
    text.split_whitespace().any(|word| word == flag)
}

fn write(items: &[Item<'_>], parent: &mut Element) {
    let mut at = 0;
    while let Some(item) = items.get(at) {
        // Lines of one kind are written together.
        let run = |mark: &str| {
            items[at..]
                .iter()
                .take_while(|one| one.text.starts_with(mark))
                .count()
        };
        let (word, rest) = item.text.split_once(' ').unwrap_or((item.text, ""));
        let mut count = 1;
        match word {
            "node" => parent.push(node(rest, &item.items)),
            "vars" => parent.push(variables(rest)),
            "alg" => in_directions(&[rest], parent, |lines, parent| {
                parent.push(algorithm(&lines[0]));
            }),
            "shape" => in_directions(&[rest], parent, |lines, parent| {
                parent.push(shape(&lines[0]));
            }),
            "of" => parent.push(path(rest, Element::new(Ns::DGM, "presOf"))),
            "-" => {
                count = run("- ");
                let lines: Vec<&str> = items[at..at + count]
                    .iter()
                    .map(|one| &one.text[2..])
                    .collect();
                in_directions(&lines, parent, |lines, parent| {
                    let list = lines.iter().flat_map(|line| constraints(line));
                    parent.push(Element::new(Ns::DGM, "constrLst").with_children(list));
                });
            }
            "!" => {
                count = run("! ");
                let list = items[at..at + count]
                    .iter()
                    .filter_map(|one| rule(&one.text[2..]));
                parent.push(Element::new(Ns::DGM, "ruleLst").with_children(list));
            }
            "each" => {
                let mut each = path(rest, Element::new(Ns::DGM, "forEach"));
                write(&item.items, &mut each);
                parent.push(each);
            }
            "if" => {
                let mut choose = Element::new(Ns::DGM, "choose");
                let is_other =
                    |one: &&Item<'_>| one.text.starts_with("elif ") || one.text == "else";
                count += items[at + 1..].iter().take_while(is_other).count();
                for one in &items[at..at + count] {
                    let mut branch = match one.text.split_once(' ') {
                        Some((_, text)) => condition(text),
                        None => Element::new(Ns::DGM, "else"),
                    };
                    write(&one.items, &mut branch);
                    choose.push(branch);
                }
                parent.push(choose);
            }
            _ => debug_assert!(false, "unknown item: {}", item.text),
        }
        at += count;
    }
}

fn node(text: &str, items: &[Item<'_>]) -> Element {
    let mut node = Element::new(Ns::DGM, "layoutNode");
    node.set_attr(
        Ns::NONE,
        "name",
        text.split_whitespace().next().unwrap_or_default(),
    );
    for (name, value) in settings(text) {
        let name = match name {
            "style" => "styleLbl",
            "order" => "chOrder",
            _ => "moveWith",
        };
        node.set_attr(Ns::NONE, name, value);
    }
    write(items, &mut node);
    node
}

fn variables(text: &str) -> Element {
    let list = text.split_whitespace().map(|word| {
        let (name, value) = word.split_once('=').unwrap_or((word, ""));
        let (name, value) = match name {
            "exact" => ("resizeHandles", "exact"),
            "bullets" => ("bulletEnabled", "1"),
            "org" => ("orgChart", "1"),
            "levels" => ("animLvl", "lvl"),
            "branches" => ("animOne", "branch"),
            name => (name, value),
        };
        let element = Element::new(Ns::DGM, name);
        if value.is_empty() {
            element
        } else {
            element.with_attr("val", value)
        }
    });
    const ORDER: [&str; 9] = [
        "orgChart",
        "chMax",
        "chPref",
        "bulletEnabled",
        "dir",
        "hierBranch",
        "animOne",
        "animLvl",
        "resizeHandles",
    ];
    let mut list: Vec<Element> = list.collect();
    list.sort_by_key(|variable| ORDER.iter().position(|name| **name == *variable.local));
    Element::new(Ns::DGM, "varLst").with_children(list)
}

fn algorithm(text: &str) -> Element {
    let parameters = settings(text).map(|(name, value)| {
        // Some parameters have several values.
        let value = value.replace(',', " ");
        Element::new(Ns::DGM, "param")
            .with_attr("type", name)
            .with_attr("val", value)
    });
    let kind = text.split_whitespace().next().unwrap_or_default();
    Element::new(Ns::DGM, "alg")
        .with_attr("type", kind)
        .with_children(parameters)
}

fn shape(text: &str) -> Element {
    let mut shape = Element::new(Ns::DGM, "shape").with_declaration(Ns::R);
    if let Some(angle) = settings(text).find(|(name, _)| *name == "rot") {
        shape.set_attr(Ns::NONE, "rot", angle.1);
    }
    let kind = text
        .split_whitespace()
        .next()
        .filter(|word| !word.contains('='));
    if let Some(kind) = kind {
        shape.set_attr(Ns::NONE, "type", kind);
    }
    shape.set_attr(Ns::R, "blip", "");
    let mut adjusts = Element::new(Ns::DGM, "adjLst");
    for (name, value) in settings(text) {
        match name {
            "z" => shape.set_attr(Ns::NONE, "zOrderOff", value),
            "adj" => {
                for (index, value) in value.split(',').enumerate() {
                    adjusts.push(
                        Element::new(Ns::DGM, "adj")
                            .with_attr("idx", (index + 1).to_string())
                            .with_attr("val", value),
                    );
                }
            }
            _ => {}
        }
    }
    if has(text, "hidden") {
        shape.set_attr(Ns::NONE, "hideGeom", "1");
    }
    if has(text, "pic") {
        shape.set_attr(Ns::NONE, "blipPhldr", "1");
    }
    shape.with_child(adjusts)
}

/// Writes the axes and the kinds of points, and which of them count.
fn path(text: &str, mut element: Element) -> Element {
    let words: Vec<&str> = text
        .split_whitespace()
        .filter(|word| !word.contains('=') && *word != "last")
        .collect();
    let every_second = |start: usize| -> String {
        words
            .iter()
            .skip(start)
            .step_by(2)
            .copied()
            .collect::<Vec<_>>()
            .join(" ")
    };
    if !words.is_empty() {
        element.set_attr(Ns::NONE, "axis", every_second(0));
        element.set_attr(Ns::NONE, "ptType", every_second(1));
    }
    if has(text, "last") {
        element.set_attr(Ns::NONE, "hideLastTrans", "0");
    }
    for (name, value) in settings(text) {
        element.set_attr(Ns::NONE, name, value.replace(',', " "));
    }
    element
}

fn condition(text: &str) -> Element {
    let words: Vec<&str> = text.split_whitespace().collect();
    let (function, rest) = words.split_first().unwrap_or((&"", &[]));
    let at = rest.len().saturating_sub(2);
    let (path_words, comparison) = rest.split_at(at);
    let operator = match comparison.first().copied().unwrap_or_default() {
        "=" => "equ",
        "!=" => "neq",
        ">" => "gt",
        "<" => "lt",
        ">=" => "gte",
        _ => "lte",
    };
    let mut condition = Element::new(Ns::DGM, "if");
    if *function == "var" {
        condition.set_attr(Ns::NONE, "func", "var");
        condition.set_attr(
            Ns::NONE,
            "arg",
            path_words.first().copied().unwrap_or_default(),
        );
    } else {
        condition = path(&path_words.join(" "), condition);
        condition.set_attr(Ns::NONE, "func", *function);
    }
    condition.set_attr(Ns::NONE, "op", operator);
    condition.set_attr(
        Ns::NONE,
        "val",
        comparison.get(1).copied().unwrap_or_default(),
    );
    condition
}

/// Writes a measure with the nodes that have it: `NAME.w`, `*NAME.w`, `#KIND.w` or `w`.
fn measure(text: &str, names: [&str; 4], element: &mut Element) {
    let (target, kind) = text.rsplit_once('.').unwrap_or(("", text));
    let [kind_name, relationship, name, point] = names;
    element.set_attr(Ns::NONE, kind_name, kind);
    if target.is_empty() {
        return;
    }
    let (inside, target) = match target.strip_prefix('*') {
        Some(target) => ("des", target),
        None => ("ch", target),
    };
    element.set_attr(Ns::NONE, relationship, inside);
    match target.strip_prefix('#') {
        Some(kind) => element.set_attr(Ns::NONE, point, kind),
        None if !target.is_empty() => element.set_attr(Ns::NONE, name, target),
        None => {}
    }
}

const TARGET: [&str; 4] = ["type", "for", "forName", "ptType"];
const REFERENCE: [&str; 4] = ["refType", "refFor", "refForName", "refPtType"];

fn constraints(text: &str) -> Vec<Element> {
    if let Some(rest) = text.strip_prefix("marg ") {
        let sides = ["tMarg", "bMarg", "lMarg", "rMarg"];
        return sides
            .iter()
            .filter_map(|side| constraint(&format!("{side} {rest}")))
            .collect();
    }
    constraint(text).into_iter().collect()
}

fn constraint(text: &str) -> Option<Element> {
    let mut words = text.split_whitespace();
    let mut constraint = Element::new(Ns::DGM, "constr");
    measure(words.next()?, TARGET, &mut constraint);
    match words.next()? {
        "==" => constraint.set_attr(Ns::NONE, "op", "equ"),
        "<=" => constraint.set_attr(Ns::NONE, "op", "lte"),
        ">=" => constraint.set_attr(Ns::NONE, "op", "gte"),
        _ => {}
    }
    let Some(value) = words.next() else {
        return Some(constraint);
    };
    if value.parse::<f64>().is_ok() {
        constraint.set_attr(Ns::NONE, "val", if value == "inf" { "INF" } else { value });
    } else {
        measure(value, REFERENCE, &mut constraint);
        if let Some(factor) = words.nth(1) {
            constraint.set_attr(Ns::NONE, "fact", factor);
        }
    }
    Some(constraint)
}

fn rule(text: &str) -> Option<Element> {
    let (target, value) = text.split_once(' ')?;
    let mut rule = Element::new(Ns::DGM, "rule");
    measure(target, TARGET, &mut rule);
    let (value, factor) = match value.strip_prefix('x') {
        Some(factor) => ("NaN", factor),
        None => (value, "NaN"),
    };
    rule.set_attr(Ns::NONE, "val", value);
    rule.set_attr(Ns::NONE, "fact", factor);
    rule.set_attr(Ns::NONE, "max", "NaN");
    Some(rule)
}
