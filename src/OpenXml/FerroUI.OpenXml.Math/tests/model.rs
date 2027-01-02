//! Equations read from their markup and written again.

mod common;

use common::show;
use ferroui_openxml::{Element, Ns};
use ferroui_openxml_math::{
    ColumnAlignment, Justification, Kind, LimitPlace, Math, MathDefaults, MAX_DEPTH,
};

const NAMES: &str = concat!(
    r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" "#,
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:x="urn:unknown""#
);

fn parse(content: &str) -> Element {
    Element::parse(&format!("<m:oMath {NAMES}>{content}</m:oMath>")).unwrap()
}

/// Reads and writes an equation, which has to be the same after it.
fn kept(content: &str) -> Math {
    let element = parse(content);
    let math = Math::read(&element);
    assert_eq!(math.to_element().to_xml(), element.to_xml());
    assert_eq!(Math::read(&math.to_element()), math);
    math
}

/// An argument with a letter.
fn letter(name: &str, text: &str) -> String {
    format!("<m:{name}><m:r><m:t>{text}</m:t></m:r></m:{name}>")
}

#[test]
fn every_object_is_kept_with_its_properties() {
    let a = |name: &str| letter(name, "a");
    let objects = [
        (
            r#"<m:acc><m:accPr><m:chr m:val="&#x303;"/></m:accPr>{e}</m:acc>"#,
            "acc 303[a]",
        ),
        (
            r#"<m:bar><m:barPr><m:pos m:val="top"/></m:barPr>{e}</m:bar>"#,
            "bar[a]",
        ),
        (
            r#"<m:box><m:boxPr><m:opEmu m:val="1"/><m:noBreak m:val="0"/><m:diff m:val="1"/><m:brk/><m:aln m:val="1"/></m:boxPr>{e}</m:box>"#,
            "box[a]",
        ),
        (
            r#"<m:borderBox><m:borderBoxPr><m:hideTop m:val="1"/><m:hideRight m:val="1"/><m:strikeH m:val="1"/><m:strikeBLTR m:val="1"/></m:borderBoxPr>{e}</m:borderBox>"#,
            "border[a]",
        ),
        (
            r#"<m:d><m:dPr><m:begChr m:val="["/><m:sepChr m:val=";"/><m:endChr m:val=""/><m:grow m:val="0"/><m:shp m:val="match"/></m:dPr>{e}{e}</m:d>"#,
            "d [-[a; a]",
        ),
        (
            r#"<m:eqArr><m:eqArrPr><m:baseJc m:val="top"/><m:maxDist m:val="1"/><m:objDist m:val="1"/><m:rSpRule m:val="3"/><m:rSp m:val="240"/></m:eqArrPr>{e}{e}</m:eqArr>"#,
            "eqarr[a; a]",
        ),
        (
            r#"<m:f><m:fPr><m:type m:val="skw"/></m:fPr>{num}{den}</m:f>"#,
            "f Skewed[a; a]",
        ),
        (r#"<m:func>{fName}{e}</m:func>"#, "func[a; a]"),
        (
            r#"<m:groupChr><m:groupChrPr><m:chr m:val="⏞"/><m:pos m:val="top"/><m:vertJc m:val="bot"/></m:groupChrPr>{e}</m:groupChr>"#,
            "group ⏞[a]",
        ),
        (r#"<m:limLow>{e}{lim}</m:limLow>"#, "low[a; a]"),
        (r#"<m:limUpp>{e}{lim}</m:limUpp>"#, "upp[a; a]"),
        (
            r#"<m:nary><m:naryPr><m:chr m:val="∏"/><m:limLoc m:val="undOvr"/><m:grow m:val="1"/><m:subHide m:val="1"/><m:supHide m:val="1"/></m:naryPr>{sub}{sup}{e}</m:nary>"#,
            "nary ∏[a; a; a]",
        ),
        (
            r#"<m:phant><m:phantPr><m:show m:val="0"/><m:zeroWid m:val="1"/><m:zeroAsc m:val="1"/><m:zeroDesc m:val="1"/><m:transp m:val="1"/></m:phantPr>{e}</m:phant>"#,
            "phantom[a]",
        ),
        (
            r#"<m:rad><m:radPr><m:degHide m:val="1"/></m:radPr>{deg}{e}</m:rad>"#,
            "rad[a; a]",
        ),
        (r#"<m:sPre>{sub}{sup}{e}</m:sPre>"#, "pre[a; a; a]"),
        (r#"<m:sSub>{e}{sub}</m:sSub>"#, "sub[a; a]"),
        (
            r#"<m:sSubSup><m:sSubSupPr><m:alnScr m:val="1"/></m:sSubSupPr>{e}{sub}{sup}</m:sSubSup>"#,
            "subsup[a; a; a]",
        ),
        (r#"<m:sSup>{e}{sup}</m:sSup>"#, "sup[a; a]"),
    ];
    for (markup, shown) in objects {
        let mut markup = markup.to_owned();
        for name in ["e", "num", "den", "fName", "lim", "sub", "sup", "deg"] {
            markup = markup.replace(&format!("{{{name}}}"), &a(name));
        }
        assert_eq!(show(&kept(&markup).equations[0]), shown);
    }
}

#[test]
fn matrices_keep_their_columns() {
    let cell = letter("e", "a");
    let math = kept(&format!(
        r#"<m:m><m:mPr><m:baseJc m:val="bot"/><m:plcHide m:val="1"/><m:rSpRule m:val="4"/><m:cGpRule m:val="3"/><m:rSp m:val="2"/><m:cGp m:val="100"/><m:mcs><m:mc><m:mcPr><m:count m:val="2"/><m:mcJc m:val="left"/></m:mcPr></m:mc><m:mc><m:mcPr><m:count m:val="1"/><m:mcJc m:val="right"/></m:mcPr></m:mc></m:mcs></m:mPr><m:mr>{cell}{cell}{cell}</m:mr><m:mr>{cell}{cell}</m:mr></m:m>"#
    ));
    assert_eq!(show(&math.equations[0]), "m [3, 2][a; a; a; a; a]");
    let object = math.equations[0].object_at(0).unwrap();
    let Kind::Matrix(matrix) = &object.kind else {
        panic!()
    };
    let sides = [
        ColumnAlignment::Left,
        ColumnAlignment::Left,
        ColumnAlignment::Right,
    ];
    assert_eq!(matrix.alignments(3), sides);
    assert_eq!(
        (matrix.cell(4), matrix.argument(1, 1), matrix.argument(1, 2)),
        ((1, 1), Some(4), None)
    );
}

#[test]
fn runs_keep_the_properties_of_the_document() {
    let math = kept(concat!(
        r#"<m:r><m:rPr><m:lit m:val="1"/><m:scr m:val="fraktur"/><m:sty m:val="b"/><m:brk m:alnAt="2"/><m:aln m:val="1"/></m:rPr>"#,
        r#"<w:rPr><w:rFonts w:ascii="Cambria Math"/><w:color w:val="FF0000"/></w:rPr><m:t>x</m:t></m:r>"#,
        r#"<m:r><m:rPr><m:nor m:val="1"/></m:rPr><a:rPr lang="en-US" sz="2000"/><m:t xml:space="preserve"> if </m:t></m:r>"#,
        r#"<m:f><m:fPr><m:ctrlPr><w:rPr><w:i/></w:rPr></m:ctrlPr></m:fPr><m:num><m:argPr><m:argSz m:val="-1"/></m:argPr>"#,
        r#"<m:ctrlPr><w:rPr><w:b/></w:rPr></m:ctrlPr></m:num><m:den/></m:f>"#,
    ));
    let fraction = math.equations[0].object_at(5).unwrap();
    assert!(fraction.control.is_some() && fraction.arguments[0].control.is_some());
    assert_eq!(fraction.arguments[0].size, -1);
}

#[test]
fn what_is_not_known_is_kept() {
    let math = kept(concat!(
        r#"<w:bookmarkStart w:id="1" w:name="here"/><x:new x:level="3">text</x:new>"#,
        r#"<m:r w:rsidRPr="00AA"><m:rPr><m:sty m:val="odd"/><x:more/></m:rPr><m:t>a</m:t></m:r>"#,
        r#"<m:sSup x:kept="1"><m:sSupPr><x:own/></m:sSupPr><x:before/><m:e/><m:sup/></m:sSup>"#,
        r#"<m:unheard><m:e/></m:unheard><w:bookmarkEnd w:id="1"/>"#,
    ));
    // The caret goes over it: there is the letter and the script.
    assert_eq!(math.equations[0].length(), 2);
}

#[test]
fn tracked_changes_are_read_through() {
    let math = kept(concat!(
        r#"<w:ins w:id="1" w:author="A"><m:r><m:t>a</m:t></m:r></w:ins>"#,
        r#"<w:sdt><w:sdtPr><w:id w:val="5"/></w:sdtPr><w:sdtContent><m:r><m:t>b</m:t></m:r></w:sdtContent></w:sdt>"#,
    ));
    assert_eq!(show(&math.equations[0]), "ins[a]sdt[b]");
}

#[test]
fn text_with_other_content_in_a_run_keeps_its_order() {
    let element =
        parse(r#"<m:r><m:rPr><m:sty m:val="p"/></m:rPr><m:t>a</m:t><w:br/><m:t>b</m:t></m:r>"#);
    let math = Math::read(&element);
    assert_eq!(show(&math.equations[0]), ".a<r>.b");
    assert!(math.equations[0].items[1].is_line_break());
    let back = math.to_element();
    assert_eq!(back.elements().count(), 3);
    assert_eq!(Math::read(&back), math);
}

#[test]
fn paragraphs_keep_their_equations() {
    let text = format!(
        concat!(
            r#"<m:oMathPara {}><m:oMathParaPr><m:jc m:val="right"/><x:more/></m:oMathParaPr>"#,
            r#"<m:oMath><m:r><m:t>a</m:t></m:r></m:oMath><w:r><w:br/></w:r><m:oMath/></m:oMathPara>"#
        ),
        NAMES
    );
    let element = Element::parse(&text).unwrap();
    let mut math = Math::read(&element);
    assert_eq!(math.justification, Some(Justification::Right));
    assert_eq!(math.equations.len(), 2);
    assert_eq!(math.to_element().to_xml(), element.to_xml());
    // The same in the text.
    math.is_display = false;
    assert!(math.to_element().is(Ns::M, "oMath"));
}

#[test]
fn what_is_left_out_is_as_the_format_says() {
    let math = Math::read(&parse("<m:nary/><m:d/><m:m/><m:f/>"));
    let kinds: Vec<&Kind> = math.equations[0]
        .items
        .iter()
        .map(|item| &item.object().unwrap().kind)
        .collect();
    assert!(matches!(kinds[0], Kind::Nary(own) if own.sign() == Some('∫')));
    assert!(
        matches!(kinds[1], Kind::Delimiter(own) if (own.open_sign(), own.close_sign()) == (Some('('), Some(')')))
    );
    // Objects have the arguments that they need.
    assert_eq!(show(&math.equations[0]), "nary ∫[; ; ]d ()[]m [][]f[; ]");
}

#[test]
fn the_settings_of_a_document_are_read() {
    let text = format!(
        concat!(
            r#"<m:mathPr {}><m:mathFont m:val="Some Math"/><m:brkBin m:val="before"/><m:smallFrac m:val="0"/>"#,
            r#"<m:dispDef/><m:lMargin m:val="100"/><m:rMargin m:val="odd"/><m:defJc m:val="left"/><m:wrapIndent m:val="720"/>"#,
            r#"<m:intLim m:val="undOvr"/><m:naryLim m:val="subSup"/></m:mathPr>"#
        ),
        NAMES
    );
    let defaults = MathDefaults::read(&Element::parse(&text).unwrap());
    assert_eq!(defaults.font.as_deref(), Some("Some Math"));
    assert_eq!(
        (
            defaults.left_margin,
            defaults.right_margin,
            defaults.wrap_indent
        ),
        (Some(100), None, Some(720))
    );
    assert_eq!(defaults.justification, Some(Justification::Left));
    assert_eq!(defaults.integral_limits, Some(LimitPlace::UnderOver));
}

#[test]
fn deep_and_large_equations_are_read_and_kept() {
    // Deeper than what is read as objects, so that the rest is kept as it is.
    let depth = MAX_DEPTH * 3;
    let text = format!(
        "{}{}{}",
        "<m:rad><m:deg/><m:e>".repeat(depth),
        "<m:r><m:t>x</m:t></m:r>",
        "</m:e></m:rad>".repeat(depth)
    );
    let math = kept(&text);
    assert_eq!(math.equations[0].depth(), MAX_DEPTH);

    let cells = "<m:e/>".repeat(1000);
    let text = format!(
        r#"<m:m><m:mPr><m:mcs><m:mc><m:mcPr><m:count m:val="2147483647"/></m:mcPr></m:mc></m:mcs></m:mPr>{}</m:m>"#,
        format!("<m:mr>{cells}</m:mr>").repeat(100)
    );
    let math = Math::read(&parse(&text));
    assert!(math.equations[0].object_at(0).unwrap().arguments.len() <= 100_000);
    for wrong in ["-5", "99999999999999999999", "", "x"] {
        let text = format!(
            r#"<m:m><m:mPr><m:cGp m:val="{wrong}"/><m:mcs><m:mc><m:mcPr><m:count m:val="{wrong}"/></m:mcPr></m:mc></m:mcs></m:mPr></m:m>"#
        );
        Math::read(&parse(&text)).to_element();
    }
}
