use super::FormItem;
use crate::schema::Schema;
use ferroui_visualbasic_project::{Designer, DesignerNode, PropertyValue};
use ferroui_visualbasic_runtime::Value;

const FORM: &str = "Begin VB.Form Form1
   BorderStyle     =   1  'Fixed Single
   Caption         =   \"Sample\"
   ClientHeight    =   3000
   ClientLeft      =   150
   ClientTop       =   780
   ClientWidth     =   4500
   BeginProperty Font
      Name            =   \"Tahoma\"
      Size            =   8.25
      Charset         =   0
      Weight          =   400
      Underline       =   0   'False
      Italic          =   0   'False
      Strikethrough   =   0   'False
   EndProperty
   LinkTopic       =   \"Form1\"
   MaxButton       =   0   'False
   ScaleHeight     =   200
   ScaleMode       =   3  'Pixel
   ScaleWidth      =   300
   StartUpPosition =   3  'Windows Default
   Begin VB.PictureBox Board
      AutoRedraw      =   -1  'True
      Height          =   101
      Left            =   10
      ScaleHeight     =   1455
      ScaleWidth      =   1455
      TabIndex        =   2
      Top             =   5
      Width           =   101
      Begin VB.Label Inner
         Caption         =   \"Inner\"
         Height          =   255
         Left            =   120
         TabIndex        =   3
         Top             =   240
         Width           =   735
      End
   End
   Begin VB.CommandButton Key
      Caption         =   \"&Two\"
      Height          =   25
      Index           =   1
      Left            =   100
      TabIndex        =   1
      Top             =   40
      Width           =   60
   End
   Begin VB.CommandButton Key
      BackColor       =   &H00FF8080&
      Caption         =   \"&One\"
      Height          =   25
      Index           =   0
      Left            =   100
      Style           =   1  'Graphical
      TabIndex        =   0
      Top             =   10
      Width           =   60
   End
   Begin VB.Line Edge
      X1              =   8
      X2              =   120
      Y1              =   96
      Y2              =   88
   End
   Begin VB.Menu mnuFile
      Caption         =   \"&File\"
      Begin VB.Menu mnuOpen
         Caption         =   \"&Open\"
         Shortcut        =   ^O
      End
      Begin VB.Menu mnuLine
         Caption         =   \"-\"
      End
   End
End
";

fn designer(text: &str) -> Designer {
    let root = DesignerNode::parse(text).0.expect("a form");
    Designer { root, ..Designer::default() }
}

#[test]
fn a_form_file_is_written_as_it_was() {
    let designer = designer(FORM);
    // Visual Basic has a blank behind the names.
    let text_of = |own: &Designer| own.root.to_text().replace("\r\n", "\n").replace(" \n", "\n");
    assert_eq!(text_of(&designer), FORM, "the file without the form");
    let form = FormItem::read(&designer);
    let written = form.to_designer(&designer);
    assert_eq!(text_of(&written), FORM);

    // Places are points inside, whatever the units are.
    let places = |name: &str| {
        let item = form.find(name).unwrap();
        ["Left", "Top", "Width", "Height"].map(|name| (item.number(name) * 100.0).round() / 100.0)
    };
    assert_eq!(places("Board"), [7.5, 3.75, 75.75, 75.75]);
    assert_eq!(places("Inner"), [6.0, 12.0, 36.75, 12.75]);
    assert_eq!(places("Edge"), [6.0, 66.0, 84.0, 6.0]);
    assert!(form.has_menu_bar());
    let front: Vec<String> = form.children().iter().rev().map(|own| own.name().to_string()).collect();
    assert_eq!(front, ["Board", "Key", "Key", "Edge", "mnuFile"]);
}

#[test]
fn lists_and_data_are_in_the_file_beside_it() {
    let schema = Schema::classic();
    let form = FormItem::new(schema.class("Form").unwrap(), "Form1");
    let list = FormItem::new(schema.class("ListBox").unwrap(), "List1");
    form.add(&list);
    list.set_rows(vec![vec![Value::text("One")], vec![Value::text("Two")]], false);
    list.set_item_data(&Value::Long(1), 12).unwrap();
    let text = FormItem::new(schema.class("TextBox").unwrap(), "Text1");
    text.put("Text", Value::text("two\r\nlines"));
    form.add(&text);
    let written = form.to_designer(&Designer::default());
    let node = &written.root.children[1];
    assert!(matches!(node.property("List"), Some(PropertyValue::Resource { .. })), "{node:?}");
    assert!(matches!(written.root.children[0].property("Text"), Some(PropertyValue::Resource { is_text: true, .. })));
    let again = FormItem::read(&written);
    assert_eq!(again.find("Text1").unwrap().text("Text"), "two\r\nlines");
    let list = again.find("List1").unwrap();
    assert_eq!((list.rows().len(), list.rows().text(1, 0)), (2, "Two".to_owned()));
    assert_eq!(list.item_data(&Value::Long(1)).unwrap(), 12);
    assert_eq!(form.to_designer(&written), again.to_designer(&written));
}

#[test]
fn a_form_is_designed() {
    let form = FormItem::read(&designer(FORM));
    let item = |name: &str| form.find(name).unwrap();
    let keys: Vec<FormItem> = form.controls().into_iter().filter(|own| &*own.name() == "Key").collect();
    let property = |own: &FormItem, name: &str| own.text_of(own.class().property(name).unwrap());
    // The units are those of the form.
    assert_eq!(property(&item("Board"), "Left"), "10");
    item("Board").design_text("Left", "30").unwrap();
    assert_eq!(item("Board").area()[0], 22.5);
    assert_eq!(property(&form, "ScaleWidth"), "300");
    // One order for the whole form.
    let order = || form.tab_order().iter().map(|own| own.name().to_string()).collect::<Vec<_>>();
    assert_eq!(order(), ["Key", "Key", "Board", "Inner"]);
    item("Inner").design("TabIndex", Value::Long(0)).unwrap();
    assert_eq!(order(), ["Inner", "Key", "Key", "Board"]);
    // Arrays of controls.
    assert_eq!(property(&item("Board"), "Index"), "");
    assert!(keys[0].design_text("Index", "").is_err());
    let other = keys[1].index().unwrap().to_string();
    assert!(keys[0].design_text("Index", &other).is_err());
    keys[0].design_text("Index", "7").unwrap();
    assert_eq!(keys[0].index(), Some(7));
    // Lines have ends.
    assert_eq!(item("Edge").ends(), Some([[6.0, 72.0], [90.0, 66.0]]));
    item("Edge").set_ends([[9.0, 6.0], [3.0, 12.0]]);
    assert_eq!(item("Edge").area(), [3.0, 6.0, 6.0, 6.0]);

    let class = |name: &str| Schema::classic().class(name).unwrap();
    let names: Vec<&str> =
        ["CommandButton", "TextBox", "DriveListBox", "ListBox", "HScrollBar", "Shape", "ComboBox", "PictureBox"]
            .iter()
            .map(|name| class(name).first_name())
            .collect();
    assert_eq!(names, ["Command", "Text", "Drive", "List", "HScroll", "Shape", "Combo", "Picture"]);
    let events = ["Form", "Timer", "ListBox", "HScrollBar", "Label", "Line"].map(|name| class(name).usual_event());
    assert_eq!(events, [Some("Load"), Some("Timer"), Some("Click"), Some("Change"), Some("Click"), None]);

    let list = FormItem::new(class("ListBox"), "List1");
    form.add(&list);
    list.design_lines("List", &["One".to_owned(), "Two".to_owned()]).unwrap();
    list.design_lines("ItemData", &["4".to_owned(), "5".to_owned()]).unwrap();
    list.design_lines("List", &["Uno".to_owned(), "Dos".to_owned(), "Tres".to_owned()]).unwrap();
    assert_eq!(list.lines_of("ItemData"), ["4", "5", "0"]);
    assert_eq!(list.lines_of("List"), ["Uno", "Dos", "Tres"]);
}
