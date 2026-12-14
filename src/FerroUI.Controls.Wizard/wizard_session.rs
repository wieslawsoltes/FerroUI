//! The state of a guided workflow in a host: the current step, the live conditions, the
//! completion evidence and the outstanding action. It never runs an operation.

use crate::{WizardCompletionRule, WizardDefinition, WizardStepDefinition};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

// usize atomics are available on the supported native and wasm32 targets. Do
// not wrap: an old asynchronous receipt must never become a valid new receipt.
static NEXT_ID: AtomicUsize = AtomicUsize::new(1);

fn next_id() -> Result<usize, WizardError> {
    let mut current = NEXT_ID.load(Ordering::Relaxed);
    loop {
        let next = current
            .checked_add(1)
            .ok_or(WizardError::IdentityExhausted)?;
        match NEXT_ID.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return Ok(current),
            Err(observed) => current = observed,
        }
    }
}

/// Whether a guide runs, was completed or was closed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(i32)]
pub enum WizardStatus {
    /// A step is current.
    #[default]
    Active = 0,
    /// The last step was left with Next.
    Completed = 1,
    /// The guide was closed.
    Cancelled = 2,
}

/// Where [`WizardSession::next`] went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardAdvance {
    Step { index: usize },
    Completed,
}

/// Whether the current step can be left, and why not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WizardStepReadiness {
    Ready,
    Blocked(Vec<String>),
    WaitingForAction,
    ActionInProgress,
    Inactive,
}

/// A correlation ticket for one host operation, not a permission or an
/// authorization token. Only a successful receipt for the outstanding ticket
/// can satisfy an action step. The token is a string so JavaScript and JSON
/// never truncate an integer identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WizardActionTicket {
    token: String,
    key: String,
    step_id: String,
    scope: String,
}

impl WizardActionTicket {
    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn step_id(&self) -> &str {
        &self.step_id
    }

    pub fn scope(&self) -> &str {
        &self.scope
    }
}

/// The result of a host operation, reported with [`WizardSession::resolve_action`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WizardActionOutcome {
    Succeeded,
    Failed(String),
    Cancelled,
}

/// A conservative, versioned navigation bookmark. Host conditions, operation
/// proofs, and outstanding action tickets are deliberately not persisted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WizardCheckpoint {
    pub schema_version: u32,
    pub definition_id: String,
    pub definition_revision: u32,
    pub definition_fingerprint: String,
    pub scope: String,
    pub current_step: String,
    pub acknowledged_steps: Vec<String>,
    pub was_completed: bool,
}

/// Why a definition, a transition or a receipt was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum WizardError {
    InvalidDefinition(String),
    NotActive,
    Busy,
    AtFirstStep,
    UnknownStep(String),
    LockedStep(String),
    RequirementsNotMet(Vec<String>),
    CompletionPending,
    NotAnActionStep,
    WrongAction { expected: String, actual: String },
    StaleAction,
    IdentityExhausted,
    IncompatibleCheckpoint,
    InvalidCheckpoint(String),
}

impl fmt::Display for WizardError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDefinition(message) => write!(formatter, "Invalid wizard: {message}"),
            Self::NotActive => formatter.write_str("The guide is not active."),
            Self::Busy => formatter.write_str("Wait for the current action to finish."),
            Self::AtFirstStep => formatter.write_str("This is the first step."),
            Self::UnknownStep(id) => write!(formatter, "Unknown guide step: {id}"),
            Self::LockedStep(id) => write!(formatter, "Complete the preceding steps before {id}."),
            Self::RequirementsNotMet(messages) => formatter.write_str(&messages.join(" ")),
            Self::CompletionPending => {
                formatter.write_str("Complete the action before continuing.")
            }
            Self::NotAnActionStep => {
                formatter.write_str("This step does not accept an action receipt.")
            }
            Self::WrongAction { expected, actual } => {
                write!(formatter, "Expected action {expected}, received {actual}.")
            }
            Self::StaleAction => formatter.write_str("This action receipt is no longer current."),
            Self::IdentityExhausted => {
                formatter.write_str("The guide cannot issue another action identity.")
            }
            Self::IncompatibleCheckpoint => {
                formatter.write_str("The saved guide belongs to another definition or scope.")
            }
            Self::InvalidCheckpoint(message) => write!(formatter, "Invalid saved guide: {message}"),
        }
    }
}

impl std::error::Error for WizardError {}

/// Host-independent guided workflow state. Cloning is cheap for immutable
/// definitions and useful for reactive state. Keep one authoritative mutable
/// session per guide; independently continued clones are separate snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WizardSession {
    definition: Arc<WizardDefinition>,
    scope: String,
    instance: usize,
    current: usize,
    status: WizardStatus,
    conditions: BTreeMap<String, bool>,
    completed: BTreeSet<String>,
    action_proofs: BTreeSet<String>,
    pending: Option<WizardActionTicket>,
    last_error: Option<String>,
}

impl WizardSession {
    pub fn start(
        definition: WizardDefinition,
        scope: impl Into<String>,
    ) -> Result<Self, WizardError> {
        definition.validate()?;
        let conditions = definition
            .condition_keys()
            .into_iter()
            .map(|key| (key.to_owned(), false))
            .collect();
        Ok(Self {
            definition: Arc::new(definition),
            scope: scope.into(),
            instance: next_id()?,
            current: 0,
            status: WizardStatus::Active,
            conditions,
            completed: BTreeSet::new(),
            action_proofs: BTreeSet::new(),
            pending: None,
            last_error: None,
        })
    }

    pub fn definition(&self) -> &WizardDefinition {
        &self.definition
    }

    pub fn current_step(&self) -> &WizardStepDefinition {
        &self.definition.steps[self.current]
    }

    pub fn current_index(&self) -> usize {
        self.current
    }

    pub fn total_steps(&self) -> usize {
        self.definition.steps.len()
    }

    pub fn status(&self) -> WizardStatus {
        self.status
    }

    pub fn scope(&self) -> &str {
        &self.scope
    }

    pub fn completed_count(&self) -> usize {
        self.completed.len()
    }

    pub fn step_completed(&self, step_id: &str) -> bool {
        self.completed.contains(step_id)
    }

    pub fn has_action_proof(&self, step_id: &str) -> bool {
        self.action_proofs.contains(step_id)
    }

    pub fn condition(&self, key: &str) -> bool {
        self.conditions.get(key).copied().unwrap_or(false)
    }

    /// Unknown keys are ignored so a host can publish a common condition map
    /// without growing the session. Returns whether a consumed value changed.
    pub fn set_condition(&mut self, key: &str, ready: bool) -> bool {
        let Some(value) = self.conditions.get_mut(key) else {
            return false;
        };
        if *value == ready {
            return false;
        }
        *value = ready;
        true
    }

    pub fn pending_action(&self) -> Option<&WizardActionTicket> {
        self.pending.as_ref()
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    fn unmet_requirements(&self) -> Vec<String> {
        self.current_step()
            .requirements
            .iter()
            .filter(|requirement| !self.condition(&requirement.key))
            .map(|requirement| requirement.message.clone())
            .collect()
    }

    pub fn readiness(&self) -> WizardStepReadiness {
        if self.status != WizardStatus::Active {
            return WizardStepReadiness::Inactive;
        }
        if self.pending.is_some() {
            return WizardStepReadiness::ActionInProgress;
        }
        // A successful operation can consume a prerequisite (for example,
        // deleting the selected item). Its actual receipt remains valid.
        if matches!(self.current_step().completion, WizardCompletionRule::Action(_))
            && self.has_action_proof(&self.current_step().id)
        {
            return WizardStepReadiness::Ready;
        }
        let mut unmet = self.unmet_requirements();
        if let WizardCompletionRule::Condition(key) = &self.current_step().completion {
            if !self.condition(key) && unmet.is_empty() {
                unmet.push("Complete this step using the controls below.".to_owned());
            }
        }
        if !unmet.is_empty() {
            return WizardStepReadiness::Blocked(unmet);
        }
        match self.current_step().completion {
            WizardCompletionRule::Action(_) => WizardStepReadiness::WaitingForAction,
            _ => WizardStepReadiness::Ready,
        }
    }

    pub fn can_advance(&self) -> bool {
        self.readiness() == WizardStepReadiness::Ready
    }

    pub fn can_go_back(&self) -> bool {
        self.pending.is_none()
            && (self.status == WizardStatus::Completed
                || (self.status == WizardStatus::Active && self.current > 0))
    }

    /// Human-readable reasons suitable for the guide status area. An action
    /// step stays blocked until the host reports real success, never just Next.
    pub fn blocking_reasons(&self) -> Vec<String> {
        match self.readiness() {
            WizardStepReadiness::Ready => Vec::new(),
            WizardStepReadiness::Blocked(messages) => messages,
            WizardStepReadiness::WaitingForAction => {
                vec!["Use the action controls to complete this step.".to_owned()]
            }
            WizardStepReadiness::ActionInProgress => {
                vec!["The action is running. Please wait for its result.".to_owned()]
            }
            WizardStepReadiness::Inactive => Vec::new(),
        }
    }

    pub fn next(&mut self) -> Result<WizardAdvance, WizardError> {
        match self.readiness() {
            WizardStepReadiness::Ready => {}
            WizardStepReadiness::Blocked(messages) => {
                return Err(WizardError::RequirementsNotMet(messages))
            }
            WizardStepReadiness::WaitingForAction => return Err(WizardError::CompletionPending),
            WizardStepReadiness::ActionInProgress => return Err(WizardError::Busy),
            WizardStepReadiness::Inactive => return Err(WizardError::NotActive),
        }
        self.completed.insert(self.current_step().id.clone());
        self.last_error = None;
        if self.current + 1 == self.total_steps() {
            self.status = WizardStatus::Completed;
            Ok(WizardAdvance::Completed)
        } else {
            self.current += 1;
            Ok(WizardAdvance::Step {
                index: self.current,
            })
        }
    }

    pub fn back(&mut self) -> Result<usize, WizardError> {
        if self.pending.is_some() {
            return Err(WizardError::Busy);
        }
        match self.status {
            WizardStatus::Cancelled => return Err(WizardError::NotActive),
            WizardStatus::Completed => self.status = WizardStatus::Active,
            WizardStatus::Active if self.current == 0 => return Err(WizardError::AtFirstStep),
            WizardStatus::Active => self.current -= 1,
        }
        self.last_error = None;
        Ok(self.current)
    }

    /// Review a reachable step. Forward navigation cannot bypass a step that
    /// has never been completed; operations still use their original receipts.
    pub fn go_to(&mut self, step_id: &str) -> Result<usize, WizardError> {
        if self.status == WizardStatus::Cancelled {
            return Err(WizardError::NotActive);
        }
        if self.pending.is_some() {
            return Err(WizardError::Busy);
        }
        let index = self.index_of(step_id)?;
        if index > self.current
            && self.definition.steps[..index]
                .iter()
                .any(|step| !self.completed.contains(&step.id))
        {
            return Err(WizardError::LockedStep(step_id.to_owned()));
        }
        self.current = index;
        self.status = WizardStatus::Active;
        self.last_error = None;
        Ok(index)
    }

    pub fn begin_action(&mut self, key: &str) -> Result<WizardActionTicket, WizardError> {
        if self.status != WizardStatus::Active {
            return Err(WizardError::NotActive);
        }
        if self.pending.is_some() {
            return Err(WizardError::Busy);
        }
        let WizardCompletionRule::Action(expected) = &self.current_step().completion else {
            return Err(WizardError::NotAnActionStep);
        };
        if expected != key {
            return Err(WizardError::WrongAction {
                expected: expected.clone(),
                actual: key.to_owned(),
            });
        }
        let unmet = self.unmet_requirements();
        if !unmet.is_empty() {
            return Err(WizardError::RequirementsNotMet(unmet));
        }
        let ticket = WizardActionTicket {
            token: format!("wizard:{:x}:{:x}", self.instance, next_id()?),
            key: key.to_owned(),
            step_id: self.current_step().id.clone(),
            scope: self.scope.clone(),
        };
        // Re-running an earlier action invalidates dependent later evidence.
        self.clear_evidence_from(self.current);
        self.pending = Some(ticket.clone());
        self.last_error = None;
        Ok(ticket)
    }

    /// Call only after the actual command completes, using the ticket captured
    /// when it began. Late, duplicate, or unrelated receipts are rejected.
    pub fn resolve_action(
        &mut self,
        token: &str,
        outcome: WizardActionOutcome,
    ) -> Result<(), WizardError> {
        if self.status != WizardStatus::Active
            || !self
                .pending
                .as_ref()
                .is_some_and(|ticket| ticket.token == token)
        {
            return Err(WizardError::StaleAction);
        }
        let ticket = self.pending.take().expect("matching pending ticket");
        match outcome {
            WizardActionOutcome::Succeeded => {
                self.action_proofs.insert(ticket.step_id);
                self.last_error = None;
            }
            WizardActionOutcome::Failed(message) => {
                self.last_error = Some(if message.trim().is_empty() {
                    "The action did not finish. Check its settings and try again.".to_owned()
                } else {
                    message.chars().take(2048).collect()
                });
            }
            WizardActionOutcome::Cancelled => {
                self.last_error = Some("The action was cancelled. You can try again.".to_owned());
            }
        }
        Ok(())
    }

    /// Explicitly withdraw proof when the host changes an input or context
    /// that makes previous work irrelevant. Any pending receipt is invalidated.
    pub fn invalidate_from(&mut self, step_id: &str) -> Result<(), WizardError> {
        let index = self.index_of(step_id)?;
        self.clear_evidence_from(index);
        self.pending = None;
        self.last_error = None;
        self.current = self.current.min(index);
        if self.status != WizardStatus::Cancelled {
            self.status = WizardStatus::Active;
        }
        Ok(())
    }

    fn index_of(&self, step_id: &str) -> Result<usize, WizardError> {
        self.definition
            .steps
            .iter()
            .position(|step| step.id == step_id)
            .ok_or_else(|| WizardError::UnknownStep(step_id.to_owned()))
    }

    fn clear_evidence_from(&mut self, index: usize) {
        for step in &self.definition.steps[index..] {
            self.completed.remove(&step.id);
            self.action_proofs.remove(&step.id);
        }
    }

    /// Restart navigation and proof, retaining the host's current live inputs.
    /// This does not undo work or cancel an external task.
    pub fn restart(&mut self) {
        self.current = 0;
        self.status = WizardStatus::Active;
        self.completed.clear();
        self.action_proofs.clear();
        self.pending = None;
        self.last_error = None;
    }

    /// Bind to a different document/selection scope. Every input and proof is
    /// reset; receipts captured in the old scope can no longer be accepted.
    pub fn rebind_scope(&mut self, scope: impl Into<String>) -> bool {
        let scope = scope.into();
        if self.scope == scope {
            return false;
        }
        self.scope = scope;
        self.conditions
            .values_mut()
            .for_each(|value| *value = false);
        self.restart();
        true
    }

    /// Close the guide and invalidate receipts. The host retains responsibility
    /// for cancellation/rollback of its own asynchronous operation.
    pub fn cancel(&mut self) {
        self.pending = None;
        self.last_error = None;
        self.status = WizardStatus::Cancelled;
    }

    pub fn checkpoint(&self) -> WizardCheckpoint {
        WizardCheckpoint {
            schema_version: 1,
            definition_id: self.definition.id.clone(),
            definition_revision: self.definition.revision,
            definition_fingerprint: self.definition.fingerprint(),
            scope: self.scope.clone(),
            current_step: self.current_step().id.clone(),
            acknowledged_steps: self.definition.steps[..=self.current]
                .iter()
                .filter(|step| {
                    step.completion == WizardCompletionRule::Acknowledge && self.step_completed(&step.id)
                })
                .map(|step| step.id.clone())
                .collect(),
            was_completed: self.status == WizardStatus::Completed,
        }
    }

    /// Restore instructional acknowledgements only. Resume at the first live
    /// condition or operation requiring re-verification. Loading a bookmark
    /// never executes an action or restores a claim that one succeeded.
    pub fn restore(
        definition: WizardDefinition,
        scope: impl Into<String>,
        checkpoint: WizardCheckpoint,
    ) -> Result<Self, WizardError> {
        definition.validate()?;
        let scope = scope.into();
        if checkpoint.schema_version != 1
            || checkpoint.definition_id != definition.id
            || checkpoint.definition_revision != definition.revision
            || checkpoint.definition_fingerprint != definition.fingerprint()
            || checkpoint.scope != scope
        {
            return Err(WizardError::IncompatibleCheckpoint);
        }
        let mut session = Self::start(definition, scope)?;
        let saved_index = session
            .index_of(&checkpoint.current_step)
            .map_err(|_| WizardError::InvalidCheckpoint("unknown current step".to_owned()))?;
        if checkpoint.was_completed && saved_index + 1 != session.total_steps() {
            return Err(WizardError::InvalidCheckpoint(
                "completion before final step".to_owned(),
            ));
        }
        if checkpoint.acknowledged_steps.len() > session.total_steps() {
            return Err(WizardError::InvalidCheckpoint(
                "too many acknowledgements".to_owned(),
            ));
        }
        let mut acknowledged = BTreeSet::new();
        for id in checkpoint.acknowledged_steps {
            let index = session.index_of(&id).map_err(|_| {
                WizardError::InvalidCheckpoint("unknown acknowledgement".to_owned())
            })?;
            if index > saved_index
                || session.definition.steps[index].completion != WizardCompletionRule::Acknowledge
                || !acknowledged.insert(id)
            {
                return Err(WizardError::InvalidCheckpoint(
                    "invalid acknowledgement".to_owned(),
                ));
            }
        }
        for index in 0..=saved_index {
            session.current = index;
            let step = &session.definition.steps[index];
            if step.completion != WizardCompletionRule::Acknowledge || !acknowledged.contains(&step.id) {
                return Ok(session);
            }
            session.completed.insert(step.id.clone());
        }
        if checkpoint.was_completed {
            session.status = WizardStatus::Completed;
        }
        Ok(session)
    }
}
