//! Interpret saved designer references against the same paths used at preview time.
use super::token;
use crate::{Result, require};
use ferroui_designer_core::TextPatch;
use ferroui_designer_project::{
    XamlFileMove, canonical_file_uri, file_path, file_uri, relative_asset_uri, relative_file_path,
};
use serde::{Deserialize, Deserializer, de::Error};
use serde_json::value::RawValue;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
pub(super) struct StageSet<'a> {
    version: u32,
    #[serde(borrow)]
    stages: Vec<Stage<'a>>,
}

#[derive(Deserialize)]
struct Stage<'a> {
    #[serde(rename = "name")]
    _name: String,
    #[serde(rename = "environment")]
    _environment: StageEnvironment,
    #[serde(borrow)]
    source_uri: &'a RawValue,
    #[serde(borrow)]
    target: Option<StageTarget<'a>>,
}

#[derive(Deserialize)]
struct StageTarget<'a> {
    kind: String,
    #[serde(default, borrow, deserialize_with = "included_consumer_source")]
    consumer: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct StageConsumer<'a> {
    kind: String,
    #[serde(borrow)]
    source_uri: Option<&'a RawValue>,
}

fn included_consumer_source<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<&'de RawValue>, D::Error>
where
    D: Deserializer<'de>,
{
    let Some(consumer) = Option::<StageConsumer<'_>>::deserialize(deserializer)? else {
        return Ok(None);
    };
    if consumer.kind != "included" {
        return Ok(None);
    }
    let uri = consumer
        .source_uri
        .ok_or_else(|| D::Error::missing_field("source_uri"))?;
    token::string(uri).map_err(D::Error::custom)?;
    Ok(Some(uri))
}

#[derive(Deserialize)]
struct StageEnvironment {
    #[serde(rename = "width")]
    _width: f64,
    #[serde(rename = "height")]
    _height: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Scenario<'a> {
    version: u32,
    #[serde(borrow)]
    document: &'a RawValue,
    #[serde(borrow)]
    prototype: Option<Prototype<'a>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Prototype<'a> {
    stage_set: String,
    #[serde(borrow)]
    sources: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct Remap<'a> {
    #[serde(borrow)]
    path: &'a RawValue,
}

impl Scenario<'_> {
    pub(super) fn moved_stage_keys<'a>(
        &self,
        base: &Path,
        stages: &'a BTreeMap<&str, BTreeSet<String>>,
    ) -> Option<&'a BTreeSet<String>> {
        let uri = resolved_path(base, &self.prototype.as_ref()?.stage_set)?;
        stages.get(uri.as_str())
    }
}

pub(super) struct Move<'a> {
    movement: &'a XamlFileMove,
    destination: PathBuf,
}

impl<'a> Move<'a> {
    pub(super) fn new(movement: &'a XamlFileMove) -> Result<Self> {
        Ok(Self {
            movement,
            destination: file_path(&movement.to)?,
        })
    }

    pub(super) fn stage_patches(
        &self,
        source: &str,
        manifest: StageSet<'_>,
    ) -> Result<(Vec<TextPatch>, BTreeSet<String>)> {
        let mut keys = BTreeSet::new();
        let mut patches = Vec::new();
        for stage in manifest.stages {
            let consumer = stage
                .target
                .filter(|target| target.kind == "definition")
                .and_then(|target| target.consumer);
            for site in std::iter::once(stage.source_uri).chain(consumer) {
                let Ok(uri) = token::string(site) else {
                    continue;
                };
                if canonical_file_uri(&uri).is_ok_and(|resolved| resolved == self.movement.from) {
                    require(
                        (1..=4).contains(&manifest.version),
                        "Update the saved stage set before moving its source",
                    )?;
                    patches.push(token::replace(source, site, &self.movement.to)?);
                    keys.insert(uri);
                }
            }
        }
        Ok((patches, keys))
    }

    pub(super) fn scenario_patches(
        &self,
        uri: &str,
        base: &Path,
        source: &str,
        scenario: Scenario<'_>,
        changed: Option<&BTreeSet<String>>,
    ) -> Result<Vec<TextPatch>> {
        let mut patches = Vec::new();
        self.patch_path(base, source, scenario.document, &mut patches)?;
        if let Some(Prototype {
            sources: Some(remaps),
            ..
        }) = scenario.prototype
        {
            let mut destinations = BTreeSet::new();
            let mut conflict = false;
            let mut rekeyed = false;
            for (key, value) in token::entries(remaps)? {
                let name = token::string(key).map_err(token::error)?;
                let remap = serde_json::from_str::<Remap<'_>>(value.get()).map_err(token::error)?;
                self.patch_path(base, source, remap.path, &mut patches)?;
                let destination = if changed.is_some_and(|keys| keys.contains(&name)) {
                    patches.push(token::replace(source, key, &self.movement.to)?);
                    rekeyed = true;
                    self.movement.to.clone()
                } else {
                    name
                };
                conflict |= !destinations.insert(destination);
            }
            require(
                !rekeyed || !conflict,
                format!(
                    "Resolve the duplicate prototype source remap before moving the file: {uri}"
                ),
            )?;
        }
        require(
            patches.is_empty() || scenario.version == 1,
            format!("Update the saved scenario before moving its source: {uri}"),
        )?;
        Ok(patches)
    }

    fn patch_path(
        &self,
        base: &Path,
        source: &str,
        value: &RawValue,
        patches: &mut Vec<TextPatch>,
    ) -> Result<()> {
        let path = token::string(value).map_err(token::error)?;
        if resolved_path(base, &path).as_deref() == Some(self.movement.from.as_str()) {
            let next = if Path::new(&path).is_absolute() {
                self.destination.to_string_lossy().into_owned()
            } else {
                let relative = relative_file_path(base, &self.destination)?;
                if path.starts_with("./") && !relative.starts_with("../") {
                    format!("./{relative}")
                } else {
                    relative
                }
            };
            patches.push(token::replace(source, value, &next)?);
        }
        Ok(())
    }

    pub(super) fn may_reference(&self, source: &str) -> bool {
        let Some(name) = file_path(&self.movement.from)
            .ok()
            .and_then(|path| path.file_name()?.to_str().map(str::to_owned))
        else {
            return false;
        };
        source.contains(&name)
            || relative_asset_uri(&name).is_some_and(|name| source.contains(&name))
    }
}

fn resolved_path(base: &Path, path: &str) -> Option<String> {
    file_uri(base.join(path).canonicalize().ok()?).ok()
}
