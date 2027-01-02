//! Reusable native workspace for editing FerroUI XAML.
//!
//! [`DesignerSession`] is the UI-thread transaction boundary used by source editing,
//! visual tools and automation. [`DesignerWorkspace`] is an optional embeddable view
//! of that session. Neither starts a window, server or background transport.
mod affine_manipulation;
mod arrangement;
mod animation_clips;
mod animation_geometry;
mod animation_keyframe_authoring;
mod animation_keyframe_transfer;
mod animation_markers;
mod animation_rsx_programs;
mod animation_preview_pose;
mod animation_preview_range;
mod animation_playback_pose;
mod animation_program_preview;
#[cfg(test)]
mod animation_playback_pose_tests;
mod animation_runtime;
mod animation_session;
mod asset_toolbox;
mod project_controls;
mod chrome;
mod canvas_guide_overlay;
mod canvas_guides_editor;
mod canvas_marquee;
mod collaboration;
mod component_browser;
mod component_session;
mod definition_manipulation;
mod definition_projection;
mod definition_session;
mod design_fixture_editor;
mod design_records;
mod design_time;
mod native_types;
mod design_time_samples;
mod editors;
mod element_names;
mod focus_order;
mod focus_order_editor;
mod flow_layout;
mod flow_layout_review;
mod layout_review_origin;
mod panel_conversion;
mod panel_conversion_recipe;
mod grid_cell;
mod grid_track_editor;
mod grid_tracks;
mod icons;
mod interaction_session;
mod layer_authoring;
mod layer_stacking;
mod layer_state;
mod layout_helper_renderer;
mod layout_property;
mod layout_source;
mod library_scopes;
mod preview_checks;
mod column_authoring;
mod included_source;
mod item_template_authoring;
mod rust_template_authoring;
mod rust_command_authoring;
mod control_template_starter;
mod item_template_copy;
mod item_template_extraction;
mod item_template_project;
mod item_template_samples;
mod item_template_scope;
mod item_template_source;
mod scoped_control_templates;
pub use scoped_control_templates::ScopedControlTemplates;
mod property_trace;
mod preview_environment;
mod preview_theme;
mod preview_assets;
mod raster_assets;
mod preview_host;
mod preview_prototype;
mod preview_prototype_editor;
pub mod preview_prototype_layout;
mod preview_prototype_player;
mod preview_prototype_transition;
mod preview_prototype_view;
#[cfg(test)]
mod preview_prototype_ui_tests;
mod preview_stages;
mod preview_stage_export;
mod preview_breakpoint_probes;
mod preview_breakpoint_review;
mod preview_stage_camera;
mod preview_stage_comparison;
mod preview_stage_matrix;
mod preview_stage_matrix_editor;
#[cfg(test)]
mod preview_stage_matrix_ui_tests;
mod preview_stage_scenarios;
mod preview_stage_state_options;
mod preview_stage_editor;
mod preview_stage_view;
mod preview_source;
mod preview_source_anchor;
#[cfg(feature = "mcp")]
mod property_binding_session;
mod property_color_editor;
mod style_composition;
mod style_report;
mod style_palette_comparison;
mod scoped_palette;
pub use scoped_palette::{PaletteEdit, ScopedPalette};
mod scoped_style_fields;
mod scoped_style_resources;
mod scoped_styles;
pub use scoped_styles::{ScopedStyleEdit, ScopedStyles};
mod style_sources;
mod property_controls;
mod property_inspector_view;
mod property_literals;
mod property_transfer;
mod property_transfer_editor;
mod resource_editor;
mod rsx_document;
mod rsx_placement;
mod rsx_session;
mod rsx_style_authoring;
pub use rsx_style_authoring::rust_style_report;
mod runtime;
mod runtime_include_sources;
mod runtime_outline;
mod runtime_patch;
#[cfg(test)]
mod sub_ms_hot_reload_tests;
mod selection_layout;
mod selection_wrap;
mod selection_unwrap;
mod unwrap_canvas_geometry;
mod unwrap_canvas_source;
mod layout_candidate;
mod session;
#[cfg(feature = "collaboration-client")]
pub mod sharing;
mod surface;
mod sizing;
mod sizing_context;
mod scroll_layout;
mod timeline_lane;
mod viewport;
mod workspace;

pub use asset_toolbox::{
    AssetIcon, AssetToolbox, AssetViewMode, DesignerAsset, default_designer_assets,
    project_designer_assets,
};
pub use project_controls::registered_designer_assets;
pub mod design_handoff;
pub use item_template_scope::ItemTemplateScopeSnapshot;
pub use chrome::designer_chrome_style;
pub use animation_keyframe_authoring::SampledKeyframe;
pub use animation_rsx_programs::validate_rsx_animation_selector;
pub use animation_preview_pose::TimelinePreviewPose;
pub use animation_program_preview::TimelineTargetOverrides;
pub use ferroui_designer_tools::{CanvasGuide, CanvasGuideAxis, CanvasGuideSettings};
pub use canvas_guides_editor::CanvasGuidesEditor;
pub use workspace::{CanvasGuideEditSnapshot, CanvasGuideViewSnapshot};
pub use component_browser::{ComponentLibrary, ComponentLibraryFilter, ComponentLibraryItem};
pub use component_session::ComponentEditPreview;
pub use definition_projection::{DefinitionPreviewOptions, DefinitionScope};
pub use design_time::{
    DesignTimeEdit, DesignTimeEditor, DesignTimeEditorModel, DesignTimeProperty,
    DesignTimeSnapshot, plan_design_time_edits,
};
pub use design_fixture_editor::DesignFixtureEditorModel;
pub use editors::{
    PropertyBindingDraft, PropertyBindingEditor, PropertyBindingOption, PropertyBindingSource,
    PropertyEditorContext, PropertyEditorFactory, PropertyEditorKind, PropertyEditorMetadata,
    PropertyLiteralValidator, PropertyObjectDraft, PropertyResourceChoice, PropertyValueCommit,
    PropertyValueEdit, PropertyValueSource, PropertyVectorEditor, binding_expression,
    create_property_editor, resolve_property_editor_metadata,
};
pub use ferroui_designer_core::{Document, Edit, NodeId};
pub use element_names::plan_element_names;
pub use ferroui_designer_tools as tools;
pub use focus_order::{
    FocusLabelAssociation, FocusLabelTarget, FocusOrderCatalog, FocusOrderEdit, FocusOrderItem,
    FocusOrderScope, FocusOrderSnapshot, navigation_mode_name,
};
pub use focus_order_editor::FocusOrderEditor;
pub use flow_layout_review::{FlowLayoutReviewItem, PreparedFlowLayoutReview};
pub use panel_conversion::PreparedPanelConversion;
pub use grid_track_editor::GridTrackEditor;
pub use layer_state::{LayerCommand, LayerEditSnapshot, LayerState, LayerViewSnapshot, LayerViewState};
pub use selection_wrap::{PreparedWrap, WrapSourceChange};
pub use selection_unwrap::PreparedUnwrap;
pub use preview_environment::{
    PREVIEW_SIZE_PRESETS, PreviewEnvironment, PreviewEnvironmentEditor, PreviewFlowDirection,
    PreviewSizePreset,
};
pub use preview_theme::PreviewTheme;
pub use preview_assets::PreviewAssets;
pub use raster_assets::{raster_asset_fragment, xaml_raster_properties};
pub use preview_host::{
    PreviewFactory, PreviewHostOptions, PreviewRequest, ResourcePreviewFactory,
};
pub use preview_prototype::{
    PreviewPrototype, PreviewPrototypeAction, PreviewPrototypeActionManifest, PreviewPrototypeFlow,
    PreviewPrototypeFlowManifest, PreviewPrototypeLink, PreviewPrototypeLinkManifest,
    PreviewPrototypeManifest, PreviewPrototypeOverlay, PreviewPrototypeOverlayOptions,
    PreviewPrototypeOverlayPlacement, PreviewPrototypeSession, MAX_PREVIEW_PROTOTYPE_FLOWS,
    MAX_PREVIEW_PROTOTYPE_HISTORY, MAX_PREVIEW_PROTOTYPE_LINKS, MAX_PREVIEW_PROTOTYPE_OVERLAYS,
    MAX_PREVIEW_PROTOTYPE_OVERLAY_OFFSET,
};
pub use preview_prototype_editor::{
    PreviewPrototypeElementChoice, PreviewPrototypeFlowEditor, PreviewPrototypeLinkEditor,
};
pub use preview_prototype_player::{
    PreviewPrototypeHotspot, PreviewPrototypeInput, PreviewPrototypePlayerAction, PreviewPrototypePlayerLayer,
    PreviewPrototypeMotionCapture, PreviewPrototypePlayerView,
};
pub use preview_prototype_transition::{
    PreviewPrototypeEffect, PreviewPrototypeLinkTransition, PreviewPrototypeMotion, PreviewPrototypeTransition,
    PreviewPrototypeTransitionEasing, MAX_PROTOTYPE_TRANSITION_MS,
};
pub use preview_prototype_view::{PreviewPrototypeView, PreviewPrototypeViewAction};
pub use preview_source_anchor::{PreviewSourceAnchor, PreviewSourceSegment};
pub use preview_stages::{
    MAX_PREVIEW_STAGES, PreviewStageBoard,
    PreviewStageConfiguration, PreviewStageDetails, PreviewStageId, PreviewStageInfo, PreviewStageManifest, PreviewStageSet, PreviewStageSpec, PreviewStageText,
    PreviewStageLayout, PreviewStageSize, PreviewStageMode, PreviewStageSelection, PreviewStageSelectionToken, PreviewStageSnapshot,
    PreviewStageSource, PreviewStageSourceMoves, PreviewStageState, PreviewStageStatus, PreviewStageTarget, PreviewStageTemplateConsumer,
    PreviewStageFocus, PreviewStageKeyboardInput, PreviewStageKeyboardTarget,
    PreviewStagePointerDevice, PreviewStagePointerInput, PreviewStagePointerOrigin,
    PreviewStagePointerPhase, PreviewStagePointerProfile, PreviewStagePointerTarget,
    PreviewPrototypeSources,
    PreviewStageAccessibility, PreviewStageAccessibleNode, PreviewStageBreakpointClass,
    PreviewStageBreakpointClassKind, PreviewStageBreakpointGroup, PreviewStageBreakpointSetter,
    PreviewStageBreakpointTrigger, PreviewStageBreakpoints,
    PreviewStageSetterKind, PreviewStageSetterValue, PreviewStageStateSetter, PreviewStageStateSetters,
};
pub use preview_stage_editor::PreviewStageEditor;
pub use preview_stage_export::{
    capture_preview_stage_png, PreviewStageExportOptions, PreviewStageImage,
    MAX_PREVIEW_STAGE_EXPORT_BYTES, MAX_PREVIEW_STAGE_EXPORT_PIXELS,
};
pub use preview_stage_camera::{PREVIEW_STAGE_ZOOM_LEVELS, PreviewStageCamera};
pub use preview_stage_comparison::PreviewStageComparison;
pub use preview_stage_matrix::{PreviewStageMatrix, PreviewStageMatrixSize, PreviewStageSampleContent, PreviewStageStateAxis};
pub use preview_breakpoint_review::{
    BreakpointChange, BreakpointLink, BreakpointReview, BreakpointReviewField, BreakpointReviewOverride,
    BreakpointReviewRule, BreakpointStatus,
};
pub use preview_stage_matrix_editor::PreviewStageMatrixEditor;
pub use preview_stage_view::{PreviewStageAction, PreviewStageView};
pub use property_color_editor::PropertyColorEditor;
pub use property_controls::{
    PropertyComponentsEditor, PropertyComponentsKind, PropertyNumberOptions,
    PropertyNumberScrubber, property_value_data_format,
};
pub use property_inspector_view::{
    PropertyInspectorFilter, PropertyInspectorSort, PropertyInspectorView,
};
pub use property_transfer::{
    CopiedProperty, CopiedPropertyKind, PropertyClipboard, PropertyPasteChange,
    PropertyPastePreview, PropertyTransferIssue,
};
pub use property_transfer_editor::PropertyTransferEditor;
pub use preview_checks::{PreviewFinding, PreviewOverflow};
pub use preview_stage_state_options::PreviewStageStateOptions;
pub use resource_editor::{
    DefinitionCreationKind, DefinitionEditorCommand, DefinitionPreviewSettings,
    DefinitionPropertyField, DefinitionReference, ResourceDefinitionEditor,
    ResourceDefinitionModel,
};
pub use runtime::{PreviewStatus, RuntimeNode};
pub use runtime_outline::{RuntimeOutlineMode, RuntimeOutlineRow};
pub use authoring_placement::{PlacementOrigin, PlacementPlan, PlacementTarget};
mod placement_landing;
pub use placement_landing::{PlacementLanding, PlacementLandingNode};
mod canvas_snapping;
pub use canvas_snapping::{CanvasSnapAdjustment, CanvasSnapQuery};
pub use selection_layout::{LayoutMatch, LayoutReset};
pub use ferroui_designer_tools::WrapKind;
pub use session::DesignerSession;
pub use surface::{DesignGesture, DesignSurface};
pub use timeline_lane::{EasingPreview, TimelineLane};
pub use viewport::{CanvasViewport, CanvasWheelMode};
pub use workspace::shell::{NavigationPane, WorkspaceViewMode};
pub use workspace::{
    CanvasLayerChoice, CanvasSelectionSnapshot, DesignerDefinitionAsset, DesignerWorkspace,
    OutlineCommand, OutlineMode, OutlinePlacement, PreviewPrototypePlaybackInfo,
};

/// The self-contained example opened by Designer Studio and usable by hosts.
pub const STARTER_XAML: &str = include_str!("Starter.xaml");

#[cfg(test)]
mod layer_state_tests;
#[cfg(test)]
mod native_extensions_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod workspace_authoring_tests;
mod workspace_layout_helpers;
#[cfg(feature = "mcp")]
mod workspace_spacing;
mod authoring_placement;
#[cfg(test)]
mod workspace_shell_tests;
#[cfg(test)]
mod workspace_navigation_tests;
#[cfg(test)]
mod workspace_guides_tests;
#[cfg(test)]
mod workspace_navigation_file_tests;
mod workspace_tools;
mod property_transition_session;
mod property_transition_rsx;
mod rsx_behavior_authoring;

pub use layout_helper_renderer::{
    DragVisualGhost, LayoutHelperRenderState, hit_test_layout_handle, hover_layout_handle,
    render_layout_helpers, render_layout_helpers_with_state, render_manipulation_metrics,
};
pub use workspace_layout_helpers::{LayoutEditPreview, LayoutHelperSnapshot};

#[cfg(feature = "mcp")]
pub mod mcp;

#[cfg(all(test, feature = "render-smoke"))]
mod render_tests;
#[cfg(all(test, feature = "render-smoke"))]
mod packaged_asset_preview_tests;

#[cfg(test)]
mod animation_integration_tests;
#[cfg(test)]
mod animation_box_shadow_tests;
#[cfg(test)]
mod animation_effect_tests;
#[cfg(test)]
mod animation_transform_tests;
#[cfg(test)]
mod animation_transform_list_tests;
#[cfg(test)]
mod animation_gradient_tests;
#[cfg(test)]
mod native_custom_animation_tests;
