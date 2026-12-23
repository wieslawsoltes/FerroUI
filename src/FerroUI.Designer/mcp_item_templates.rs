use super::selection_workflows::{accepted_target_report, require_model};
use super::{decode, ensure_revision, node_id, schema as s, state, DesignerMcp};
use crate::DesignerSession;
use ferroui_designer_core::{Document, NodeId, TextPatch};
use ferroui_designer_language::LineIndex;
use ferroui_designer_tools::{ItemTemplateChange, ItemTemplateMember};
use ferroui_mcp::UiToolProvider;
use serde_json::{json, Value};
use std::hash::{DefaultHasher, Hash, Hasher};

#[path = "mcp_rust_templates.rs"]
mod rust;
pub(super) use rust::call_workspace as call_rust_workspace;
pub use rust::{
    rust_template_declaration_plan, rust_template_navigation, rust_template_report,
    rust_template_source_plan,
};

const QUERY: &str = "designer_item_templates";
pub(super) const ACTION: &str = "designer_item_template";
const EXTRACTION_DRAFT: &str = "extract_resource_draft";
const EXTRACT: &str = "extract_resource";

pub(super) fn handles(name: &str) -> bool {
    matches!(name, QUERY | ACTION)
}

pub(super) fn tools() -> Vec<Value> {
    let properties = json!({"enum":ItemTemplateMember::AUTHORABLE});
    let arguments = json!({"node":s::id(),"property":properties,"expected_model":s::string()});
    let mut assign = arguments.clone();
    assign["resource"] = s::id();
    let mut included = arguments.clone();
    included["key"] = s::string();
    let mut create = arguments.clone();
    create["rust_type"] = json!({"type":"string","minLength":1,"maxLength":512});
    let required = ["node", "property", "expected_model"];
    let mut extraction = arguments.clone();
    extraction["resource_owner"] = s::id();
    extraction["key"] = s::string();
    let extraction_required = [
        "node",
        "property",
        "expected_model",
        "resource_owner",
        "key",
    ];
    let mut query_properties = extraction.clone();
    query_properties["action"] = json!({"const":EXTRACTION_DRAFT});
    let mut query_schema = s::object(query_properties, &["node"]);
    query_schema["oneOf"] = json!([
        s::object(
            json!({"node":s::id(),"property":{"const":"Template"}}),
            &["node"]
        ),
        s::action(
            EXTRACTION_DRAFT,
            extraction.clone(),
            &extraction_required,
            false
        )
    ]);
    vec![
        s::tool(
            QUERY,
            "Read authored template slots. Pass property Template for a control template. Use extract_resource_draft with a model and a reported resource owner to review extracting an inline XAML template.",
            query_schema,
            false,
        ),
        s::actions(
            ACTION,
            "Open a native template preview or edit a source-owned XAML or mapped RSX template. Supply rust_type when creating an empty Rust slot. Resource assignment and copies apply to XAML. Each source edit is one undo step and checks the accepted model and revision.",
            vec![
                s::action("preview", arguments.clone(), &required, true),
                s::action("create_inline", create, &required, true),
                s::action("copy_inline", arguments.clone(), &required, true),
                s::action("reset", arguments, &required, true),
                s::action(
                    "assign_resource",
                    assign,
                    &["node", "property", "expected_model", "resource"],
                    true,
                ),
                s::action(
                    "assign_included_resource",
                    included,
                    &["node", "property", "expected_model", "key"],
                    true,
                ),
                s::action(EXTRACT, extraction, &extraction_required, true),
            ],
            true,
        ),
    ]
}

pub(super) fn call(
    session: &mut DesignerSession,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    if session.uses_rust_source() {
        if matches!(args["action"].as_str(), Some(EXTRACT | EXTRACTION_DRAFT)) {
            return Err("Template resource extraction requires inline XAML".into());
        }
        return rust::call(session, name, args);
    }
    let node = node_id(args, "node")?;
    if name == ACTION && args["action"] == EXTRACT {
        let slot = session.item_template_slot(node, decode(args, "property")?)?;
        let (owner, key) = extraction_destination(args)?;
        let model = args["expected_model"]
            .as_str()
            .ok_or("Review the extraction before applying")?;
        session.apply_reviewed_inline_template_extraction(&slot, owner, key, model)?;
        return Ok(state(session));
    }
    let control = args["property"] == "Template";
    let report = report(session, node, control)?;
    if name == QUERY {
        if args["action"] == EXTRACTION_DRAFT {
            require_model(args, &report)?;
            let slot = session.item_template_slot(node, decode(args, "property")?)?;
            let (owner, key) = extraction_destination(args)?;
            let plan = session.plan_inline_template_extraction(&slot, owner, key)?;
            return serde_json::to_value(plan).map_err(|error| error.to_string());
        }
        return Ok(report);
    }
    require_model(args, &report)?;
    let property = decode::<ItemTemplateMember>(args, "property")?;
    if args["action"] == "preview" {
        let slot = session.item_template_slot(node, property)?;
        if let Some(target) = session.included_item_template_preview(&slot)? {
            return Ok(json!({"document":state(session), "openDefinition":target}));
        }
        session.preview_item_template(node, property)?;
    } else {
        let change = serde_json::from_value::<ItemTemplateChange>(args.clone())
            .map_err(|error| error.to_string())?;
        session.edit_item_template(node, property, change)?;
    }
    Ok(state(session))
}

impl DesignerMcp {
    /// Validate the draft for an editor that owns the source and undo history.
    pub fn prepare_template_extraction(
        &self,
        args: &Value,
    ) -> Result<(Document, Vec<TextPatch>), String> {
        self.validate(ACTION, args)?;
        if args["action"] != EXTRACT {
            return Err("Choose an inline template extraction".into());
        }
        let session = self.session()?;
        let session = session
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        ensure_revision(&session, args)?;
        let slot = session.item_template_slot(node_id(args, "node")?, decode(args, "property")?)?;
        let (owner, key) = extraction_destination(args)?;
        let model = args["expected_model"]
            .as_str()
            .ok_or("Review the extraction before applying")?;
        let plan = session.reviewed_inline_template_extraction(&slot, owner, key, model)?;
        Ok((plan.basis, plan.patches))
    }
}

fn extraction_destination(args: &Value) -> Result<(NodeId, &str), String> {
    Ok((
        node_id(args, "resource_owner")?,
        args["key"].as_str().ok_or("A resource key is required")?,
    ))
}

fn report(session: &DesignerSession, node: u64, control: bool) -> Result<Value, String> {
    let document = session.document();
    let member = if control {
        ItemTemplateMember::Template
    } else {
        ItemTemplateMember::ItemTemplate
    };
    let slots = if control {
        vec![session.item_template_slot(node, member)?]
    } else {
        session.item_template_slots(node)?
    };
    let (resources, included_resources) = if slots.iter().any(|slot| slot.reason.is_none()) {
        (
            session.local_template_resources(node, member)?,
            session.included_template_resources(node, member)?,
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let index = LineIndex::new(document.source());
    let slots = slots
        .iter()
        .map(|slot| {
            let copy = session.inline_template_copy_offer(slot);
            let copy_stamp = copy
                .as_ref()
                .and_then(|copy| copy.as_ref().ok())
                .map(|edits| {
                    let mut hash = DefaultHasher::new();
                    json!(edits).to_string().hash(&mut hash);
                    format!("{:016x}", hash.finish())
                });
            Ok(json!({
                "property":slot.property, "value":slot.value, "reason":slot.reason,
                "range":slot.span.and_then(|span| index.range(span).ok()),
                "localDefinition":session.local_template_definition(slot),
                "includedDefinition":session.included_template_definition(slot)?,
                "canCopyInline":copy_stamp.is_some(),
                "copyStamp":copy_stamp,
                "copyReason":copy.and_then(Result::err),
                "extractionOwners":session.inline_template_extraction_owners(slot),
                "canReset":slot.reason.is_none() && slot.can_reset
            }))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(accepted_target_report(
        session,
        QUERY,
        json!({"node":node,"slots":slots,"resources":resources,"includedResources":included_resources}),
    ))
}
