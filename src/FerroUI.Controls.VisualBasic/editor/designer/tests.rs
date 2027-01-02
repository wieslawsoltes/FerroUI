//! Forms as a user designs them.

#[path = "classic_tests.rs"]
mod classic_tests;

use super::FormWindow;
use crate::editor::tests::{stage, Stage};
use crate::editor::{EditorPane, VisualBasicCommand as C};
use crate::tests::{controls, run, settle};
use ferroui_base::input::{Key, MouseButton, RawInputModifiers};
use ferroui_base::{IntoRef, Point, Ref};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{ComboBox, Control, ListBox, TextBlock, TextBox};
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_visualbasic_forms::{is_classic, office, FormItem, Schema};
use std::rc::Rc;

const NONE: RawInputModifiers = RawInputModifiers::NONE;
const CONTROL: RawInputModifiers = RawInputModifiers::CONTROL;
const SHIFT: RawInputModifiers = RawInputModifiers::SHIFT;

struct Design {
    stage: Stage,
    window: Rc<FormWindow>,
}

/// A project with a new form in front.
fn design() -> Design {
    let stage = stage("");
    stage.run(C::InsertForm);
    let window = stage.editor.form_window().expect("the form is in front");
    Design { stage, window }
}

impl Design {
    /// A place of the form in the window, given in points of the form.
    fn at(&self, x: f64, y: f64) -> Point {
        let scale = 96.0 / 72.0;
        let origin = self.window.origin();
        let place = Point::new(origin.x + (x * scale).round(), origin.y + (y * scale).round());
        self.window.surface.translate_point(place, &self.stage.window).expect("the surface is shown")
    }

    fn drag(&self, from: (f64, f64), to: (f64, f64), modifiers: RawInputModifiers) {
        let (from, to) = (self.at(from.0, from.1), self.at(to.0, to.1));
        let window = &self.stage.window;
        window.mouse_move(from, modifiers);
        window.mouse_down(from, MouseButton::Left, modifiers);
        window.mouse_move(Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0), modifiers);
        window.mouse_move(to, modifiers);
        window.mouse_up(to, MouseButton::Left, modifiers);
        settle();
    }

    fn click(&self, x: f64, y: f64, modifiers: RawInputModifiers) {
        self.drag((x, y), (x, y), modifiers);
    }

    fn draw(&self, class: &str, from: (f64, f64), to: (f64, f64)) -> FormItem {
        let schema = if self.window.form().is_classic() { Schema::classic() } else { Schema::office() };
        self.stage.editor.choose_tool(schema.class(class), false);
        self.drag(from, to, NONE);
        self.window.first()
    }

    fn names(&self) -> Vec<String> {
        self.window.selection().iter().map(|own| own.name().to_string()).collect()
    }

    /// The form as the project has it.
    fn stored(&self) -> FormItem {
        let project = self.window.file.macros.project();
        let module = project.as_ref().unwrap().module(&self.window.file.name()).unwrap();
        let stored = module.designer.as_ref().unwrap();
        if is_classic(stored) {
            return FormItem::read(stored);
        }
        FormItem::read(&office::open(stored).unwrap())
    }

    fn area(&self, name: &str) -> [f64; 4] {
        self.stored().find(name).unwrap_or_else(|| panic!("no control {name}")).area()
    }

    /// Selects a property in the list, and gives back what changes its value.
    fn property<T: ferroui_base::ObjectType>(&self, name: &str) -> Ref<T> {
        let view = self.stage.editor.properties.borrow().as_ref().unwrap().control();
        let row = controls::<TextBlock>(&view)
            .into_iter()
            .find(|own| own.text().as_deref() == Some(name) && own.is_effectively_visible());
        let row = row.unwrap_or_else(|| panic!("no property {name}"));
        row.bring_into_view();
        settle();
        let place = row.translate_point(Point::new(3.0, 3.0), &self.stage.window).unwrap();
        self.stage.window.mouse_move(place, NONE);
        self.stage.window.mouse_down(place, MouseButton::Left, NONE);
        self.stage.window.mouse_up(place, MouseButton::Left, NONE);
        settle();
        let field =
            controls::<Control>(&view).into_iter().find(|own| AutomationProperties::get_name(own).as_deref() == Some(name));
        field.unwrap_or_else(|| panic!("no field for {name}")).cast::<T>().expect("another control")
    }

    fn write(&self, name: &str, text: &str) {
        let field = self.property::<TextBox>(name);
        field.set_text(Some(text));
        self.stage.key(Key::Enter, NONE);
    }
}

#[test]
fn controls_are_drawn_moved_and_sized() {
    run(|| {
        let design = design();
        assert_eq!(design.names(), ["UserForm1"]);
        assert!(design.stage.editor.is_pane_shown(EditorPane::Toolbox));
        design.draw("CommandButton", (11.0, 13.0), (83.0, 37.0));
        assert_eq!(design.names(), ["CommandButton1"]);
        assert_eq!(design.area("CommandButton1"), [12.0, 12.0, 72.0, 24.0]);
        // A click gives the control its usual size, and the tool is used up.
        let list = design.draw("ListBox", (120.0, 12.0), (120.0, 12.0));
        assert!(list.area()[2] >= 48.0, "{:?}", list.area());
        assert!(design.stage.editor.tool().is_none());

        design.drag((30.0, 20.0), (49.0, 45.0), NONE);
        assert_eq!(design.names(), ["CommandButton1"]);
        assert_eq!(design.area("CommandButton1"), [30.0, 36.0, 72.0, 24.0]);
        // The handle at the lower right corner.
        design.drag((102.5, 60.5), (115.0, 79.0), NONE);
        assert_eq!(design.area("CommandButton1"), [30.0, 36.0, 84.0, 42.0]);
        design.stage.key(Key::Right, NONE);
        design.stage.key(Key::Right, NONE);
        design.stage.key(Key::Down, SHIFT);
        assert_eq!(design.area("CommandButton1"), [42.0, 36.0, 84.0, 48.0]);
        // Both steps of the same kind are one.
        design.stage.key(Key::Z, CONTROL);
        design.stage.key(Key::Z, CONTROL);
        assert_eq!(design.area("CommandButton1"), [30.0, 36.0, 84.0, 42.0]);
        design.stage.run(C::Undo);
        assert_eq!(design.area("CommandButton1"), [30.0, 36.0, 72.0, 24.0]);
        design.stage.run(C::Redo);
        assert_eq!(design.area("CommandButton1"), [30.0, 36.0, 84.0, 42.0]);
        assert_eq!(design.names(), ["CommandButton1"]);

        design.stage.key(Key::Delete, NONE);
        assert!(design.stored().find("CommandButton1").is_none());
        assert_eq!(design.names(), ["UserForm1"]);
        design.stage.run(C::Undo);
        assert!(design.stored().find("CommandButton1").is_some());
        design.stage.close();
    });
}

#[test]
fn a_form_gets_another_size() {
    run(|| {
        let design = design();
        let [_, _, width, height] = design.window.form().area();
        let room = design.window.host().room_of(&design.window.form()).unwrap();
        let (right, bottom) = (room.width * 0.75, room.height * 0.75);
        design.drag((right + 0.5, bottom + 0.5), (right + 24.5, bottom + 36.5), NONE);
        let [_, _, wider, higher] = design.stored().area();
        assert!(
            (wider - width - 24.0).abs() <= 3.0 && (higher - height - 36.0).abs() <= 3.0,
            "{width} {height} {wider} {higher}"
        );
        design.stage.close();
    });
}

#[test]
fn controls_are_selected_and_arranged() {
    run(|| {
        let design = design();
        design.draw("Label", (12.0, 12.0), (60.0, 24.0));
        design.draw("TextBox", (72.0, 18.0), (132.0, 42.0));
        design.draw("CheckBox", (30.0, 60.0), (90.0, 72.0));
        // A band over the first two.
        design.drag((6.0, 48.0), (150.0, 6.0), NONE);
        assert_eq!(design.names(), ["Label1", "TextBox1"]);
        design.stage.run(C::AlignTops);
        design.stage.run(C::SameSize);
        assert_eq!(design.area("Label1"), [12.0, 18.0, 60.0, 24.0]);
        design.click(60.0, 66.0, SHIFT);
        assert_eq!(design.names(), ["Label1", "TextBox1", "CheckBox1"]);
        design.stage.run(C::AlignLefts);
        design.stage.run(C::SpaceVertically);
        assert_eq!([design.area("Label1")[0], design.area("TextBox1")[0]], [30.0, 30.0]);
        design.stage.key(Key::Escape, NONE);
        assert_eq!(design.names(), ["UserForm1"]);
        design.stage.key(Key::Tab, NONE);
        design.stage.key(Key::Tab, NONE);
        assert_eq!(design.names(), ["TextBox1"]);
        design.stage.run(C::SendToBack);
        let all: Vec<String> = design.stored().children().iter().map(|own| own.name().to_string()).collect();
        assert_eq!(all, ["TextBox1", "Label1", "CheckBox1"]);
        design.stage.close();
    });
}

#[test]
fn controls_are_copied_and_put_into_frames() {
    run(|| {
        let design = design();
        design.draw("OptionButton", (12.0, 12.0), (72.0, 24.0));
        design.stage.key(Key::C, CONTROL);
        design.stage.key(Key::V, CONTROL);
        assert_eq!(design.names(), ["OptionButton2"]);
        assert_eq!(design.area("OptionButton2"), [18.0, 18.0, 60.0, 12.0]);
        design.drag((60.0, 26.0), (60.0, 44.0), NONE);
        design.draw("Frame", (96.0, 6.0), (210.0, 90.0));
        // Into the frame, and a copy of it there with the control key.
        design.drag((30.0, 42.0), (130.0, 42.0), NONE);
        let stored = design.stored();
        assert_eq!(&*stored.find("OptionButton2").unwrap().parent().unwrap().name(), "Frame1");
        let before = design.window.place_of(&design.window.first()).unwrap();
        let inside =
            Point::new((before.x - design.window.origin().x + 20.0) * 0.75, (before.y - design.window.origin().y + 5.0) * 0.75);
        design.drag((inside.x, inside.y), (inside.x, inside.y + 24.0), CONTROL);
        let copies = design.stored().find("Frame1").unwrap().children().len();
        assert_eq!(copies, 2);
        // The frame takes what is in it along.
        design.click(150.0, 88.0, NONE);
        assert_eq!(design.names(), ["Frame1"]);
        design.stage.run(C::Copy);
        design.stage.key(Key::Escape, NONE);
        design.stage.run(C::Paste);
        let stored = design.stored();
        assert_eq!(stored.find("Frame2").unwrap().children().len(), 2);
        assert_eq!(stored.controls().len(), 7);
        design.stage.close();
    });
}

#[test]
fn properties_are_written_and_chosen() {
    run(|| {
        let design = design();
        design.draw("CommandButton", (12.0, 12.0), (84.0, 36.0));
        design.write("Caption", "Go");
        assert_eq!(design.stored().find("CommandButton1").unwrap().text("Caption"), "Go");
        // What is typed above the form goes to the property that is selected.
        design.window.focus();
        design.stage.write("Start");
        design.stage.key(Key::Enter, NONE);
        assert_eq!(design.stored().find("CommandButton1").unwrap().text("Caption"), "Start");
        design.property::<ComboBox>("Enabled").set_selected_index(1);
        settle();
        design.write("BackColor", "&H0000FF00&");
        design.write("(Name)", "Go");
        design.write("Width", "90,5");
        design.stage.press("OK");
        design.write("Width", "90.5");
        let button = design.stored().find("Go").expect("the new name");
        assert!(!button.flag("Enabled"));
        assert_eq!(button.whole("BackColor"), 0xFF00);
        assert_eq!(button.area()[2].round(), 91.0);
        design.draw("Label", (12.0, 60.0), (84.0, 72.0));
        design.write("(Name)", "go");
        assert!(design.stage.texts(design.stage.editor.desk()).iter().any(|own| own.contains("Ambiguous name")));
        design.stage.press("OK");
        // Both at once.
        design.click(40.0, 20.0, SHIFT);
        design.write("Caption", "Same");
        let stored = design.stored();
        assert!(["Go", "Label1"].iter().all(|name| stored.find(name).unwrap().text("Caption") == "Same"));
        // The form gets its name from the module.
        design.stage.key(Key::Escape, NONE);
        design.window.select(Vec::new());
        design.write("(Name)", "Orders");
        assert_eq!(&*design.window.file.name(), "Orders");
        assert_eq!(&*design.window.form().name(), "Orders");
        design.write("Caption", "All orders");
        assert_eq!(design.stored().text("Caption"), "All orders");
        design.stage.close();
    });
}

#[test]
fn a_form_is_written_and_runs() {
    run(|| {
        let design = design();
        design.draw("TextBox", (12.0, 12.0), (84.0, 30.0));
        design.draw("CommandButton", (12.0, 42.0), (84.0, 66.0));
        let button = design.window.first();
        design.stage.editor.show_event(&design.window, &button);
        settle();
        design.stage.write("TextBox1.Text = \"Done\"");
        let code = design.stage.code_of("UserForm1");
        assert!(code.contains("Private Sub CommandButton1_Click()\n"), "{code}");
        design.stage.run(C::ViewObject);
        assert!(design.stage.editor.form_window().is_some());
        design.stage.run(C::Run);
        let forms = design.stage.editor.runner().shown_forms();
        assert_eq!(forms.len(), 1, "{:?}", design.stage.texts(design.stage.editor.desk()));
        design.stage.close();
    });
}

#[test]
fn pages_and_the_order_of_the_tabulator_are_changed() {
    run(|| {
        let design = design();
        let pages = design.draw("MultiPage", (12.0, 12.0), (200.0, 120.0));
        assert_eq!(pages.children().len(), 2);
        design.stage.run(C::NewPage);
        assert_eq!(pages.shown_part().unwrap().place(), Some(2));
        design.draw("TextBox", (30.0, 60.0), (90.0, 78.0));
        design.draw("CheckBox", (30.0, 84.0), (90.0, 96.0));
        let stored = design.stored();
        let page = stored.find("TextBox1").unwrap().parent().unwrap();
        assert_eq!((page.class().name, page.place()), ("Page", Some(2)));
        design.stage.run(C::TabOrder);
        let list = controls::<ListBox>(design.stage.editor.desk()).pop().expect("the list");
        list.set_selected_index(1);
        design.stage.press("Move Up");
        design.stage.press("OK");
        let order: Vec<String> =
            design.window.first().parent().unwrap().tab_order().iter().map(|own| own.name().to_string()).collect();
        assert_eq!(order, ["CheckBox1", "TextBox1"]);
        design.window.select(vec![pages.clone()]);
        design.stage.run(C::MovePage);
        let list = controls::<ListBox>(design.stage.editor.desk()).pop().expect("the list");
        list.set_selected_index(2);
        design.stage.press("Move Up");
        design.stage.press("OK");
        assert_eq!(pages.shown_part().unwrap().place(), Some(1));
        design.stage.run(C::DeletePage);
        let stored = design.stored();
        assert!(stored.find("TextBox1").is_none());
        design.stage.close();
    });
}

#[test]
fn texts_are_written_in_their_place() {
    run(|| {
        let design = design();
        let label = design.draw("Label", (12.0, 12.0), (84.0, 30.0));
        design.window.edit_text(&label);
        settle();
        let root: Ref<Control> = (&design.window.canvas).into_ref();
        let input = controls::<TextBox>(&root).pop().expect("a field");
        input.set_text(Some("Name:"));
        design.stage.key(Key::Enter, NONE);
        assert_eq!(design.stored().find("Label1").unwrap().text("Caption"), "Name:");
        assert!(controls::<TextBox>(&root).is_empty());
        design.stage.close();
    });
}
