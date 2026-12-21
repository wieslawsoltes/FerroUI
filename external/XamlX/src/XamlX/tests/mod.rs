//! Tests ported from the upstream `tests/XamlParserTests` project (the ones that do not need to
//! run generated code) plus AST level tests of the transformers on the fake type system.

#![allow(clippy::cloned_ref_to_slice_refs)]

mod ast_tests;
mod emit_tests;
mod helpers;
mod parser_tests;
mod test_xaml_language;
mod transformer_tests;
mod type_system_tests;
mod whitespace_tests;

/// Live Rust <-> Lean 4 differential verification & formal-proof regression tests for `xamlx`.
///
/// Run with:
///   `FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test -p xamlx --lib lean_formal_tests`
mod lean_formal_tests {
    use std::io::Write;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::rc::Rc;

    use crate::ast::{
        IXamlAstTypeReference, IXamlAstValueNode, XamlAstTextNode, XamlAstXmlTypeReference,
        XamlLineInfo,
    };
    use crate::diagnostics::{
        throw_exception_if_any_error, XamlDiagnostic, XamlDiagnosticSeverity,
    };
    use crate::exceptions::XamlError;
    use crate::parsers::{split_conditional_namespace, CommaSeparatedParenthesesTreeParser};
    use crate::transform::{
        AstTransformationContext, NamespaceInfoHelper, WhitespaceNormalization,
        XamlTransformHelpers,
    };

    use super::test_xaml_language::TestHost;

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
    fn xamlx_differential_parity_with_lean_oracle() {
        let ws_cases = [
            ("  a\t\n  b  ", true, true),
            ("  a\t\n  b  ", false, false),
            ("   \r\n\t  ", true, true),
            ("hello   world", true, false),
            ("\n\t x \r\n y \t", false, true),
            ("single", true, true),
        ];
        let cond_cases = [
            "using:App?IsApiContractPresent(Windows.Foundation.UniversalApiContract,5)",
            "clr-namespace:Foo?p:CustomCond(1, 2)",
            "http://example.com/no-cond",
            "?MissingBase(1)",
            "using:App?BadParen(1",
        ];
        let diag_cases: [Vec<XamlDiagnosticSeverity>; 4] = [
            vec![XamlDiagnosticSeverity::None, XamlDiagnosticSeverity::Warning],
            vec![XamlDiagnosticSeverity::Warning, XamlDiagnosticSeverity::Error],
            vec![XamlDiagnosticSeverity::Error, XamlDiagnosticSeverity::Fatal],
            vec![
                XamlDiagnosticSeverity::None,
                XamlDiagnosticSeverity::Error,
                XamlDiagnosticSeverity::Error,
                XamlDiagnosticSeverity::Fatal,
            ],
        ];
        let xmlns_cases = [
            "clr-namespace:My.App;assembly=MyAsm",
            "clr-namespace:My.App",
            "using:FerroUI.Controls",
        ];
        let paren_cases = ["A(B,C(D))", "A)B", "A(B)C"];

        let mut queries = Vec::new();
        for &(s, ts, te) in &ws_cases {
            queries.push(format!(
                "xaml_ws_norm {} {} {}",
                hex_encode(s),
                usize::from(ts),
                usize::from(te)
            ));
        }
        for &ns in &cond_cases {
            queries.push(format!("xaml_split_cond_ns {}", hex_encode(ns)));
        }
        for sevs in &diag_cases {
            let csv = sevs
                .iter()
                .map(|s| match s {
                    XamlDiagnosticSeverity::None => "0",
                    XamlDiagnosticSeverity::Warning => "1",
                    XamlDiagnosticSeverity::Error => "2",
                    XamlDiagnosticSeverity::Fatal => "3",
                })
                .collect::<Vec<_>>()
                .join(",");
            queries.push(format!("xaml_diag_agg {csv}"));
        }
        for &u in &xmlns_cases {
            queries.push(format!("xaml_xmlns_kind {}", hex_encode(u)));
        }
        for &p in &paren_cases {
            queries.push(format!("xaml_paren_check 64 {}", hex_encode(p)));
        }

        let Some(answers) = query_lean_oracle(&queries) else {
            return;
        };
        let mut cursor = 0usize;

        for &(s, ts, te) in &ws_cases {
            let rust_out = WhitespaceNormalization::normalize_whitespace(s, ts, te);
            assert_eq!(
                hex_encode(&rust_out),
                answers[cursor],
                "WhitespaceNormalization mismatch on {s:?} ({ts},{te})"
            );
            // Idempotence check (proved in Lean `collapse_ws_idempotent`)
            assert_eq!(
                WhitespaceNormalization::normalize_whitespace(&rust_out, ts, te),
                rust_out
            );
            cursor += 1;
        }

        for &ns in &cond_cases {
            let rust_out = match split_conditional_namespace(ns) {
                None => "none".to_string(),
                Some((base, cond)) => format!(
                    "{base}|{}|{}|{}",
                    cond.prefix.as_deref().unwrap_or("-"),
                    cond.name,
                    cond.argument
                ),
            };
            assert_eq!(rust_out, answers[cursor], "split_conditional_namespace mismatch on {ns:?}");
            cursor += 1;
        }

        for sevs in &diag_cases {
            let diags: Vec<XamlDiagnostic> = sevs
                .iter()
                .map(|&s| XamlDiagnostic::new("XAML0001", s, "msg", Some(1), Some(1)))
                .collect();
            let rust_out = match throw_exception_if_any_error(&diags) {
                Ok(()) => "ok".to_string(),
                Err(XamlError::Aggregate(v)) => format!("aggregate:{}", v.len()),
                Err(_) => "single".to_string(),
            };
            assert_eq!(rust_out, answers[cursor], "throw_exception_if_any_error mismatch");
            cursor += 1;
        }

        let host = TestHost::new();
        for &u in &xmlns_cases {
            let resolved = NamespaceInfoHelper::try_resolve(&host.configuration, Some(u))
                .expect("should resolve");
            assert_eq!(resolved.len(), 1);
            let r = &resolved[0];
            let rust_out = if u.starts_with("clr-namespace:") {
                let asm = if u.contains(";assembly=") {
                    r.assembly_name.as_deref().unwrap_or("-")
                } else {
                    "-"
                };
                format!("clr:{}:{asm}", r.clr_namespace)
            } else {
                format!("using:{}", r.clr_namespace)
            };
            assert_eq!(rust_out, answers[cursor], "NamespaceInfoHelper mismatch on {u:?}");
            cursor += 1;
        }

        for &p in &paren_cases {
            let rust_ok = CommaSeparatedParenthesesTreeParser::parse(p).is_ok();
            let lean_ok = answers[cursor] == "ok";
            assert_eq!(rust_ok, lean_ok, "paren parser mismatch on {p:?}");
            cursor += 1;
        }
        assert_eq!(cursor, answers.len());
    }

    #[test]
    fn xml_type_reference_equals_distinguishes_generic_arguments() {
        let li = XamlLineInfo::new(1, 1);
        let int_arg = XamlAstXmlTypeReference::new(&li, Some("x"), "Int32");
        let str_arg = XamlAstXmlTypeReference::new(&li, Some("x"), "String");
        let list_int_a = XamlAstXmlTypeReference::with_generic_arguments(
            &li,
            Some("sys"),
            "List",
            vec![int_arg.clone()],
        );
        let list_int_b = XamlAstXmlTypeReference::with_generic_arguments(
            &li,
            Some("sys"),
            "List",
            vec![int_arg],
        );
        let list_str = XamlAstXmlTypeReference::with_generic_arguments(
            &li,
            Some("sys"),
            "List",
            vec![str_arg],
        );
        assert!(list_int_a.equals(&*list_int_b));
        assert!(!list_int_a.equals(&*list_str));
    }

    #[test]
    fn parse_method_conversion_rejects_instance_and_private_parse() {
        let host = TestHost::new();
        let str_ty = host.ts.get("System.String");

        // Non-static and non-public Parse methods must be rejected.
        let bad = host.asm.define_class("ParseTests", "BadParse");
        bad.add_method("Parse", bad.as_type(), vec![str_ty.clone()], false);
        let priv_static = bad.add_method("Parse", bad.as_type(), vec![str_ty.clone()], true);
        priv_static.is_public.set(false);

        // Public static Parse method must be accepted.
        let good = host.asm.define_class("ParseTests", "GoodParse");
        good.add_method("Parse", good.as_type(), vec![str_ty.clone()], true);

        let li = XamlLineInfo::new(1, 1);
        let ctx = AstTransformationContext::new(host.configuration.clone(), None);
        let txt_bad: Rc<dyn IXamlAstValueNode> =
            XamlAstTextNode::with_type(&li, "hello", true, Some(str_ty.clone()));
        let txt_good: Rc<dyn IXamlAstValueNode> =
            XamlAstTextNode::with_type(&li, "hello", true, Some(str_ty));

        let bad_res = XamlTransformHelpers::try_get_correctly_typed_value(
            &ctx,
            &txt_bad,
            &bad.as_type(),
        )
        .expect("no fatal error");
        assert!(bad_res.is_none(), "instance/private Parse must never be selected");

        let good_res = XamlTransformHelpers::try_get_correctly_typed_value(
            &ctx,
            &txt_good,
            &good.as_type(),
        )
        .expect("no fatal error");
        assert!(good_res.is_some(), "public static Parse must be selected");
    }
}
