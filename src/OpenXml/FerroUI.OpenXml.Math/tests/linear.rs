//! The linear format, read and written.

mod common;

use common::show;
use ferroui_openxml_math::{Argument, Math};

fn read(text: &str) -> String {
    show(&Argument::from_linear(text))
}

#[test]
fn fractions_take_the_operands_beside_them() {
    assert_eq!(read("a/b"), "f[a; b]");
    assert_eq!(read("a+2bc/(d-1)+e"), "a+f[2bc; d-1]+e");
    assert_eq!(read("(a+b)/c"), "f[a+b; c]");
    assert_eq!(read("((a+b))/c"), "f[d ()[a+b]; c]");
    assert_eq!(read("a/b/c"), "f[f[a; b]; c]");
    assert_eq!(read("a/b c"), "f[a; b]c");
    assert_eq!(
        read("a⁄b+c∕d+(n¦k)"),
        "f Skewed[a; b]+f Linear[c; d]+d ()[f NoBar[n; k]]"
    );
    assert_eq!(read("n\\choose k"), "d ()[f NoBar[n; k]]");
    assert_eq!(read("3.14/2"), "f[3.14; 2]");
    assert_eq!(read(r"a\/b"), "a!/b");
    assert_eq!(read("()/()"), "f[; ]");
}

#[test]
fn scripts_are_at_the_last_factor() {
    assert_eq!(read("E=mc^2"), "E=msup[c; 2]");
    assert_eq!(read("a_i^2+a^2_i"), "subsup[a; i; 2]+subsup[a; i; 2]");
    assert_eq!(read("x_ij^2k y"), "subsup[x; ij; 2k]y");
    assert_eq!(read("2^2^n"), "sup[2; sup[2; n]]");
    assert_eq!(read("x^-1+y^*"), "sup[x; -1]+sup[y; *]");
    assert_eq!(read("(a+b)^2"), "sup[d ()[a+b]; 2]");
    assert_eq!(read("12^3"), "sup[12; 3]");
    assert_eq!(read("x²+a₁₂"), "sup[x; 2]+sub[a; 12]");
    assert_eq!(read("_2^4 He"), "pre[2; 4; H]e");
    assert_eq!(read("(_2^4)He+1"), "pre[2; 4; H]e+1");
    assert_eq!(read("(_2^4)"), "d ()[subsup[; 2; 4]]");
    assert_eq!(read("f'^2"), "sup[f'; 2]");
    assert_eq!(read("x^"), "x^");
}

#[test]
fn names_stand_for_their_characters() {
    assert_eq!(read(r"\alpha+\beta \gamma"), "α+βγ");
    assert_eq!(read(r"\Gamma x"), ".Γx");
    assert_eq!(read(r"\sqrt(x+1)"), "rad[; x+1]");
    assert_eq!(read(r"\sqrt(3&x)+∛y"), "rad[3; x]+rad[3; y]");
    assert_eq!(read(r"\doubleR^n"), "sup[D.R; n]");
    assert_eq!(read(r"\nothing"), "!\\nothing");
    assert_eq!(read(r"x\le 1"), "x≤1");
}

#[test]
fn large_operators_have_limits_and_an_operand() {
    assert_eq!(read(r"\sum_(i=1)^n i^2+1"), "nary ∑[i=1; n; sup[i; 2]]+1");
    assert_eq!(read("∑_(i=1)^n▒〖a+b〗"), "nary ∑[i=1; n; a+b]");
    assert_eq!(read("∫_0^1▒f(x)ⅆx"), "nary ∫[0; 1; fd ()[x]ⅆx]");
    assert_eq!(read("∏_k 1/k"), "nary ∏[k; ; f[1; k]]");
    assert_eq!(read("∮┬C▒z"), "nary ∮[C; ; z]");
    assert_eq!(read("∑"), "∑");
}

#[test]
fn functions_have_an_upright_name_and_an_operand() {
    assert_eq!(read("sin x+1"), "func[.sin; x]+1");
    assert_eq!(read("2sin(x)/y"), "f[2func[.sin; d ()[x]]; y]");
    assert_eq!(read("sin\u{2061}x/2"), "func[.sin; f[x; 2]]");
    assert_eq!(read("sin^2 x"), "func[sup[.sin; 2]; x]");
    assert_eq!(
        read(r"lim_(n\to\infty) a_n"),
        "func[low[.lim; n→∞]; sub[a; n]]"
    );
    assert_eq!(read("xsin y"), "xsin y");
    assert_eq!(read("g\u{2061}(x)"), "func[g; d ()[x]]");
    assert_eq!(read("log_2\u{2061}x"), "func[sub[.log; 2]; x]");
    assert_eq!(read("g^2\u{2061}x"), "func[sup[g; 2]; x]");
    assert_eq!(read("x^sin\u{2061}y"), "sup[x; func[.sin; y]]");
}

#[test]
fn brackets_are_of_any_kind() {
    assert_eq!(read("[a,b)"), "d [)[a,b]");
    assert_eq!(read("|a|+‖b‖"), "d ||[a]+d ‖‖[b]");
    assert_eq!(read("⟨a│b⟩"), "d ⟨⟩[a; b]");
    assert_eq!(read("P(A|B)"), "Pd ()[A; B]");
    assert_eq!(read("├]a┤["), "d ][[a]");
    assert_eq!(read("{█(a&b@c&d)┤"), "d {-[eqarr[a&b; c&d]]");
    assert_eq!(read("(a+b"), "(a+b");
    assert_eq!(read("a+b)"), "a+b)");
    assert_eq!(read("〖ab〗^2"), "sup[ab; 2]");
    assert_eq!(read("|a+|b|+c|"), "d ||[a+]bd ||[+c]");
}

#[test]
fn arrays_have_rows_and_cells() {
    assert_eq!(read("■(a&b@c&d)"), "m [2, 2][a; b; c; d]");
    assert_eq!(read("(■(1&0@0))"), "d ()[m [2, 2][1; 0; 0; ]]");
    assert_eq!(
        read(r"\pmatrix(a&b@c&1/2)"),
        "d ()[m [2, 2][a; b; c; f[1; 2]]]"
    );
    assert_eq!(read("█(a&=b@c&=d)"), "eqarr[a&=b; c&=d]");
    assert_eq!(read(r"\cases(a&b@c&d)"), "d {-[eqarr[a&b; c&d]]");
    assert_eq!(read("E=mc^2#(1)"), "eqarr[E=msup[c; 2]#d ()[1]]");
}

#[test]
fn marks_are_over_and_under_their_base() {
    assert_eq!(read("x̂+(ab)̃"), "acc 302[x]+acc 303[ab]");
    assert_eq!(read(r"x\vec +¯(x+y)"), "acc 20D7[x]+bar[x+y]");
    assert_eq!(read("⏟(a+b)_n"), "low[group ⏟[a+b]; n]");
    assert_eq!(read("⏞(a+b)^n"), "upp[group ⏞[a+b]; n]");
    assert_eq!(read("x┴n"), "upp[x; n]");
    assert_eq!(read("a→┴(f) b"), "abox[group →[f]]b");
    assert_eq!(read("▭(E=m)+▭(3&a)"), "border[E=m]+border[a]");
    assert_eq!(read("⟡(x)+⬍(y)"), "phantom[x]+phantom[y]");
}

#[test]
fn text_is_in_quotation_marks() {
    assert_eq!(read(r#"x "if" y"#), "x \"if\" y");
    assert_eq!(
        read(r#""rate"=1/"two \"2\"""#),
        "\"rate\"=f[1; \"two \"2\"\"]"
    );
    assert_eq!(read(r#"a"b"#), "a!\"b");
}

/// What is written is read as the same model.
#[test]
fn what_is_written_is_read_again() {
    let texts = [
        "a/b+c",
        "2 x",
        "〖2〗^3",
        "a_i^2 b_j c",
        "x^2  y",
        "((a+b))/(c+d)",
        "√(a+b)+√x y+√(3&x)",
        "∑_(i=1)^n▒i^2",
        "∑_(i=1)^n▒〖a+b〗 c",
        "∬_D▒〖f(x,y)〗",
        "sin\u{2061}x+cos^2\u{2061}〖2x〗",
        "lim_(n→∞)\u{2061}〖a_n〗",
        "⟨a│b⟩",
        "├]a,b┤[",
        "{█(a&b@c&d)┤",
        "|x|",
        "||x|+1|",
        "(■(a&b@c&d))^T",
        "█(a&=b@c&=1/2)",
        "x̂+(a+b)̃",
        "¯(x+y) z",
        "⏟(a+b)_n",
        "a→┴(f) b",
        "▭(19&a)",
        "⟡(x)+⬍(y)",
        "_2^4 X",
        "a \"if\" b",
        r"a\/b\^c",
        "x+〖a/b〗 c",
        "Γ+𝛤+𝐀+ℝ+𝔤",
        "\"d\"x/\"d\"y",
        "f'(x)+f''",
        "n!/k!",
        "E=m#(1)",
        "(a|b)+[a,b)",
    ];
    for text in texts {
        let model = Argument::from_linear(text);
        let written = model.to_linear();
        assert_eq!(
            show(&Argument::from_linear(&written)),
            show(&model),
            "{text} was written as {written}"
        );
    }
}

#[test]
fn what_is_written_is_short() {
    let same = |text: &str| assert_eq!(Argument::from_linear(text).to_linear(), text);
    same("a/b+x^2 y");
    same("√(a+b)");
    same("∑_(i=1)^n▒i");
    same("(x+1)^2");
    same("■(a&b@c&d)");
    same("x̂");
    same("sin\u{2061}x");
    assert_eq!(Math::from_linear("a/b\nc", true).to_linear(), "a/b\nc");
}

/// Long and deep texts are read in a short time without an overflow of the stack.
#[test]
fn hostile_texts_end() {
    for part in [
        "(", "a^", "a_", "√", "∑", "a/", "x\u{302}", "|", "│", "\"", "\\", "sin ", "■(", "a┬", "^",
        "〖", ")", "├", "'", "(a|", "²",
    ] {
        let model = Argument::from_linear(&part.repeat(20_000));
        assert!(model.depth() <= ferroui_openxml_math::MAX_DEPTH, "{part}");
        let _ = model.to_linear();
    }
    for (open, close) in [
        ("(", ")"),
        ("√(", ")"),
        ("x^(", ")"),
        ("■(", ")"),
        ("{", "}"),
        ("|(", ")|"),
        ("a/(", ")"),
    ] {
        let text = open.repeat(3000) + "x" + &close.repeat(3000);
        let model = Argument::from_linear(&text);
        assert!(model.depth() <= ferroui_openxml_math::MAX_DEPTH, "{open}");
        let _ = model.to_linear();
    }
}
