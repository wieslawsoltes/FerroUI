//! The examples of the specification, and forms that are written and read again.

use super::*;
use ferroui_visualbasic_project::Property;

/// Writes the bytes of an example: numbers in the order of files, and texts.
struct Bytes(Vec<u8>);

impl Bytes {
    fn hex(mut self, text: &str) -> Self {
        let digits: Vec<u32> = text.chars().filter_map(|character| character.to_digit(16)).collect();
        self.0.extend(digits.as_chunks::<2>().0.iter().map(|pair| (pair[0] * 16 + pair[1]) as u8));
        self
    }

    fn long(mut self, number: u32) -> Self {
        self.0.extend(number.to_le_bytes());
        self
    }

    fn word(mut self, number: u16) -> Self {
        self.0.extend(number.to_le_bytes());
        self
    }

    fn text(mut self, text: &str) -> Self {
        self.0.extend(text.as_bytes());
        self
    }
}

fn number(node: &DesignerNode, name: &str) -> Option<f64> {
    number_of(node, name)
}

fn text<'a>(node: &'a DesignerNode, name: &str) -> &'a str {
    match node.property(name) {
        Some(PropertyValue::Text(text)) => text,
        other => panic!("{name}: {other:?}"),
    }
}

/// 3.4: a form with a control of another library.
fn example_form() -> Designer {
    // The mask has NextAvailableID, DisplayedSize, LogicalSize, Font, ShapeCookie and DrawBuffer.
    let mask = 1 << 3 | 1 << 10 | 1 << 11 | 1 << 20 | 1 << 26 | 1 << 27;
    let form = Bytes(Vec::new()).hex("0004").word(0x24).long(mask).long(1).word(0xFFFF).word(0).long(1).long(0x7D00);
    let form = form.long(0x16F2).long(0x1231).long(0x1139C).long(0x89CE);
    let form = form.hex("0352E30B918FCE119DE300AA004BB851 01 0000 00 9001").long(0x14244).hex("07").text("Verdana");
    // The class of the control, and its place.
    let form = form.word(1).word(0).word(0x38).long(0b100_1011).long(0);
    let form = form.hex("12450200000000000000000000000000 121DD28B42ECCE119E0D00AA006002F3 18450200000000000000000000000000");
    let form = form.long(1).long(0x2C).hex("0001 9D9D").word(0).word(0x24).long(0b1_1110_0101);
    let form = form.long(0x8000_0008).long(1).long(0x38).word(0).word(0x8000).text("RefEdit1").long(0x845).long(0x69D);
    assert_eq!(form.0.len(), 0xBC);
    let object: Vec<u8> = (0..0x38).collect();
    let frame = "Begin {C62A69F0-16DC-11CE-9E98-00AA00574A4F} UserForm1\n Caption = \"Choose\"\n ClientHeight = 2640\n \
                 ClientLeft = 120\n ClientTop = 465\n ClientWidth = 3330\n StartUpPosition = 2 'CenterScreen\n TypeInfoVer = 3\nEnd\n";
    Designer {
        root: DesignerNode::parse(frame).0.unwrap(),
        streams: vec![("f".into(), form.0), ("o".into(), object)],
        ..Designer::default()
    }
}

#[test]
fn a_form_of_the_specification() {
    let designer = example_form();
    let open = open(&designer).unwrap();
    let root = &open.root;
    assert_eq!((root.class.as_str(), root.name.as_str(), text(root, "Caption")), ("MSForms.UserForm", "UserForm1", "Choose"));
    // 166.5 and 132 points for the controls.
    assert_eq!((number(root, "Width"), number(root, "Height")), (Some(178.5), Some(161.25)));
    assert_eq!((number(root, "Left"), number(root, "StartUpPosition")), (Some(6.0), Some(2.0)));
    assert_eq!((number(root, "ScrollWidth"), number(root, "ScrollHeight")), (Some(2000.0), Some(1000.0)));
    let Some(PropertyValue::Group { properties, .. }) = root.property("Font") else { panic!() };
    assert_eq!(properties[0].value, PropertyValue::Text("Verdana".into()));
    assert_eq!(properties[1].value, PropertyValue::Number(8.25));
    let control = &root.children[0];
    assert_eq!((control.class.as_str(), control.name.as_str()), ("{00024512-0000-0000-0000-000000000000}", "RefEdit1"));
    assert_eq!(
        (number(control, "Left"), number(control, "Top"), number(control, "TabIndex")),
        (Some(60.0), Some(48.0), Some(0.0))
    );

    // What is written again is the same where the example has no free bytes.
    let saved = save(&open).unwrap();
    assert_eq!(saved.root, designer.root);
    let stream = |name: &str| &saved.streams.iter().find(|own| own.0 == name).unwrap().1;
    let mut expected = designer.streams[0].1.clone();
    expected[0x92..0x94].fill(0);
    assert_eq!(*stream("f"), expected);
    assert_eq!(*stream("o"), designer.streams[1].1);
    assert_eq!(super::open(&saved).unwrap(), open);
}

#[test]
fn a_command_button_of_the_specification() {
    let picture: Vec<u8> = (0..0x2FE_u32).map(|at| at as u8).collect();
    let button = Bytes(Vec::new()).hex("0002").word(0x24).long(1 << 3 | 1 << 5 | 1 << 6 | 1 << 10).long(0x8000_000E);
    let button = button.hex("63 00").word(0xFFFF).text("CommandButton1").word(0).long(0x115D).long(0x4F6);
    let mut button = button.hex("0452E30B918FCE119DE300AA004BB851").long(0x746C).long(0x2FE);
    button.0.extend(&picture);
    assert_eq!(button.0.len(), 0x33E);
    let mut reader = Reader::new(&button.0);
    let record = reader.record(tables::COMMAND_BUTTON, false).unwrap();
    assert!(reader.rest().is_empty());
    let class = Schema::office().class("CommandButton").unwrap();
    let (mut node, mut shelf) = (DesignerNode::default(), Shelf::default());
    values::take(&mut node, class, &record, &mut shelf);
    assert_eq!(
        (text(&node, "Caption"), number(&node, "Width"), number(&node, "Height")),
        ("CommandButton1", Some(126.0), Some(36.0))
    );
    assert_eq!(number(&node, "MousePointer"), Some(99.0));
    let resources = Resources { bytes: &shelf.bytes, page: CodePage::default() };
    let again = values::give(&node, class, tables::COMMAND_BUTTON, &resources);
    assert_eq!(again.write(tables::COMMAND_BUTTON, [0, 2], false, 0).unwrap(), button.0);
}

#[test]
fn a_tab_strip_of_the_specification() {
    let mask = 1 | 1 << 4 | 1 << 5 | 1 << 15 | 1 << 17 | 1 << 19 | 1 << 20 | 1 << 21 | 1 << 22 | 1 << 23;
    let mut strip =
        Bytes(Vec::new()).hex("0002").word(0xB0).long(mask).long(0).long(0x18).long(0x30).long(0x18).long(3).long(0xC);
    strip = strip.long(3).long(0x18).long(0x1727).long(0xFB5);
    for at in 1..=3 {
        strip = strip.long(0x8000_0004).text(&format!("Tab{at}"));
    }
    for at in 1..=3 {
        strip = strip.long(0x8000_000B).text(&format!("Select Tab{at}")).hex("00");
    }
    for at in 1..=3 {
        strip = strip.long(0x8000_0004).text(&format!("Tab{at}"));
    }
    strip = strip.long(0).long(0).long(0);
    for at in 1..=3 {
        strip = strip.long(0x8000_0001).text(&at.to_string()).hex("000000");
    }
    assert_eq!(strip.0.len(), 0xB4);
    let site = Site { record: Record(vec![("Name", Raw::Text("Strip".into()))]), class: 18, id: 1, info: None, guid: None };
    let folder = Folder { streams: &[], path: String::new() };
    // The font, and the flags of the tabs: the second is hidden.
    let behind = Bytes(strip.0.clone()).hex("0002").word(0x18).long(0b101_0101).long(0x8000_0006).long(0xA5).hex("0002 01 00");
    let behind = behind.text("Tahoma").word(0).long(3).long(2).long(3);
    assert_eq!(behind.0.len(), 0xDC);
    let node = read_control(&folder, &site, &behind.0, &mut Shelf::default(), 0).unwrap();
    let tabs: Vec<_> =
        node.children.iter().map(|tab| (tab.name.as_str(), text(tab, "ControlTipText"), text(tab, "Accelerator"))).collect();
    assert_eq!(tabs, [("Tab1", "Select Tab1", "1"), ("Tab2", "Select Tab2", "2"), ("Tab3", "Select Tab3", "3")]);
    assert_eq!(node.children.iter().map(|tab| number(tab, "Visible")).collect::<Vec<_>>(), [None, Some(0.0), None]);
    assert_eq!((number(&node, "Value"), number(&node, "Width")), (Some(0.0), Some(168.0)));
    let out = Out { resources: Resources { bytes: &[], page: CodePage::default() }, streams: Vec::new(), last: 0 };
    let class = Schema::office().class("TabStrip").unwrap();
    // The tags are left out when all are empty.
    let bytes = out.record(&node, class, 18).unwrap();
    assert_eq!(bytes.len(), behind.0.len() - 4 - 12);
    assert_eq!(read_control(&folder, &site, &bytes, &mut Shelf::default(), 0).unwrap(), node);
}

/// A control with properties as a `.frm` file has them.
fn control(class: &str, name: &str, properties: &str) -> DesignerNode {
    let text = format!("Begin MSForms.{class} {name}\n{properties}\nEnd\n");
    DesignerNode::parse(&text).0.unwrap()
}

/// A form with a control of each class.
pub(crate) fn full_form() -> Designer {
    let font = "BeginProperty Font\nName = \"Tahoma\"\nSize = 8.25\nCharset = 0\nWeight = 400\nUnderline = 0 'False\n\
                Italic = 0 'False\nStrikethrough = 0 'False\nEndProperty\n";
    let bold = font.replace("400", "700").replace("8.25", "12");
    let place = |left: i32, top: i32, width: i32, height: i32| {
        format!("Left = {left}\nTop = {top}\nWidth = {width}\nHeight = {height}\n")
    };
    let mut root = control(
        "UserForm",
        "Order",
        &format!(
            "Caption = \"Orders\"\nWidth = 312\nHeight = 269.25\nLeft = 6\nTop = 23.25\n\
        StartUpPosition = 1\nTypeInfoVer = 1\nBackColor = &H8000000F&\nDrawBuffer = 32000\nShowModal = 0 'False\n{font}"
        ),
    );
    root.set("BackColor", None);
    let mut add = |class: &str, name: &str, at: i32, properties: String| {
        let mut node = control(class, name, &format!("{properties}\nTabIndex = {at}"));
        node.set(values::ID, Some(PropertyValue::Whole(at + 1)));
        root.children.push(node);
    };
    add(
        "Label",
        "Title",
        0,
        format!("{}Caption = \"Größe: Ω\"\nTextAlign = 2\nWordWrap = 0 'False\n{bold}", place(6, 6, 120, 18)),
    );
    add(
        "TextBox",
        "Amount",
        1,
        format!(
            "{}Value = \"12.50\"\nMultiLine = -1 'True\nScrollBars = 2\nMaxLength = 40\n\
        PasswordChar = \"*\"\nControlSource = \"Sheet1!A1\"\nEnterKeyBehavior = -1 'True\n{font}",
            place(6, 30, 120, 18)
        ),
    );
    add(
        "ComboBox",
        "Kind",
        2,
        format!(
            "{}ColumnCount = 2\nColumnWidths = \"36 pt;72 pt\"\nRowSource = \"Sheet1!A1:B4\"\nStyle = 2\n\
        ShowDropButtonWhen = 2\nMatchEntry = 1\nListWidth = 144\n{font}",
            place(6, 54, 120, 18)
        ),
    );
    add(
        "ListBox",
        "Names",
        3,
        format!("{}MultiSelect = 2\nBoundColumn = 0\nMatchEntry = 0\nIntegralHeight = 0 'False\n{font}", place(6, 78, 120, 60)),
    );
    add(
        "CheckBox",
        "Paid",
        4,
        format!(
            "{}Caption = \"Paid\"\nAccelerator = \"P\"\nValue = -1 'True\nTripleState = -1 'True\n\
        Alignment = 0\nControlTipText = \"Whether it is paid\"\n{font}",
            place(132, 6, 108, 18)
        ),
    );
    add(
        "OptionButton",
        "Fast",
        5,
        format!("{}Caption = \"Fast\"\nValue = 0 'False\nGroupName = \"Speed\"\n{font}", place(132, 24, 108, 18)),
    );
    add("ToggleButton", "Hold", 6, format!("{}Caption = \"Hold\"\nEnabled = 0 'False\n{font}", place(132, 48, 72, 24)));
    add(
        "CommandButton",
        "Send",
        7,
        format!(
            "{}Caption = \"Send\"\nDefault = -1 'True\nTakeFocusOnClick = 0 'False\nTag = \"go\"\n\
        PicturePosition = 1\n{font}",
            place(132, 78, 72, 24)
        ),
    );
    add("SpinButton", "More", 8, format!("{}Max = 10\nValue = 3\nOrientation = 0", place(210, 78, 12, 24)));
    add(
        "ScrollBar",
        "Level",
        9,
        format!(
            "{}Min = -5\nMax = 5\nLargeChange = 2\nProportionalThumb = 0 'False\nVisible = 0 'False",
            place(132, 108, 108, 12)
        ),
    );
    add(
        "Image",
        "Logo",
        10,
        format!("{}PictureSizeMode = 1\nBorderStyle = 0\nAutoSize = -1 'True\nBackColor = &H00FF0000&", place(246, 6, 48, 48)),
    );
    let size = place(0, 0, 96, 60);
    let inner = |class: &str, name: &str, id: i32, properties: &str| {
        let mut node = control(class, name, &format!("{}TabIndex = 0\n{properties}\n{font}", place(6, 6, 60, 18)));
        node.set(values::ID, Some(PropertyValue::Whole(id)));
        node
    };
    add(
        "Frame",
        "Address",
        11,
        format!(
            "{}Caption = \"Address\"\nScrollBars = 2\nKeepScrollBarsVisible = 0\nScrollHeight = 200\n{font}",
            place(132, 126, 108, 60)
        ),
    );
    add("MultiPage", "Pages", 12, format!("{}Value = 1\nTabOrientation = 1\n{font}", place(6, 144, 120, 72)));
    let frame = &mut root.children[11];
    frame.children.push(inner("TextBox", "Street", 20, "Value = \"Main Street\""));
    let mut deep = control("Frame", "Deep", &format!("{}TabIndex = 1", place(0, 30, 60, 24)));
    deep.set(values::ID, Some(PropertyValue::Whole(21)));
    deep.children.push(inner("CheckBox", "Inside", 22, "Caption = \"Inside\"\nValue = 0 'False"));
    frame.children.push(deep);
    for (at, name) in ["First", "Second"].into_iter().enumerate() {
        let mut page = control("Page", name, &format!("Caption = \"{name} page\"\nWidth = 120\nHeight = 72"));
        if at == 1 {
            page.set("TransitionEffect", Some(PropertyValue::Whole(3)));
            page.set("TransitionPeriod", Some(PropertyValue::Whole(250)));
            page.set("Accelerator", Some(PropertyValue::Text("S".into())));
        }
        page.set(values::ID, Some(PropertyValue::Whole(30 + at as i32 * 2)));
        page.children.push(inner("Label", &format!("On{name}"), 31 + at as i32 * 2, "Caption = \"Text\""));
        root.children[12].children.push(page);
    }
    let mut strip = control(
        "TabStrip",
        "Strip",
        &format!("{size}Value = 0\nStyle = 1\nMultiRow = -1 'True\nTabFixedWidth = 36\nTabIndex = 13\n{font}"),
    );
    strip.set(values::ID, Some(PropertyValue::Whole(14)));
    strip.children = ["One", "Two"].map(|name| control("Tab", name, &format!("Caption = \"{name}\""))).into();
    strip.children[1].set("Enabled", Some(PropertyValue::Boolean(false)));
    root.children.push(strip);
    let mut shelf = Shelf::default();
    let picture = shelf.add(b"BM a picture of a logo");
    root.children[10].set("Picture", Some(picture));
    Designer { root, resources: shelf.bytes, ..Designer::default() }
}

/// The properties of a control and of those in it, a line each, as the order in files says nothing.
fn lines(node: &DesignerNode, path: &str, all: &mut Vec<String>) {
    let path = format!("{path}/{}", node.name);
    all.push(format!("{path}: {}", node.class));
    let line = |path: &str, property: &Property| format!("{path}.{} = {:?}", property.name, property.value);
    for property in &node.properties {
        match &property.value {
            PropertyValue::Group { properties, .. } => {
                all.extend(
                    properties
                        .iter()
                        .map(|own| line(&format!("{path}.{}", property.name), &Property { note: None, ..own.clone() })),
                );
            }
            _ => all.push(line(&path, property)),
        }
    }
    node.children.iter().for_each(|child| lines(child, &path, all));
}

fn sorted(node: &DesignerNode) -> Vec<String> {
    let mut all = Vec::new();
    lines(node, "", &mut all);
    all.sort();
    all
}

#[test]
fn every_control_is_written_and_read() {
    let form = full_form();
    let saved = save(&form).unwrap();
    assert!(is_office(&saved) && saved.root.children.is_empty() && saved.resources.is_empty());
    let paths: Vec<&str> = saved.streams.iter().map(|own| own.0.as_str()).collect();
    for path in ["f", "o", "\u{1}CompObj", "i12/f", "i12/i21/o", "i13/x", "i13/i30/f", "i13/i32/o"] {
        assert!(paths.contains(&path), "{path}: {paths:?}");
    }
    let back = open(&saved).unwrap();
    let (one, two) = (sorted(&form.root), sorted(&back.root));
    let lost: Vec<&String> = one.iter().filter(|line| !two.contains(line)).collect();
    let new: Vec<&String> = two.iter().filter(|line| !one.contains(line)).collect();
    assert!(lost.is_empty() && new.is_empty(), "lost: {lost:#?}\nnew: {new:#?}");
    assert_eq!(back.resources, form.resources);
    // What was read is written in the same way.
    assert_eq!(save(&back).unwrap(), saved);
}

#[test]
fn new_controls_get_numbers() {
    let mut form = open(&example_form()).unwrap();
    let text = PropertyValue::Text("New".into());
    form.root.children.push(DesignerNode { properties: vec![Property::new("Caption", text)], ..control("Label", "Label1", "") });
    form.root.children.push(control("Frame", "Frame1", ""));
    form.root.children[2].children.push(control("TextBox", "TextBox1", ""));
    let back = open(&save(&form).unwrap()).unwrap();
    let ids: Vec<Option<f64>> = back.root.children.iter().map(|child| number(child, values::ID)).collect();
    assert_eq!(ids, [Some(1.0), Some(2.0), Some(3.0)]);
    assert_eq!(
        (back.root.children[2].children[0].name.as_str(), number(&back.root.children[2].children[0], values::ID)),
        ("TextBox1", Some(4.0))
    );
}

#[test]
fn damaged_forms_are_refused() {
    let saved = save(&full_form()).unwrap();
    for (at, (path, content)) in saved.streams.iter().enumerate() {
        for cut in (0..content.len()).step_by(7) {
            let mut broken = saved.clone();
            broken.streams[at].1.truncate(cut);
            let _ = open(&broken);
            let mut broken = saved.clone();
            broken.streams[at].1[cut] ^= 0xFF;
            let _ = open(&broken).map(|form| save(&form));
        }
        let _ = path;
    }
    assert_eq!(
        open(&Designer { streams: vec![("f".into(), vec![0, 4, 200])], ..Designer::default() }),
        Err(FormError::Damaged("a control ends early"))
    );
}
