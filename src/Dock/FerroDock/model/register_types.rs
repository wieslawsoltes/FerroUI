//! Original model assembly identity, factory-base and enum/flags registration.
use crate::model::*;
use ferroui_base::{
    data::core::ValueTypes,
    metadata::{MarkupAssembly, MarkupType, MarkupTyped},
};
/// Registers original model values and factory-base metadata without loading UI controls.
pub fn register_types() {
    ferroui_base::register_types();
    crate::model::recycling::register_types();
    register_factory_rust_paths();
    crate::model::model_handles::register();
    crate::model::control_contract_registration::register();
    crate::model::local_target_metadata::register();
    crate::model::global_target_metadata::register();
    crate::model::host_contract_metadata::register();
    crate::model::dock_window_host_factory_metadata::register();
    crate::model::container_metadata::register();
    crate::model::dockable_metadata::register();
    crate::model::dock_metadata::register();
    crate::model::dockable_list_metadata::register();
    ValueTypes::register_nullable::<
        ferrodock_model::collections::ListHandle<
            Option<std::rc::Rc<dyn ferrodock_model::core::IDockable>>,
        >,
    >();

    ferrodock_model::runtime::register_value_type::<std::rc::Rc<dyn ferrodock_model::core::IDockable>>();
    ferrodock_model::runtime::register_value_type::<std::rc::Rc<dyn ferrodock_model::core::IDock>>();
    crate::model::factory_metadata::register();
    crate::model::factory_locators::register();
    crate::model::factory_search::register();
    crate::model::capability_registration::register();
    crate::model::dock_window_metadata::register();
    crate::model::core_options_metadata::register();
    ValueTypes::register_nullable::<ferrodock_model::core::DockCapabilityValueSource>();
    ValueTypes::register_nullable::<std::rc::Rc<dyn ferrodock_model::core::IDockable>>();
    ValueTypes::register_nullable::<std::rc::Rc<dyn ferrodock_model::controls::IRootDock>>();
    ValueTypes::register_nullable::<std::rc::Rc<dyn ferrodock_model::core::IDockWindow>>();
    ValueTypes::register_nullable::<std::rc::Rc<dyn ferrodock_model::core::IHostWindow>>();
    crate::model::event_metadata::register();
    crate::model::factory_registry_reference::register();
    crate::model::factory_base_reference::register();
    ValueTypes::register_nullable::<ferrodock_model::core::DockTrackingChangeReason>();
    ValueTypes::register_nullable::<ferrodock_model::core::Alignment>();
    ValueTypes::register_nullable::<ferrodock_model::core::DockCapability>();
    ValueTypes::register_nullable::<ferrodock_model::command_bars::DockCommandBarKind>();
    ValueTypes::register_nullable::<ferrodock_model::command_bars::DockCommandBarMergeMode>();
    ValueTypes::register_nullable::<ferrodock_model::core::DockFloatingWindowHostMode>();
    ValueTypes::register_nullable::<ferrodock_model::core::DockMode>();
    ValueTypes::register_nullable::<ferrodock_model::core::DockOperation>();
    ValueTypes::register_nullable::<ferrodock_model::core::DockWindowOwnerMode>();
    ValueTypes::register_nullable::<ferrodock_model::core::DockWindowState>();
    ValueTypes::register_nullable::<ferrodock_model::core::DockingWindowState>();
    ValueTypes::register_nullable::<ferrodock_model::core::DocumentCloseButtonShowMode>();
    ValueTypes::register_nullable::<ferrodock_model::core::DocumentLayoutMode>();
    ValueTypes::register_nullable::<ferrodock_model::core::DocumentTabLayout>();
    ValueTypes::register_nullable::<ferrodock_model::core::DockGridResizeDirection>();
    ValueTypes::register_nullable::<ferrodock_model::core::GripMode>();
    ValueTypes::register_nullable::<ferrodock_model::core::MdiWindowState>();
    ValueTypes::register_nullable::<ferroui_base::layout::Orientation>();
    ValueTypes::register_nullable::<ferrodock_model::core::PinnedDockDisplayMode>();
    ValueTypes::register_nullable::<ferrodock_model::core::TrackingMode>();
    ValueTypes::register_nullable::<ferroui_controls::SplitViewDisplayMode>();
    ValueTypes::register_nullable::<ferroui_controls::SplitViewPanePlacement>();
    ValueTypes::register_display::<ferrodock_model::core::DockingWindowState>();
    ferroui_base::__ferro_compiler_metadata! {
        ferroui_base::metadata::register_type_rust_paths(&[
            (||std::any::TypeId::of::<ferrodock_model::core::Alignment>(), "::ferrodock_model::core::Alignment"),
            (||std::any::TypeId::of::<ferrodock_model::core::DockCapability>(), "::ferrodock_model::core::DockCapability"),
            (||std::any::TypeId::of::<ferrodock_model::command_bars::DockCommandBarKind>(), "::ferrodock_model::command_bars::DockCommandBarKind"),
            (||std::any::TypeId::of::<ferrodock_model::command_bars::DockCommandBarMergeMode>(), "::ferrodock_model::command_bars::DockCommandBarMergeMode"),
            (||std::any::TypeId::of::<ferrodock_model::core::DockFloatingWindowHostMode>(), "::ferrodock_model::core::DockFloatingWindowHostMode"),
            (||std::any::TypeId::of::<ferrodock_model::core::DockMode>(), "::ferrodock_model::core::DockMode"),
            (||std::any::TypeId::of::<ferrodock_model::core::DockOperation>(), "::ferrodock_model::core::DockOperation"),
            (||std::any::TypeId::of::<ferrodock_model::core::DockWindowOwnerMode>(), "::ferrodock_model::core::DockWindowOwnerMode"),
            (||std::any::TypeId::of::<ferrodock_model::core::DockWindowState>(), "::ferrodock_model::core::DockWindowState"),
            (||std::any::TypeId::of::<ferrodock_model::core::DockingWindowState>(), "::ferrodock_model::core::DockingWindowState"),
            (||std::any::TypeId::of::<ferrodock_model::core::DocumentCloseButtonShowMode>(), "::ferrodock_model::core::DocumentCloseButtonShowMode"),
            (||std::any::TypeId::of::<ferrodock_model::core::DocumentLayoutMode>(), "::ferrodock_model::core::DocumentLayoutMode"),
            (||std::any::TypeId::of::<ferrodock_model::core::DocumentTabLayout>(), "::ferrodock_model::core::DocumentTabLayout"),
            (||std::any::TypeId::of::<ferrodock_model::core::DockGridResizeDirection>(), "::ferrodock_model::core::DockGridResizeDirection"),
            (||std::any::TypeId::of::<ferrodock_model::core::GripMode>(), "::ferrodock_model::core::GripMode"),
            (||std::any::TypeId::of::<ferrodock_model::core::MdiWindowState>(), "::ferrodock_model::core::MdiWindowState"),
            (||std::any::TypeId::of::<ferrodock_model::core::PinnedDockDisplayMode>(), "::ferrodock_model::core::PinnedDockDisplayMode"),
            (||std::any::TypeId::of::<ferrodock_model::core::TrackingMode>(), "::ferrodock_model::core::TrackingMode"),
        ]);
        ferroui_base::metadata::register_type_rust_paths(&[(|| std::any::TypeId::of::<ferrodock_model::core::DockTrackingChangeReason>(), "::ferrodock_model::core::DockTrackingChangeReason")]);
        ferroui_base::metadata::register_type_rust_paths(&[(||std::any::TypeId::of::<ferrodock_model::core::DockCapabilityValueSource>(),"::ferrodock_model::core::DockCapabilityValueSource")]);
        MarkupType::register_rust_paths(&[
            (DockCapabilityValueSourceMetadata::MARKUP,"::ferrodock::model::DockCapabilityValueSourceMetadata",false),
            (DockTrackingChangeReasonMetadata::MARKUP, "::ferrodock::model::DockTrackingChangeReasonMetadata", false),
            (AlignmentMetadata::MARKUP, "::ferrodock::model::AlignmentMetadata", false),
            (DockCapabilityMetadata::MARKUP, "::ferrodock::model::DockCapabilityMetadata", false),
            (DockCommandBarKindMetadata::MARKUP, "::ferrodock::model::DockCommandBarKindMetadata", false),
            (DockCommandBarMergeModeMetadata::MARKUP, "::ferrodock::model::DockCommandBarMergeModeMetadata", false),
            (DockFloatingWindowHostModeMetadata::MARKUP, "::ferrodock::model::DockFloatingWindowHostModeMetadata", false),
            (DockModeMetadata::MARKUP, "::ferrodock::model::DockModeMetadata", false),
            (DockOperationMetadata::MARKUP, "::ferrodock::model::DockOperationMetadata", false),
            (DockWindowOwnerModeMetadata::MARKUP, "::ferrodock::model::DockWindowOwnerModeMetadata", false),
            (DockWindowStateMetadata::MARKUP, "::ferrodock::model::DockWindowStateMetadata", false),
            (DockingWindowStateMetadata::MARKUP, "::ferrodock::model::DockingWindowStateMetadata", false),
            (DocumentCloseButtonShowModeMetadata::MARKUP, "::ferrodock::model::DocumentCloseButtonShowModeMetadata", false),
            (DocumentLayoutModeMetadata::MARKUP, "::ferrodock::model::DocumentLayoutModeMetadata", false),
            (DocumentTabLayoutMetadata::MARKUP, "::ferrodock::model::DocumentTabLayoutMetadata", false),
            (DockGridResizeDirectionMetadata::MARKUP, "::ferrodock::model::DockGridResizeDirectionMetadata", false),
            (GripModeMetadata::MARKUP, "::ferrodock::model::GripModeMetadata", false),
            (MdiWindowStateMetadata::MARKUP, "::ferrodock::model::MdiWindowStateMetadata", false),
            (PinnedDockDisplayModeMetadata::MARKUP, "::ferrodock::model::PinnedDockDisplayModeMetadata", false),
            (TrackingModeMetadata::MARKUP, "::ferrodock::model::TrackingModeMetadata", false),
        ]);
    }
    MarkupType::register_all(&[
        DockCapabilityValueSourceMetadata::MARKUP,
        DockTrackingChangeReasonMetadata::MARKUP,
        AlignmentMetadata::MARKUP,
        DockCapabilityMetadata::MARKUP,
        DockCommandBarKindMetadata::MARKUP,
        DockCommandBarMergeModeMetadata::MARKUP,
        DockFloatingWindowHostModeMetadata::MARKUP,
        DockModeMetadata::MARKUP,
        DockOperationMetadata::MARKUP,
        DockWindowOwnerModeMetadata::MARKUP,
        DockWindowStateMetadata::MARKUP,
        DockingWindowStateMetadata::MARKUP,
        DocumentCloseButtonShowModeMetadata::MARKUP,
        DocumentLayoutModeMetadata::MARKUP,
        DocumentTabLayoutMetadata::MARKUP,
        DockGridResizeDirectionMetadata::MARKUP,
        GripModeMetadata::MARKUP,
        MdiWindowStateMetadata::MARKUP,
        PinnedDockDisplayModeMetadata::MARKUP,
        TrackingModeMetadata::MARKUP,
    ]);
    MarkupAssembly::register_table(&crate::ASSEMBLY);
}

mod factory_paths {
    ferroui_base::ferro_rust_paths! {classes:[],types:[crate::model::DockCapabilityResolverMetadata,crate::model::FactoryExtensionsMetadata,crate::model::FactoryBaseReference,crate::model::DockableControlMapReference,crate::model::DockableObjectMapReference],contracts:[crate::model::IDockWindowHostFactoryMetadata,crate::model::IDocumentDockFactoryMetadata,crate::model::IToolTemplateMetadata,crate::model::IToolDockContentMetadata,crate::model::DockWindowListMetadata,crate::model::IDockDockMetadata,crate::model::IDocumentContentMetadata,crate::model::IDocumentDockContentMetadata,crate::model::IDocumentDockMetadata,crate::model::IDocumentMetadata,crate::model::IDocumentTemplateMetadata,crate::model::IGridDockMetadata,crate::model::IGridDockSplitterMetadata,crate::model::IProportionalDockMetadata,crate::model::IProportionalDockSplitterMetadata,crate::model::IRootDockMetadata,crate::model::ISplitViewDockMetadata,crate::model::ISplitterMetadata,crate::model::IStackDockMetadata,crate::model::IToolContentMetadata,crate::model::IToolDockMetadata,crate::model::IToolMetadata,crate::model::IUniformGridDockMetadata,crate::model::IWrapDockMetadata,crate::model::IMdiDocumentMetadata,crate::model::ILocalTargetMetadata,crate::model::IGlobalTargetMetadata,crate::model::IDockItemContainerMetadataDescriptor,crate::model::IHostWindowMetadata,crate::model::IHostWindowStateMetadata,crate::model::IDockManagerStateMetadata,crate::model::IDockableMetadata,crate::model::IDockMetadata,crate::model::DockableListMetadata,crate::model::DockWindowOptionsMetadata,crate::model::DockCapabilityEvaluationMetadata,crate::model::IDockWindowMetadata,crate::model::IDockCapabilityPolicyMetadata,crate::model::DockCapabilityPolicyMetadata,crate::model::DockCapabilityOverridesMetadata,crate::model::IFactoryMetadata,crate::model::DockControlListMetadata,crate::model::HostWindowListMetadata],generics:[],generic_contracts:[]}
    pub(super) fn register() {
        register_rust_paths();
    }
}
fn register_factory_rust_paths() {
    factory_paths::register();
}
