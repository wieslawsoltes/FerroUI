use ferroui_base::{
    metadata::MarkupAssembly,
    TypeInfo,
};
ferroui_base::ferro_rust_paths! {classes:[crate::diagnostics::controls::RootDockDebug,crate::diagnostics::controls::DockableDebugView,crate::diagnostics::controls::DockDebugView,crate::diagnostics::controls::DockWindowDebugView,crate::diagnostics::controls::RootDockInfoDebugView,crate::diagnostics::controls::DockDockDebugView,crate::diagnostics::controls::GridDockDebugView,crate::diagnostics::controls::GridDockSplitterDebugView,crate::diagnostics::controls::ProportionalDockDebugView,crate::diagnostics::controls::ProportionalDockSplitterDebugView,crate::diagnostics::controls::StackDockDebugView,crate::diagnostics::controls::WrapDockDebugView,crate::diagnostics::controls::UniformGridDockDebugView,crate::diagnostics::controls::DocumentDockDebugView,crate::diagnostics::controls::ToolDockDebugView,crate::diagnostics::controls::DocumentContentDebugView,crate::diagnostics::controls::ToolContentDebugView,crate::diagnostics::controls::DocumentTemplateDebugView,crate::diagnostics::controls::DocumentDockContentDebugView], types:[crate::diagnostics::controls::RootDockDebugExtensions,crate::diagnostics::behaviors::RootDockDebugBehavior,crate::diagnostics::DockDebugOverlayExtensions], contracts:[], generics:[], generic_contracts:[]}

const NAMESPACES: &[(&str, &str)] = &[
    (
        "ferrodock::diagnostics::behaviors",
        "FerroDock.Ferro.Diagnostics.Behaviors",
    ),
    (
        "ferrodock::diagnostics::controls",
        "FerroDock.Ferro.Diagnostics.Controls",
    ),
];
/// Registers the original native diagnostics implemented so far.
pub fn register_types() {
    crate::register_types::register_controls();
    // The inspector edits the orientation of a dock as text: the names of its members convert.
    ferroui_base::data::core::ValueTypes::register_enum_text_conversion::<ferroui_base::layout::Orientation>();
    ferroui_base::data::core::ValueTypes::register_nullable::<ferroui_base::input::KeyGesture>();
    ferroui_base::data::core::ValueTypes::register_nullable::<
        std::rc::Rc<ferroui_base::metadata::MarkupDelegate>,
    >();

    TypeInfo::register_namespaces(NAMESPACES);
    TypeInfo::register_table(&[crate::diagnostics::controls::RootDockDebugExtensions::TYPE]);
    ferroui_base::metadata::MarkupType::register_table(&[
        <crate::diagnostics::controls::RootDockDebugExtensions as ferroui_base::metadata::MarkupTyped>::MARKUP,
    ]);

    crate::diagnostics::behaviors::root_dock_debug_behavior::register_items();
    crate::diagnostics::behaviors::RootDockDebugBehavior::TYPE.ensure_class_init();
    ferroui_base::metadata::MarkupType::register_table(&[
        <crate::diagnostics::behaviors::RootDockDebugBehavior as ferroui_base::metadata::MarkupTyped>::MARKUP,
    ]);

    ferroui_base::metadata::MarkupAssembly::register_table(&crate::ASSEMBLY);
    ferroui_base::metadata::MarkupType::register_table(&[
        <crate::diagnostics::DockDebugOverlayExtensions as ferroui_base::metadata::MarkupTyped>::MARKUP,
    ]);
    TypeInfo::register_namespaces(&[(
        "ferrodock::diagnostics::dock_debug_overlay_extensions",
        "FerroDock.Ferro.Diagnostics",
    )]);
    TypeInfo::register_table(&[crate::diagnostics::DockDebugOverlayExtensions::TYPE]);
    crate::compiled_markup::register();
    TypeInfo::register_table(&[
        crate::diagnostics::controls::RootDockDebug::TYPE,
        crate::diagnostics::controls::DockableDebugView::TYPE,
        crate::diagnostics::controls::DockDebugView::TYPE,
        crate::diagnostics::controls::DockWindowDebugView::TYPE,
        crate::diagnostics::controls::RootDockInfoDebugView::TYPE,
        crate::diagnostics::controls::DockDockDebugView::TYPE,
        crate::diagnostics::controls::GridDockDebugView::TYPE,
        crate::diagnostics::controls::GridDockSplitterDebugView::TYPE,
        crate::diagnostics::controls::ProportionalDockDebugView::TYPE,
        crate::diagnostics::controls::ProportionalDockSplitterDebugView::TYPE,
        crate::diagnostics::controls::StackDockDebugView::TYPE,
        crate::diagnostics::controls::WrapDockDebugView::TYPE,
        crate::diagnostics::controls::UniformGridDockDebugView::TYPE,
        crate::diagnostics::controls::DocumentDockDebugView::TYPE,
        crate::diagnostics::controls::ToolDockDebugView::TYPE,
        crate::diagnostics::controls::DocumentContentDebugView::TYPE,
        crate::diagnostics::controls::ToolContentDebugView::TYPE,
        crate::diagnostics::controls::DocumentTemplateDebugView::TYPE,
        crate::diagnostics::controls::DocumentDockContentDebugView::TYPE,
    ]);
    register_rust_paths();
    TypeInfo::register_namespaces(&[(
        "ferrodock::diagnostics::controls::selection_overlay_adorner",
        "FerroDock.Ferro.Diagnostics.Controls",
    )]);
    TypeInfo::register_namespaces(&[(
        "ferrodock::diagnostics::controls::debug_overlay_adorner",
        "FerroDock.Ferro.Diagnostics.Controls",
    )]);
    TypeInfo::register_table(&[
        crate::diagnostics::controls::SelectionOverlayAdorner::TYPE,
        crate::diagnostics::controls::DebugOverlayAdorner::TYPE,
    ]);
}
