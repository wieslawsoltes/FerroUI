use crate::document::DesignDocument;
use crate::edits::{editor_edits, module_edits, rust_name_edit};
use crate::layout_edit::LayoutSourceEdit;
use crate::protocol::{EditResult, Source};
use crate::renderer::{Presentation, Renderer, Stage};
use crate::rsx_animation;
use ferroui_designer::mcp::{
    ARRANGEMENT, ARRANGEMENT_EDIT, DesignerMcp, BEHAVIORS, BEHAVIOR_EDIT, FLOW_LAYOUT, FLOW_LAYOUT_EDIT,
    FLOW_LAYOUT_REVIEW, PANEL_CONVERSION, PANEL_CONVERSION_EDIT,
    GRID_CELL, GRID_CELL_EDIT,
    GRID_TRACK_EDIT, LAYER_AUTHORING, LAYER_AUTHORING_EDIT, LIBRARY_SCOPES,
    PROPERTY_TRANSITION_EDIT, PROPERTY_TRANSITIONS, RSX_COMMAND_EDIT, RSX_COMMANDS, RSX_STYLES,
    RSX_STYLE_EDIT, SCROLL_LAYOUT, SIZING, SIZING_EDIT, UNWRAP_SELECTION, UNWRAP_SELECTION_EDIT, grid_track_source_action,
};
use ferroui_designer_core::{NodeId, TextPatch};
use ferroui_mcp::{Permissions, UiToolProvider};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Deserialize)]
pub(crate) struct Query {
    pub(crate) frame: u64,
    pub(crate) name: String,
    pub(crate) arguments: Value,
    pub(crate) selection: Option<Vec<NodeId>>,
}

#[derive(Deserialize)]
pub(crate) struct Edit {
    #[serde(flatten)]
    document: Source,
    #[serde(flatten)]
    query: Query,
}

#[derive(Deserialize)]
pub(crate) struct RustModuleSourceCheck {
    frame: u64,
    uri: String,
    source: String,
}

pub(crate) fn verify_rust_module_source(renderer: &Renderer, check: RustModuleSourceCheck) -> Result<(), String> {
    renderer.stage(check.frame)?.authored_rsx.as_ref()
        .ok_or("Render the current Rust invocation first")?
        .require_module_source(&check.uri, &check.source)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Present {
    #[serde(flatten)]
    query: Query,
    next_frame: u64,
}

pub(crate) fn catalog() -> Value {
    let (tools, edits): (Vec<_>, Vec<_>) = DesignerMcp::session_tool_definitions()
        .into_iter()
        .partition(is_query);
    let presentations = edits.iter().cloned().filter_map(|tool| action_definition(tool, presentation_action)).collect::<Vec<_>>();
    let rsx_edits = edits.iter().filter(|tool| matches!(tool["name"].as_str(), Some("designer_program" | "designer_state" | "designer_item_template" | RSX_STYLE_EDIT | RSX_COMMAND_EDIT | BEHAVIOR_EDIT))).cloned()
        .filter_map(|tool| action_definition(tool, |name, action| rsx_animation::program_edit(name, action)
            || rsx_animation::keyframe_edit(name, action) || rsx_animation::state_edit(name, action)
            || rsx_animation::clip_placement_edit(name, action) || rust_template_edit(name, action)
            || rust_behavior_edit(name, action) || matches!(name, RSX_STYLE_EDIT | RSX_COMMAND_EDIT)))
        .collect::<Vec<_>>();
    json!({"tools":tools,"presentations":presentations,"rsxEdits":rsx_edits,
        "xamlEdits":edits.into_iter().filter(|tool| !matches!(tool["name"].as_str(), Some(RSX_STYLE_EDIT | RSX_COMMAND_EDIT)))
            .filter_map(|tool| action_definition(tool, source_action)).collect::<Vec<_>>()})
}

pub(crate) fn present(renderer: &mut Renderer, request: Present) -> Result<Presentation, String> {
    let query = request.query;
    if request.next_frame <= query.frame || !presentation_action(&query.name, query.arguments["action"].as_str()) {
        return Err("Choose a current Studio presentation action".into());
    }
    let stage = renderer.stage(query.frame)?;
    if query.name == "designer_open_style_source" && stage.authored_rsx.is_some() {
        return Err("Edit Rust-owned style builders in Rust source.".into());
    }
    let mut arguments = query.arguments;
    let revision = stage.session.borrow().document().revision();
    arguments.as_object_mut().ok_or("arguments must be an object")?
        .insert("expected_revision".into(), json!(revision));
    let provider = DesignerMcp::new(&stage.session);
    provider.validate(&query.name, &arguments)?;
    if let Some(selection) = &query.selection { select(stage, selection)?; }
    if let Some(rust) = stage.authored_rsx.as_ref().filter(|_| query.name == "designer_item_template") {
        let projection = rust.projection()?;
        let navigation = stage.sources.run(|| ferroui_designer::mcp::rust_template_navigation(
            &stage.session.borrow(), rust.source(), &projection, &arguments,
        ))?;
        let mut result = renderer.present(request.next_frame, false)?;
        result.open_rust_template = Some(navigation);
        return Ok(result);
    }
    let route_source = if query.name == "designer_state" && arguments["action"] == "preview_transition" {
        stage.authored_rsx.as_ref().and_then(|source| source.state_route_range(&arguments))
    } else { None };
    let permissions = Permissions {
        allow_property_writes: true,
        allow_input: query.name == "designer_behavior" && arguments["action"] == "preview",
    };
    let result = stage.sources.run(|| provider.call(&query.name, &arguments, permissions))?;
    let mut presentation = renderer.present(request.next_frame, query.name == "designer_layer")?;
    presentation.timeline_position = result.get("timelinePosition").cloned();
    presentation.timeline_targets = result.get("timelineTargets").cloned();
    presentation.transition_position = result.get("transitionPosition").cloned();
    presentation.open_definition = result.get("openDefinition").cloned();
    presentation.return_to_consumer = result["returnToConsumer"].as_str().map(str::to_owned);
    if let (Some(position), Some(range)) = (&mut presentation.transition_position, route_source) {
        position["sourceRange"] = json!(range);
    }
    Ok(presentation)
}

fn presentation_action(tool: &str, action: Option<&str>) -> bool {
    match tool {
        "designer_program" => matches!(
            action,
            Some("preview" | "preview_targets" | "scrub" | "scrub_all" | "play_program" | "play_range" | "advance_program" | "pause_program" | "stop_program" | "play_all")
        ),
        "designer_state" => matches!(action, Some("preview" | "preview_transition" | "advance_preview" | "clear_preview")),
        "designer_behavior" => matches!(action, Some("preview" | "clear_preview")),
        "designer_definition" => matches!(action, Some("enter" | "enter_included_template" | "exit")),
        "designer_item_template" => action == Some("preview"),
        "designer_open_style_source" => action.is_none(),
        "designer_design_data_edit" => matches!(action, Some("enabled" | "fixture")),
        "designer_layer" => action.is_some(),
        _ => false,
    }
}

fn rust_behavior_edit(tool: &str, action: Option<&str>) -> bool {
    tool == BEHAVIOR_EDIT && matches!(action, Some(
        "upsert" | "remove" | "set_trigger" | "append_action" | "set_action" | "move_action" | "remove_action"
    ))
}

fn is_query(tool: &Value) -> bool {
    tool["annotations"]["readOnlyHint"] == true
        && !matches!(
            tool["name"].as_str(),
            Some("designer_document" | "designer_collaboration_state" | "designer_rsx_views")
        )
}

pub(crate) fn query(stage: &Stage, query: &Query) -> Result<Value, String> {
    if !DesignerMcp::session_tool_definitions()
        .iter()
        .any(|definition| definition["name"] == query.name && is_query(definition))
    {
        return Err(
            "Use the corresponding editor action or the attached Designer Studio MCP server".into(),
        );
    }
    let needs_selection = match query.name.as_str() {
        "designer_style_catalog" => query.arguments.get("target").is_none(),
        "designer_style_definition" | "designer_style_source" | "designer_style_resources" | "designer_palette"
        | "designer_item_templates" | "designer_marquee" | "designer_layer_navigation" | GRID_CELL
        | RSX_STYLES | RSX_COMMANDS | LIBRARY_SCOPES | SIZING | FLOW_LAYOUT | FLOW_LAYOUT_REVIEW | SCROLL_LAYOUT | ARRANGEMENT | UNWRAP_SELECTION | PANEL_CONVERSION | LAYER_AUTHORING => false,
        _ => true,
    };
    // Independent queries can run while another view holds a selection-based
    // plan. Leave its selection in place.
    if let (true, Some(selection)) = (needs_selection, &query.selection) {
        select(stage, selection)?;
    }
    if query.name == "designer_preview_checks" {
        return crate::preview_checks::query(stage, &query.arguments);
    }
    if query.name == ARRANGEMENT {
        let selection = query.selection.as_deref().ok_or("Select controls from the accepted design frame")?;
        validate_selection(&stage.session.borrow(), selection)?;
        let projection = stage.authored_rsx.as_ref().map(crate::rsx_animation::AuthoredRsxFrame::projection).transpose()?;
        let rust = stage.authored_rsx.as_ref().zip(projection.as_ref()).map(|(frame, projection)| (frame.source(), projection));
        return stage.sources.run(|| stage.studio.arrangement_query(&query.arguments, selection, rust));
    }
    if let Some(rust) = stage.authored_rsx.as_ref().filter(|_| query.name == GRID_CELL) {
        let projection = rust.projection()?;
        return stage.sources.run(|| stage.studio.grid_cell_rust_query(&query.arguments, &projection));
    }
    if let Some(rust) = stage.authored_rsx.as_ref().filter(|_| query.name == SIZING) {
        let projection = rust.projection()?;
        return stage.sources.run(|| stage.studio.sizing_rust_query(&query.arguments, rust.source(), &projection));
    }
    if let Some(rust) = stage.authored_rsx.as_ref().filter(|_| query.name == FLOW_LAYOUT) {
        let projection = rust.projection()?;
        return stage.sources.run(|| stage.studio.flow_layout_rust_query(&query.arguments, rust.source(), &projection));
    }
    if query.name == FLOW_LAYOUT_REVIEW {
        let projection = stage.authored_rsx.as_ref()
            .map(crate::rsx_animation::AuthoredRsxFrame::projection).transpose()?;
        let rust = stage.authored_rsx.as_ref().zip(projection.as_ref())
            .map(|(frame, projection)| (frame.source(), projection));
        return stage.sources.run(|| stage.studio.flow_layout_review_query(&query.arguments, rust));
    }
    if let Some(rust) = stage.authored_rsx.as_ref().filter(|_| query.name == BEHAVIORS) {
        stage.studio.validate(&query.name, &query.arguments)?;
        return stage.sources.run(|| ferroui_designer::mcp::rust_behavior_report(
            &stage.session.borrow(), rust.source(), &rust.projection()?, &query.arguments,
        ));
    }
    if let Some(rust) = stage.authored_rsx.as_ref().filter(|_| query.name == PROPERTY_TRANSITIONS) {
        stage.studio.validate(&query.name, &query.arguments)?;
        let projection = rust.projection()?;
        return stage.sources.run(|| ferroui_designer::mcp::rust_property_transition_report(
            &stage.session.borrow(), rust.source(), &projection, &query.arguments,
        ));
    }
    if query.name == RSX_STYLES {
        stage.studio.validate(&query.name, &query.arguments)?;
        let rust = stage.authored_rsx.as_ref().ok_or("Open an authored RSX view")?;
        let node = query.arguments["node"].as_u64().and_then(|node| usize::try_from(node).ok());
        return ferroui_designer::rust_style_report(rust.source(), &rust.projection()?, node);
    }
    if query.name == RSX_COMMANDS {
        stage.studio.validate(&query.name, &query.arguments)?;
        let rust = stage.authored_rsx.as_ref().ok_or("Open an authored RSX view")?;
        return ferroui_designer::mcp::rust_command_report(
            &stage.session.borrow(), rust.source(), &rust.projection()?, &query.arguments,
        );
    }
    if let Some(rust) = stage.authored_rsx.as_ref().filter(|_| query.name == LIBRARY_SCOPES) {
        stage.studio.validate(&query.name, &query.arguments)?;
        return ferroui_designer::mcp::rust_library_scopes_report(
            &stage.session.borrow(), rust.source(), &rust.projection()?,
        );
    }
    if let Some(rust) = stage.authored_rsx.as_ref().filter(|_| query.name == "designer_property_trace") {
        stage.studio.validate(&query.name, &query.arguments)?;
        let project = rust.projection()?;
        let (_, map) = project.mapped_markup();
        return stage.sources.run(|| ferroui_designer::mcp::property_trace_report(
            &stage.session.borrow(), &query.arguments, Some((rust.source(), &map)),
        ));
    }
    if let Some(rust) = stage.authored_rsx.as_ref().filter(|_| query.name == "designer_columns") {
        stage.studio.validate(&query.name, &query.arguments)?;
        let node = query.arguments["node"].as_u64().ok_or("Select an authored table")?;
        let projection = rust.projection()?;
        return stage.sources.run(|| ferroui_designer::mcp::columns_report(
            &stage.session.borrow(), node, Some((rust.source(), &projection)),
        ));
    }
    if let Some(rust) = stage.authored_rsx.as_ref().filter(|_| query.name == "designer_item_templates") {
        stage.studio.validate(&query.name, &query.arguments)?;
        let projection = rust.projection()?;
        return stage.sources.run(|| ferroui_designer::mcp::rust_template_report(
            &stage.session.borrow(), rust.source(), &projection, &query.arguments,
        ));
    }
    if stage.authored_rsx.is_some() && matches!(query.name.as_str(),
        "designer_style_catalog" | "designer_style_definition" | "designer_style_source" | "designer_style_resources" | "designer_palette")
    {
        return Err("Edit Rust-owned style builders in Rust source".into());
    }
    if query.name == "designer_wrap_selection" {
        let rsx = stage.authored_rsx.as_ref().map(crate::rsx_animation::AuthoredRsxFrame::projection).transpose()?;
        return stage.sources.run(|| stage.studio.wrap_query(&query.arguments, rsx));
    }
    if query.name == UNWRAP_SELECTION {
        let selection = query.selection.as_deref().ok_or("Select a container from the accepted design frame")?;
        validate_selection(&stage.session.borrow(), selection)?;
        let rsx = stage.authored_rsx.as_ref()
            .map(crate::rsx_animation::AuthoredRsxFrame::projection).transpose()?;
        return stage.sources.run(|| stage.studio.unwrap_query(&query.arguments, selection, rsx));
    }
    if query.name == PANEL_CONVERSION {
        let rsx = stage.authored_rsx.as_ref()
            .map(crate::rsx_animation::AuthoredRsxFrame::projection).transpose()?;
        return stage.sources.run(|| stage.studio.panel_conversion_query(&query.arguments, rsx.as_ref()));
    }
    if query.name == LAYER_AUTHORING {
        let selection = query.selection.as_deref().ok_or("Select authored layers from the accepted design frame")?;
        validate_selection(&stage.session.borrow(), selection)?;
        let rsx = stage.authored_rsx.as_ref()
            .map(crate::rsx_animation::AuthoredRsxFrame::projection).transpose()?;
        return stage.sources.run(|| stage.studio.layer_authoring_query(&query.arguments, selection, rsx.as_ref()));
    }
    if let Some(rsx) = stage.authored_rsx.as_ref().filter(|_| query.name == "designer_keyframe_draft") {
        rsx.validate_keyframe_draft(&stage.session.borrow(), &query.arguments)?;
    }
    let mut result = stage.sources.run(|| stage.studio.call(&query.name, &query.arguments, Permissions::default()))?;
    if let Some(owners) = &stage.rsx_spacing {
        owners.check_query(&query.name, &mut result)?;
    }
    if let Some(rsx) = stage.authored_rsx.as_ref().filter(|_| query.name == "designer_programs") {
        rsx.annotate_programs(&mut result);
    }
    if let Some(rsx) = stage.authored_rsx.as_ref().filter(|_| query.name == "designer_states") {
        rsx.annotate_states(&mut result, query.arguments["owner"].as_u64());
        if let Some(source) = query.arguments["event_source"].as_u64() {
            result["stateTriggers"] = json!(rsx.state_trigger_report(source)?);
        }
    }
    Ok(result)
}

pub(crate) fn edit(renderer: &mut Renderer, request: Edit, projects: &crate::projects::Projects) -> Result<EditResult, String> {
    let query = request.query;
    let stage = renderer.stage(query.frame)?;
    // Source validation and patch translation can outlive the retired frame.
    let modules = stage.rust_modules(&request.document);
    let mut design = DesignDocument::parse_with_rust_modules(
        &request.document,
        projects.source(&request.document)?,
        modules.as_deref(),
    )?;
    let action = query.arguments["action"].as_str();
    let template_extraction = query.name == "designer_item_template" && action == Some("extract_resource");
    let rust_keyframe = design.rsx.is_some() && rsx_animation::keyframe_edit(&query.name, action);
    let rust_program = design.rsx.is_some() && rsx_animation::program_edit(&query.name, action);
    let rust_state = design.rsx.is_some() && rsx_animation::state_edit(&query.name, action);
    let rust_placement = design.rsx.is_some() && rsx_animation::clip_placement_edit(&query.name, action);
    let rust_columns = design.rsx.is_some() && query.name == "designer_columns_edit";
    let rust_style = design.rsx.is_some() && query.name == RSX_STYLE_EDIT;
    let rust_command = design.rsx.is_some() && query.name == RSX_COMMAND_EDIT;
    let rust_transitions = design.rsx.is_some() && query.name == PROPERTY_TRANSITION_EDIT;
    let rust_behavior = design.rsx.is_some() && rust_behavior_edit(&query.name, action);
    let rust_template = design.rsx.is_some() && rust_template_edit(&query.name, action);
    let rust_property = design.rsx.is_some() && query.name == "designer_property";
    let spacing = query.name == "designer_spacing_edit";
    let wrapping = query.name == "designer_wrap_selection_edit";
    let unwrapping = query.name == UNWRAP_SELECTION_EDIT;
    let converting_panel = query.name == PANEL_CONVERSION_EDIT;
    let grid_cell = query.name == GRID_CELL_EDIT;
    let grid_tracks = query.name == GRID_TRACK_EDIT && grid_track_source_action(action);
    let sizing = query.name == SIZING_EDIT;
    let flow = query.name == FLOW_LAYOUT_EDIT;
    let arrangement = query.name == ARRANGEMENT_EDIT;
    let layer_authoring = query.name == LAYER_AUTHORING_EDIT;
    if design.rsx.is_some()
        && !rust_keyframe
        && !rust_program
        && !rust_state
        && !rust_placement
        && !rust_property
        && !rust_columns
        && !rust_style
        && !rust_command
        && !rust_transitions
        && !rust_behavior
        && !rust_template
        && !spacing
        && !wrapping
        && !unwrapping
        && !converting_panel
        && !grid_cell
        && !sizing
        && !flow
        && !arrangement
        && !layer_authoring
        && (!matches!(query.name.as_str(), "designer_selection_layout_edit" | GRID_TRACK_EDIT)
            || !design.editable_structure())
    {
        return Err("This Studio operation requires XAML or a fully mapped RSX layout.".into());
    }
    if let Some(rsx) = &stage.authored_rsx {
        rsx.require_source(&design)?;
    }
    if !rust_state && !source_action(&query.name, query.arguments["action"].as_str()) {
        return Err("Choose a source edit from the Studio authoring catalog".into());
    }
    let mut arguments = query.arguments;
    let properties = arguments
        .as_object_mut()
        .ok_or("arguments must be an object")?;
    {
        let session = stage.session.borrow();
        if stage.project != request.document.project
            || session.document_uri() != request.document.uri
            || session.document().source() != design.xaml.source()
        {
            return Err("The rendered design does not match the current source".into());
        }
        properties.insert(
            "expected_revision".into(),
            json!(session.document().revision()),
        );
    }
    if template_extraction {
        let (basis, patches) = stage.sources.run(|| stage.studio.prepare_template_extraction(&arguments))?;
        return crate::layer_edits::xaml(&design, &basis, patches);
    }
    stage.studio.validate(&query.name, &arguments)?;
    if grid_cell || grid_tracks || sizing || flow || arrangement || layer_authoring {
        let selection = if grid_cell || sizing {
            vec![arguments["node"].as_u64().ok_or("Choose an authored control")?]
        } else if arrangement || layer_authoring {
            query.selection.ok_or("Select controls from the accepted design frame")?
        } else {
            query.selection.unwrap_or_else(|| stage.session.borrow().selection().to_vec())
        };
        validate_selection(&stage.session.borrow(), &selection)?;
        let edit = if grid_cell { LayoutSourceEdit::GridCell }
            else if grid_tracks { LayoutSourceEdit::GridTracks }
            else if sizing { LayoutSourceEdit::Sizing }
            else if arrangement { LayoutSourceEdit::Arrangement }
            else if layer_authoring { LayoutSourceEdit::LayerAuthoring }
            else { LayoutSourceEdit::Flow };
        return stage.sources.run(|| edit.prepare(stage, &design, &arguments, &selection));
    }
    if unwrapping {
        let selection = query.selection.as_deref().ok_or("Select a container from the accepted design frame")?;
        validate_selection(&stage.session.borrow(), selection)?;
        return crate::structural_layout_edit::unwrap(stage, &mut design, &arguments, selection);
    }
    if converting_panel {
        return crate::structural_layout_edit::panel_conversion(stage, &design, &arguments);
    }
    if let Some(selection) = &query.selection {
        select(stage, selection)?;
    }
    if spacing {
        return crate::spacing::source_edit(stage, &design, &arguments);
    }
    if rust_columns || rust_template || rust_style || rust_command || rust_transitions || rust_behavior {
        let projection = design.rsx.as_ref().ok_or("Open the current RSX invocation")?;
        let (patches, selection) = {
            let session = stage.session.borrow();
            let (patches, uri) = if rust_style {
                let plan = stage.sources.run(|| ferroui_designer::mcp::rust_style_source_plan(&session, projection, &arguments))?;
                (plan.patches, plan.source_uri)
            } else if rust_columns {
                let plan = stage.sources.run(|| ferroui_designer::mcp::rust_column_declaration_plan(
                    &session, design.source, projection, &arguments))?;
                (plan.patches, plan.source.uri)
            } else if rust_command {
                let patches = ferroui_designer::mcp::rust_command_source_plan(
                    &session, design.source, projection, &arguments,
                )?;
                (patches, None)
            } else if rust_behavior {
                let patches = stage.sources.run(|| ferroui_designer::mcp::rust_behavior_source_plan(
                    &session, projection, &arguments,
                ))?;
                (patches, None)
            } else if rust_transitions {
                let patches = stage.sources.run(|| ferroui_designer::mcp::rust_property_transition_source_plan(
                    &session, projection, &arguments,
                ))?;
                (patches, None)
            } else {
                let plan = stage.sources.run(|| ferroui_designer::mcp::rust_template_declaration_plan(
                    &session, design.source, projection, &arguments))?;
                (plan.patches, plan.source.uri)
            };
            if let Some(uri) = uri {
                let source = stage.authored_rsx.as_ref().and_then(|rust| rust.module_source(&uri))
                    .ok_or("The supplying Rust module is outside the accepted frame")?;
                return module_edits(uri, source, patches);
            }
            let selection = crate::edit_selection::rsx_control_ranges(&design, &patches, session.selection())?;
            (patches, selection)
        };
        let mut result = editor_edits(&design, patches)?;
        if !result.edits.is_empty() {
            result.retained_selection = selection;
            renderer.stage.take();
        }
        return Ok(result);
    }
    if rust_property {
        let nodes: Vec<NodeId> = serde_json::from_value(arguments["nodes"].clone())
            .map_err(|error| error.to_string())?;
        let name = arguments["property"].as_str().ok_or("Choose an authored property")?;
        let value = match arguments["action"].as_str() {
            Some("reset") => None,
            Some("set") if name == "Name" => Some(arguments["value"].as_str()
                .ok_or("Enter a text control name")?.to_owned()),
            Some("set") => Some(ferroui_designer::mcp::property_value(&arguments)?),
            _ => return Err("Choose set or reset for the property".into()),
        };
        let edit = if name == "Name" {
            rust_name_edit(&design, &nodes, value.as_deref())?
        } else {
            let projection = design.rsx.as_ref().ok_or("Open the current RSX invocation")?;
            let indices = nodes.iter().map(|&id| design.rsx_node(id).map(|(index, _)| index)
                .ok_or("The selected control has no Rust source mapping")).collect::<Result<Vec<_>, _>>()?;
            let patches = projection.edit_properties(&indices, name, value.as_deref())?;
            let selection = crate::edit_selection::rsx_control_ranges(&design, &patches, &nodes)?;
            let mut edit = editor_edits(&design, patches)?;
            edit.retained_selection = selection;
            edit
        };
        if !edit.edits.is_empty() {
            renderer.stage.take();
        }
        return Ok(edit);
    }
    if query.name == "designer_property" && arguments["action"] == "set" {
        let nodes: Vec<NodeId> = serde_json::from_value(arguments["nodes"].clone())
            .map_err(|error| error.to_string())?;
        let name = arguments["property"].as_str().ok_or("Choose an authored property")?;
        let value = ferroui_designer::mcp::property_value(&arguments)?;
        for id in nodes {
            let node = design.xaml.ast().node(id).ok_or("The selected control changed")?;
            crate::property_fields::validate_property_components(&design, node, name, &value)?;
        }
    }
    if wrapping {
        use ferroui_designer::WrapSourceChange;
        let block = design.rsx.as_ref().map(|rsx| design.range(rsx.invocation)).transpose()?;
        let plan = stage.sources.run(|| stage.studio.prepare_wrap_edit(&arguments, design.rsx.take()))?;
        let edited = match &plan.change {
            WrapSourceChange::Xaml(_) => plan.basis.source(),
            WrapSourceChange::Rust(edit) => &edit.authored_source,
        };
        let range = ferroui_designer_language::LineIndex::new(edited).range(plan.wrapper).map_err(|error| error.to_string())?;
        let mut result = match plan.change {
            WrapSourceChange::Xaml(patches) => crate::layer_edits::xaml(&design, &plan.basis, patches)?,
            WrapSourceChange::Rust(edit) => crate::layer_edits::rust_in_block(&design, edit, block.ok_or("Open the current RSX view")?)?,
        };
        result.retained_selection = vec![range];
        return Ok(result);
    }
    if rust_state || rust_keyframe || rust_program || rust_placement {
        let rsx = stage.authored_rsx.as_ref().ok_or("Render the current Rust view before editing motion")?;
        let (patches, pose, program_key, keys, retained_selection) = {
            let session = stage.session.borrow();
            let (patches, pose, program_key, keys) = if rust_state {
                (rsx_animation::state_patches(&design, &arguments)?, None, None, None)
            } else if rust_placement {
                (rsx_animation::clip_placement_patches(&design, &session, &arguments)?, None, None, None)
            } else if rust_program {
                let plan = stage.sources.run(|| rsx_animation::program_patches(&design, &arguments))?;
                (plan.patches, None, plan.selected_key, None)
            } else {
                let plan = stage.sources.run(|| rsx.keyframe_patches(&session, &arguments))?;
                (plan.patches, plan.pose, None, plan.keys)
            };
            let ranges = crate::edit_selection::rsx_control_ranges(&design, &patches, session.selection())?;
            (patches, pose, program_key, keys, ranges)
        };
        let mut result = editor_edits(&design, patches)?;
        if !result.edits.is_empty() {
            result.timeline_pose = pose;
            result.timeline_program_key = program_key;
            result.timeline_keys = keys;
            result.retained_selection = retained_selection;
            renderer.stage.take();
        }
        return Ok(result);
    }
    // Retire the frame before touching the native session. VS Code owns the undo
    // transaction and renders a new frame from its buffer even on rejection.
    let stage = renderer.take_stage().expect("frame checked above");
    let operation = stage.sources.run(|| stage.studio.call(
        &query.name,
        &arguments,
        Permissions {
            allow_property_writes: true,
            ..Default::default()
        },
    ))?;
    let session = stage.session.borrow();
    let source = session.document().source();
    let patches = if let Some(projection) = &design.rsx {
        projection.apply_xaml(source)?
    } else {
        TextPatch::between(design.source, source)
            .into_iter()
            .collect()
    };
    let recorded = matches!(query.name.as_str(), "designer_record_property" | "designer_record_geometry")
        || query.name == "designer_program" && arguments["action"] == "record_keyframe";
    let retained_selection = if recorded {
        session.selection().iter().filter_map(|&node| crate::edit_selection::authored_range(
            &design, session.document(), &patches, node)).collect()
    } else { Vec::new() };
    let mut edit = if design.rsx.is_none() {
        crate::layer_edits::xaml(&design, session.document(), patches)?
    } else {
        editor_edits(&design, patches)?
    };
    if recorded { edit.timeline_pose = session.timeline_preview_pose(); }
    if query.name == "designer_program" {
        edit.timeline_keys = operation.get("keyframes")
            .filter(|keys| !keys.is_null())
            .map(|keys| serde_json::from_value(keys.clone()).map_err(|error| error.to_string()))
            .transpose()?;
    }
    edit.retained_selection = retained_selection;
    Ok(edit)
}

fn select(stage: &Stage, selection: &[NodeId]) -> Result<(), String> {
    let mut session = stage.session.borrow_mut();
    validate_selection(&session, selection)?;
    if session.selection() != selection {
        session.select(selection.iter().copied());
    }
    Ok(())
}

fn validate_selection(session: &ferroui_designer::DesignerSession, selection: &[NodeId]) -> Result<(), String> {
    let mut distinct = BTreeSet::new();
    if selection.len() > 128
        || selection.iter().any(|&id| {
            !distinct.insert(id)
                || !session
                    .document()
                    .ast()
                    .node(id)
                    .is_some_and(|node| node.is_element())
        })
    {
        return Err("Select up to 128 distinct authored nodes from the current frame".into());
    }
    Ok(())
}

fn rust_template_edit(tool: &str, action: Option<&str>) -> bool {
    tool == "designer_item_template" && matches!(action, Some("create_inline" | "reset"))
}

fn source_action(tool: &str, action: Option<&str>) -> bool {
    match tool {
        "designer_program" => matches!(
            action,
            Some("create" | "rename" | "duplicate" | "remove" | "selector" | "source" | "update" | "update_timing" | "place_clips" |
                "upsert_keyframe" | "record_keyframe" | "remove_keyframe" | "move_keyframes" | "scale_keyframes" |
                "mirror_keyframes" | "paste_keyframes" | "duplicate_keyframes" | "remove_keyframes")
        ),
        "designer_state" => matches!(action, Some("upsert" | "remove")),
        "designer_behavior" => matches!(action, Some(
            "upsert" | "remove" | "source" | "set_trigger" | "append_action" | "set_action" | "move_action" | "remove_action"
        )),
        PROPERTY_TRANSITION_EDIT => matches!(action, Some("timing" | "add" | "retarget" | "move" | "remove")),
        "designer_design_data_edit" => {
            matches!(action, Some("set_value" | "set_object" | "sample_items"))
        }
        "designer_item_template" => matches!(action, Some("create_inline" | "copy_inline" | "reset" | "assign_resource" | "assign_included_resource" | "extract_resource")),
        // All actions for these schemas are source-backed.
        "designer_component"
        | "designer_style_edit"
        | RSX_STYLE_EDIT
        | RSX_COMMAND_EDIT
        | "designer_palette_edit"
        | "designer_property"
        | "designer_record_property"
        | "designer_record_geometry"
        | "designer_binding_edit"
        | GRID_TRACK_EDIT
        | GRID_CELL_EDIT
        | SIZING_EDIT
        | FLOW_LAYOUT_EDIT
        | ARRANGEMENT_EDIT
        | LAYER_AUTHORING_EDIT
        | "designer_columns_edit"
        | "designer_spacing_edit"
        | "designer_wrap_selection_edit"
        | UNWRAP_SELECTION_EDIT
        | PANEL_CONVERSION_EDIT
        | "designer_set_event"
        | "designer_focus_edit"
        | "designer_selection_layout_edit"
        | "designer_property_transfer_edit" => true,
        _ => false,
    }
}

fn action_definition(mut tool: Value, allowed: impl Fn(&str, Option<&str>) -> bool) -> Option<Value> {
    let name = tool["name"].as_str()?.to_owned();
    let schema = &mut tool["inputSchema"];
    if let Some(actions) = schema.get_mut("oneOf").and_then(Value::as_array_mut) {
        actions.retain(|action| {
            allowed(&name, action["properties"]["action"]["const"].as_str())
        });
        if actions.is_empty() {
            return None;
        }
        let (names, keys): (Vec<_>, BTreeSet<_>) = (
            actions
                .iter()
                .map(|action| action["properties"]["action"]["const"].clone())
                .collect(),
            actions
                .iter()
                .filter_map(|action| action["properties"].as_object())
                .flat_map(|properties| properties.keys().cloned())
                .collect(),
        );
        actions.iter_mut().for_each(hide_native_revision);
        if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
            properties.retain(|key, _| keys.contains(key));
        }
        schema["properties"]["action"]["enum"] = json!(names);
    } else if !allowed(&name, None) {
        return None;
    }
    hide_native_revision(schema);
    Some(tool)
}

fn hide_native_revision(schema: &mut Value) {
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.retain(|key| key != "expected_revision");
    }
    if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        properties.remove("expected_revision");
    }
}

#[cfg(test)]
mod tests {
    use super::{action_definition, hide_native_revision};
    use serde_json::json;

    #[test]
    fn hide_native_revision_handles_missing_schema_sections() {
        let mut minimal = json!({});
        hide_native_revision(&mut minimal);
        assert_eq!(minimal, json!({}));

        let mut schema = json!({
            "required": ["expected_revision", "node"],
            "properties": { "expected_revision": { "type": "integer" }, "node": { "type": "integer" } }
        });
        hide_native_revision(&mut schema);
        assert_eq!(schema["required"], json!(["node"]));
        assert!(schema["properties"].get("expected_revision").is_none());
    }

    #[test]
    fn action_definition_handles_sparse_one_of_entries() {
        let tool = json!({
            "name": "designer_test",
            "inputSchema": {
                "oneOf": [
                    { "properties": { "action": { "const": "inspect" }, "expected_revision": { "type": "integer" } } },
                    { "properties": { "action": { "const": "blocked" } } }
                ],
                "properties": {
                    "action": { "type": "string" },
                    "expected_revision": { "type": "integer" },
                    "unused": { "type": "string" }
                }
            }
        });
        let filtered = action_definition(tool, |_, action| action == Some("inspect")).unwrap();
        assert_eq!(filtered["inputSchema"]["properties"]["action"]["enum"], json!(["inspect"]));
        assert!(filtered["inputSchema"]["properties"].get("expected_revision").is_none());
        assert!(filtered["inputSchema"]["properties"].get("unused").is_none());
    }
}
