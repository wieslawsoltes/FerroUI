//! Bounded Cartesian comparisons of real preview environments and authored states.
//! Planning observes source only; every descriptor is validated before a host adds any card.
use crate::{
    DefinitionPreviewOptions, MAX_PREVIEW_STAGES, PREVIEW_SIZE_PRESETS, PreviewFlowDirection,
    PreviewSourceAnchor, PreviewStageConfiguration, PreviewStageSpec, PreviewStageState,
    PreviewStageTarget, PreviewTheme,
};
use ferroui_designer_animation::VisualStateGroup;
use ferroui_designer_core::Document;
use ferroui_designer_tools::ComponentKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewStageMatrixSize {
    pub name: String,
    pub width: f64,
    pub height: f64,
}

impl PreviewStageMatrixSize {
    pub fn presets() -> Vec<Self> {
        PREVIEW_SIZE_PRESETS
            .iter()
            .map(|size| Self {
                name: size
                    .name
                    .split('·')
                    .next()
                    .unwrap_or(size.name)
                    .trim()
                    .into(),
                width: size.width,
                height: size.height,
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewStageStateAxis {
    pub owner: PreviewSourceAnchor,
    pub group: String,
    pub states: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewStageSampleContent {
    pub name: String,
    pub content: String,
}

/// An empty environment axis keeps the base stage's value. Each nonempty axis
/// participates in the Cartesian product. State axes override only their named
/// owner/group; the base stage's other selected state endpoints remain intact.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewStageMatrix {
    #[serde(default)]
    pub sizes: Vec<PreviewStageMatrixSize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sample_sizes: Vec<PreviewStageMatrixSize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sample_contents: Vec<PreviewStageSampleContent>,
    #[serde(default)]
    pub themes: Vec<PreviewTheme>,
    #[serde(default)]
    pub directions: Vec<PreviewFlowDirection>,
    #[serde(default)]
    pub design_time_data: Vec<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub design_fixtures: Vec<String>,
    #[serde(default)]
    pub state_groups: Vec<PreviewStageStateAxis>,
}

impl PreviewStageMatrix {
    /// Validate descriptors and count without allocating the expanded product.
    pub fn count(&self) -> Result<usize, String> {
        if self.sizes.len() > MAX_PREVIEW_STAGES
            || self.sample_sizes.len() > MAX_PREVIEW_STAGES
            || self.sample_contents.len() > MAX_PREVIEW_STAGES
            || self.themes.len() > 4
            || self.directions.len() > 3
            || self.design_time_data.len() > 2
            || self.design_fixtures.len() > MAX_PREVIEW_STAGES
            || self.state_groups.len() > 32
        {
            return Err("The comparison contains too many values on an axis".into());
        }
        size_axis(&self.sizes, |size| {
            crate::PreviewEnvironment {
                width: size.width,
                height: size.height,
                ..Default::default()
            }
            .validate()
        })?;
        size_axis(&self.sample_sizes, |size| {
            DefinitionPreviewOptions {
                width: size.width,
                height: size.height,
                ..Default::default()
            }
            .validate()
        })?;
        let mut names = BTreeSet::new();
        let mut contents = BTreeSet::new();
        for sample in &self.sample_contents {
            label(&sample.name, 64, "Sample content name")?;
            DefinitionPreviewOptions::validate_sample_content(&sample.content)?;
            if !names.insert(&sample.name) || !contents.insert(&sample.content) {
                return Err("Sample content variations must have distinct names and values".into());
            }
        }
        unique(&self.themes, "themes")?;
        unique(&self.directions, "reading directions")?;
        unique(&self.design_time_data, "design-data modes")?;
        unique(&self.design_fixtures, "design fixtures")?;
        for fixture in &self.design_fixtures {
            ferroui_designer_core::design_fixtures::validate_name(fixture)?;
        }
        if !self.design_fixtures.is_empty() && self.design_time_data.contains(&false) {
            return Err("A named fixture requires design-time data".into());
        }
        let mut groups = BTreeSet::new();
        for axis in &self.state_groups {
            axis.owner.validate()?;
            label(&axis.group, 256, "State group")?;
            if axis.states.is_empty() || axis.states.len() > MAX_PREVIEW_STAGES {
                return Err("Select between 1 and 16 values for each state axis".into());
            }
            if !groups.insert((
                serde_json::to_string(&axis.owner).map_err(|error| error.to_string())?,
                &axis.group,
            )) {
                return Err(
                    "A state group on one owner may appear only once in a comparison".into(),
                );
            }
            for state in &axis.states {
                label(state, 256, "Visual state")?;
            }
            unique(&axis.states, "visual states")?;
        }
        let lengths = [
            self.sizes.len(),
            self.sample_sizes.len(),
            self.sample_contents.len(),
            self.themes.len(),
            self.directions.len(),
            self.design_time_data.len(),
            self.design_fixtures.len(),
        ];
        let mut count = 1_usize;
        for length in lengths
            .into_iter()
            .chain(self.state_groups.iter().map(|axis| axis.states.len()))
        {
            count = count
                .checked_mul(length.max(1))
                .ok_or("The comparison is too large")?;
        }
        Ok(count)
    }

    /// Produce deterministic configurations using the current authored source.
    /// Invalid/ambiguous owners, definitions and state names reject the entire plan.
    /// Native rendering failures after installation remain individual card diagnostics.
    pub fn expand(
        &self,
        base: &PreviewStageConfiguration,
        document: &Document,
        available: usize,
    ) -> Result<Vec<PreviewStageConfiguration>, String> {
        if !self.design_fixtures.is_empty() {
            return Err("Expand named fixtures using the stage's source context".into());
        }
        self.expand_specs(&base.clone().into(), document, available, &[])
            .map(|specs| specs.into_iter().map(|spec| spec.configuration).collect())
    }

    pub(crate) fn expand_specs(
        &self,
        base: &PreviewStageSpec,
        document: &Document,
        available: usize,
        fixtures: &[String],
    ) -> Result<Vec<PreviewStageSpec>, String> {
        base.validate()?;
        let count = self.count()?;
        if count > available.min(MAX_PREVIEW_STAGES) {
            return Err(format!(
                "This comparison creates {count} stages, but only {} of {MAX_PREVIEW_STAGES} slots are available. Reduce the selected variations or remove stages.",
                available.min(MAX_PREVIEW_STAGES)
            ));
        }
        if !document.is_valid() {
            return Err("Repair the comparison source before selecting authored states".into());
        }
        for fixture in &self.design_fixtures {
            if !fixtures.contains(fixture) {
                return Err(format!(
                    "Unknown design fixture '{fixture}' in the stage source"
                ));
            }
        }
        let samples = template_axes(&base.configuration, document)?;
        if !self.sample_sizes.is_empty() && !samples.sizes {
            return Err(
                "Choose a template, theme, or style preview to vary its sample size".into(),
            );
        }
        if !self.sample_contents.is_empty() && !samples.contents {
            return Err("Choose a definition with a supported sample content property".into());
        }
        let scope = match &base.configuration.target {
            PreviewStageTarget::Document => document.ast().root(),
            PreviewStageTarget::Definition { anchor, .. } => anchor.resolve(document)?,
        };
        let groups = VisualStateGroup::read(document);
        for axis in &self.state_groups {
            let owner = axis.owner.resolve(document)?;
            if !document.ast().subtree(scope).any(|node| node.id == owner) {
                return Err(format!(
                    "State group '{}' is outside this preview's authored scope",
                    axis.group
                ));
            }
            let matches = groups
                .iter()
                .filter(|group| group.owner == owner && group.name == axis.group)
                .collect::<Vec<_>>();
            let [group] = matches.as_slice() else {
                return Err(format!(
                    "State group '{}' is missing or ambiguous",
                    axis.group
                ));
            };
            group.validate().map_err(|error| error.to_string())?;
            for state in &axis.states {
                if !group.states.iter().any(|value| value.name == *state) {
                    return Err(format!("Unknown state '{state}' in group '{}'", axis.group));
                }
            }
        }
        let mut variants = vec![(base.clone(), Vec::<String>::new())];
        multiply(&mut variants, &self.sizes, |spec, size| {
            spec.configuration.environment.width = size.width;
            spec.configuration.environment.height = size.height;
            size.name.clone()
        });
        multiply(&mut variants, &self.sample_sizes, |spec, size| {
            if let PreviewStageTarget::Definition { options, .. } = &mut spec.configuration.target {
                options.width = size.width;
                options.height = size.height;
            }
            format!("Sample {}", size.name)
        });
        multiply(&mut variants, &self.sample_contents, |spec, sample| {
            if let PreviewStageTarget::Definition { options, .. } = &mut spec.configuration.target {
                options.sample_content.clone_from(&sample.content);
                options.sample_content_override = true;
            }
            format!("Content {}", sample.name)
        });
        multiply(&mut variants, &self.themes, |spec, theme| {
            spec.configuration.environment.theme = *theme;
            match theme {
                PreviewTheme::Light => "Light",
                PreviewTheme::Dark => "Dark",
                PreviewTheme::Inherit => "App theme",
                PreviewTheme::HighContrast => "High contrast",
            }
            .into()
        });
        multiply(&mut variants, &self.directions, |spec, direction| {
            spec.configuration.environment.flow_direction = *direction;
            match direction {
                PreviewFlowDirection::Inherit => "Inherited direction",
                PreviewFlowDirection::LeftToRight => "LTR",
                PreviewFlowDirection::RightToLeft => "RTL",
            }
            .into()
        });
        multiply(&mut variants, &self.design_time_data, |spec, enabled| {
            spec.configuration.design_time_data = *enabled;
            if *enabled {
                "Design data"
            } else {
                "Runtime data"
            }
            .into()
        });
        multiply(&mut variants, &self.design_fixtures, |spec, fixture| {
            spec.configuration.design_time_data = true;
            spec.design_fixture = Some(fixture.clone());
            format!("Fixture {fixture}")
        });
        for axis in &self.state_groups {
            multiply(&mut variants, &axis.states, |spec, state| {
                let config = &mut spec.configuration;
                config.states.retain(|selected| {
                    selected.owner != axis.owner || selected.group != axis.group
                });
                config.states.push(PreviewStageState {
                    owner: axis.owner.clone(),
                    group: axis.group.clone(),
                    state: state.clone(),
                });
                format!("{}={state}", axis.group)
            });
        }
        let mut names = BTreeSet::new();
        variants
            .into_iter()
            .enumerate()
            .map(|(index, (mut spec, labels))| {
                let config = &mut spec.configuration;
                let base_name = &base.configuration.name;
                let full = if labels.is_empty() {
                    format!("{base_name} · Copy")
                } else {
                    format!("{base_name} · {}", labels.join(" · "))
                };
                config.name = bounded_name(&full, index, false);
                let mut suffix = index;
                while names.contains(&config.name) {
                    config.name = bounded_name(&full, suffix, true);
                    suffix += 1;
                }
                names.insert(config.name.clone());
                for state in &config.states {
                    let owner = state.owner.resolve(document)?;
                    if !document.ast().subtree(scope).any(|node| node.id == owner) {
                        return Err(format!(
                            "State group '{}' is outside this preview's authored scope",
                            state.group
                        ));
                    }
                    let matching = groups
                        .iter()
                        .filter(|group| group.owner == owner && group.name == state.group)
                        .collect::<Vec<_>>();
                    let [group] = matching.as_slice() else {
                        return Err(format!(
                            "State group '{}' is missing or ambiguous",
                            state.group
                        ));
                    };
                    group.validate().map_err(|error| error.to_string())?;
                    if !group.states.iter().any(|value| value.name == state.state) {
                        return Err(format!(
                            "Unknown state '{}' in group '{}'",
                            state.state, state.group
                        ));
                    }
                }
                spec.validate()?;
                Ok(spec)
            })
            .collect()
    }
}

#[derive(Default)]
pub(crate) struct TemplateMatrixAxes {
    pub(crate) sizes: bool,
    pub(crate) contents: bool,
}

pub(crate) fn template_axes(
    base: &PreviewStageConfiguration,
    document: &Document,
) -> Result<TemplateMatrixAxes, String> {
    let PreviewStageTarget::Definition {
        anchor, options, ..
    } = &base.target
    else {
        return Ok(TemplateMatrixAxes::default());
    };
    let scope = crate::definition_projection::scope_for(
        document,
        anchor.resolve(document)?,
        options.clone(),
        Vec::new(),
    )?;
    if scope.kind == ComponentKind::DataTemplate {
        return Ok(TemplateMatrixAxes {
            sizes: true,
            contents: true,
        });
    }
    let sizes = matches!(
        scope.kind,
        ComponentKind::ControlTemplate | ComponentKind::ControlTheme | ComponentKind::Style
    );
    let contents = sizes
        && document.ast().node(scope.node).is_some_and(|node| {
            crate::definition_projection::target_type(
                document,
                node,
                options.target_type.as_deref(),
            )
            .is_ok_and(|(_, name)| {
                crate::definition_projection::sample_content_property(&name).is_some()
            })
        });
    Ok(TemplateMatrixAxes { sizes, contents })
}

fn size_axis(
    values: &[PreviewStageMatrixSize],
    validate: impl Fn(&PreviewStageMatrixSize) -> Result<(), String>,
) -> Result<(), String> {
    let mut names = BTreeSet::new();
    let mut dimensions = BTreeSet::new();
    for size in values {
        label(&size.name, 64, "Size name")?;
        if !names.insert(&size.name)
            || !dimensions.insert((size.width.to_bits(), size.height.to_bits()))
        {
            return Err("Comparison sizes must have distinct names and dimensions".into());
        }
        validate(size)?;
    }
    Ok(())
}

fn multiply<T>(
    variants: &mut Vec<(PreviewStageSpec, Vec<String>)>,
    values: &[T],
    update: impl Fn(&mut PreviewStageSpec, &T) -> String,
) {
    if values.is_empty() {
        return;
    }
    *variants = variants
        .iter()
        .flat_map(|(base, labels)| {
            values.iter().map(|value| {
                let mut config = base.clone();
                let mut labels = labels.clone();
                labels.push(update(&mut config, value));
                (config, labels)
            })
        })
        .collect();
}

fn unique<T: PartialEq>(values: &[T], name: &str) -> Result<(), String> {
    if values
        .iter()
        .enumerate()
        .any(|(index, value)| values[..index].contains(value))
    {
        Err(format!("Choose distinct {name} in a comparison"))
    } else {
        Ok(())
    }
}

fn label(value: &str, limit: usize, name: &str) -> Result<(), String> {
    if value.trim().is_empty() || value.len() > limit || value.contains('\0') {
        Err(format!("{name} must be nonempty and at most {limit} bytes"))
    } else {
        Ok(())
    }
}

fn bounded_name(full: &str, index: usize, force_suffix: bool) -> String {
    if full.len() <= 128 && !force_suffix {
        return full.into();
    }
    let suffix = format!(" … {}", index + 1);
    let mut end = (128 - suffix.len()).min(full.len());
    while !full.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{suffix}", full[..end].trim_end())
}

#[cfg(test)]
#[path = "preview_stage_matrix_tests.rs"]
mod tests;
