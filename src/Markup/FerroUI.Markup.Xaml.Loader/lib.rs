//! ferroui-markup-xaml-loader
//!
//! The XAML language of the framework: the compiler extensions (language definition,
//! well-known types, AST nodes, transformers) that turn a parsed XAML document into the typed
//! AST the back ends consume. The crate builds on `xamlx` and mirrors the layout of the
//! upstream loader project module for module:
//!
//! | Module | Upstream | Contents |
//! |---|---|---|
//! | [`compiler_extensions`] | `CompilerExtensions/` | language, well-known types, nodes, transformers |
//! | [`parsers`] | `Markup.Xaml/Parsers` | parsers shared with the markup runtime |
//! | [`back_end`] | (none) | what the interpreter and the emitter of Rust source share |
//! | [`testing`] | (none) | the in-memory framework fixture for unit tests (feature `testing`) |
//!
//! There is no IL back end. Types that generate IL upstream carry their data and document the
//! semantics a back end has to implement; see the table in [`compiler_extensions`].

#![forbid(unsafe_code)]
// The port keeps the upstream shapes (constructor argument lists, callback signatures).
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

/// What the run-time and the build-time back end share, read from the transformed AST alone.
pub mod back_end;
pub mod compiler_extensions;
/// The closed table of runtime library types, shared by the run-time and the build-time type system.
pub mod core_table;
pub mod parsers;
#[cfg(all(debug_assertions, feature = "hot-reload"))]
pub mod binding_capture;

/// Which built-in crate a type is in, for the errors of the build-time compiler and, with the
/// feature `built-in-type-hints`, of the run-time loader. Without that feature the run-time loader
/// does not compile it, so no application links the table.
#[cfg(any(feature = "compiler", feature = "built-in-type-hints", test))]
mod built_in_types;

/// The run-time back end: the run-time type system and the AST interpreter.
#[cfg(feature = "runtime")]
pub mod runtime;

/// The emitter of Rust source: the build-time back end over the same transformed AST.
#[cfg(any(feature = "compiler", all(test, feature = "runtime")))]
pub mod rust_emitter;

#[cfg(feature = "runtime")]
mod ferro_runtime_xaml_loader;
#[cfg(feature = "runtime")]
mod ferro_xaml_il_runtime_compiler;

#[cfg(feature = "runtime")]
pub use ferro_runtime_xaml_loader::{DocumentGroup, FerroRuntimeXamlLoader};
#[cfg(feature = "runtime")]
pub use ferro_xaml_il_runtime_compiler::FerroXamlIlRuntimeCompiler;

/// The in-memory framework type system used by unit tests of the compiler extensions.
#[cfg(any(test, feature = "testing"))]
pub mod testing;

/// Live Rust <-> Lean 4 differential verification & formal-proof regression tests for
/// `ferroui-markup-xaml-loader` and `ferroui-markup`.
///
/// Run with:
///   `FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test -p ferroui-markup-xaml-loader --lib lean_formal_tests`
#[cfg(test)]
mod lean_formal_tests {
    use std::io::Write;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    fn formal_dir() -> Option<PathBuf> {
        let mut cur = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        loop {
            let candidate = cur.join("formal");
            if candidate.join("Oracle.lean").is_file() {
                return Some(candidate);
            }
            if !cur.pop() {
                return None;
            }
        }
    }

    fn hex_encode(s: &str) -> String {
        if s.is_empty() {
            return "-".to_string();
        }
        let mut out = String::with_capacity(s.len() * 2);
        for b in s.as_bytes() {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "{b:02x}");
        }
        out
    }

    fn query_lean_oracle(queries: &[String]) -> Option<Vec<String>> {
        let require = std::env::var("FERROUI_REQUIRE_LEAN_ORACLE").ok().as_deref() == Some("1");
        let Some(dir) = formal_dir() else {
            if require {
                panic!("formal/Oracle.lean not found walking up from {}", env!("CARGO_MANIFEST_DIR"));
            }
            return None;
        };
        let mut child = match Command::new("lake")
            .args(["env", "lean", "--run", "Oracle.lean"])
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(err) => {
                if require {
                    panic!("Failed to spawn Lean oracle: {err}");
                }
                return None;
            }
        };
        {
            let mut stdin = child.stdin.take().expect("oracle stdin");
            for q in queries {
                writeln!(stdin, "{q}").expect("write oracle query");
            }
        }
        let out = child.wait_with_output().expect("wait oracle");
        assert!(
            out.status.success(),
            "Oracle.lean failed ({:?}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8(out.stdout).expect("utf8 oracle output");
        let lines: Vec<String> = text
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(lines.len(), queries.len(), "oracle response count mismatch");
        Some(lines)
    }

    #[test]
    fn uleb128_and_rust_emitter_lexer_match_lean_oracle() {
        let uleb_values: [u32; 8] = [0, 1, 127, 128, 300, 16_384, 1_048_576, u32::MAX];
        let brace_cases = [
            "let c: char = '{'; fn f() {}",
            "fn f<'a>() { let q = '\"'; }",
            "let s = \"{\" ; let d = '}'; {",
            "let u = '\\u{7b}';",
            "fn g<'static>(x: &'static str) { let a = '{'; let b = '}'; }",
        ];

        let mut queries = Vec::new();
        for &v in &uleb_values {
            queries.push(format!("uleb128_encode {v}"));
        }
        #[cfg(any(feature = "compiler", feature = "runtime"))]
        for &src in &brace_cases {
            queries.push(format!("xaml_brace_balance {}", hex_encode(src)));
        }

        let Some(answers) = query_lean_oracle(&queries) else {
            return;
        };
        let mut cursor = 0usize;

        for &v in &uleb_values {
            let mut buf = Vec::new();
            ferroui_markup::compiled_operands::unsigned(&mut buf, v);
            let rust_csv = buf.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(",");
            assert_eq!(rust_csv, answers[cursor], "ULEB128 encode mismatch for {v}");
            let mut slice = buf.as_slice();
            let decoded = ferroui_markup::compiled_operands::read_unsigned(&mut slice)
                .expect("roundtrip decode");
            assert_eq!(decoded, v);
            assert!(slice.is_empty());
            cursor += 1;
        }

        #[cfg(any(feature = "compiler", feature = "runtime"))]
        for &src in &brace_cases {
            let rust_bal = crate::rust_emitter::brace_balance_for_test(src);
            assert_eq!(rust_bal.to_string(), answers[cursor], "brace_balance mismatch on {src:?}");
            cursor += 1;
        }
        assert_eq!(cursor, answers.len());
    }

    #[cfg(any(feature = "compiler", feature = "runtime"))]
    #[test]
    fn rust_emitter_char_literal_and_theme_unit_graph_regressions() {
        // `without_strings` must not confuse `'"'` char literal for a string opener.
        let stripped = crate::rust_emitter::without_strings_for_test(
            "let q = '\"'; let s = \"hello\"; let c = '{';",
        );
        assert_eq!(stripped, "let q = '\"'; let s = \"\"; let c = '{';");

        // Unmatched `]` in a selector must not underflow/panic, and quoted/escaped keys must resolve.
        let xaml = r#"<ResourceDictionary xmlns="https://ferroui.dev" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
            <Style Selector="Button[Tag=1]]" />
            <Border Background="{StaticResource 'Quoted Key'}" />
            <StaticResourceExtension ResourceKey="{}EscapedLiteral" />
        </ResourceDictionary>"#;
        let refs = crate::rust_emitter::document_references(xaml).expect("valid XML");
        assert!(refs.keys.contains("Quoted Key"), "single-quoted StaticResource key must be extracted");
        assert!(refs.keys.contains("EscapedLiteral"), "escaped {{}} literal ResourceKey must be extracted");
    }
}
