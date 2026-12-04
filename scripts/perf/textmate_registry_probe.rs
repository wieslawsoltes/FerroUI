//! Measure construction and initial tokenization using a linked TextMate library.
//! Run each registry mode in a fresh process so syntax caches start empty.

use ferroui_textmate::BundledCatalog;
use std::{env, rc::Rc, time::Instant};

fn main() {
    let mut args = env::args().skip(1);
    let mode = args.next().expect("eager or lazy registry");
    let language = args.next().unwrap_or_else(|| "rust".into());
    let lines: &[&str] = match language.as_str() {
        "rust" => &["fn main() {", "    let x = 42;", "}"],
        "csharp" => &["public class Program {", "    public int Value => 42;", "}"],
        "javascript" => &["function greeting(who) {", "    return `Hello ${who}`;", "}"],
        "html" => &[
            "<style>",
            "  body { color: red; }",
            "</style>",
            "<script>",
            "  let n = 42;",
            "</script>",
        ],
        _ => panic!("unknown fixture language"),
    };

    let start = Instant::now();
    let catalog = Rc::new(BundledCatalog::new().unwrap());
    let registry = match mode.as_str() {
        "lazy" => catalog.clone().lazy_registry().unwrap(),
        "eager" => catalog.registry().unwrap(),
        _ => panic!("unknown registry mode"),
    };
    let scope = catalog
        .language_by_id(&language)
        .unwrap()
        .scope_name
        .as_deref()
        .unwrap();
    let grammar = registry.load_grammar(scope).unwrap();
    let mut stack = None;
    let mut tokens = Vec::new();
    for line in lines {
        let output = grammar.tokenize_line(line, stack.as_ref()).unwrap();
        tokens.push(output.tokens);
        stack = Some(output.rule_stack);
    }

    println!("{}", start.elapsed().as_nanos());
    println!("{tokens:?}");
}
