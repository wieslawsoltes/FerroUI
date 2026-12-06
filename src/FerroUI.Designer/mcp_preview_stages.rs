//! Workspace-local preview automation with exact source/board optimistic guards.
use super::schema as s;
use super::{decode, integer, text, Permissions};
use crate::{
    DesignerWorkspace, PREVIEW_STAGE_ZOOM_LEVELS, PreviewEnvironment, PreviewStageSpec,
    PreviewStageSet, PreviewStageMode, PreviewTheme,
};
use base64::Engine;
use ferroui_inspect::TreeKind;
use serde_json::{json, Value};
use std::rc::Rc;

#[path = "mcp_stage_breakpoints.rs"]
mod breakpoints;

pub(super) fn handles(name: &str) -> bool {
    breakpoints::handles(name) || matches!(
        name,
        "designer_preview_stages"
            | "designer_preview_stage"
            | "designer_preview_matrix"
            | "designer_preview_image"
            | "designer_preview_stage_checks"
            | "designer_preview_stage_source_compare"
            | "designer_preview_stage_layout_compare"
            | "designer_preview_stage_states"
            | "designer_preview_stage_fixtures"
            | "designer_preview_stage_input"
            | "designer_preview_stage_pointer"
    )
}

fn bounded_string(maximum: usize) -> Value {
    json!({"type":"string","maxLength":maximum})
}

fn environment_schema() -> Value {
    let dimension = json!({"type":"number","minimum":1,"maximum":16384});
    s::object(
        json!({"width":dimension,"height":dimension,"theme":{"enum":["light","dark","inherit","high_contrast"]},
        "flow_direction":{"enum":["inherit","left_to_right","right_to_left"]}}),
        &["width", "height", "theme", "flow_direction"],
    )
}

pub(super) fn anchor_schema() -> Value {
    let segment = s::object(
        json!({"namespace":bounded_string(4096),"type_name":bounded_string(512),
        "name":s::nullable(bounded_string(512)),"key":s::nullable(bounded_string(512))}),
        &["namespace", "type_name", "name", "key"],
    );
    s::object(json!({"path":s::array(segment,128)}), &["path"])
}

fn configuration_schema() -> Value {
    let anchor = anchor_schema();
    let options = s::object(
        json!({"target_type":s::nullable(bounded_string(512)),"sample_content":bounded_string(65536),
        "sample_content_override":{"type":"boolean"},
        "width":{"type":"number","minimum":1,"maximum":8192},"height":{"type":"number","minimum":1,"maximum":8192}}),
        &["target_type", "sample_content", "width", "height"],
    );
    let consumer = json!({"oneOf":[
        s::object(json!({"kind":{"const":"assigned"},"owner":anchor,"property":bounded_string(128)}),
            &["kind","owner","property"]),
        s::object(json!({"kind":{"const":"included"},"source_uri":bounded_string(8192),
            "owner":anchor,"property":bounded_string(128),"key":s::nullable(bounded_string(512))}),
            &["kind","source_uri","owner","property"])
    ]});
    let target = json!({"oneOf":[s::object(json!({"kind":{"const":"document"}}), &["kind"]),
        s::object(json!({"kind":{"const":"definition"},"anchor":anchor,"options":options,"consumer":consumer}),
            &["kind", "anchor", "options"])]});
    let state = s::object(
        json!({"owner":anchor,"group":bounded_string(256),"state":bounded_string(256)}),
        &["owner", "group", "state"],
    );
    s::object(
        json!({"name":bounded_string(128),"source_uri":bounded_string(8192),"target":target,
        "environment":environment_schema(),"layout":{"enum":["fixed","size_that_fits","fixed_width","fixed_height"]},"design_time_data":{"type":"boolean"},
        "text":s::object(json!({"locale":s::nullable(bounded_string(128)),
            "scale_percent":{"type":"integer","minimum":50,"maximum":300}}), &[]),
        "pointer_input":{"enum":["automatic","touch","pen"]},
        "design_fixture":s::nullable(bounded_string(128)),"states":s::array(state,32),
        "pinned":{"type":"boolean"},"auto_update":{"type":"boolean"},"mode":{"enum":["select","live"]}}),
        &[
            "name",
            "source_uri",
            "target",
            "environment",
            "design_time_data",
            "states",
            "pinned",
            "auto_update",
            "mode",
        ],
    )
}

fn matrix_schema() -> Value {
    let dimension = json!({"type":"number","minimum":1,"maximum":16384});
    let sample_dimension = json!({"type":"number","minimum":1,"maximum":8192});
    s::object(
        json!({
            "sizes":s::array(s::object(json!({"name":bounded_string(64),"width":dimension,"height":dimension}), &["name","width","height"]),16),
            "sample_sizes":s::array(s::object(json!({"name":bounded_string(64),"width":sample_dimension,"height":sample_dimension}), &["name","width","height"]),16),
            "sample_contents":s::array(s::object(json!({"name":bounded_string(64),"content":bounded_string(65536)}), &["name","content"]),16),
            "themes":s::array(json!({"enum":["light","dark","inherit","high_contrast"]}),4),
            "directions":s::array(json!({"enum":["inherit","left_to_right","right_to_left"]}),3),
            "design_time_data":s::array(json!({"type":"boolean"}),2),
            "design_fixtures":s::array(bounded_string(128),16),
            "state_groups":s::array(s::object(json!({"owner":anchor_schema(),"group":bounded_string(256),"states":s::array(bounded_string(256),16)}), &["owner","group","states"]),32)
        }),
        &[],
    )
}

pub(super) fn pointer_schema() -> Value {
    let axis = json!({"type":"number","minimum":-1024,"maximum":1024});
    let tilt = json!({"type":"number","minimum":-90,"maximum":90});
    s::object(json!({
        "contact":{"type":"integer","minimum":0,"maximum":4294967295_u64},
        "phase":{"enum":["down","move","up","cancel"]}, "device":{"enum":["mouse","touch","pen"]},
        "x":axis,"y":axis,"pressure":{"type":"number","minimum":0,"maximum":1},
        "tiltX":tilt,"tiltY":tilt,"twist":{"type":"number","minimum":0,"exclusiveMaximum":360}
    }), &["contact","phase","device","x","y"])
}

pub(super) fn keyboard_schema() -> Value {
    json!({"oneOf":[
        s::object(json!({"kind":{"const":"focus"}}), &["kind"]),
        s::object(json!({"kind":{"const":"key"},"key":bounded_string(64)}), &["kind","key"]),
        s::object(json!({"kind":{"const":"text"},"text":bounded_string(8192)}), &["kind","text"])
    ]})
}

fn manifest_schema() -> Value {
    s::object(
        json!({"version":{"enum":[1,2,3,4]},"stages":s::array(configuration_schema(),crate::MAX_PREVIEW_STAGES),
        "active":s::nullable(json!({"type":"integer","minimum":0,"maximum":15})),
        "prototype":super::prototype::graph_schema(true),
        "prototype_transitions":super::prototype::transitions_schema()}),
        &["version", "stages", "active"],
    )
}

fn action(name: &str, mut properties: Value, required: &[&str]) -> Value {
    properties["expected_model"] = bounded_string(16);
    let mut required = required.to_vec();
    required.push("expected_model");
    s::action(name, properties, &required, false)
}

pub(super) fn tools() -> Vec<Value> {
    let mut edit = s::actions(
        "designer_preview_stage",
        "Configure workspace-local native preview stages using the model from designer_preview_stages. Sources must already be open. Live preview changes require allow_input as well as allow_property_writes. Focus and select activate the owning document and definition. Restore accepts a versioned manifest. Camera sets display zoom and scroll for a mounted stage using its current epoch and the reported zoom levels.",
        vec![
            action(
                "add",
                json!({"configuration":configuration_schema()}),
                &["configuration"],
            ),
            action(
                "update",
                json!({"stage":s::id(),"configuration":configuration_schema()}),
                &["stage", "configuration"],
            ),
            action("duplicate", json!({"stage":s::id()}), &["stage"]),
            action("remove", json!({"stage":s::id()}), &["stage"]),
            action(
                "move",
                json!({"stage":s::id(),"index":{"type":"integer","minimum":0,"maximum":15}}),
                &["stage", "index"],
            ),
            action(
                "pause",
                json!({"stage":s::id(),"paused":{"type":"boolean"}}),
                &["stage", "paused"],
            ),
            action("refresh", json!({"stage":s::id()}), &["stage"]),
            action("camera", json!({"stage":s::id(),"expected_epoch":s::id(),"camera":s::object(json!({
                "zoom_percent":s::nullable(json!({"enum":PREVIEW_STAGE_ZOOM_LEVELS})),
                "x":{"type":"number","minimum":0}, "y":{"type":"number","minimum":0}
            }), &["zoom_percent", "x", "y"])}), &["stage", "expected_epoch", "camera"]),
            action("refresh_all", json!({}), &[]),
            action("focus", json!({"stage":s::id()}), &["stage"]),
            action(
                "select",
                json!({"stage":s::id(),"inspector_id":s::id()}),
                &["stage", "inspector_id"],
            ),
            action("show", json!({"visible":{"type":"boolean"}}), &["visible"]),
            action(
                "restore",
                json!({"manifest":manifest_schema()}),
                &["manifest"],
            ),
            action(
                "compare",
                json!({"stage":s::id(),"variants":s::array(s::object(json!({"name":bounded_string(128),"environment":environment_schema()}), &["name", "environment"]),crate::MAX_PREVIEW_STAGES)}),
                &["stage", "variants"],
            ),
            action("compare_matrix", json!({"stage":s::id(),"matrix":matrix_schema()}), &["stage","matrix"]),
        ],
        false,
    );
    edit["annotations"]["readOnlyHint"] = json!(false);
    edit["annotations"]["destructiveHint"] = json!(true);
    edit["inputSchema"]["required"] = json!(["action", "expected_model"]);
    let mut input = s::tool(
        "designer_preview_stage_input",
        "Focus the current Live stage or send it a key gesture or text. Use the model and stage epoch from designer_preview_stages. Returns the focused control's accessible name and role. Requires allow_input and allow_property_writes.",
        s::object(json!({"stage":s::id(),"expected_model":bounded_string(16),"expected_epoch":s::revision(),
            "input":keyboard_schema()}), &["stage","expected_model","expected_epoch","input"]),
        true,
    );
    input["annotations"]["destructiveHint"] = json!(false);
    let mut pointer = s::tool(
        "designer_preview_stage_pointer",
        "Send a primary pointer contact to a current Live stage. Begin inside the artboard using normalized coordinates and the current stage ID, model and epoch. Follow with move and up or cancel using the same contact and device. The stage's explicit device takes precedence over the supplied device. Requires allow_input and allow_property_writes.",
        s::object(json!({"stage":s::id(),"expected_model":bounded_string(16),"expected_epoch":s::revision(),
            "input":pointer_schema()}), &["stage","expected_model","expected_epoch","input"]),
        true,
    );
    pointer["annotations"]["destructiveHint"] = json!(false);
    let mut tools = vec![
        s::tool(
            "designer_preview_stages",
            "Read independent preview configurations, accepted/pending/failed status, manifest and optimistic model without rebuilding controls or applying source. Optional stage/tree includes its native runtime rows. Source IDs are absent when a retained preview is stale. Pin follows its open source across tabs; pause stops automatic rebuilds.",
            s::object(
                json!({"stage":s::id(),"tree":{"enum":["visual","logical"]}}),
                &[],
            ),
            false,
        ),
        s::tool(
            "designer_preview_matrix",
            "Plan a bounded Cartesian set of viewport sizes, definition sample sizes and content, themes, reading directions, design fixtures and authored states. Empty axes keep the base values. Returns exact configurations and the optimistic model without constructing views or changing source. Apply through designer_preview_stage compare_matrix with the same model.",
            s::object(json!({"stage":s::id(),"matrix":matrix_schema()}), &["stage","matrix"]), false,
        ),
        s::tool(
            "designer_preview_image",
            "Capture an accepted, current, already-arranged native preview as PNG without card chrome, source updates, layout changes or input. Returns an image and stage/source/dimension metadata. Scale changes raster density only (0.25..4); maximum 16777216 pixels. Paused previews are accepted only while their source is still current. No filesystem paths are opened.",
            s::object(json!({"stage":s::id(),"expected_model":bounded_string(16),"scale":{"type":"number","minimum":0.25,"maximum":4}}), &["stage","expected_model"]), false,
        ),
        s::tool(
            "designer_preview_stage_checks",
            "Read source-linked layout, contrast and accessibility findings, the native accessibility tree, and Tab order from a visible, current native stage. Use the model returned by designer_preview_stages.",
            s::object(json!({"stage":s::id(),"expected_model":bounded_string(16)}), &["stage","expected_model"]), false,
        ),
        s::tool(
            "designer_preview_stage_layout_compare",
            "Compare native layout boxes, effective visibility and property origins for the sole Design control selected before opening Stages. Both previews must use the exact current authored source. Supply the selected source node and the current stage, model and epoch. Does not refresh previews or change source.",
            s::object(json!({"node":s::id(),"stage":s::id(),"expected_epoch":s::revision(),
                "expected_model":bounded_string(16)}), &["node","stage","expected_epoch","expected_model"]), false,
        ),
        s::tool(
            "designer_preview_stage_source_compare",
            "Compare the whole authored file for one stage with an exact local Git branch, tag, or commit. Includes the current unsaved draft and defaults to HEAD. Set open to show the source comparison with allow_property_writes.",
            s::object(json!({"stage":s::id(),"expected_epoch":s::id(),"expected_model":bounded_string(16),
                "reference":bounded_string(512),"open":{"type":"boolean"}}), &["stage","expected_epoch","expected_model"]), false,
        ),
        s::tool(
            "designer_preview_stage_states",
            "Read the authored state choices and owner anchors for one current stage. Update the stage's configuration to select states or change its design data flag.",
            s::object(json!({"stage":s::id(),"expected_model":bounded_string(16)}), &["stage","expected_model"]), false,
        ),
        s::tool(
            "designer_preview_stage_fixtures",
            "Read the authored design fixtures for a stage. Set design_fixture in its configuration to select one.",
            s::object(json!({"stage":s::id(),"expected_model":bounded_string(16)}), &["stage","expected_model"]), false,
        ),
        input,
        pointer,
        edit,
    ];
    tools.extend(breakpoints::tools());
    tools
}

fn report(workspace: &DesignerWorkspace, args: &Value) -> Result<Value, String> {
    let view = workspace.preview_stage_view();
    let stages = workspace
        .preview_stages()
        .into_iter()
        .map(|stage| {
            let current = workspace.preview_stage_source_is_current(stage.id);
            let id = stage.id;
            let mut value = json!(stage);
            if let Some(spec) = workspace.preview_stage_spec(id) {
                value["configuration"] = json!(spec);
            }
            value["current_source"] = json!(current);
            value["current_image_source"] =
                json!(workspace.preview_stage_image_source_is_current(stage.id));
            if let Some(camera) = view.as_ref().and_then(|view| view.camera(id)) {
                value["camera"] = json!(camera);
            }
            value
        })
        .collect::<Vec<_>>();
    let mut value = json!({"model":workspace.preview_stage_model(),"epoch":workspace.preview_stage_epoch(),
        "available_themes":PreviewTheme::available(),
        "text_environment":true, "pointer_input":true, "source_comparison":!cfg!(target_arch = "wasm32"),
        "camera_zooms":PREVIEW_STAGE_ZOOM_LEVELS,
        "visible":workspace.preview_stages_visible(),"stages":stages,"manifest":workspace.preview_stage_set(),
        "active_source_uri":workspace.session().borrow().document_uri()});
    if let Some(stage) = args["stage"].as_u64() {
        let kind = if args["tree"] == "logical" {
            TreeKind::Logical
        } else {
            TreeKind::Visual
        };
        let rows = workspace.preview_stage_runtime_tree(stage, kind)?;
        value["tree_truncated"] = json!(rows.len() > 10000);
        value["tree"] = json!(rows.iter().take(10000).map(|row| json!({"inspector_id":row.inspector_id,
            "source_id":row.source_id,"parent":row.parent,"depth":row.depth,"type_name":row.type_name,"name":row.name,
            "bounds":row.bounds.map(|bounds| json!({"x":bounds.x,"y":bounds.y,"width":bounds.width,"height":bounds.height}))})).collect::<Vec<_>>());
    } else if args.get("tree").is_some() {
        return Err("Select a stage to read its native tree".into());
    }
    Ok(value)
}

fn needs_input(workspace: &DesignerWorkspace, action: &str, args: &Value) -> Result<bool, String> {
    if action == "camera" {
        return Ok(false);
    }
    if action == "show"
        && args["visible"] == true
        && workspace.preview_stages().is_empty()
        && workspace.design_surface().interactive()
    {
        return Ok(true);
    }
    if let Some(value) = args.get("configuration") {
        let config: PreviewStageSpec =
            serde_json::from_value(value.clone()).map_err(|error| error.to_string())?;
        config.validate()?;
        if config.configuration.mode == PreviewStageMode::Live {
            return Ok(true);
        }
    }
    if action == "restore" {
        let manifest: PreviewStageSet = decode(args, "manifest")?;
        manifest.validate()?;
        if manifest
            .stages
            .iter()
            .any(|config| config.configuration.mode == PreviewStageMode::Live)
        {
            return Ok(true);
        }
    }
    // Synchronizing an open source can rebuild another automatically updating Live
    // stage. Guard the entire native operation, not only the requested stage's mode.
    Ok(workspace.preview_stages().iter().any(|stage| {
        stage.configuration.mode == PreviewStageMode::Live
            && !(action == "remove" && args["stage"].as_u64() == Some(stage.id))
            && (stage.configuration.auto_update
                || args["stage"].as_u64() == Some(stage.id)
                || action == "refresh_all")
    }))
}

pub(super) fn call(
    workspace: &Rc<DesignerWorkspace>,
    name: &str,
    args: &Value,
    permissions: Permissions,
) -> Result<Value, String> {
    if breakpoints::handles(name) {
        return breakpoints::call(workspace, name, args, permissions);
    }
    if name == "designer_preview_stages" {
        return report(workspace, args);
    }
    if name == "designer_preview_matrix" {
        let configurations = workspace
            .plan_preview_stage_matrix_specs(integer(args, "stage")?, &decode(args, "matrix")?)?;
        return Ok(
            json!({"model":workspace.preview_stage_model(),"stage":args["stage"],"stage_count":configurations.len(),"available":crate::MAX_PREVIEW_STAGES.saturating_sub(workspace.preview_stages().len()),"configurations":configurations}),
        );
    }
    if text(args, "expected_model")? != workspace.preview_stage_model() {
        return Err(
            "The documents or stage board changed; read designer_preview_stages again".into(),
        );
    }
    if name == "designer_preview_stage_checks" {
        let id = integer(args, "stage")?;
        let stage = workspace.preview_stage(id).ok_or("The preview stage was removed")?;
        return Ok(json!({"stage":id,"epoch":stage.epoch,"uri":stage.configuration.source_uri,
            "findings":workspace.preview_stage_checks(id)?, "accessibility":workspace.preview_stage_accessibility(id)?}));
    }
    if name == "designer_preview_stage_layout_compare" {
        return serde_json::to_value(workspace.compare_preview_stage_layout(
            integer(args, "node")?, integer(args, "stage")?, integer(args, "expected_epoch")?,
        )?).map_err(|error| error.to_string());
    }
    if name == "designer_preview_stage_source_compare" {
        let open = args["open"].as_bool().unwrap_or(false);
        if open && !permissions.allow_property_writes {
            return Err("Opening the stage source comparison requires allow_property_writes".into());
        }
        let id = integer(args, "stage")?;
        let epoch = integer(args, "expected_epoch")?;
        let reference = args["reference"].as_str().unwrap_or("HEAD").to_owned();
        let comparison = workspace.compare_stage_source(id, epoch, reference)?;
        if open {
            workspace.show_stage_source_comparison(id, epoch, Some(&comparison))?;
        }
        return Ok(json!({"stage":id,"epoch":epoch,"comparison":comparison}));
    }
    if name == "designer_preview_stage_states" {
        let id = integer(args, "stage")?;
        return Ok(json!({"stage":id,"groups":workspace.preview_stage_state_options(id)?}));
    }
    if name == "designer_preview_stage_fixtures" {
        let id = integer(args, "stage")?;
        return Ok(json!({"stage":id,"fixtures":workspace.preview_stage_fixture_options(id)?}));
    }
    if name == "designer_preview_stage_input" {
        if !permissions.allow_input {
            return Err("Stage keyboard input requires allow_input".into());
        }
        let focus = workspace.preview_stage_keyboard(
            integer(args, "stage")?,
            integer(args, "expected_epoch")?,
            decode(args, "input")?,
        )?;
        return Ok(json!(focus));
    }
    if name == "designer_preview_stage_pointer" {
        if !permissions.allow_input {
            return Err("Stage pointer input requires allow_input".into());
        }
        workspace.preview_stage_pointer(
            integer(args, "stage")?, integer(args, "expected_epoch")?, decode(args, "input")?,
        )?;
        return Ok(json!({"interacted":true}));
    }
    if name == "designer_preview_image" {
        let id = integer(args, "stage")?;
        let image = workspace.preview_stage_image(
            id,
            crate::PreviewStageExportOptions {
                scale: args["scale"].as_f64().unwrap_or(1.0),
            },
        )?;
        let stage = workspace
            .preview_stage(id)
            .ok_or("The stage was removed during capture")?;
        return Ok(
            json!({"mimeType":"image/png","data":base64::engine::general_purpose::STANDARD.encode(image.png),
            "stage":id,"name":stage.configuration.name,"source_uri":stage.configuration.source_uri,
            "rendered_revision":stage.rendered_revision,"epoch":stage.epoch,"model":workspace.preview_stage_model(),
            "logical_width":image.logical_width,"logical_height":image.logical_height,
            "width":image.pixel_width,"height":image.pixel_height,"scale":image.scale}),
        );
    }
    let action = text(args, "action")?;
    if needs_input(workspace, &action, args)? && !permissions.allow_input {
        return Err("Creating, resuming or focusing a Live preview requires allow_input".into());
    }
    let mut result = json!({});
    match action.as_str() {
        "add" => {
            result["created_stage"] =
                json!(workspace.add_preview_stage_spec(decode(args, "configuration")?)?)
        }
        "update" => workspace
            .update_preview_stage_spec(integer(args, "stage")?, decode(args, "configuration")?)?,
        "duplicate" => {
            result["created_stage"] =
                json!(workspace.duplicate_preview_stage(integer(args, "stage")?)?)
        }
        "remove" => workspace.remove_preview_stage(integer(args, "stage")?)?,
        "move" => workspace
            .move_preview_stage(integer(args, "stage")?, integer(args, "index")? as usize)?,
        "pause" => workspace
            .set_preview_stage_paused(integer(args, "stage")?, args["paused"].as_bool().unwrap())?,
        "refresh" => workspace.refresh_preview_stage(integer(args, "stage")?)?,
        "camera" => workspace.preview_stage_view().ok_or("Open the native Stages board first")?
            .set_camera(integer(args, "stage")?, integer(args, "expected_epoch")?, decode(args, "camera")?)?,
        "refresh_all" => {
            result["refresh_errors"] = json!(workspace
                .refresh_all_preview_stages()
                .iter()
                .map(|(stage, message)| json!({"stage":stage,"message":message}))
                .collect::<Vec<_>>())
        }
        "focus" => workspace.set_active_preview_stage(integer(args, "stage")?)?,
        "select" => workspace.select_preview_stage_runtime(
            integer(args, "stage")?,
            integer(args, "inspector_id")?,
        )?,
        "show" => workspace.set_preview_stages_visible(args["visible"].as_bool().unwrap())?,
        "restore" => workspace.restore_preview_stage_set(decode(args, "manifest")?)?,
        "compare" => {
            let variants = args["variants"]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| {
                    let environment: PreviewEnvironment = decode(value, "environment")?;
                    Ok((text(value, "name")?, environment))
                })
                .collect::<Result<Vec<_>, String>>()?;
            result["created_stages"] =
                json!(workspace.compare_preview_stage(integer(args, "stage")?, variants)?);
        }
        "compare_matrix" => {
            result["created_stages"] = json!(workspace
                .compare_preview_stage_matrix(integer(args, "stage")?, decode(args, "matrix")?)?);
        }
        _ => return Err("Unknown preview-stage action".into()),
    }
    result["board"] = report(workspace, &json!({}))?;
    Ok(result)
}

#[cfg(test)]
#[path = "mcp_preview_stage_permission_tests.rs"]
mod permission_tests;
#[cfg(test)]
#[path = "mcp_preview_stages_tests.rs"]
mod tests;
