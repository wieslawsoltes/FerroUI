//! Port of `App.xaml.cs`: the class of the document `App.xaml`.

use crate::demo_type::DemoType;
use crate::main_window::MainWindow;
use crate::markup::xaml_class;
use ferroui_base::{ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Ref};
use ferroui_controls::{Application, ApplicationImpl, NewApplication};
use std::cell::Cell;

#[repr(C)]
pub struct App {
    base: Application,
    demo_type: Cell<DemoType>,
}

ferro_class!(App: Application);
ferro_class_info!(App { new: App::new });
ferro_impl_classes!(App: FerroObjectImpl);
xaml_class!(App, "/App.xaml");

impl NewApplication for App {
    fn new_application() -> Ref<Self> {
        Self::new()
    }
}

#[ferroui_base::ferro_override]
impl ApplicationImpl for App {
    fn initialize(this: &Self) {
        crate::register_types();
        this.initialize_component();
    }

    // The managed original does not call the implementation of the base class.
    fn on_framework_initialization_completed(this: &Self) {
        let lifetime = this.application_lifetime();
        if let Some(desktop_lifetime) = lifetime.as_ref().and_then(|l| l.as_classic_desktop_style_application_lifetime()) {
            desktop_lifetime.set_main_window(Some(MainWindow::with_demo_type(this.demo_type()).upcast()));
        }
    }
}

impl App {
    pub fn construct() -> Self {
        Self { base: Application::construct(), demo_type: Cell::new(DemoType::default()) }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    pub fn demo_type(&self) -> DemoType {
        self.demo_type.get()
    }

    pub fn set_demo_type(&self, value: DemoType) {
        self.demo_type.set(value);
    }
}
