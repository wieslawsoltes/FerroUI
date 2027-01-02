//! Bidirectional Designer Studio [`DocumentBridge`] for `ferroui-inspect`, `ferroui-mcp`,
//! and `ferroui-devtools`.
//!
//! Maps live runtime `Inspector` node IDs back to authored Designer Studio AST nodes,
//! harvests runtime property differences, applies transactional diffs (semantic operations,
//! raw AST edits, UTF-8 text patches, unified diffs, or live runtime diffs) with dry-run
//! previews and full undo/redo history, and emits [`RuntimeEvents`] on every mutation.

use crate::runtime::PreviewStatus;
use crate::{DesignerSession, DesignerWorkspace};
use ferroui_base::data::BindingPriority;
use ferroui_base::{FerroObject, Ref, StyledElement, Visual};
use ferroui_designer_core::{
    format_unified_diff, parse_unified_diff, ChangeSet, DesignerError, DocumentHistorySnapshot,
    Edit, NodeId, SourceSpan, TextPatch, Transaction,
};
use ferroui_inspect::{
    display_property_value, register_document_bridge, DocumentBridge, DocumentBridgeGuard,
    Inspector, RuntimeEvents,
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

/// Properties that are structural/runtime-derived and should never be harvested from the
/// live preview into authored XAML attributes by `diff_runtime`.
const SKIP_RUNTIME_DIFF_PROPS: &[&str] = &[
    "Name",
    "DataContext",
    "Tag",
    "TemplatedParent",
    "Parent",
    "VisualParent",
    "Styles",
    "Resources",
    "Transitions",
    "Classes",
    "ActualThemeVariant",
    "RequestedThemeVariant",
    "PasswordChar",
    "RevealPassword",
    "SelectedText",
    "CaretIndex",
    "SelectionStart",
    "SelectionEnd",
    "Bounds",
    "DesiredSize",
    "IsFocused",
    "IsPointerOver",
    "IsKeyboardFocusWithin",
    "IsMeasureValid",
    "IsArrangeValid",
    "IsEffectivelyEnabled",
    "IsEffectivelyVisible",
    "Clock",
    "Template",
];

fn is_password_control(visual: &Ref<Visual>) -> bool {
    let type_name = visual.get_type().name();
    if type_name.contains("Password") {
        return true;
    }
    if let Some(tb) = visual.cast::<ferroui_controls::TextBox>() {
        if tb.password_char() != '\0' {
            return true;
        }
    }
    false
}

/// UI-thread [`DocumentBridge`] backed weakly by a [`DesignerSession`] and optional
/// [`DesignerWorkspace`]. Dropping the owning session or workspace retires the bridge cleanly.
struct StudioDocumentBridge {
    session: Weak<RefCell<DesignerSession>>,
    workspace: Option<Weak<DesignerWorkspace>>,
}

impl StudioDocumentBridge {
    fn session(&self) -> Result<Rc<RefCell<DesignerSession>>, String> {
        self.session
            .upgrade()
            .ok_or_else(|| "Designer Studio session has closed".to_owned())
    }

    fn refresh_workspace(&self) {
        if let Some(workspace) = self.workspace.as_ref().and_then(Weak::upgrade) {
            workspace.refresh(true);
        }
    }
}

impl DesignerSession {
    /// Registers this session as the active UI-thread [`DocumentBridge`] for `ferroui-mcp`
    /// and `ferroui-devtools` until the returned guard is dropped.
    pub fn register_document_bridge(
        session: &Rc<RefCell<Self>>,
    ) -> DocumentBridgeGuard {
        register_document_bridge(Rc::new(StudioDocumentBridge {
            session: Rc::downgrade(session),
            workspace: None,
        }))
    }

    /// Returns the complete undo/redo history stacks for this session (XAML, Rust/RSX, or
    /// collaboration replica).
    pub fn history_snapshot(&self) -> DocumentHistorySnapshot {
        if let Some(collab) = self.collaboration_history_snapshot() {
            return collab;
        }
        if let Some(rust) = &self.rust {
            return rust.history_snapshot(self.document.revision());
        }
        self.document.history_snapshot()
    }

    /// Undoes `steps` transactions atomically. Returns an error without mutating the document
    /// if fewer than `steps` entries exist in history or if the session is read-only.
    pub fn undo_steps(&mut self, steps: usize) -> Result<ChangeSet, DesignerError> {
        self.ensure_writable()?;
        if steps == 0 {
            return Ok(ChangeSet {
                label: "Undo".into(),
                previous_revision: self.document.revision(),
                revision: self.document.revision(),
                inserted: Vec::new(),
                removed: Vec::new(),
                changed: Vec::new(),
                patches: Vec::new(),
                valid: self.authored_is_valid(),
            });
        }
        if steps == 1 {
            return self.undo();
        }
        let history = self.history_snapshot();
        if history.undo_stack.len() < steps {
            return Err(DesignerError::NothingToUndo);
        }
        if !self.uses_rust_source() && !self.has_collaboration() {
            self.remember_playback_for_reload();
            let change = self.document.undo_steps(steps)?;
            self.changed(true);
            return Ok(change);
        }
        let before_rev = self.document.revision();
        let before_source = self.authored_source().to_owned();
        let mut last_change = self.undo()?;
        for _ in 1..steps {
            last_change = self.undo()?;
        }
        last_change.previous_revision = before_rev;
        last_change.label = format!("Undo {steps} steps");
        last_change.patches = TextPatch::between(&before_source, self.authored_source())
            .into_iter()
            .collect();
        Ok(last_change)
    }

    /// Redoes `steps` transactions atomically. Returns an error without mutating the document
    /// if fewer than `steps` entries exist in redo history or if the session is read-only.
    pub fn redo_steps(&mut self, steps: usize) -> Result<ChangeSet, DesignerError> {
        self.ensure_writable()?;
        if steps == 0 {
            return Ok(ChangeSet {
                label: "Redo".into(),
                previous_revision: self.document.revision(),
                revision: self.document.revision(),
                inserted: Vec::new(),
                removed: Vec::new(),
                changed: Vec::new(),
                patches: Vec::new(),
                valid: self.authored_is_valid(),
            });
        }
        if steps == 1 {
            return self.redo();
        }
        let history = self.history_snapshot();
        if history.redo_stack.len() < steps {
            return Err(DesignerError::NothingToRedo);
        }
        if !self.uses_rust_source() && !self.has_collaboration() {
            self.remember_playback_for_reload();
            let change = self.document.redo_steps(steps)?;
            self.changed(true);
            return Ok(change);
        }
        let before_rev = self.document.revision();
        let before_source = self.authored_source().to_owned();
        let mut last_change = self.redo()?;
        for _ in 1..steps {
            last_change = self.redo()?;
        }
        last_change.previous_revision = before_rev;
        last_change.label = format!("Redo {steps} steps");
        last_change.patches = TextPatch::between(&before_source, self.authored_source())
            .into_iter()
            .collect();
        Ok(last_change)
    }

    /// Applies a standard unified diff atomically as a single undoable transaction.
    pub fn apply_unified_diff(
        &mut self,
        expected_revision: Option<u64>,
        label: impl Into<String>,
        unified_diff: &str,
    ) -> Result<ChangeSet, DesignerError> {
        self.ensure_writable()?;
        if let Some(expected) = expected_revision {
            if expected != self.document.revision() {
                return Err(DesignerError::RevisionConflict {
                    expected,
                    actual: self.document.revision(),
                });
            }
        }
        let patches = parse_unified_diff(self.authored_source(), unified_diff)?;
        let label = label.into();
        if self.uses_rust_source() {
            let next_source = TextPatch::apply_all(self.authored_source(), patches)?;
            let update = self
                .rust
                .as_mut()
                .expect("rust document")
                .update(&mut self.document, next_source.into(), &label, true)?;
            self.changed(true);
            return Ok(update.change);
        }
        let change = self.commit_xaml_patches(label, patches)?;
        self.changed(true);
        Ok(change)
    }
}

impl DesignerWorkspace {
    /// Registers this workspace (and its underlying [`DesignerSession`]) as the active
    /// UI-thread [`DocumentBridge`] for `ferroui-mcp` and `ferroui-devtools`.
    pub fn register_document_bridge(self: &Rc<Self>) -> DocumentBridgeGuard {
        register_document_bridge(Rc::new(StudioDocumentBridge {
            session: Rc::downgrade(&self.session()),
            workspace: Some(Rc::downgrade(self)),
        }))
    }
}

fn preview_status_json(status: &PreviewStatus) -> Value {
    match status {
        PreviewStatus::Ready { revision } => json!({ "state": "ready", "revision": revision }),
        PreviewStatus::InvalidSource { revision } => {
            json!({ "state": "invalid_source", "revision": revision })
        }
        PreviewStatus::Failed { revision, message } => {
            json!({ "state": "failed", "revision": revision, "message": message })
        }
    }
}

fn history_json(snapshot: &DocumentHistorySnapshot, limit: Option<usize>) -> Value {
    let take_stack = |stack: &[ferroui_designer_core::HistoryEntrySnapshot]| -> Vec<Value> {
        let iter = stack.iter();
        let entries: Vec<&ferroui_designer_core::HistoryEntrySnapshot> = match limit {
            Some(max) => iter.take(max).collect(),
            None => iter.collect(),
        };
        entries
            .into_iter()
            .map(|entry| {
                json!({
                    "sequence": entry.sequence,
                    "label": entry.label,
                    "delta_bytes": entry.delta_bytes,
                })
            })
            .collect()
    };
    json!({
        "revision": snapshot.revision,
        "can_undo": snapshot.can_undo,
        "can_redo": snapshot.can_redo,
        "undo_label": snapshot.undo_label,
        "redo_label": snapshot.redo_label,
        "limit": snapshot.limit,
        "undo_count": snapshot.undo_stack.len(),
        "redo_count": snapshot.redo_stack.len(),
        "undo_stack": take_stack(&snapshot.undo_stack),
        "redo_stack": take_stack(&snapshot.redo_stack),
    })
}

fn changeset_json(change: &ChangeSet) -> Value {
    json!({
        "label": change.label,
        "previous_revision": change.previous_revision,
        "revision": change.revision,
        "inserted": change.inserted,
        "removed": change.removed,
        "changed": change.changed,
        "valid": change.valid,
        "patches": change.patches.iter().map(|p| json!({
            "start": p.span.start,
            "end": p.span.end,
            "replacement": p.replacement,
        })).collect::<Vec<_>>(),
    })
}

fn collect_bindings(session: &DesignerSession) -> (BTreeMap<u64, NodeId>, BTreeMap<NodeId, u64>) {
    let mapped = session.preview.mapped_visuals();
    let shared = Inspector::shared();
    let mut inspector = shared.borrow_mut();
    let mut runtime_to_source = BTreeMap::new();
    let mut source_to_runtime = BTreeMap::new();
    for (source_id, visual) in mapped {
        let runtime_id = inspector.node_id(&visual.upcast::<FerroObject>());
        runtime_to_source.insert(runtime_id, source_id);
        source_to_runtime.insert(source_id, runtime_id);
    }
    (runtime_to_source, source_to_runtime)
}

fn bindings_json(
    runtime_to_source: &BTreeMap<u64, NodeId>,
    source_to_runtime: &BTreeMap<NodeId, u64>,
) -> Value {
    let r2s: serde_json::Map<String, Value> = runtime_to_source
        .iter()
        .map(|(r, s)| (r.to_string(), json!(s)))
        .collect();
    let s2r: serde_json::Map<String, Value> = source_to_runtime
        .iter()
        .map(|(s, r)| (s.to_string(), json!(r)))
        .collect();
    json!({
        "runtime_to_source": r2s,
        "source_to_runtime": s2r,
        "mapped_count": source_to_runtime.len(),
    })
}

struct RuntimeDiffCandidate {
    source_id: NodeId,
    runtime_node_id: u64,
    type_name: String,
    name: Option<String>,
    property: String,
    authored_value: Option<String>,
    runtime_value: String,
}

fn harvest_runtime_diffs(
    session: &DesignerSession,
    filter_runtime_id: Option<u64>,
    filter_source_id: Option<NodeId>,
) -> (Vec<RuntimeDiffCandidate>, Vec<Edit>) {
    let mapped = session.preview.mapped_visuals();
    let ast = session.document.ast();

    let mut pairs: Vec<(NodeId, u64, Ref<Visual>)> = Vec::with_capacity(mapped.len());
    {
        let shared = Inspector::shared();
        let mut inspector = shared.borrow_mut();
        for (source_id, visual) in mapped {
            let runtime_id = inspector.node_id(&visual.clone().upcast::<FerroObject>());
            if filter_source_id.is_some_and(|wanted| wanted != source_id) {
                continue;
            }
            if filter_runtime_id.is_some_and(|wanted| wanted != runtime_id) {
                continue;
            }
            pairs.push((source_id, runtime_id, visual));
        }
    }

    let mut diffs = Vec::new();
    let mut edits = Vec::new();

    for (source_id, runtime_id, visual) in pairs {
        let Some(ast_node) = ast.node(source_id) else {
            continue;
        };
        if !ast_node.is_element() {
            continue;
        }
        let is_password = is_password_control(&visual);
        let has_element_children = ast_node
            .children
            .iter()
            .filter_map(|cid| ast.node(*cid))
            .any(|child| child.is_element());
        let name = visual
            .cast::<StyledElement>()
            .and_then(|el| el.name());
        let type_name = visual.get_type().name().to_owned();

        for prop_info in Inspector::properties(&visual) {
            if prop_info.read_only
                || prop_info.has_binding
                || prop_info.priority != Some(BindingPriority::LocalValue)
            {
                continue;
            }
            let prop_name = &prop_info.name;
            if SKIP_RUNTIME_DIFF_PROPS.contains(&prop_name.as_str()) {
                continue;
            }
            if is_password && matches!(prop_name.as_str(), "Text" | "SelectedText") {
                continue;
            }
            if prop_name == "Content" && has_element_children {
                continue;
            }
            let Some(display) = display_property_value(&prop_info.value) else {
                continue;
            };
            if display.is_empty()
                || display == "Brush"
                || display == "Gradient brush"
                || display.contains("[opaque]")
            {
                continue;
            }

            let authored = ast_node.attribute(prop_name).map(str::to_owned);
            // Avoid overwriting authored markup extensions (bindings/resources) automatically.
            if authored
                .as_deref()
                .is_some_and(|val| val.trim_start().starts_with('{'))
            {
                continue;
            }
            if authored
                .as_deref()
                .is_some_and(|val| literals_equivalent(val, &display))
            {
                continue;
            }
            // Skip numeric NaN / Infinity defaults that can appear as local values.
            if matches!(display.as_str(), "NaN" | "Infinity" | "-Infinity" | "inf" | "-inf") {
                continue;
            }

            diffs.push(RuntimeDiffCandidate {
                source_id,
                runtime_node_id: runtime_id,
                type_name: type_name.clone(),
                name: name.clone(),
                property: prop_name.clone(),
                authored_value: authored,
                runtime_value: display.clone(),
            });
            edits.push(Edit::SetAttribute {
                node: source_id,
                name: prop_name.clone(),
                value: display,
            });
        }
    }

    (diffs, edits)
}

fn literals_equivalent(authored: &str, runtime: &str) -> bool {
    let a = authored.trim();
    let b = runtime.trim();
    if a == b || a.eq_ignore_ascii_case(b) {
        return true;
    }
    if let (Ok(fa), Ok(fb)) = (a.parse::<f64>(), b.parse::<f64>()) {
        if fa.is_finite() && fb.is_finite() && (fa - fb).abs() < 1e-6 {
            return true;
        }
    }
    // Compare normalized Thickness ("10" vs "10,10,10,10" or "8,4" vs "8,4,8,4").
    let norm_thickness = |s: &str| -> Option<[f64; 4]> {
        let nums: Vec<f64> = s
            .split([',', ' '])
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<f64>().ok())
            .collect::<Option<Vec<_>>>()?;
        match nums.as_slice() {
            [a] => Some([*a, *a, *a, *a]),
            [h, v] => Some([*h, *v, *h, *v]),
            [l, t, r, b] => Some([*l, *t, *r, *b]),
            _ => None,
        }
    };
    if let (Some(ta), Some(tb)) = (norm_thickness(a), norm_thickness(b)) {
        if ta
            .iter()
            .zip(tb.iter())
            .all(|(x, y)| (x - y).abs() < 1e-6)
        {
            return true;
        }
    }
    false
}

fn resolve_target_source_id(
    session: &DesignerSession,
    runtime_to_source: &BTreeMap<u64, NodeId>,
    obj: &serde_json::Map<String, Value>,
    source_key: &str,
    runtime_keys: &[&str],
    name_key: &str,
) -> Result<NodeId, String> {
    if let Some(id) = obj.get(source_key).and_then(Value::as_u64) {
        if session.document.ast().node(id).is_some() {
            return Ok(id);
        }
        return Err(format!("Unknown document source_id {id}"));
    }
    for key in runtime_keys {
        if let Some(rid) = obj.get(*key).and_then(Value::as_u64) {
            return runtime_to_source
                .get(&rid)
                .copied()
                .ok_or_else(|| format!("Runtime node {rid} is not mapped to an authored document node"));
        }
    }
    if let Some(name) = obj.get(name_key).and_then(Value::as_str) {
        let matches: Vec<NodeId> = session
            .document
            .ast()
            .elements()
            .filter(|node| node.xaml_name() == Some(name))
            .map(|node| node.id)
            .collect();
        return match matches.as_slice() {
            [only] => Ok(*only),
            [] => Err(format!("No document element named '{name}'")),
            _ => Err(format!(
                "Element name '{name}' is ambiguous; specify source_id or runtime_node_id"
            )),
        };
    }
    Err(format!(
        "Operation target requires {source_key}, runtime_node_id, or {name_key}"
    ))
}

fn parse_semantic_operations(
    session: &DesignerSession,
    runtime_to_source: &BTreeMap<u64, NodeId>,
    ops: &[Value],
) -> Result<Vec<Edit>, String> {
    let mut edits = Vec::with_capacity(ops.len());
    for (idx, op_val) in ops.iter().enumerate() {
        let obj = op_val
            .as_object()
            .ok_or_else(|| format!("operations[{idx}] must be an object"))?;
        let op = obj
            .get("op")
            .or_else(|| obj.get("kind"))
            .or_else(|| obj.get("type"))
            .and_then(Value::as_str)
            .ok_or_else(|| format!("operations[{idx}] requires an 'op' string"))?;
        match op {
            "set_attribute" | "set_property" => {
                let node = resolve_target_source_id(
                    session,
                    runtime_to_source,
                    obj,
                    "source_id",
                    &["runtime_node_id", "node_id", "nodeId"],
                    "name",
                )?;
                let prop = obj
                    .get("attribute")
                    .or_else(|| obj.get("property"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        format!("operations[{idx}] ({op}) requires 'property' or 'attribute'")
                    })?;
                let val_field = obj.get("value").ok_or_else(|| {
                    format!("operations[{idx}] ({op}) requires 'value'")
                })?;
                let value = match val_field {
                    Value::String(s) => s.clone(),
                    Value::Bool(b) => b.to_string(),
                    Value::Number(n) => n.to_string(),
                    Value::Null => {
                        edits.push(Edit::RemoveAttribute {
                            node,
                            name: prop.to_owned(),
                        });
                        continue;
                    }
                    _ => {
                        return Err(format!(
                            "operations[{idx}] ({op}) value must be string, number, boolean, or null"
                        ))
                    }
                };
                edits.push(Edit::SetAttribute {
                    node,
                    name: prop.to_owned(),
                    value,
                });
            }
            "remove_attribute" | "clear_property" => {
                let node = resolve_target_source_id(
                    session,
                    runtime_to_source,
                    obj,
                    "source_id",
                    &["runtime_node_id", "node_id", "nodeId"],
                    "name",
                )?;
                let prop = obj
                    .get("attribute")
                    .or_else(|| obj.get("property"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        format!("operations[{idx}] ({op}) requires 'property' or 'attribute'")
                    })?;
                edits.push(Edit::RemoveAttribute {
                    node,
                    name: prop.to_owned(),
                });
            }
            "insert_child" => {
                let parent = resolve_target_source_id(
                    session,
                    runtime_to_source,
                    obj,
                    "parent_source_id",
                    &["parent_runtime_node_id", "parent_node_id", "parent", "source_id", "runtime_node_id", "node_id"],
                    "parent_name",
                )?;
                let default_index = session
                    .document
                    .ast()
                    .node(parent)
                    .map(|p| {
                        p.children
                            .iter()
                            .filter(|cid| {
                                session
                                    .document
                                    .ast()
                                    .node(**cid)
                                    .is_some_and(|child| child.is_element())
                            })
                            .count()
                    })
                    .unwrap_or(0);
                let index = obj
                    .get("index")
                    .and_then(Value::as_u64)
                    .map(|i| i as usize)
                    .unwrap_or(default_index);
                let source = obj
                    .get("source")
                    .or_else(|| obj.get("xaml"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("operations[{idx}] (insert_child) requires 'source' or 'xaml'"))?;
                edits.push(Edit::InsertChild {
                    parent,
                    index,
                    source: source.to_owned(),
                });
            }
            "remove_node" => {
                let node = resolve_target_source_id(
                    session,
                    runtime_to_source,
                    obj,
                    "source_id",
                    &["runtime_node_id", "node_id", "nodeId"],
                    "name",
                )?;
                edits.push(Edit::RemoveNode { node });
            }
            "move_node" => {
                let node = resolve_target_source_id(
                    session,
                    runtime_to_source,
                    obj,
                    "source_id",
                    &["runtime_node_id", "node_id", "nodeId"],
                    "name",
                )?;
                let parent = resolve_target_source_id(
                    session,
                    runtime_to_source,
                    obj,
                    "parent_source_id",
                    &["parent_runtime_node_id", "parent_node_id", "parent"],
                    "parent_name",
                )?;
                let index = obj
                    .get("index")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| format!("operations[{idx}] (move_node) requires 'index'"))?
                    as usize;
                edits.push(Edit::MoveNode {
                    node,
                    parent,
                    index,
                });
            }
            "replace_source" => {
                let source = obj
                    .get("source")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("operations[{idx}] (replace_source) requires 'source'"))?;
                edits.push(Edit::ReplaceSource {
                    source: source.to_owned(),
                });
            }
            other => {
                return Err(format!(
                    "Unsupported operation '{other}' at operations[{idx}]"
                ));
            }
        }
    }
    Ok(edits)
}

fn parse_text_patches(patches: &[Value]) -> Result<Vec<TextPatch>, String> {
    let mut out = Vec::with_capacity(patches.len());
    for (idx, p) in patches.iter().enumerate() {
        let obj = p
            .as_object()
            .ok_or_else(|| format!("patches[{idx}] must be an object"))?;
        let start = obj
            .get("start")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("patches[{idx}] requires integer 'start'"))?
            as usize;
        let end = obj
            .get("end")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("patches[{idx}] requires integer 'end'"))?
            as usize;
        let replacement = obj
            .get("replacement")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("patches[{idx}] requires string 'replacement'"))?
            .to_owned();
        out.push(TextPatch {
            span: SourceSpan::new(start, end),
            replacement,
        });
    }
    Ok(out)
}

impl DocumentBridge for StudioDocumentBridge {
    fn get_document(&self, args: &Value) -> Result<Value, String> {
        let session_rc = self.session()?;
        let session = session_rc
            .try_borrow()
            .map_err(|_| "Designer Studio session is busy".to_owned())?;
        let include_source = args["include_source"].as_bool().unwrap_or(true);
        let include_ast = args["include_ast"].as_bool().unwrap_or(true);
        let include_bindings = args["include_bindings"].as_bool().unwrap_or(true);
        let include_diagnostics = args["include_diagnostics"].as_bool().unwrap_or(true);

        let (runtime_to_source, source_to_runtime) = if include_ast || include_bindings {
            collect_bindings(&session)
        } else {
            (BTreeMap::new(), BTreeMap::new())
        };

        let history = session.history_snapshot();
        let mut out = json!({
            "uri": session.document_uri(),
            "language": if session.uses_rust_source() { "rust" } else { "xaml" },
            "revision": session.document.revision(),
            "generation": session.generation(),
            "valid": session.authored_is_valid(),
            "dirty": session.authored_is_dirty(),
            "read_only": session.is_read_only(),
            "can_undo": session.can_undo(),
            "can_redo": session.can_redo(),
            "undo_label": history.undo_label,
            "redo_label": history.redo_label,
            "undo_count": history.undo_stack.len(),
            "redo_count": history.redo_stack.len(),
            "selection": session.selection(),
            "preview_status": preview_status_json(session.preview_status()),
        });

        if include_source {
            out["source"] = json!(session.authored_source());
        }
        if include_ast {
            let ast = session.document.ast();
            let nodes: Vec<Value> = ast
                .elements()
                .map(|node| {
                    let attrs: Vec<Value> = node
                        .attributes
                        .iter()
                        .map(|attr| json!({ "name": attr.name, "value": attr.value }))
                        .collect();
                    json!({
                        "source_id": node.id,
                        "parent_id": node.parent,
                        "type": node.local_name(),
                        "name": node.xaml_name(),
                        "span": { "start": node.span.start, "end": node.span.end },
                        "runtime_node_id": source_to_runtime.get(&node.id).copied(),
                        "attributes": attrs,
                    })
                })
                .collect();
            out["ast"] = json!(nodes);
        }
        if include_bindings {
            out["bindings"] = bindings_json(&runtime_to_source, &source_to_runtime);
        }
        if include_diagnostics {
            let diags: Vec<Value> = session
                .authored_diagnostics()
                .iter()
                .map(|d| {
                    json!({
                        "message": d.message,
                        "line": d.line,
                        "column": d.column,
                        "span": { "start": d.span.start, "end": d.span.end },
                    })
                })
                .collect();
            out["diagnostics"] = json!(diags);
        }
        Ok(out)
    }

    fn get_history(&self, args: &Value) -> Result<Value, String> {
        let session_rc = self.session()?;
        let session = session_rc
            .try_borrow()
            .map_err(|_| "Designer Studio session is busy".to_owned())?;
        let limit = args["limit"].as_u64().map(|n| n as usize);
        let snapshot = session.history_snapshot();
        Ok(history_json(&snapshot, limit))
    }

    fn diff_runtime(&self, args: &Value) -> Result<Value, String> {
        let session_rc = self.session()?;
        let session = session_rc
            .try_borrow()
            .map_err(|_| "Designer Studio session is busy".to_owned())?;
        let filter_runtime = args["node_id"].as_u64();
        let filter_source = args["source_id"].as_u64();

        let (diffs, edits) = harvest_runtime_diffs(&session, filter_runtime, filter_source);
        let preview = if edits.is_empty() || session.uses_rust_source() {
            None
        } else {
            session
                .document
                .preview_transact(Transaction::new("Sync runtime changes", edits.clone()))
                .ok()
        };
        let unified_diff = preview
            .as_ref()
            .map(|p| p.unified_diff.clone())
            .unwrap_or_default();

        let differences: Vec<Value> = diffs
            .into_iter()
            .map(|d| {
                json!({
                    "source_id": d.source_id,
                    "runtime_node_id": d.runtime_node_id,
                    "type": d.type_name,
                    "name": d.name,
                    "property": d.property,
                    "authored_value": d.authored_value,
                    "runtime_value": d.runtime_value,
                    "action": "set_attribute",
                })
            })
            .collect();

        Ok(json!({
            "uri": session.document_uri(),
            "revision": session.document.revision(),
            "has_changes": !differences.is_empty(),
            "difference_count": differences.len(),
            "differences": differences,
            "edits": serde_json::to_value(&edits).unwrap_or(Value::Array(vec![])),
            "unified_diff": unified_diff,
            "preview": preview.map(|p| json!({
                "change": changeset_json(&p.change),
                "resulting_source": p.resulting_source,
            })),
        }))
    }

    fn apply_diff(&self, args: &Value) -> Result<Value, String> {
        let session_rc = self.session()?;
        let label = args["label"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Apply transactional diff")
            .to_owned();
        let expected_revision = args["expected_revision"].as_u64();
        let dry_run = args["dry_run"].as_bool().unwrap_or(false);

        enum Payload {
            Edits(Vec<Edit>),
            Patches(Vec<TextPatch>),
            UnifiedDiff(String),
        }

        let payload = {
            let session = session_rc
                .try_borrow()
                .map_err(|_| "Designer Studio session is busy".to_owned())?;
            if let Some(expected) = expected_revision {
                if expected != session.document.revision() {
                    return Err(DesignerError::RevisionConflict {
                        expected,
                        actual: session.document.revision(),
                    }
                    .to_string());
                }
            }
            if !dry_run {
                session.ensure_writable().map_err(|e| e.to_string())?;
            }

            let mut mode_count = 0usize;
            if args.get("operations").is_some_and(|v| !v.is_null())
                || args.get("edits").is_some_and(|v| !v.is_null())
            {
                mode_count += 1;
            }
            if args.get("patches").is_some_and(|v| !v.is_null()) {
                mode_count += 1;
            }
            if args.get("unified_diff").is_some_and(|v| !v.is_null()) {
                mode_count += 1;
            }
            if args["from_runtime"].as_bool().unwrap_or(false) {
                mode_count += 1;
            }
            if mode_count == 0 {
                return Err(
                    "Provide one of: operations, edits, patches, unified_diff, or from_runtime=true"
                        .into(),
                );
            }
            if mode_count > 1 {
                return Err(
                    "Provide only one diff input kind per transaction (operations/edits, patches, unified_diff, or from_runtime)"
                        .into(),
                );
            }

            if args["from_runtime"].as_bool().unwrap_or(false) {
                let (_, edits) =
                    harvest_runtime_diffs(&session, args["node_id"].as_u64(), args["source_id"].as_u64());
                Payload::Edits(edits)
            } else if let Some(diff_str) = args["unified_diff"].as_str() {
                Payload::UnifiedDiff(diff_str.to_owned())
            } else if let Some(patches_arr) = args["patches"].as_array() {
                Payload::Patches(parse_text_patches(patches_arr)?)
            } else {
                let mut edits = Vec::new();
                if let Some(ops) = args["operations"].as_array() {
                    let (r2s, _) = collect_bindings(&session);
                    edits.extend(parse_semantic_operations(&session, &r2s, ops)?);
                }
                if let Some(raw_edits) = args["edits"].as_array() {
                    for (idx, item) in raw_edits.iter().enumerate() {
                        let edit: Edit = serde_json::from_value(item.clone())
                            .map_err(|e| format!("Invalid edits[{idx}]: {e}"))?;
                        edits.push(edit);
                    }
                }
                Payload::Edits(edits)
            }
        };

        if dry_run {
            let session = session_rc
                .try_borrow()
                .map_err(|_| "Designer Studio session is busy".to_owned())?;
            let current_rev = session.document.revision();
            let preview = match payload {
                Payload::Edits(edits) => {
                    if session.uses_rust_source() {
                        let rust = session.rust.as_ref().expect("rust document");
                        let patches = rust
                            .plan_edit(&session.document, &label, edits)
                            .map_err(|e| e.to_string())?;
                        let resulting = TextPatch::apply_all(session.authored_source(), patches)
                            .map_err(|e| e.to_string())?;
                        let unified =
                            format_unified_diff(session.authored_source(), &resulting, session.document_uri());
                        let proposed = if resulting == session.authored_source() {
                            current_rev
                        } else {
                            current_rev + 1
                        };
                        return Ok(json!({
                            "applied": false,
                            "dry_run": true,
                            "revision": current_rev,
                            "proposed_revision": proposed,
                            "unified_diff": unified,
                            "resulting_source": resulting,
                            "history": history_json(&session.history_snapshot(), None),
                        }));
                    }
                    let mut tx = Transaction::new(label.clone(), edits);
                    tx.expected_revision = expected_revision;
                    session
                        .document
                        .preview_transact(tx)
                        .map_err(|e| e.to_string())?
                }
                Payload::Patches(patches) => {
                    if session.uses_rust_source() {
                        let resulting = TextPatch::apply_all(session.authored_source(), patches)
                            .map_err(|e| e.to_string())?;
                        let unified =
                            format_unified_diff(session.authored_source(), &resulting, session.document_uri());
                        let proposed = if resulting == session.authored_source() {
                            current_rev
                        } else {
                            current_rev + 1
                        };
                        return Ok(json!({
                            "applied": false,
                            "dry_run": true,
                            "revision": current_rev,
                            "proposed_revision": proposed,
                            "unified_diff": unified,
                            "resulting_source": resulting,
                            "history": history_json(&session.history_snapshot(), None),
                        }));
                    }
                    session
                        .document
                        .preview_text_patches(expected_revision, label.clone(), patches)
                        .map_err(|e| e.to_string())?
                }
                Payload::UnifiedDiff(diff_str) => {
                    if session.uses_rust_source() {
                        let patches = parse_unified_diff(session.authored_source(), &diff_str)
                            .map_err(|e| e.to_string())?;
                        let resulting = TextPatch::apply_all(session.authored_source(), patches)
                            .map_err(|e| e.to_string())?;
                        let unified =
                            format_unified_diff(session.authored_source(), &resulting, session.document_uri());
                        let proposed = if resulting == session.authored_source() {
                            current_rev
                        } else {
                            current_rev + 1
                        };
                        return Ok(json!({
                            "applied": false,
                            "dry_run": true,
                            "revision": current_rev,
                            "proposed_revision": proposed,
                            "unified_diff": unified,
                            "resulting_source": resulting,
                            "history": history_json(&session.history_snapshot(), None),
                        }));
                    }
                    session
                        .document
                        .preview_unified_diff(expected_revision, label.clone(), &diff_str)
                        .map_err(|e| e.to_string())?
                }
            };
            return Ok(json!({
                "applied": false,
                "dry_run": true,
                "revision": current_rev,
                "proposed_revision": preview.change.revision,
                "change": changeset_json(&preview.change),
                "unified_diff": preview.unified_diff,
                "resulting_source": preview.resulting_source,
                "history": history_json(&session.history_snapshot(), None),
            }));
        }

        // Commit transaction atomically.
        let (before_source, change, uri, after_source, history, preview_status) = {
            let mut session_guard = session_rc
                .try_borrow_mut()
                .map_err(|_| "Designer Studio session is busy".to_owned())?;
            let prev_suppress = session_guard.suppress_bridge_event;
            session_guard.suppress_bridge_event = true;
            let before_source = session_guard.authored_source().to_owned();
            let result: Result<ChangeSet, String> = (|| {
                match payload {
                    Payload::Edits(edits) => {
                        if let Some(expected) = expected_revision {
                            session_guard
                                .apply_at(expected, label.clone(), edits)
                                .map_err(|e| e.to_string())
                        } else {
                            session_guard
                                .apply(label.clone(), edits)
                                .map_err(|e| e.to_string())
                        }
                    }
                    Payload::Patches(patches) => {
                        session_guard.ensure_writable().map_err(|e| e.to_string())?;
                        if let Some(expected) = expected_revision {
                            if expected != session_guard.document.revision() {
                                return Err(DesignerError::RevisionConflict {
                                    expected,
                                    actual: session_guard.document.revision(),
                                }
                                .to_string());
                            }
                        }
                        if session_guard.uses_rust_source() {
                            let next_source =
                                TextPatch::apply_all(session_guard.authored_source(), patches)
                                    .map_err(|e| e.to_string())?;
                            let session_ref = &mut *session_guard;
                            let update = session_ref
                                .rust
                                .as_mut()
                                .expect("rust document")
                                .update(&mut session_ref.document, next_source.into(), &label, true)
                                .map_err(|e| e.to_string())?;
                            session_ref.changed(true);
                            Ok(update.change)
                        } else {
                            let c = session_guard
                                .commit_xaml_patches(label.clone(), patches)
                                .map_err(|e| e.to_string())?;
                            session_guard.changed(true);
                            Ok(c)
                        }
                    }
                    Payload::UnifiedDiff(diff_str) => session_guard
                        .apply_unified_diff(expected_revision, label.clone(), &diff_str)
                        .map_err(|e| e.to_string()),
                }
            })();
            session_guard.suppress_bridge_event = prev_suppress;
            let change = result?;
            (
                before_source,
                change,
                session_guard.document_uri().to_owned(),
                session_guard.authored_source().to_owned(),
                session_guard.history_snapshot(),
                session_guard.preview_status().clone(),
            )
        };

        self.refresh_workspace();

        let (r2s, s2r) = {
            let session = session_rc.borrow();
            collect_bindings(&session)
        };
        let unified_diff = format_unified_diff(&before_source, &after_source, &uri);
        let applied = !change.is_empty();

        if applied {
            RuntimeEvents::emit(
                "document_changed",
                "ferroui://studio/document",
                json!({
                    "uri": uri,
                    "label": change.label,
                    "previousRevision": change.previous_revision,
                    "revision": change.revision,
                    "inserted": change.inserted,
                    "removed": change.removed,
                    "changed": change.changed,
                    "canUndo": history.can_undo,
                    "canRedo": history.can_redo,
                }),
            );
        }

        Ok(json!({
            "applied": applied,
            "dry_run": false,
            "previous_revision": change.previous_revision,
            "revision": change.revision,
            "label": change.label,
            "change": changeset_json(&change),
            "unified_diff": unified_diff,
            "history": history_json(&history, None),
            "preview_status": preview_status_json(&preview_status),
            "bindings": bindings_json(&r2s, &s2r),
        }))
    }

    fn undo(&self, args: &Value) -> Result<Value, String> {
        let session_rc = self.session()?;
        let steps = args["steps"].as_u64().unwrap_or(1) as usize;
        let expected_revision = args["expected_revision"].as_u64();

        let (before_source, change, uri, after_source, history, preview_status) = {
            let mut session = session_rc
                .try_borrow_mut()
                .map_err(|_| "Designer Studio session is busy".to_owned())?;
            if let Some(expected) = expected_revision {
                if expected != session.document.revision() {
                    return Err(DesignerError::RevisionConflict {
                        expected,
                        actual: session.document.revision(),
                    }
                    .to_string());
                }
            }
            let before_source = session.authored_source().to_owned();
            let prev_suppress = session.suppress_bridge_event;
            session.suppress_bridge_event = true;
            let result = session.undo_steps(steps).map_err(|e| e.to_string());
            session.suppress_bridge_event = prev_suppress;
            let change = result?;
            (
                before_source,
                change,
                session.document_uri().to_owned(),
                session.authored_source().to_owned(),
                session.history_snapshot(),
                session.preview_status().clone(),
            )
        };

        self.refresh_workspace();

        let (r2s, s2r) = {
            let session = session_rc.borrow();
            collect_bindings(&session)
        };
        let unified_diff = format_unified_diff(&before_source, &after_source, &uri);

        RuntimeEvents::emit(
            "document_undone",
            "ferroui://studio/document",
            json!({
                "uri": uri,
                "steps": steps,
                "previousRevision": change.previous_revision,
                "revision": change.revision,
                "canUndo": history.can_undo,
                "canRedo": history.can_redo,
            }),
        );

        Ok(json!({
            "steps": steps,
            "previous_revision": change.previous_revision,
            "revision": change.revision,
            "change": changeset_json(&change),
            "unified_diff": unified_diff,
            "history": history_json(&history, None),
            "preview_status": preview_status_json(&preview_status),
            "bindings": bindings_json(&r2s, &s2r),
        }))
    }

    fn redo(&self, args: &Value) -> Result<Value, String> {
        let session_rc = self.session()?;
        let steps = args["steps"].as_u64().unwrap_or(1) as usize;
        let expected_revision = args["expected_revision"].as_u64();

        let (before_source, change, uri, after_source, history, preview_status) = {
            let mut session = session_rc
                .try_borrow_mut()
                .map_err(|_| "Designer Studio session is busy".to_owned())?;
            if let Some(expected) = expected_revision {
                if expected != session.document.revision() {
                    return Err(DesignerError::RevisionConflict {
                        expected,
                        actual: session.document.revision(),
                    }
                    .to_string());
                }
            }
            let before_source = session.authored_source().to_owned();
            let prev_suppress = session.suppress_bridge_event;
            session.suppress_bridge_event = true;
            let result = session.redo_steps(steps).map_err(|e| e.to_string());
            session.suppress_bridge_event = prev_suppress;
            let change = result?;
            (
                before_source,
                change,
                session.document_uri().to_owned(),
                session.authored_source().to_owned(),
                session.history_snapshot(),
                session.preview_status().clone(),
            )
        };

        self.refresh_workspace();

        let (r2s, s2r) = {
            let session = session_rc.borrow();
            collect_bindings(&session)
        };
        let unified_diff = format_unified_diff(&before_source, &after_source, &uri);

        RuntimeEvents::emit(
            "document_redone",
            "ferroui://studio/document",
            json!({
                "uri": uri,
                "steps": steps,
                "previousRevision": change.previous_revision,
                "revision": change.revision,
                "canUndo": history.can_undo,
                "canRedo": history.can_redo,
            }),
        );

        Ok(json!({
            "steps": steps,
            "previous_revision": change.previous_revision,
            "revision": change.revision,
            "change": changeset_json(&change),
            "unified_diff": unified_diff,
            "history": history_json(&history, None),
            "preview_status": preview_status_json(&preview_status),
            "bindings": bindings_json(&r2s, &s2r),
        }))
    }
}
