//! The types of `ReactiveUI.FerroUI` resolve in the default XML namespace with no prefix, and
//! through the XML namespace of ReactiveUI (`http://reactiveui.net`), which stays as an alias so
//! existing markup keeps working, in the run-time loader and in the markup compiler (#1281,
//! ground rule 7 of `docs/porting/PORTING-GUIDE.md`).

use crate::{RoutedViewHost, ViewModelViewHost};
use ferroui_base::reactive::IDisposable;
use ferroui_base::threading::{Dispatcher, UnitTestDispatcherScope};
use ferroui_base::{FerroLocator, Ref};
use ferroui_controls::{Control, StackPanel};
use ferroui_markup_xaml::RuntimeXamlLoaderConfiguration;
use ferroui_markup_xaml_loader::rust_emitter::compile_documents;
use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
use std::rc::Rc;

struct Scope {
    locator: Option<Rc<dyn IDisposable>>,
    _dispatcher: UnitTestDispatcherScope,
}

fn scope() -> Scope {
    ferroui_controls::register_types();
    crate::register_types();
    let dispatcher = Dispatcher::unit_test_scope();
    Control::reset_loaded_queue_for_unit_tests();
    let locator = FerroLocator::enter_scope();
    FerroRuntimeXamlLoader::register();
    Scope { locator: Some(locator), _dispatcher: dispatcher }
}

impl Drop for Scope {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            Dispatcher::reset_for_unit_tests();
        }
        if let Some(locator) = self.locator.take() {
            locator.dispose();
        }
        Control::reset_loaded_queue_for_unit_tests();
    }
}

/// The two view hosts with no prefix.
const UNPREFIXED: &str = r#"<StackPanel xmlns="https://github.com/ferroui">
  <RoutedViewHost />
  <ViewModelViewHost />
</StackPanel>"#;

/// The two view hosts through the XML namespace of ReactiveUI.
const OLD_URI: &str = r#"<StackPanel xmlns="https://github.com/ferroui" xmlns:rxui="http://reactiveui.net">
  <rxui:RoutedViewHost />
  <rxui:ViewModelViewHost />
</StackPanel>"#;

fn assert_hosts(panel: &Ref<StackPanel>) {
    let children = panel.children();
    assert_eq!(children.count(), 2);
    assert!(children.get(0).cast::<RoutedViewHost>().is_some(), "a RoutedViewHost first");
    assert!(children.get(1).cast::<ViewModelViewHost>().is_some(), "a ViewModelViewHost second");
}

#[test]
fn the_view_hosts_load_with_no_prefix_and_through_the_old_xml_namespace() {
    let _scope = scope();
    for (form, xaml) in [("no prefix", UNPREFIXED), ("http://reactiveui.net", OLD_URI)] {
        let panel = FerroRuntimeXamlLoader::parse_as::<Ref<StackPanel>>(xaml, None)
            .unwrap_or_else(|error| panic!("{form}: {error:?}"));
        assert_hosts(&panel);
    }
}

#[test]
fn the_view_hosts_compile_with_no_prefix_and_through_the_old_xml_namespace() {
    let _scope = scope();
    for (form, xaml) in [("no prefix", UNPREFIXED), ("http://reactiveui.net", OLD_URI)] {
        let compiled = compile_documents(
            &[("Hosts.xaml", xaml)],
            Some("ferres://App/"),
            &RuntimeXamlLoaderConfiguration::default(),
            &[],
        );
        let source = compiled[0].source.as_ref().unwrap_or_else(|reason| panic!("{form}: {reason}"));
        assert!(source.contains("RoutedViewHost"), "{form}: {source}");
        assert!(source.contains("ViewModelViewHost"), "{form}: {source}");
    }
}
