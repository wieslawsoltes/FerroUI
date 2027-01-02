//! What an editor asks.

use super::*;
use crate::{Completion, Definition};
use std::fmt::Write;

/// The modules of the tests. `|` in the last one is the place that is asked about.
fn asked<T>(text: &str, give: impl FnOnce(&crate::Compilation, usize, &str, u32) -> T) -> T {
    let (before, after) = text.split_once('|').expect("the place");
    // What is compiled is older than the text.
    let compiled = format!(
        "{}\n{}",
        before.rsplit_once('\n').map_or("", |(lines, _)| lines),
        after.split_once('\n').map_or("", |(_, lines)| lines)
    );
    let project = Project::new("Test")
        .with(Source::class("Account", "Public Owner As String\nPrivate total As Currency\nPublic Parent As Account\nPublic Event Changed(ByVal Amount As Currency, Cancel As Boolean)\nPublic Property Get Balance() As Currency\nEnd Property\nPublic Property Let Balance(ByVal amount As Currency)\nEnd Property\nPublic Sub Deposit(ByVal Amount As Currency, Optional ByVal Note As String = \"none\")\nEnd Sub\n"))
        .with(Source::standard("Shapes", "Public Enum Color\n  Red = 1\n  Green\nEnd Enum\nPublic Type Point\n  X As Long\n  Y As Long\n  Next As Account\nEnd Type\nPublic Const Limit = 5\nPrivate Hidden As Long\nPublic Function Paint(ByVal With_ As Color, Optional Fast As Boolean) As Point\nEnd Function\nPublic Sub Run()\nEnd Sub\n"))
        .with(Source::standard("Module1", &compiled));
    let compilation = crate::compile(&project);
    give(&compilation, 2, &format!("{before}{after}"), before.len() as u32)
}

fn names(text: &str) -> String {
    let list = asked(text, |own, module, text, place| {
        let found = own.complete(module, text, place);
        found.fitting(text).iter().map(|own| own.name.to_string()).collect::<Vec<_>>()
    });
    list.join(" ")
}

fn completion(text: &str) -> Completion {
    asked(text, |own, module, text, place| own.complete(module, text, place))
}

/// The signature with the active parameter in brackets.
fn signature(text: &str) -> String {
    let help = asked(text, |own, module, text, place| own.signature(module, text, place));
    let Some(help) = help else { return String::new() };
    let mut shown = String::new();
    let active = help.active.map(|at| help.parameters[at].clone()).unwrap_or(0..0);
    let _ = write!(shown, "{}<{}>{}", &help.text[..active.start], &help.text[active.clone()], &help.text[active.end..]);
    shown
}

fn described(text: &str) -> String {
    asked(text, |own, module, text, place| own.describe(module, text, place)).unwrap_or_default()
}

#[test]
fn members_come_behind_a_point() {
    assert_eq!(names("Sub A()\nDim one As Account\none.|\nEnd Sub"), "Balance Deposit Owner Parent");
    assert_eq!(names("Sub A()\nDim one As New Account\nx = one.Parent.Parent.Ba|lance\nEnd Sub"), "Balance");
    assert_eq!(names("Sub A()\nDim one() As Account\none(3).O|\nEnd Sub"), "Owner");
    assert_eq!(names("Sub A()\nDim p As Point: p.|\nEnd Sub"), "Next X Y");
    assert_eq!(names("Sub A()\nx = Paint(Red, False).Next.D|\nEnd Sub"), "Deposit");
    assert_eq!(names("Sub A()\nx = Shapes.|\nEnd Sub"), "Color Green Limit Paint Red Run");
    assert_eq!(names("Sub A()\nx = Color.|\nEnd Sub"), "Green Red");
    assert_eq!(names("Sub A()\nx = VbMsgBoxResult.vbY|\nEnd Sub"), "vbYes");
    assert_eq!(names("Sub A()\nDim list As New Collection\nlist.|\nEnd Sub"), "Add Count Item Remove");
    assert_eq!(names("Sub A()\nx = VBA.UC|\nEnd Sub"), "UCase");
    assert_eq!(names("Sub A()\nErr.Cl|\nEnd Sub"), "Clear");
    assert!(completion("Sub A()\nErr.|\nEnd Sub").shows_itself);
    assert_eq!(names("Sub A()\nnothing_known.|\nEnd Sub"), "");
}

#[test]
fn a_with_block_gives_the_object() {
    assert_eq!(names("Sub A()\nDim p As Point\nWith p\n.N|\nEnd With\nEnd Sub"), "Next");
    assert_eq!(
        names("Sub A()\nDim p As Point\nWith p\nWith .Next ' an account\n.X = 1\nx = 1 + .O|\nEnd With\nEnd With\nEnd Sub"),
        "Owner"
    );
    assert_eq!(names("Sub A()\nDim p As Point\nWith p\nWith .Next\nEnd With\n.|\nEnd With\nEnd Sub"), "Next X Y");
    assert_eq!(names("Sub A()\nDim p As Point\nWith p\nRun .Next.B|\nEnd With\nEnd Sub"), "Balance");
}

#[test]
fn names_types_and_labels() {
    let list =
        names("Sub A(first As Long)\nDim fine As Long\nConst five = 5\nfi|\nEnd Sub\nSub Fill()\nEnd Sub\nPrivate fit As Long");
    assert_eq!(list, "FileAttr FileCopy FileDateTime FileLen FileSystem Fill Filter Financial fine first fit five Fix");
    assert_eq!(names("Sub A()\nx = Ac|\nEnd Sub"), "");
    assert_eq!(
        names("Sub A()\nDim x As |\nEnd Sub").split(' ').take(4).collect::<Vec<_>>(),
        ["Account", "Boolean", "Byte", "Collection"]
    );
    assert_eq!(
        names("Sub A()\nDim x As New |\nEnd Sub"),
        "Account Collection Dictionary FileSystemObject RegExp Scripting VBA VBScript_RegExp_55"
    );
    assert_eq!(names("Sub A()\nDim x As Shapes.|\nEnd Sub"), "Color Point");
    assert_eq!(names("Sub A()\nIf TypeOf x Is Acc|\nEnd Sub"), "Account");
    assert_eq!(names("Sub A()\nOn Error GoTo |\nFailed:\nEnd Sub"), "0 Failed");
    assert_eq!(names("Sub A()\nx = \"one.|\"\nEnd Sub"), "");
    assert_eq!(names("Sub A() ' one.|\nEnd Sub"), "");
    assert_eq!(names("Sub A()\nDim ac|\nEnd Sub"), "");
    assert_eq!(names("Pub|"), "Public");
    assert!(names("Sub A()\nSel|\nEnd Sub").contains("Select Case"));
}

#[test]
fn values_that_fit_come_first() {
    let list = completion("Sub A()\nPaint |\nEnd Sub");
    let first: Vec<_> = list.list.iter().take_while(|own| own.is_expected).map(|own| &*own.name).collect();
    assert_eq!(first, ["Green", "Red"]);
    assert!(list.shows_itself);
    let first = |text: &str| completion(text).list.first().map(|own| (own.name.to_string(), own.is_expected));
    assert_eq!(first("Sub A()\nx = Paint(Red, |)\nEnd Sub"), Some(("False".to_owned(), true)));
    assert_eq!(first("Sub A()\nx = Paint(Red, Fast:=|)\nEnd Sub"), Some(("False".to_owned(), true)));
    assert_eq!(first("Sub A()\nDim c As Color\nc = |\nEnd Sub"), Some(("Green".to_owned(), true)));
    assert_eq!(first("Sub A()\nMsgBox \"x\", |\nEnd Sub"), Some(("vbAbortRetryIgnore".to_owned(), true)));
    assert!(names("Sub A()\nMsgBox \"x\", T|\nEnd Sub").contains("Title"));
}

#[test]
fn the_parameters_of_a_call() {
    assert_eq!(signature("Sub A()\nx = Paint(|\nEnd Sub"), "Paint(<ByVal With_ As Color>, [Fast As Boolean]) As Point");
    assert_eq!(signature("Sub A()\nx = Paint(Red, |\nEnd Sub"), "Paint(ByVal With_ As Color, <[Fast As Boolean]>) As Point");
    assert_eq!(
        signature("Sub A()\nx = Paint(Mid(\"a,b\", 1, |\nEnd Sub"),
        "Mid(String, Start As Long, <[Length As Long]>) As String"
    );
    assert_eq!(
        signature("Sub A()\nx = Paint(Mid(\"a,b\", 1, 2), |\nEnd Sub"),
        "Paint(ByVal With_ As Color, <[Fast As Boolean]>) As Point"
    );
    assert_eq!(
        signature("Sub A()\nDim a As Account\na.Deposit |\nEnd Sub"),
        "Deposit(<ByVal Amount As Currency>, [ByVal Note As String = \"none\"])"
    );
    assert_eq!(
        signature("Sub A()\nDim a As Account\na.Deposit 1, _\n  |\nEnd Sub"),
        "Deposit(ByVal Amount As Currency, <[ByVal Note As String = \"none\"]>)"
    );
    assert_eq!(
        signature("Sub A()\nDim a As Account\nCall a.Deposit(Note:=|\nEnd Sub"),
        "Deposit(ByVal Amount As Currency, <[ByVal Note As String = \"none\"]>)"
    );
    assert_eq!(signature("Sub A()\nDim c As New Collection\nx = c(|\nEnd Sub"), "Item(<Index>)");
    assert_eq!(signature("Sub A()\nIf (|\nEnd Sub"), "");
    assert_eq!(signature("Sub A()\nRun|\nEnd Sub"), "");
    assert_eq!(signature("Sub A()\nx = 1|\nEnd Sub"), "");
}

#[test]
fn what_a_name_is() {
    assert_eq!(described("Sub A()\nDim one As Account\non|e.Deposit 1\nEnd Sub"), "one As Account");
    assert_eq!(
        described("Sub A()\nDim one As Account\none.Dep|osit 1\nEnd Sub"),
        "Sub Deposit(ByVal Amount As Currency, [ByVal Note As String = \"none\"])"
    );
    assert_eq!(described("Sub A()\nDim one(3) As Long\none|(1) = 2\nEnd Sub"), "one() As Long");
    assert_eq!(described("Sub A()\nx = Lim|it\nEnd Sub"), "Const Limit = 5");
    assert_eq!(described("Sub A()\nx = Gre|en\nEnd Sub"), "Color.Green = 2");
    assert_eq!(described("Sub A()\nx = vbCr|Lf\nEnd Sub"), "Const vbCrLf = \"  \"");
    assert_eq!(described("Sub A()\nx = Left|(\"a\", 1)\nEnd Sub"), "Left(String, Length As Long) As String");
    assert_eq!(described("Sub A()\nDim p As Poi|nt\nEnd Sub"), "Type Point");
    assert_eq!(described("Function Tot|al(x As Long) As Double\nEnd Function"), "Function Total(x As Long) As Double");
}

#[test]
fn where_a_name_is_declared() {
    let place = |text: &str| asked(text, |own, module, text, place| own.definition(module, text, place));
    let source = |module, start, end| Some(Definition::Source { module, span: ferroui_visualbasic_syntax::Span { start, end } });
    assert_eq!(place("Sub A()\nDim one As Account\non|e.Deposit 1\nEnd Sub"), source(2, 12, 15));
    assert_eq!(place("Sub A()\nB|\nEnd Sub\nSub B()\nEnd Sub"), source(2, 22, 23));
    assert!(matches!(place("Sub A()\nx = Lim|it\nEnd Sub"), Some(Definition::Source { module: 1, .. })));
    assert!(matches!(place("Sub A()\nDim x As Acc|ount\nEnd Sub"), Some(Definition::Source { module: 0, .. })));
    let Some(Definition::Library { group, member, .. }) = place("Sub A()\nx = vbY|es\nEnd Sub") else { panic!("no library") };
    assert_eq!((&*group, member.as_deref()), ("VbMsgBoxResult", Some("vbYes")));
}

#[test]
fn spellings_and_outlines() {
    asked("Sub Main()\n|Dim myValue\nEnd Sub", |own, _, _, _| {
        for (written, declared) in
            [("MSGBOX", "MsgBox"), ("deposit", "Deposit"), ("GREEN", "Green"), ("vbcrlf", "vbCrLf"), ("with_", "With_")]
        {
            assert_eq!(own.spelling(written).as_deref(), Some(declared));
        }
        assert_eq!(own.spelling("unknown_name"), None);
        let text: Vec<String> = own.outline(1).iter().map(|own| own.text.clone()).collect();
        assert_eq!(text[..4], ["Enum Color", "Type Point", "Const Limit = 5", "Hidden As Long"]);
        assert_eq!(own.outline(1)[1].members.len(), 3);
        assert!(!own.outline(1)[3].is_public);
    });
}

#[test]
fn the_events_of_a_module() {
    let project = Project::new("Test")
        .with(Source::class("Account", "Public Event Changed(ByVal Amount As Currency, Cancel As Boolean)\nPublic Sub Close_(x)\nEnd Sub\nPublic Owner As String"))
        .with(Source::class("User", "Private WithEvents own As Account\nImplements Account\nPrivate Sub own_Changed(ByVal a As Currency, b As Boolean)\nEnd Sub"));
    let list = crate::compile(&project).event_sources(1);
    let names: Vec<_> = list
        .iter()
        .map(|own| (&*own.name, own.handlers.iter().map(|own| (&*own.name, own.place.is_some())).collect::<Vec<_>>()))
        .collect();
    assert_eq!(
        names,
        [
            ("Class", vec![("Initialize", false), ("Terminate", false)]),
            ("own", vec![("Changed", true)]),
            ("Account", vec![("Close_", false), ("Owner", false)]),
        ]
    );
    assert_eq!(list[1].handlers[0].text, "Private Sub own_Changed(ByVal Amount As Currency, Cancel As Boolean)\n\nEnd Sub\n");
    assert_eq!(list[2].handlers[0].text, "Private Sub Account_Close_(x)\n\nEnd Sub\n");
}

/// A place in the middle of a name of several bytes is no place, and the others are all fine.
#[test]
fn every_place_can_be_asked() {
    let text = "Option Explicit\nSub Ä(x As Long)\n With x: .y 1, \"ü|\n x = (a!b.c)(1, , z:=2).d _\n  .e\n [a b].c: If x Then y\nEnd Sub\nPublic";
    let text = text.replace('|', "");
    let project = Project::new("Test").with(Source::standard("Module1", &text));
    let compilation = crate::compile(&project);
    for place in 0..=text.len() as u32 + 1 {
        compilation.complete(0, &text, place);
        compilation.signature(0, &text, place);
        compilation.describe(0, &text, place);
        compilation.definition(0, &text, place);
    }
}
