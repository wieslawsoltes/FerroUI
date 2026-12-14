//! Portable editor tools. Hosts supply measured geometry and apply checked source or view plans.
pub mod breakpoints;
mod canvas_guides;
mod canvas_guide_edit;
mod components;
pub mod component_styles;
pub mod component_palette;
mod geometry;
mod grid_tracks;
pub mod scenario;
mod layout;
mod layout_ancestor_bindings;
mod layout_attributes;
mod table_columns;
mod layout_helpers;
mod layout_wrap;
mod layout_unwrap_source;
mod layout_panel_conversion;
mod properties;
mod selection;
pub mod theme_variants;
pub mod token_handoff;

pub use canvas_guide_edit::{CanvasGuideDraft, CanvasGuideEdit, CanvasGuideUpdate};
pub use canvas_guides::{CANVAS_MIN_ZOOM, CANVAS_RULER, CanvasGuide, CanvasGuideAxis, CanvasGuideSettings, CanvasRuler, CanvasSnapPreferences, ruler_ticks};
pub use components::{
    ComponentAction, ComponentCatalog, ComponentEntry, ComponentKind, ComponentReference, ControlTemplatePart,
    ComponentResourceContext, ComponentResourceLocation, ComponentResourceResolution,
    ResourceValue, ResourceValueStep, ResourceValueTrace,
    ScopedResourceResolution, AuthoredResourceScope, scoped_resource_resolution,
    resource_move_entry, resource_move_scope, resource_move_fragment, link_resource_dictionary,
    ComponentResourceSources, IncludedResourceDocument, ItemTemplateChange, ItemTemplateDeclaration,
    ItemTemplateMember, ItemTemplateResource, ItemTemplateSlot, ItemTemplateValue, ResourceCopySources, item_template_resources,
    keyed_item_template, keyed_template, template_resources,
    component_fragment,
    component_property_attribute, component_property_elements, component_property_extractable,
    component_property_object, component_property_resource_owners,
    component_resource_expression, component_resource_location, component_resource_references,
    component_resource_resolution, declaration_container, is_component_include, is_component_template,
    plan_component_action, plan_component_action_in_context, plan_property_object,
    resolve_component_resource, resolve_component_resource_in_context, visible_component_resources,
    visible_component_resources_in_context,
};
pub use components::extraction::{DictionaryExtraction, DictionarySite, dictionary_extraction_site, plan_dictionary_extraction};
pub use components::references::theme_key as component_theme_key;
pub use geometry::{
    Affine, Alignment, Axis, Point, Rect, SnapGuide, SnapIndex, SnapResult, SnapSettings, align,
    distribute,
};
pub use grid_tracks::{
    GridTrackChange, GridTrackLengthEdit, GridTrackPlacement, MAX_GRID_TRACK_LENGTH_EDITS,
    MAX_GRID_TRACK_MOVE_LENGTH,
    grid_track_values, plan_grid_track_change, plan_grid_track_change_with_placements,
    plan_grid_track_lengths,
};
pub use layout::{
    DockSide, GridLength, GridLines, LayoutAction, LayoutAdapter, LayoutCapabilities,
    LayoutContext, LayoutRegistry, RelativeRelation, ResolvedLayout, plan_canvas_axis_translation,
};
pub use layout_attributes::{authored_layout_property_span, plan_layout_attributes};
pub use layout_panel_conversion::{
    PanelConversion, panel_conversion_property, plan_panel_conversion, supports_panel_conversion,
};
pub use table_columns::{AuthoredColumn, ColumnChange, ColumnChoice, ColumnField, ColumnFieldKind, ColumnKind, TableColumns, TableKind, nearest_table, plan_column_change, table_columns};
pub use layout_wrap::{SelectionWrap, WrapKind, plan_selection_wrap};
pub use layout_unwrap_source::{
    SelectionUnwrap, is_unwrap_layout_property, plan_selection_unwrap,
    supports_layout_unwrap_wrapper,
};
pub use layout_helpers::{
    LayoutGuide, LayoutGuideGeometry, LayoutGuideRole, LayoutHandle, LayoutHandleAction,
    LayoutHelperRequest, LayoutHelperScene, LayoutPlacement,
};
pub use properties::{
    EditorRegistry, ExpressionPolicy, PropertyComponentType, PropertyComponents, PropertyDescriptor, PropertyKind, PropertyRegistry,
    PropertyState, PropertyValueShape, ValueEditor,
};
pub use selection::{MoveGesture, Selection, SelectionMode, outermost};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolError(pub String);
impl std::fmt::Display for ToolError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}
impl std::error::Error for ToolError {}
pub type Result<T> = std::result::Result<T, ToolError>;
pub(crate) fn require(condition: bool, message: impl Into<String>) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(ToolError(message.into()))
    }
}
pub(crate) fn error(error: impl std::fmt::Display) -> ToolError {
    ToolError(error.to_string())
}

#[cfg(test)]
mod tests;
