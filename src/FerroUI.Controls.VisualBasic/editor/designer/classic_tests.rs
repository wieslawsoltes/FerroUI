//! Forms of Visual Basic 6 as a user designs them.

use super::*;
use crate::editor::tests::stage_of;
use ferroui_controls::CheckBox;
use ferroui_visualbasic_project::{ProjectKind, ProjectModule, VisualBasicProject};

/// A program with a new form in front.
fn design() -> Design {
    let mut project = VisualBasicProject::new("Project1");
    project.kind = ProjectKind::Executable;
    project.startup = "Form1".to_owned();
    project.modules.push(ProjectModule::standard("Module1", ""));
    let stage = stage_of(project);
    stage.run(C::InsertForm);
    let window = stage.editor.form_window().expect("the form is in front");
    Design { stage, window }
}

impl Design {
    /// The names of the controls with their places in arrays, those behind first.
    fn all(&self) -> Vec<String> {
        self.stored().controls().iter().map(crate::editor::designer::full_name).collect()
    }

    fn boxes(&self) -> Vec<String> {
        self.stage.texts(self.stage.editor.desk())
    }

    /// Writes into a field of the dialog.
    fn fill(&self, name: &str, text: &str) {
        let field = self.field::<TextBox>(name);
        field.set_text(Some(text));
        settle();
    }

    fn field<T: ferroui_base::ObjectType>(&self, name: &str) -> Ref<T> {
        let all = controls::<Control>(self.stage.editor.desk());
        let is_it = |own: &Ref<Control>| AutomationProperties::get_name(own).as_deref() == Some(name);
        all.into_iter().filter(is_it).find_map(|own| own.cast::<T>()).unwrap_or_else(|| panic!("no field {name}"))
    }
}

#[test]
fn a_program_gets_a_form_of_its_own() {
    run(|| {
        let design = design();
        assert_eq!(&*design.window.file.name(), "Form1");
        assert!(design.window.form().is_classic());
        design.draw("CommandButton", (11.0, 13.0), (83.0, 37.0));
        assert_eq!(design.names(), ["Command1"]);
        assert_eq!(design.area("Command1"), [12.0, 12.0, 72.0, 24.0]);
        // The numbers are in twips.
        design.write("Left", "480");
        assert_eq!(design.area("Command1")[0], 24.0);
        // A timer has always the same size, and no handles for another one.
        design.draw("Timer", (120.0, 12.0), (160.0, 40.0));
        let place = design.area("Timer1");
        assert_eq!((place[2], place[3]), (21.0, 21.0));
        design.drag((141.0, 33.0), (160.0, 60.0), NONE);
        assert_eq!(design.area("Timer1")[2], 21.0);
        design.stage.editor.show_event(&design.window, &design.window.first());
        design.stage.run(C::ViewObject);
        design.stage.editor.show_event(&design.window, &design.window.form());
        let code = design.stage.code_of("Form1");
        assert!(code.contains("Sub Timer1_Timer()\n") && code.contains("Sub Form_Load()\n"), "{code}");
        design.stage.run(C::ViewObject);
        // A line has two ends.
        design.draw("Line", (12.0, 72.0), (60.0, 84.0));
        assert_eq!(design.stored().find("Line1").unwrap().ends(), Some([[12.0, 72.0], [60.0, 84.0]]));
        design.drag((60.0, 84.0), (24.0, 60.0), NONE);
        assert_eq!(design.stored().find("Line1").unwrap().ends(), Some([[12.0, 72.0], [24.0, 60.0]]));
        // It is taken at the line and not in the area around it.
        design.stage.key(Key::Escape, NONE);
        design.click(13.5, 61.0, NONE);
        assert_eq!(design.names(), ["Form1"]);
        design.click(18.0, 66.0, NONE);
        assert_eq!(design.names(), ["Line1"]);
        design.stage.run(C::Run);
        assert_eq!(design.stage.editor.runner().shown_forms().len(), 1, "{:?}", design.boxes());
        design.stage.close();
    });
}

#[test]
fn controls_become_arrays() {
    run(|| {
        let design = design();
        design.draw("OptionButton", (12.0, 12.0), (84.0, 30.0));
        design.draw("OptionButton", (12.0, 36.0), (84.0, 54.0));
        assert_eq!(design.names(), ["Option2"]);
        design.write("(Name)", "Option1");
        assert!(design.boxes().iter().any(|own| own.contains("create a control array")), "{:?}", design.boxes());
        design.stage.press("No");
        assert_eq!(design.all(), ["Option1", "Option2"]);
        design.write("(Name)", "Option1");
        design.stage.press("Yes");
        assert_eq!(design.all(), ["Option1(0)", "Option1(1)"]);
        // More parts come without a question.
        design.stage.run(C::Copy);
        design.stage.run(C::Paste);
        assert_eq!(design.all(), ["Option1(0)", "Option1(1)", "Option1(2)"]);
        design.write("Index", "1");
        assert!(design.boxes().iter().any(|own| own.contains("already has an element")), "{:?}", design.boxes());
        design.stage.press("OK");
        design.write("Index", "9");
        assert_eq!(design.all()[2], "Option1(9)");
        design.write("(Name)", "Other");
        assert_eq!(design.all()[2], "Other");
        design.stage.run(C::Undo);
        assert_eq!(design.all()[2], "Option1(9)");
        design.stage.close();
    });
}

#[test]
fn lists_have_rows_from_the_beginning() {
    run(|| {
        let design = design();
        design.draw("ListBox", (12.0, 12.0), (84.0, 60.0));
        design.property::<Control>("List");
        design.stage.editor.form_window().unwrap().choose_value("List");
        settle();
        design.fill("List", "  One\nTwo\n");
        design.stage.press("OK");
        let list = design.stored().find("List1").unwrap();
        assert_eq!(list.lines_of("List"), ["  One", "Two"]);
        design.stage.close();
    });
}

#[test]
fn menus_are_made() {
    run(|| {
        let design = design();
        design.stage.run(C::MenuEditor);
        design.fill("Caption", "&File");
        design.stage.press("OK");
        assert!(design.boxes().iter().any(|own| own.contains("must have a name")), "{:?}", design.boxes());
        design.stage.press("OK");
        design.fill("Name", "mnuFile");
        design.stage.press("Next");
        design.stage.press("→");
        design.fill("Caption", "&Open…");
        design.fill("Name", "mnuOpen");
        design.field::<ComboBox>("Shortcut").set_selected_index(15);
        settle();
        design.stage.press("Next");
        design.fill("Caption", "-");
        design.fill("Name", "mnuLine");
        design.stage.press("Next");
        design.fill("Caption", "Ready");
        design.fill("Name", "mnuReady");
        controls::<CheckBox>(design.stage.editor.desk())[0].set_is_checked(Some(true));
        settle();
        design.stage.press("↑");
        design.stage.press("Next");
        design.stage.press("Next");
        design.stage.press("OK");
        let stored = design.stored();
        assert!(stored.has_menu_bar());
        let file = stored.find("mnuFile").unwrap();
        let entries: Vec<String> = file.children().iter().map(|own| own.name().to_string()).collect();
        assert_eq!(entries, ["mnuOpen", "mnuReady", "mnuLine"]);
        assert_eq!(stored.find("mnuOpen").unwrap().text("Shortcut"), "^O");
        assert!(stored.find("mnuReady").unwrap().flag("Checked"));
        // The form is below the bar with the menus now.
        design.draw("CommandButton", (12.0, 12.0), (84.0, 36.0));
        assert_eq!(design.area("Command1"), [12.0, 12.0, 72.0, 24.0]);
        design.stage.run(C::MenuEditor);
        for _ in 0..4 {
            design.stage.press("Delete");
        }
        design.stage.press("OK");
        assert!(!design.stored().has_menu_bar());
        design.stage.run(C::Undo);
        assert!(design.stored().has_menu_bar());
        design.stage.close();
    });
}
