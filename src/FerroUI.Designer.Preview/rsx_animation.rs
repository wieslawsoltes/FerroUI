use crate::document::DesignDocument;
use ferroui_designer_animation::KeyframeEdit;
use ferroui_designer_core::{NodeId, SourceSpan, TextPatch};
use ferroui_designer_language::LineIndex;
use ferroui_designer_project::RustModuleSources;
use ferroui_designer_rsx::{RsxAnimation, RsxAnimationIssue, RsxCatalog, RsxStateGroup};
use ferroui_remote_protocol::designer::{DesignAnimationProgram, DesignAnimationSourcePatch};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::rc::Rc;

mod states;
pub(crate) use states::{state_edit, state_patches};
mod hosted_states;

mod keyframes;
pub(crate) use keyframes::keyframe_edit;
mod programs;
pub(crate) use programs::{clip_placement_edit, clip_placement_patches, program_edit, program_patches};

struct StateOwnerMapping {
    ordinal: usize,
    line: u32,
    can_create: bool,
}

pub(crate) struct AuthoredRsxFrame {
    pub(crate) uri: String,
    source: Box<str>,
    modules: Option<Rc<RustModuleSources>>,
    invocation: SourceSpan,
    pub(crate) scope: AuthoredRustScope,
    clips: BTreeMap<NodeId, RsxAnimation>,
    catalog: RsxCatalog,
    states: BTreeMap<(NodeId, String), RsxStateGroup>,
    state_owners: BTreeMap<NodeId, StateOwnerMapping>,
    clip_owners: BTreeMap<NodeId, (usize, u32)>,
    issues: Vec<RsxAnimationIssue>,
}

#[derive(Clone, serde::Serialize)]
pub(crate) struct AuthoredRustScope {
    active: ferroui_designer_language::Range,
    blocks: Vec<ferroui_designer_language::Range>,
}

impl AuthoredRsxFrame {
    pub(crate) fn source(&self) -> &str { &self.source }

    pub(crate) fn active_range(&self) -> &ferroui_designer_language::Range {
        &self.scope.active
    }

    pub(crate) fn module_source(&self, uri: &str) -> Option<&str> {
        Some(self.modules.as_ref()?.source(uri)?.source.as_ref())
    }

    pub(crate) fn require_module_source(&self, uri: &str, source: &str) -> Result<(), String> {
        if self.module_source(uri) != Some(source) {
            return Err("The Rust module changed after the accepted preview".into());
        }
        Ok(())
    }

    pub(crate) fn module_sources(&self) -> Option<Rc<RustModuleSources>> {
        self.modules.clone()
    }

    pub(crate) fn projection(&self) -> Result<ferroui_designer_rsx::RsxProjection<'_>, String> {
        self.catalog.project_with_modules(
            &self.source,
            self.invocation.start,
            self.modules.as_deref(),
        )
    }

    pub(crate) fn capture(design: &DesignDocument<'_>, uri: &str) -> Option<Self> {
        let rsx = design.rsx.as_ref()?;
        Some(Self {
            uri: uri.into(),
            source: design.source.into(),
            modules: rsx.module_sources().cloned().map(Rc::new),
            invocation: rsx.invocation,
            scope: AuthoredRustScope {
                active: design.index.range(rsx.invocation).ok()?,
                blocks: rsx.blocks.iter().filter_map(|span| design.index.range(*span).ok()).collect(),
            },
            clips: design.rsx_animations.clone(),
            catalog: design.rsx_catalog().clone(),
            states: design.rsx_states.clone(),
            clip_owners: design.xaml.ast().nodes_in_source_order().filter_map(|node| {
                let (index, authored) = design.rsx_node(node.id)?;
                let line = design.index.position(authored.name.start).ok()?.line + 1;
                rsx.can_create_animation(index).then_some((node.id, (index, line)))
            }).collect(),
            state_owners: design.xaml.ast().nodes_in_source_order().filter_map(|node| {
                let (ordinal, authored) = design.rsx_node(node.id)?;
                let line = design.index.position(authored.name.start).ok()?.line + 1;
                Some((node.id, StateOwnerMapping { ordinal, line, can_create: rsx.can_create_state_group(ordinal) }))
            }).collect(),
            issues: rsx.animation_issues.clone(),
        })
    }

    pub(crate) fn require_source(&self, design: &DesignDocument<'_>) -> Result<(), String> {
        if design.source == self.source.as_ref()
            && design
                .rsx
                .as_ref()
                .is_some_and(|rsx| rsx.invocation == self.invocation)
        {
            Ok(())
        } else {
            Err("The rendered RSX invocation does not match the current source".into())
        }
    }

    pub(crate) fn annotate_programs(&self, models: &mut Value) {
        let index = LineIndex::new(&self.source);
        if let Some(programs) = models["programs"].as_array_mut() {
            for program in programs {
                let Some(clip) = program["id"].as_u64().and_then(|id| self.clips.get(&id)) else {
                    if program["clip"].is_object() {
                        program["clip"]["editable"] = json!(false);
                    }
                    continue;
                };
                if let Ok(range) = index.range(clip.declaration) {
                    program["sourceRange"] = json!(range);
                }
            }
        }
        self.annotate_issues(models);
    }

    pub(crate) fn annotate_states(&self, models: &mut Value, owner: Option<NodeId>) {
        let index = LineIndex::new(&self.source);
        models["creatableOwners"] = json!(self.state_owners.iter()
            .filter(|(id, source)| source.can_create && owner.is_none_or(|owner| owner == **id))
            .map(|(id, _)| id).collect::<Vec<_>>());
        models["sources"] = json!(self.states.iter().filter_map(|((id, _), group)| {
            if owner.is_some_and(|owner| owner != *id) { return None; }
            group.source_ranges(*id, &index)
        }).collect::<Vec<_>>());
    }

    pub(crate) fn state_trigger_report(&self, source: NodeId) -> Result<Option<ferroui_designer_rsx::StateTriggerReport>, String> {
        let Some(source) = self.state_owners.get(&source) else { return Ok(None) };
        Ok(self.projection()?.state_trigger_report(source.ordinal))
    }

    pub(crate) fn state_route_range(&self, args: &Value) -> Option<ferroui_designer_language::Range> {
        let group = self.states.get(&(args["owner"].as_u64()?, args["group"].as_str()?.to_owned()))?;
        let to = args["to"].as_str()?;
        let span = group.transition_span(args["from"].as_str(), to).or_else(|| group.transition_span(None, to))?;
        LineIndex::new(&self.source).range(span).ok()
    }

    pub(crate) fn annotate_issues(&self, catalog: &mut Value) {
        if self.issues.is_empty() {
            return;
        }
        let index = LineIndex::new(&self.source);
        catalog["sourceIssues"] = Value::Array(
            self.issues
                .iter()
                .filter_map(|issue| {
                    let range = index.range(issue.declaration).ok()?;
                    Some(json!({ "range": range, "reason": issue.reason }))
                })
                .collect(),
        );
    }

    pub(crate) fn map_hosted_program(&self, program: &mut DesignAnimationProgram) {
        let clip = u64::try_from(program.id)
            .ok()
            .and_then(|id| self.clips.get(&id));
        if let Some(timing) = &mut program.clip {
            timing.editable &= clip.is_some();
        }
        program.source_utf16 = clip
            .and_then(|clip| {
                i32::try_from(self.source[..clip.declaration.start].encode_utf16().count()).ok()
            })
            .unwrap_or(-1);
        if let Some(authoring) = &mut program.authoring {
            authoring.tracks.retain_mut(|track| {
                track.keys.retain(|key| {
                    let kind = serde_json::from_value(Value::String(key.value_kind.clone())).ok();
                    kind.zip(clip)
                        .is_some_and(|(kind, clip)| clip.maps_key(&track.property, key.time, kind))
                });
                !track.keys.is_empty()
            });
            if authoring.tracks.is_empty() {
                program.authoring = None;
            }
        }
    }

    pub(crate) fn hosted_patch(
        &self,
        program: i64,
        property: &str,
        edit: KeyframeEdit<'_>,
    ) -> Result<Option<DesignAnimationSourcePatch>, String> {
        let clip = u64::try_from(program)
            .ok()
            .and_then(|id| self.clips.get(&id))
            .ok_or("Choose an animation with a mapped Rust declaration")?;
        let patches = clip.author_keyframe(&self.source, &self.catalog, property, edit)?;
        let edited = TextPatch::apply_all(&self.source, patches).map_err(|error| error.to_string())?;
        crate::hosted_animation::checked_source_patch(&self.source, &edited)
    }
}
