//! Install a checked canvas definition on an existing board without replacing its cards.
use super::{stages_sources, Projects, StageDocument, StageSource, Stages};
use ferroui_designer::{PreviewStageSourceMoves, PreviewStageSpec, PreviewStageTarget, PreviewStageTemplateConsumer, MAX_PREVIEW_STAGES};
use ferroui_designer_project::PreviewSourceBuffer;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Addition {
    configuration: PreviewStageSpec,
    sources: Vec<StageDocument>,
    #[serde(default, rename = "localSources")]
    local_sources: Vec<PreviewSourceBuffer>,
}

impl Stages {
    pub(super) fn add_definition(&mut self, addition: Addition, projects: &Projects) -> Result<(), String> {
        let Addition { configuration, sources, local_sources } = addition;
        let active = self.active.as_deref().ok_or("Open a Stages board")?;
        let spec = &configuration.configuration;
        if spec.source_uri != active {
            return Err("Open the definition's own Stages board before pinning it".into());
        }
        let PreviewStageTarget::Definition { consumer, .. } = &spec.target else {
            return Err("Pin an authored definition from the current Design preview".into());
        };
        let mut expected = BTreeSet::from([active]);
        if let Some(PreviewStageTemplateConsumer::Included { source_uri, .. }) = consumer {
            expected.insert(source_uri);
        }
        let supplied: BTreeSet<_> = sources.iter().map(|source| source.authored.uri.as_str()).collect();
        if supplied != expected || sources.len() != expected.len() {
            return Err("Supply the current authored definition and its consumer source".into());
        }
        let mut prospective = self.board.stage_set();
        if prospective.stages.len() >= MAX_PREVIEW_STAGES {
            return Err("A preview board supports at most 16 stages".into());
        }
        prospective.stages.push(configuration.clone());
        prospective.validate()?;
        let mut updated = BTreeMap::new();
        for source in sources {
            let uri = source.authored.uri.clone();
            let entry = StageSource::parse(source, self.sources.get(&uri), projects, &local_sources)?;
            updated.insert(uri, entry);
        }
        let merged = self.sources.iter().filter(|(uri, _)| !updated.contains_key(*uri)).chain(&updated);
        stages_sources::sync_board(&mut self.board, active, merged.map(|(uri, entry)| (uri.as_str(), entry)), &PreviewStageSourceMoves::default())?;
        self.board.add_spec(configuration)?;
        self.sources.extend(updated);
        Ok(())
    }
}
