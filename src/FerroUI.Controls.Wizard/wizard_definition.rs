//! The definition of a guided workflow: its steps, what each needs before it can be left and how
//! it is completed. Plain `serde` data, validated when a session starts.

use crate::WizardError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// How a step obtains completion evidence. Only instructional steps should use
/// `Acknowledge`; operation steps require a successful host action receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "key", rename_all = "snake_case")]
pub enum WizardCompletionRule {
    Acknowledge,
    Condition(String),
    Action(String),
}

/// A live prerequisite supplied by the host. The message explains how the user
/// can satisfy it, rather than exposing an internal condition identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WizardRequirement {
    pub key: String,
    pub message: String,
}

impl WizardRequirement {
    pub fn new(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            message: message.into(),
        }
    }
}

/// One step of a workflow: its title and instruction, the host control or region it is about,
/// its requirements and its completion rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WizardStepDefinition {
    pub id: String,
    pub title: String,
    pub instruction: String,
    /// Stable host control or semantic-region identity. The engine never
    /// interprets it or assumes that a control is currently mounted.
    pub target: Option<String>,
    pub requirements: Vec<WizardRequirement>,
    pub completion: WizardCompletionRule,
}

impl WizardStepDefinition {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        instruction: impl Into<String>,
        completion: WizardCompletionRule,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            instruction: instruction.into(),
            target: None,
            requirements: Vec::new(),
            completion,
        }
    }

    pub fn acknowledge(
        id: impl Into<String>,
        title: impl Into<String>,
        instruction: impl Into<String>,
    ) -> Self {
        Self::new(id, title, instruction, WizardCompletionRule::Acknowledge)
    }

    pub fn condition(
        id: impl Into<String>,
        title: impl Into<String>,
        instruction: impl Into<String>,
        key: impl Into<String>,
    ) -> Self {
        Self::new(
            id,
            title,
            instruction,
            WizardCompletionRule::Condition(key.into()),
        )
    }

    pub fn action(
        id: impl Into<String>,
        title: impl Into<String>,
        instruction: impl Into<String>,
        key: impl Into<String>,
    ) -> Self {
        Self::new(id, title, instruction, WizardCompletionRule::Action(key.into()))
    }

    pub fn with_target(mut self, target: impl Into<String>) -> Self {
        self.target = Some(target.into());
        self
    }

    pub fn requires(mut self, key: impl Into<String>, message: impl Into<String>) -> Self {
        self.requirements.push(WizardRequirement::new(key, message));
        self
    }
}

/// A guided workflow: its stable identity and revision, its title and summary and its steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WizardDefinition {
    pub id: String,
    /// Change this when the host changes the semantics of a workflow.
    pub revision: u32,
    pub title: String,
    pub summary: String,
    pub steps: Vec<WizardStepDefinition>,
}

impl WizardDefinition {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        steps: impl Into<Vec<WizardStepDefinition>>,
    ) -> Self {
        Self {
            id: id.into(),
            revision: 1,
            title: title.into(),
            summary: String::new(),
            steps: steps.into(),
        }
    }

    pub fn with_summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = summary.into();
        self
    }

    pub fn with_revision(mut self, revision: u32) -> Self {
        self.revision = revision;
        self
    }

    pub fn validate(&self) -> Result<(), WizardError> {
        key(&self.id, "wizard identity")?;
        text(&self.title, "wizard title", 256, false)?;
        text(&self.summary, "wizard summary", 8192, true)?;
        if self.revision == 0 {
            return invalid("wizard revision must be greater than zero");
        }
        if self.steps.is_empty() || self.steps.len() > 256 {
            return invalid("a wizard must contain between 1 and 256 steps");
        }
        let mut ids = BTreeSet::new();
        for step in &self.steps {
            key(&step.id, "step identity")?;
            if !ids.insert(&step.id) {
                return invalid(format!("duplicate step identity: {}", step.id));
            }
            text(&step.title, "step title", 256, false)?;
            text(&step.instruction, "step instruction", 8192, false)?;
            if let Some(target) = &step.target {
                key(target, "step target")?;
            }
            if step.requirements.len() > 64 {
                return invalid("a step cannot contain more than 64 requirements");
            }
            let mut requirements = BTreeSet::new();
            for requirement in &step.requirements {
                key(&requirement.key, "requirement identity")?;
                text(&requirement.message, "requirement message", 2048, false)?;
                if !requirements.insert(&requirement.key) {
                    return invalid(format!(
                        "duplicate requirement {} in step {}",
                        requirement.key, step.id
                    ));
                }
            }
            if let WizardCompletionRule::Condition(value) | WizardCompletionRule::Action(value) =
                &step.completion
            {
                key(value, "completion identity")?;
            }
        }
        Ok(())
    }

    /// All live condition identifiers consumed by this definition, in stable
    /// order. Hosts may use this to validate a condition-provider registry.
    pub fn condition_keys(&self) -> BTreeSet<&str> {
        self.steps
            .iter()
            .flat_map(|step| {
                step.requirements
                    .iter()
                    .map(|requirement| requirement.key.as_str())
                    .chain(match &step.completion {
                        WizardCompletionRule::Condition(key) => Some(key.as_str()),
                        _ => None,
                    })
            })
            .collect()
    }

    /// Deterministic compatibility fingerprint. This detects a changed
    /// definition during restore; it is not a cryptographic authorization token.
    pub fn fingerprint(&self) -> String {
        let mut hash = Fingerprint(0xcbf29ce484222325);
        hash.bytes(&self.revision.to_le_bytes());
        for value in [&self.id, &self.title, &self.summary] {
            hash.bytes(value.as_bytes());
        }
        hash.bytes(&(self.steps.len() as u64).to_le_bytes());
        for step in &self.steps {
            for value in [&step.id, &step.title, &step.instruction] {
                hash.bytes(value.as_bytes());
            }
            hash.bytes(step.target.as_deref().unwrap_or_default().as_bytes());
            hash.bytes(&(step.requirements.len() as u64).to_le_bytes());
            for requirement in &step.requirements {
                hash.bytes(requirement.key.as_bytes());
                hash.bytes(requirement.message.as_bytes());
            }
            match &step.completion {
                WizardCompletionRule::Acknowledge => hash.bytes(b"acknowledge"),
                WizardCompletionRule::Condition(key) => {
                    hash.bytes(b"condition");
                    hash.bytes(key.as_bytes());
                }
                WizardCompletionRule::Action(key) => {
                    hash.bytes(b"action");
                    hash.bytes(key.as_bytes());
                }
            }
        }
        format!("{:016x}", hash.0)
    }
}

struct Fingerprint(u64);
impl Fingerprint {
    fn bytes(&mut self, value: &[u8]) {
        for byte in (value.len() as u64).to_le_bytes().iter().chain(value) {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
    }
}

fn key(value: &str, name: &str) -> Result<(), WizardError> {
    if value.trim().is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
        invalid(format!(
            "{name} must be a nonempty identifier of at most 256 bytes"
        ))
    } else {
        Ok(())
    }
}

fn text(value: &str, name: &str, maximum: usize, empty: bool) -> Result<(), WizardError> {
    if (!empty && value.trim().is_empty())
        || value.len() > maximum
        || value
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t' && c != '\r')
    {
        invalid(format!("invalid {name}: maximum length is {maximum} bytes"))
    } else {
        Ok(())
    }
}

fn invalid<T>(message: impl Into<String>) -> Result<T, WizardError> {
    Err(WizardError::InvalidDefinition(message.into()))
}
