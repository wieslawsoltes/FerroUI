//! LaTeX, read and written.

mod common;

use common::show;
use ferroui_openxml_math::{Argument, Math, MAX_DEPTH};

fn read(text: &str) -> String {
    show(&Argument::from_latex(text))
}

#[test]
fn structures_are_read() {
    assert_eq!(read(r"\frac{a+b}{c}"), "f[a+b; c]");
    assert_eq!(read(r"\frac12x"), "f[1; 2]x");
    assert_eq!(
        read(r"{a \over b}+\binom{n}{k}"),
        "f[a; b]+d ()[f NoBar[n; k]]"
    );
    assert_eq!(
        read(r"x^2 + x_i^{2k} + x'^2"),
        "sup[x; 2]+subsup[x; i; 2k]+sup[x′; 2]"
    );
    assert_eq!(read(r"(a+b)^2"), "sup[(a+b); 2]");
    assert_eq!(read(r"{}_2^4 X"), "pre[2; 4; X]");
    assert_eq!(read(r"\sqrt{x}+\sqrt[3]{x+1}"), "rad[; x]+rad[3; x+1]");
    assert_eq!(
        read(
            r"$$ a % a comment
        = b $$"
        ),
        "a=b"
    );
}

#[test]
fn operators_take_what_is_behind_them() {
    assert_eq!(read(r"\sum_{i=1}^n i^2 + 1"), "nary ∑[i=1; n; sup[i; 2]]+1");
    assert_eq!(read(r"\int_0^1 (x+1) dx = y"), "nary ∫[0; 1; (x+1)dx]=y");
    assert_eq!(read(r"\int x+1 \mathrm{d}x"), "nary ∫[; ; x+1.dx]");
    assert_eq!(read(r"\int\limits_A f"), "nary ∫[A; ; f]");
    assert_eq!(
        read(r"\sum_i \sum_j a_{ij}"),
        "nary ∑[i; ; nary ∑[j; ; sub[a; ij]]]"
    );
    assert_eq!(read(r"\sin x \cos 2y + 1"), "func[.sin; x]func[.cos; 2y]+1");
    assert_eq!(read(r"\sin(x+1) y"), "func[.sin; (x+1)]y");
    assert_eq!(
        read(r"\log_2 n + \sin^2 x"),
        "func[sub[.log; 2]; n]+func[sup[.sin; 2]; x]"
    );
    assert_eq!(read(r"\lim_{x \to 0} f(x)"), "func[low[.lim; x→0]; f(x)]");
    assert_eq!(
        read(r"\operatorname*{argmax}_x f"),
        "func[low[.argmax; x]; f]"
    );
}

#[test]
fn brackets_and_arrays_are_read() {
    assert_eq!(read(r"\left( a \middle| b \right]"), "d (][a; b]");
    assert_eq!(read(r"\left. x \right|_0^1"), "subsup[d -|[x]; 0; 1]");
    assert_eq!(
        read(r"\left\{ x \right\}\left\| y \right\|"),
        "d {}[x]d ‖‖[y]"
    );
    assert_eq!(
        read(r"\begin{pmatrix} a & b \\ c & d \\ \end{pmatrix}"),
        "d ()[m [2, 2][a; b; c; d]]"
    );
    assert_eq!(
        read(r"\begin{array}{lr} a \\ c & d \end{array}"),
        "m [2, 2][a; ; c; d]"
    );
    assert_eq!(
        read(r"\begin{cases} 1 & x>0 \\ 0 \end{cases}"),
        "d {-[m [2, 2][1; x>0; 0; ]]"
    );
    assert_eq!(
        read(r"\begin{aligned} a &= b \\[2pt] &= c \end{aligned}"),
        "eqarr[a&=b; &=c]"
    );
    assert_eq!(read(r"a &= b \\ &= c"), "eqarr[a&=b; &=c]");
    assert_eq!(read(r"E = mc^2 \tag{1}"), "eqarr[E=msup[c; 2]#d ()[1]]");
    assert_eq!(
        read(r"\sum_{\substack{i<n \\ j<m}} a"),
        "nary ∑[eqarr[i<n; j<m]; ; a]"
    );
}

#[test]
fn letters_and_marks_are_read() {
    assert_eq!(read(r"\alpha\Gamma\mathit{\Gamma}"), "α.ΓΓ");
    assert_eq!(
        read(r"\mathbb{R}^n\mathcal L\mathbf{x}\boldsymbol{y}"),
        "sup[D.R; n]S.L*.x*y"
    );
    assert_eq!(read(r"{\bf x}y"), "*.xy");
    assert_eq!(
        read(r"\hat{x}\widehat{ab}\vec v\overline{z}"),
        "acc 302[x]acc 302[ab]acc 20D7[v]bar[z]"
    );
    assert_eq!(
        read(r"\underbrace{a+b}_{n}\overbrace{c}^{m}"),
        "low[group ⏟[a+b]; n]upp[group ⏞[c]; m]"
    );
    assert_eq!(read(r"a \xrightarrow{f} b"), "abox[group →[f]]b");
    assert_eq!(read(r"x \text{ if } y"), "x\" if \"y");
    assert_eq!(read(r"a\,b\quad c"), "a\u{2009}b\u{2003}c");
    assert_eq!(read(r"\not= \not\in"), "≠∉");
    assert_eq!(
        read(r"\cancel{x}\boxed{y}\phantom{z}"),
        "border[x]border[y]phantom[z]"
    );
    assert_eq!(read(r"\overset{!}{=}\underset{x}{y}"), "upp[=; !]low[y; x]");
    assert_eq!(read(r"\unknown x"), "\"\\unknown\"x");
}

#[test]
fn what_is_written_is_latex() {
    let same = |text: &str| assert_eq!(Argument::from_latex(text).to_latex(), text);
    same(r"\frac{a+b}{c}");
    same(r"x_i^2+x^{2k}");
    same(r"\sum_{i=1}^n i^2+1");
    same(r"\sin x");
    same(r"\sqrt{x}+\sqrt[{3}]{y}");
    same(r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}");
    same(r"\left(\alpha+\beta\right)^2");
    same(r"\binom{n}{k}");
    same(r"E=mc^2 \tag{1}");
    same(r"\mathbb{R}\alpha x");
}

/// What is written is read as the same model, from LaTeX and from the linear format.
#[test]
fn what_is_written_is_read_again() {
    let latex = [
        r"{}_2^4{X}y",
        r"\int_0^1 (x+1) dx = y",
        r"\int\limits_A f",
        r"\sum_i \sum_j a_{ij} x",
        r"\sin x \cos 2y + 1",
        r"\lim_{x \to 0} f(x)",
        r"\operatorname*{argmax}_x f",
        r"\operatorname{foo} x",
        r"\left( a \middle| b \right]",
        r"\left. x \right|_0^1",
        r"\begin{array}{lr} a & b \\ c & d \end{array}",
        r"\begin{cases} 1 & x>0 \\ 0 & y \end{cases}",
        r"\begin{aligned} a &= b \\ &= c \end{aligned}",
        r"\alpha\Gamma\mathit{\Gamma}\mathbb{R}\mathbf{xy}1",
        r"\underbrace{a+b}_{n}\overbrace{c}^{m}",
        r"a \xrightarrow{f} b",
        r"x \text{ if $\{$ } y\,z",
        r"\cancel{x}\boxed{y}\phantom{z}\smash{w}",
        r"\overset{!}{=}\underset{x}{y}",
        r"{a \atop b}\sfrac{a}{b}",
        r"\{a\}\%\#\&\_",
        r"f''(x)+{ab}^2+{{}}^2",
    ];
    for text in latex {
        let model = Argument::from_latex(text);
        let written = model.to_latex();
        assert_eq!(
            show(&Argument::from_latex(&written)),
            show(&model),
            "{text} was written as {written}"
        );
    }
    let linear = [
        "∑_(i=1)^n▒〖a+b〗 c",
        "∑_(i=1)^n▒i x",
        "sin\u{2061}x y",
        "(a+b)/(c+d) x^(1/2)",
        "⟨a│b⟩ √(3&x+1)",
        "(a)/b",
        "{█(a&b@c&d)┤",
    ];
    for text in linear {
        let model = Argument::from_linear(text);
        let written = model.to_latex();
        assert_eq!(
            show(&Argument::from_latex(&written)),
            show(&model),
            "{text} was written as {written}"
        );
    }
}

#[test]
fn hostile_texts_end() {
    let parts = [
        "{",
        "}",
        "^",
        "_",
        "a^",
        "\\frac",
        "\\sqrt",
        "\\sum",
        "\\sin",
        "\\left(",
        "\\right)",
        "(",
        ")",
        ")^2",
        "&",
        "\\\\",
        "\\begin{matrix}",
        "\\end{matrix}",
        "\\over",
        "\\text{",
        "\\",
        "%",
        "\\hat",
        "\\not",
        "{}_a",
        "\\int",
        "\\middle|",
        "'",
        "\\begin{matrix}a&",
        "\\substack{",
        "[",
        "\\sqrt[",
        "\\cal",
        "\\tag{",
    ];
    for part in parts {
        let model = Argument::from_latex(&part.repeat(10_000));
        assert!(model.depth() <= MAX_DEPTH, "{part}");
        let _ = model.to_latex();
    }
    let math = Math::from_latex(&("{".repeat(3000) + "x" + &"}".repeat(3000)), true);
    assert!(math.equations[0].depth() <= MAX_DEPTH);
}
