//! What an application says about its editor.

use ferroui_base::input::KeyEventArgs;
use ferroui_base::media::Color;
use ferroui_base::Ref;
use ferroui_controls::primitives::FlyoutBase;
use ferroui_controls::Control;
use ferroui_controls_office::TileGroup;
use ferroui_openxml::properties::CoreProperties;
use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// What a button says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub label: String,
    /// The name of an [office icon](ferroui_controls_office::icon_text), or nothing.
    pub icon: &'static str,
    /// The keys that do the same.
    pub keys: Option<String>,
    /// Whether the button stays down while something is on.
    pub is_toggle: bool,
}

/// Whether a button can be used, and whether what it turns on is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub is_enabled: bool,
    pub is_checked: bool,
}

/// How a number of the ribbon is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberForm {
    pub label: &'static str,
    pub icon: &'static str,
    pub unit: &'static str,
    pub step: f64,
    pub range: (f64, f64),
}

/// The form of a gallery in the ribbon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GalleryForm {
    /// The size of a picture in it.
    pub picture: (f64, f64),
    pub has_labels: bool,
    /// The fewest and the most items in a line.
    pub columns: (i32, i32),
    /// How wide all the rest of the tab is, and how much of the other room the gallery gets.
    pub beside: (f64, f64),
}

/// What a gallery offers for what is selected.
pub trait Choices {
    fn count(&self) -> usize;
    fn groups(&self) -> Vec<TileGroup>;
    /// The choice that what is selected has now.
    fn selected(&self) -> Option<usize>;
    /// Shows in the document what a choice would do, or the document as it is.
    fn preview(&self, index: Option<usize>);
    fn pick(&self, index: usize);
    /// The names and icons of the commands under the choices, and whether they can be used.
    fn rows(&self) -> Vec<(String, &'static str, bool)>;
    fn pick_row(&self, index: usize);
}

/// An editor, as the ribbon and the bar at the bottom see it.
///
/// The types are usually enumerations of the editor and of the application. Their names, as
/// `Debug` writes them, are the names the ribbon has for its items.
pub trait Host: 'static {
    /// Something the editor can do.
    type Command: Copy + PartialEq + Debug + 'static;
    /// A menu, a gallery or a palette.
    type Flyout: Copy + PartialEq + Debug + 'static;
    /// A number of what is selected, such as its width.
    type Number: Copy + PartialEq + Debug + 'static;
    /// Something that is on or off and is no command of the editor.
    type Switch: Copy + PartialEq + Debug + 'static;
    /// What must be selected for a tab to be there.
    type Context: Copy + PartialEq + Debug + 'static;
    /// What is known about what is selected. It is asked for once for all items.
    type Status;

    fn status(&self) -> Option<Self::Status>;
    /// Calls a handler each time the status can be another one.
    fn when_changed(&self, handler: Rc<dyn Fn()>);
    /// Calls a handler each time another part of the document is seen.
    fn when_moved(&self, _: Rc<dyn Fn()>) {}
    /// Gives the keys to the document.
    fn focus(&self);

    fn about(&self, command: Self::Command) -> About;
    fn state(&self, status: &Self::Status, command: Self::Command) -> State;
    fn run(&self, command: Self::Command);
    /// A longer name for what a command would do now, such as the step that is undone.
    fn tip(&self, _: &Self::Status, _: Self::Command) -> Option<String> {
        None
    }

    fn about_flyout(&self, flyout: Self::Flyout) -> About;
    fn flyout(&self, flyout: Self::Flyout) -> Ref<FlyoutBase>;
    fn is_flyout_enabled(&self, status: &Self::Status, flyout: Self::Flyout) -> bool;
    /// The color that was chosen last in a palette.
    fn last_color(&self, _: Self::Flyout) -> Option<Color> {
        None
    }
    fn apply_last_color(&self, _: Self::Flyout) {}

    /// What the gallery of a flyout has in it, for one that is in the ribbon itself.
    fn choices(&self, _: Self::Flyout) -> Option<Box<dyn Choices>> {
        None
    }
    fn gallery_form(&self, flyout: Self::Flyout) -> GalleryForm;
    /// What the pictures of a gallery depend on. They are made again when it is another one.
    fn gallery_key(&self, _: Self::Flyout) -> String {
        String::new()
    }

    fn number_form(&self, number: Self::Number) -> NumberForm;
    /// The number of what is selected; `None` when it has none or cannot be changed.
    fn number(&self, status: &Self::Status, number: Self::Number) -> Option<f64>;
    fn set_number(&self, number: Self::Number, value: f64);

    fn switch_label(&self, switch: Self::Switch) -> &'static str;
    fn switch_state(&self, status: &Self::Status, switch: Self::Switch) -> State;
    fn set_switch(&self, switch: Self::Switch, is_on: bool);

    /// The font of the selected text, which is empty for several; `None` when there is no text
    /// that can be changed.
    fn font(&self, status: &Self::Status) -> Option<String>;
    /// The size of the selected text in points; `None` for several.
    fn font_size(&self, status: &Self::Status) -> Option<f64>;
    fn set_font(&self, name: &str);
    fn set_font_size(&self, size: f64);
    /// The fonts that are named before those of the system.
    fn theme_fonts(&self) -> Vec<String> {
        Vec::new()
    }

    /// The identifier and the title of a context.
    fn about_context(&self, context: Self::Context) -> (&'static str, &'static str);
    fn contexts(&self, status: &Self::Status) -> Vec<Self::Context>;

    /// How large the document is shown; 1 is its real size.
    fn zoom(&self, status: &Self::Status) -> f64;
    fn set_zoom(&self, zoom: f64);
    /// Shows the document as large as there is room for it.
    fn fit_zoom(&self);
}

/// The file that is edited, for the window and the File page.
pub trait File: Host {
    /// The name of the application.
    const APPLICATION: &'static str;
    /// The name of a document that has none yet.
    const UNTITLED: &'static str;
    /// What a document is called in a sentence.
    const KIND: &'static str;

    /// The control of the editor.
    fn control(&self) -> Ref<Control>;
    fn path(&self) -> Option<PathBuf>;
    fn is_modified(&self) -> bool;
    /// The name of the document for the title of the window.
    fn title(&self) -> String {
        let name = self.path();
        let name = name.as_deref().and_then(Path::file_stem);
        name.map_or_else(
            || Self::UNTITLED.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    }
    /// Whether something would be lost when the window closes: several documents can be open.
    fn has_changes(&self) -> bool {
        self.is_modified()
    }
    /// Asks whether to save what was changed, and goes on when it is saved or can be lost.
    fn leave(&self, then: Box<dyn FnOnce()>);
    /// Opens a file. What was changed in the other one is asked for first.
    fn open_path(&self, path: &Path);

    /// The command of some keys. Keys that text boxes know as well are for the document only.
    fn command_for(&self, keys: &KeyEventArgs) -> Option<(Self::Command, bool)>;

    const OPEN: Self::Command;
    const SAVE: Self::Command;
    const SAVE_AS: Self::Command;

    fn properties(&self) -> CoreProperties;
    fn set_properties(&self, properties: CoreProperties);
    /// What is counted in the document: names and values.
    fn facts(&self) -> Vec<(String, String)>;
}
