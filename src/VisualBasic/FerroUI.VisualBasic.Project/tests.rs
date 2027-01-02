use crate::{
    CodePage, Designer, DesignerNode, ProjectError, ProjectKind, ProjectModule, Property, PropertyValue as V, Reference,
    ReferenceKind, Resource, Resources, VisualBasicProject,
};
use ferroui_openxml_encryption::compound::CompoundFile;
use ferroui_visualbasic_runtime::ModuleKind;
use ferroui_visualbasic_syntax::Literal;
use std::collections::BTreeMap;

fn project() -> VisualBasicProject {
    let mut project = VisualBasicProject::new("VBAProject");
    project.id = "{917DED54-440B-4FD1-A5C1-74ACF261E600}".to_owned();
    project.description = "An \"example\"".to_owned();
    project.constants = "DEBUG_ = 1 : NAME_ = \"x\"".to_owned();
    project.version = (0x6000_0001, 12);
    project.help_context = 7;
    project.references = vec![
        Reference::library(
            "VBA",
            "{000204EF-0000-0000-C000-000000000046}",
            (4, 2),
            "C:\\VBE7.DLL",
            "Visual Basic For Applications",
        ),
        Reference {
            name: "Tools".to_owned(),
            kind: ReferenceKind::Project {
                absolute: "*\\CC:\\Tools.xlam".to_owned(),
                relative: "*\\CTools.xlam".to_owned(),
                version: (5, 3),
            },
        },
        Reference {
            name: "MSForms".to_owned(),
            kind: ReferenceKind::Control {
                original: Some(
                    "*\\G{0D452EE1-E08F-101A-852E-02608C4D0BB4}#2.0#0#C:\\FM20.DLL#Microsoft Forms 2.0 Object Library".to_owned(),
                ),
                twiddled: "*\\G{00000000-0000-0000-0000-000000000000}#0.0#0##".to_owned(),
                extended_name: Some("MSForms_".to_owned()),
                extended: "*\\G{1}#2.0#0#C:\\MSForms.exd#x".to_owned(),
                library: [7; 16],
                cookie: 9,
            },
        },
    ];
    let mut sheet = ProjectModule::document(
        "Sheet1",
        "{00020820-0000-0000-C000-000000000046}",
        "Private Sub Worksheet_Change(ByVal Target)\nEnd Sub\n",
    );
    sheet.description = "A sheet".to_owned();
    sheet.window = "23, 23, 911, 280, Z".to_owned();
    let mut code = "Option Explicit\n\n' Zażółć\nSub Hello()\n    MsgBox \"Hello\"\nEnd Sub\n".to_owned();
    code.push_str(&"Sub Filler()\nEnd Sub\n".repeat(600));
    let mut module = ProjectModule::standard("Module1", &code);
    module.set_attribute(Some("Hello"), "VB_ProcData.VB_Invoke_Func", Some(Literal::String("H\\n14".into())));
    module.is_private = true;
    let mut form = ProjectModule::new("UserForm1", ModuleKind::Form, "Private Sub UserForm_Click()\nEnd Sub\n");
    let root = "Begin {C62A69F0-16DC-11CE-9E98-00AA00574A4F} UserForm1 \r\n   Caption         =   \"A \"\"form\"\"\"\r\n   ClientHeight    =   3210\r\n   StartUpPosition =   1  'CenterOwner\r\nEnd\r\n";
    let streams = vec![("f".to_owned(), vec![1, 2, 3]), ("i01/o".to_owned(), vec![5; 5000])];
    form.designer = Some(Designer { root: DesignerNode::parse(root).0.unwrap_or_default(), streams, ..Designer::default() });
    project.modules = vec![sheet, module, ProjectModule::class("Class1", "Public Name As String\n"), form];
    project.code_page = CodePage(1250);
    project
}

#[test]
fn a_binary_project_comes_back() -> Result<(), ProjectError> {
    let project = project();
    let bytes = project.to_binary()?;
    let back = VisualBasicProject::from_binary(&bytes)?;
    for (one, two) in back.modules.iter().zip(&project.modules) {
        // The name is an attribute of the file.
        let others: Vec<_> = one.attributes.iter().filter(|own| &*own.name != "VB_Name").cloned().collect();
        assert_eq!(others, two.attributes);
        assert_eq!((&one.name, one.kind, &one.code, one.is_private), (&two.name, two.kind, &two.code, two.is_private));
        assert_eq!(one.designer, two.designer);
        assert!(two.window.is_empty() || one.window == two.window);
    }
    assert_eq!(back.references, project.references);
    assert_eq!(
        (&back.description, &back.constants, back.version, back.help_context),
        (&project.description, &project.constants, project.version, 7)
    );
    assert_eq!(VisualBasicProject::from_binary(&back.to_binary()?)?, back);
    assert_eq!(back.shortcuts(), [("Module1.Hello".to_owned(), 'H')]);

    // What other programs look for.
    let file = CompoundFile::open(&bytes).map_err(|_| ProjectError::NotAProject)?;
    let text = String::from_utf8_lossy(&file.stream("PROJECT").unwrap_or_default()).into_owned();
    assert!(text.starts_with("ID=\"{917DED54-440B-4FD1-A5C1-74ACF261E600}\"\r\nDocument=Sheet1/&H00000000\r\nModule=Module1\r\nClass=Class1\r\nPackage={AC9F2F90-E877-11CE-9F68-00AA00574A4F}\r\nBaseClass=UserForm1\r\nName=\"VBAProject\"\r\nHelpContextID=\"7\"\r\nDescription=\"An \"\"example\"\"\"\r\nVersionCompatible32=\"393222000\"\r\nCMG=\"0705D8"), "{text}");
    assert!(text.contains("\r\n[Workspace]\r\nSheet1=23, 23, 911, 280, Z\r\nModule1=0, 0, 0, 0, C\r\n"));
    Ok(())
}

#[test]
fn references_tell_what_they_are() {
    let references = project().references;
    assert_eq!(references[0].guid(), Some("{000204EF-0000-0000-C000-000000000046}"));
    assert_eq!((references[0].version(), references[0].path()), (Some((4, 2)), "C:\\VBE7.DLL"));
    assert_eq!(references[0].description(), "Visual Basic For Applications");
    assert_eq!((references[1].guid(), references[1].path()), (None, "C:\\Tools.xlam"));
    assert_eq!(references[2].guid(), Some("{0D452EE1-E08F-101A-852E-02608C4D0BB4}"));
}

#[test]
fn a_password_hides_a_project() -> Result<(), ProjectError> {
    let mut project = project();
    assert!(!project.protection.is_locked());
    project.lock("zażółć");
    let mut back = VisualBasicProject::from_binary(&project.to_binary()?)?;
    assert!(back.protection.is_locked() && back.is_password("zażółć") && !back.is_password("other"));
    back.unlock();
    assert!(!VisualBasicProject::from_binary(&back.to_binary()?)?.protection.is_locked());
    Ok(())
}

#[test]
fn damaged_projects_are_mistakes_and_no_panics() -> Result<(), ProjectError> {
    let bytes = project().to_binary()?;
    assert_eq!(VisualBasicProject::from_binary(b"PK"), Err(ProjectError::NotAProject));
    for at in (0..bytes.len()).step_by(61) {
        let _ = VisualBasicProject::from_binary(&bytes[..at]);
        let mut other = bytes.clone();
        other[at] ^= 0x55;
        let _ = VisualBasicProject::from_binary(&other);
    }
    Ok(())
}

const PROJECT: &str = "Type=Exe\r\nForm=Form1.frm\r\nReference=*\\G{00020430-0000-0000-C000-000000000046}#2.0#0#..\\stdole2.tlb#OLE Automation\r\n\
    Object={831FDD16-0C5C-11D2-A9FC-0000F8754DA1}#2.0#0; MSCOMCTL.OCX\r\nModule=Module1; Source\\Module1.bas\r\nClass=Account; Account.cls\r\n\
    IconForm=\"Form1\"\r\nStartup=\"Form1\"\r\nHelpFile=\"\"\r\nTitle=\"Example\"\r\nExeName32=\"Example.exe\"\r\nName=\"Example\"\r\n\
    HelpContextID=\"0\"\r\nCondComp=\"DEMO = -1\"\r\nMajorVer=2\r\nMinorVer=5\r\nRevisionVer=7\r\nCompilationType=0\r\n\r\n\
    [MS Transaction Server]\r\nAutoRefresh=1\r\n";
const FORM: &str = "VERSION 5.00\r\nObject = \"{831FDD16-0C5C-11D2-A9FC-0000F8754DA1}#2.0#0\"; \"MSCOMCTL.OCX\"\r\nBegin VB.Form Form1 \r\n\
    \x20  BackColor       =   &H8000000F&\r\n   Caption         =   \"The form\"\r\n   Icon            =   \"Form1.frx\":0000\r\n\
    \x20  ScaleWidth      =   4680.5\r\n   MaxButton       =   0   'False\r\n   StartUpPosition =   3  'Windows Default\r\n\
    \x20  BeginProperty Font \r\n      Name            =   \"Tahoma\"\r\n      Size            =   8.25\r\n      Italic          =   0   'False\r\n   EndProperty\r\n\
    \x20  Begin VB.Frame Frame1 \r\n      Caption         =   \"A \"\"frame\"\" 'x\"\r\n      Begin VB.TextBox Text1 \r\n         Text            =   $\"Form1.frx\":0014\r\n         Visible         =   -1  'True\r\n      End\r\n   End\r\n\
    \x20  Begin VB.Menu mnuOpen \r\n      Shortcut        =   ^O\r\n      Index           =   -1\r\n   End\r\nEnd\r\n\
    Attribute VB_Name = \"Form1\"\r\nAttribute VB_PredeclaredId = True\r\nPrivate Sub Form_Load()\r\n    Text1 = Total\r\nEnd Sub\r\n";
const CLASS: &str = "VERSION 1.0 CLASS\r\nBEGIN\r\n  MultiUse = -1  'True\r\n  Persistable = 0  'NotPersistable\r\nEND\r\n\
    Attribute VB_Name = \"Account\"\r\nAttribute VB_Exposed = False\r\nPublic Owner As String\r\n";

fn files() -> BTreeMap<String, Vec<u8>> {
    let mut resources = Vec::new();
    assert_eq!(Resource::Picture(vec![1; 8]).add_to(&mut resources, CodePage(1252)), 0);
    assert_eq!(Resource::Text("long ".repeat(60)).add_to(&mut resources, CodePage(1252)), 0x14);
    let list = [
        ("Form1.frm", FORM.into()),
        ("Form1.frx", resources),
        ("Source/Module1.bas", b"Attribute VB_Name = \"Module1\"\r\nFunction Total()\r\nEnd Function\r\n".to_vec()),
        ("Account.cls", CLASS.into()),
    ];
    list.into_iter().map(|(name, content)| (name.to_owned(), content)).collect()
}

#[test]
fn a_project_of_visual_basic_6() -> Result<(), ProjectError> {
    let files = files();
    let project = VisualBasicProject::open(PROJECT.as_bytes(), &mut |path| files.get(path).cloned())?;
    assert_eq!((project.name.as_str(), project.kind, project.version), ("Example", ProjectKind::Executable, (2, 5)));
    assert_eq!(
        (project.startup.as_str(), project.setting("Title"), project.setting("RevisionVer")),
        ("Form1", Some("Example"), Some("7"))
    );
    let kinds: Vec<_> = project.modules.iter().map(|module| (module.name.as_str(), module.kind)).collect();
    assert_eq!(kinds, [("Form1", ModuleKind::Form), ("Module1", ModuleKind::Standard), ("Account", ModuleKind::Class)]);
    assert_eq!(VisualBasicProject::caption_of(&project.modules[0]), Some("The form"));
    let Some(designer) = &project.modules[0].designer else { return Err(ProjectError::NotAProject) };
    let root = &designer.root;
    assert_eq!((root.class.as_str(), root.children.len()), ("VB.Form", 2));
    assert_eq!(root.property("BackColor"), Some(&V::Hexadecimal(0x8000_000F)));
    assert_eq!(root.property("MaxButton"), Some(&V::Boolean(false)));
    assert_eq!(root.property("ScaleWidth"), Some(&V::Number(4680.5)));
    assert!(matches!(root.property("Font"), Some(V::Group { properties, .. }) if properties.len() == 3));
    assert_eq!(root.children[0].property("caption"), Some(&V::Text("A \"frame\" 'x".to_owned())));
    assert_eq!(root.children[1].property("Shortcut"), Some(&V::Other("^O".to_owned())));
    let resources = Resources { bytes: &designer.resources, page: project.code_page };
    assert_eq!(resources.picture(0), Some(vec![1; 8]));
    let Some(V::Resource { place, is_text: true, .. }) = root.children[0].children[0].property("Text") else {
        return Err(ProjectError::NotAProject);
    };
    assert_eq!(resources.text(*place), Some("long ".repeat(60)));

    // The files of the modules are written as they were.
    let written: BTreeMap<String, Vec<u8>> = project.to_files("Example").into_iter().collect();
    let text = |name: &str| written.get(name).map(|content| String::from_utf8_lossy(content).into_owned()).unwrap_or_default();
    assert_eq!(text("Form1.frm"), FORM);
    assert!(text("Account.cls").contains("MultiUse") && text("Account.cls").ends_with("Public Owner As String\r\n"));
    for name in ["Form1.frx", "Source/Module1.bas"] {
        assert_eq!(written.get(name), files.get(name));
    }
    let back = VisualBasicProject::open(text("Example.vbp").as_bytes(), &mut |path| written.get(path).cloned())?;
    assert_eq!(back, project);

    let missing = VisualBasicProject::open(PROJECT.as_bytes(), &mut |_| None);
    assert_eq!(missing, Err(ProjectError::Missing("Form1.frm".to_owned())));
    assert_eq!(VisualBasicProject::open(b"nothing", &mut |_| None), Err(ProjectError::NotAProject));
    Ok(())
}

/// The editor of Office exports a form with its controls in a `.frx` file.
#[test]
fn an_exported_form_of_office_comes_back() -> Result<(), ProjectError> {
    let project = project();
    let form = &project.modules[3];
    let (text, resources) = form.to_file("UserForm1", project.code_page);
    assert!(String::from_utf8_lossy(&text).contains("OleObjectBlob   =   \"UserForm1.frx\":0000"));
    let back = ProjectModule::from_file("UserForm1.frm", &text, project.code_page, &mut |path| {
        (path == "UserForm1.frx").then(|| resources.clone()).flatten()
    })?;
    assert_eq!((back.kind, &back.code, &back.designer), (form.kind, &form.code, &form.designer));
    Ok(())
}

#[test]
fn constants_reach_the_compiler() {
    let mut project = project();
    project.modules = vec![ProjectModule::standard(
        "M",
        "#If DEBUG_ = 1 And NAME_ = \"x\" Then\nSub A()\nEnd Sub\n#Else\nSub B()\nEnd Sub\n#End If\n",
    )];
    let sources = project.to_compiler(&[]);
    let names: Vec<_> = sources.modules[0].module.procedures().map(|procedure| procedure.name.text.to_string()).collect();
    assert_eq!(names, ["A"]);
}

#[test]
fn lists_and_code_pages() {
    let list = Resource::List(vec!["One".to_owned(), "Dwóch".to_owned(), String::new()]);
    let mut bytes = vec![0; 3];
    let place = list.add_to(&mut bytes, CodePage(1250));
    let resources = Resources { bytes: &bytes, page: CodePage(1250) };
    assert_eq!(resources.list(place).map(Resource::List), Some(list));
    assert_eq!((resources.picture(0), resources.text(9999)), (None, None));
    assert_eq!(CodePage::for_text("plain"), CodePage(1252));
    #[cfg(feature = "codepages")]
    {
        assert_eq!(CodePage::for_text("Zażółć"), CodePage(1250));
        assert_eq!(CodePage::for_text("Модуль"), CodePage(1251));
        assert_eq!(CodePage(936).decode(&CodePage(936).encode("模块1")), "模块1");
    }
    assert_eq!(CodePage(1252).encode("a模"), b"a?");
}

#[test]
fn properties_change() {
    let mut node = DesignerNode { class: "VB.Label".to_owned(), name: "Label1".to_owned(), ..DesignerNode::default() };
    node.set("Caption", Some(V::Text("x".to_owned())));
    node.set("Visible", Some(V::Boolean(false)));
    node.set("caption", Some(V::Text("y".to_owned())));
    assert_eq!(node.properties[0], Property::new("Caption", V::Text("y".to_owned())));
    node.set("Caption", None);
    assert_eq!(node.to_text(), "Begin VB.Label Label1 \r\n   Visible         =   0   'False\r\nEnd\r\n");
    assert_eq!(node.property("Visible").and_then(V::number), Some(0.0));
}

#[test]
fn macros_are_added_and_removed() {
    let mut project = VisualBasicProject::new("VBAProject");
    assert_eq!(project.add_macro("Alpha"), "Module1");
    assert_eq!(project.add_macro_text("'Of beta\nSub Beta()\n    MsgBox 1\nEnd Sub\n"), "Module1");
    assert_eq!(project.free_macro_name(), "Macro1");
    project.add_macro("macro1");
    assert_eq!(project.free_macro_name(), "Macro2");
    let module = project.module_mut("Module1").unwrap();
    module.set_macro_options("Beta", "Says one", Some('K'));
    assert_eq!(module.code, "Sub Alpha()\n\nEnd Sub\n\n'Of beta\nSub Beta()\n    MsgBox 1\nEnd Sub\n\nSub macro1()\n\nEnd Sub\n");
    assert!(module.source().contains("Attribute Beta.VB_ProcData.VB_Invoke_Func = \"K\\n14\""), "{}", module.source());
    assert_eq!(project.shortcuts(), [("Module1.Beta".to_owned(), 'K')]);
    let module = project.module_mut("Module1").unwrap();
    assert!(module.remove_procedure("BETA") && !module.remove_procedure("Beta"));
    assert!(module.attributes.iter().all(|own| own.of.is_none()));
    assert!(module.remove_procedure("Alpha"));
    assert_eq!(module.code, "Sub macro1()\n\nEnd Sub\n");
}
