//! Verified state-machine runtime checks, generic [`VerifiedMachineDriver`], custom machine
//! checked XAML emission, orthogonal `VisualStateGroup` isolation, and live FerroUI
//! `VisualStateManager` bridge.
//!
//! Directly mirrors and enforces:
//! - `FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01`
//! - `FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02`

use crate::verified_bindings::{StateMachineDesc, VerifiedStateMachine};
use ferroui_base::animation::SignedDuration;
use ferroui_base::Ref;
use ferroui_controls::visual_state::{VisualState, VisualStateGroup, VisualStateManager, VisualTransition};
use ferroui_controls::Control;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Structural violation found when checking a user-defined state-machine specification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateMachineViolation {
    InvalidIdentifier { kind: &'static str, value: String },
    EmptyStates,
    DuplicateState(String),
    DuplicateEvent(String),
    InitialStateMissing(String),
    TerminalStateMissing(String),
    UndeclaredTransitionFrom { from: String, event: String },
    UndeclaredTransitionTo { to: String, event: String },
    UndeclaredTransitionEvent { from: String, event: String },
    NonDeterministicTransition { from: String, event: String },
    UnreachableState(String),
    DeadlockNonTerminal(String),
}

impl fmt::Display for StateMachineViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIdentifier { kind, value } => {
                write!(f, "invalid {kind} identifier '{value}' (must be non-empty and XML-safe)")
            }
            Self::EmptyStates => write!(f, "state machine must declare at least one state"),
            Self::DuplicateState(s) => write!(f, "duplicate state '{s}'"),
            Self::DuplicateEvent(e) => write!(f, "duplicate event '{e}'"),
            Self::InitialStateMissing(s) => write!(f, "initial state '{s}' is not declared"),
            Self::TerminalStateMissing(s) => write!(f, "terminal state '{s}' is not declared"),
            Self::UndeclaredTransitionFrom { from, event } => {
                write!(f, "transition on '{event}' references undeclared source state '{from}'")
            }
            Self::UndeclaredTransitionTo { to, event } => {
                write!(f, "transition on '{event}' references undeclared target state '{to}'")
            }
            Self::UndeclaredTransitionEvent { from, event } => {
                write!(f, "transition from '{from}' references undeclared event '{event}'")
            }
            Self::NonDeterministicTransition { from, event } => {
                write!(f, "non-deterministic duplicate transition for ({from}, {event})")
            }
            Self::UnreachableState(s) => write!(f, "state '{s}' is unreachable from initial state"),
            Self::DeadlockNonTerminal(s) => write!(f, "non-terminal state '{s}' has no outgoing transition"),
        }
    }
}

impl std::error::Error for StateMachineViolation {}

fn is_valid_xaml_ident(s: &str) -> bool {
    !s.is_empty()
        && !s.chars().any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '&'))
}

fn format_millis_timespan(ms: u32) -> String {
    let total_secs = ms / 1000;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    let rem = ms % 1000;
    format!("{hours}:{mins}:{secs}.{rem:03}")
}

/// Generic typed runtime driver for any Lean 4 kernel-verified [`VerifiedStateMachine`]
/// (`CommonControlState`, `FocusVisualState`, `ModalDialogState`, `AsyncViewState`,
/// `WizardFlowState`).
///
/// Tracks transition history and optionally synchronizes every accepted transition directly
/// with FerroUI's [`VisualStateManager`].
#[derive(Clone, Debug)]
pub struct VerifiedMachineDriver<S: VerifiedStateMachine> {
    current: S,
    history: Vec<(S, S::Event, S)>,
}

impl<S: VerifiedStateMachine> Default for VerifiedMachineDriver<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: VerifiedStateMachine> VerifiedMachineDriver<S> {
    pub fn new() -> Self {
        Self {
            current: S::INITIAL,
            history: Vec::new(),
        }
    }

    pub fn with_state(initial: S) -> Self {
        Self {
            current: initial,
            history: Vec::new(),
        }
    }

    pub const fn current(&self) -> S {
        self.current
    }

    pub fn is_terminal(&self) -> bool {
        self.current.is_terminal()
    }

    pub fn history(&self) -> &[(S, S::Event, S)] {
        &self.history
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn can_step(&self, event: S::Event) -> bool {
        self.current.step(event).is_some()
    }

    pub fn allowed_events(&self) -> Vec<S::Event> {
        S::all_events()
            .iter()
            .copied()
            .filter(|&ev| self.current.step(ev).is_some())
            .collect()
    }

    /// Executes a single certified transition; returns `Some(next)` if allowed by the proof table.
    pub fn step(&mut self, event: S::Event) -> Option<S> {
        let next = self.current.step(event)?;
        let prev = self.current;
        self.current = next;
        self.history.push((prev, event, next));
        Some(next)
    }

    /// Applies an event trace; unmatched events leave state unchanged (preserving state closure).
    pub fn run_trace(&mut self, events: &[S::Event]) -> S {
        for &ev in events {
            let _ = self.step(ev);
        }
        self.current
    }

    /// Attaches the Lean-verified `VisualStateGroup` for `S` to `template_root`.
    pub fn attach_visual_states(&self, template_root: &Control) -> Ref<VisualStateGroup> {
        attach_verified_visual_states(template_root, S::descriptor())
    }

    /// Atomically advances the verified Rust state AND invokes `VisualStateManager::go_to_state`
    /// on `control`, committing the state transition only if both accept it.
    pub fn step_visual_state(&mut self, control: &Control, event: S::Event, use_transitions: bool) -> Option<S> {
        let next = self.current.step(event)?;
        if VisualStateManager::go_to_state(control, next.xaml_name(), use_transitions) {
            let prev = self.current;
            self.current = next;
            self.history.push((prev, event, next));
            Some(next)
        } else {
            None
        }
    }
}

/// Owned transition rule for opt-in user-defined state machines checked at runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomTransitionRule {
    pub from: String,
    pub event: String,
    pub to: String,
    pub duration_ms: u32,
}

/// Owned declarative state machine specification verified against Lean `isWellFormedSpec`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomStateMachineSpec {
    pub spec_id: String,
    pub group_name: String,
    pub states: Vec<String>,
    pub events: Vec<String>,
    pub initial: String,
    pub terminal_states: Vec<String>,
    pub transitions: Vec<CustomTransitionRule>,
}

/// Proof-checked custom state machine guaranteed unique, closed, deterministic, reachable,
/// XML-safe, and deadlock-free on all non-terminal states.
#[derive(Clone, Debug)]
pub struct VerifiedCustomMachine {
    spec: CustomStateMachineSpec,
    current: String,
}

impl VerifiedCustomMachine {
    /// Checks all five Lean `isWellFormedSpec` invariants plus XAML identifier validity before
    /// constructing the machine.
    pub fn try_new(spec: CustomStateMachineSpec) -> Result<Self, Vec<StateMachineViolation>> {
        let mut violations = Vec::new();
        if !is_valid_xaml_ident(&spec.spec_id) {
            violations.push(StateMachineViolation::InvalidIdentifier {
                kind: "spec_id",
                value: spec.spec_id.clone(),
            });
        }
        if !is_valid_xaml_ident(&spec.group_name) {
            violations.push(StateMachineViolation::InvalidIdentifier {
                kind: "group_name",
                value: spec.group_name.clone(),
            });
        }
        if spec.states.is_empty() {
            violations.push(StateMachineViolation::EmptyStates);
        }

        let mut state_set = BTreeSet::new();
        for st in &spec.states {
            if !is_valid_xaml_ident(st) {
                violations.push(StateMachineViolation::InvalidIdentifier {
                    kind: "state",
                    value: st.clone(),
                });
            }
            if !state_set.insert(st.as_str()) {
                violations.push(StateMachineViolation::DuplicateState(st.clone()));
            }
        }
        let mut event_set = BTreeSet::new();
        for ev in &spec.events {
            if !is_valid_xaml_ident(ev) {
                violations.push(StateMachineViolation::InvalidIdentifier {
                    kind: "event",
                    value: ev.clone(),
                });
            }
            if !event_set.insert(ev.as_str()) {
                violations.push(StateMachineViolation::DuplicateEvent(ev.clone()));
            }
        }
        if !state_set.contains(spec.initial.as_str()) {
            violations.push(StateMachineViolation::InitialStateMissing(spec.initial.clone()));
        }
        let mut terminal_set = BTreeSet::new();
        for term in &spec.terminal_states {
            if !state_set.contains(term.as_str()) {
                violations.push(StateMachineViolation::TerminalStateMissing(term.clone()));
            }
            terminal_set.insert(term.as_str());
        }

        let mut seen_pairs = BTreeSet::new();
        for tr in &spec.transitions {
            if !state_set.contains(tr.from.as_str()) {
                violations.push(StateMachineViolation::UndeclaredTransitionFrom {
                    from: tr.from.clone(),
                    event: tr.event.clone(),
                });
            }
            if !state_set.contains(tr.to.as_str()) {
                violations.push(StateMachineViolation::UndeclaredTransitionTo {
                    to: tr.to.clone(),
                    event: tr.event.clone(),
                });
            }
            if !event_set.contains(tr.event.as_str()) {
                violations.push(StateMachineViolation::UndeclaredTransitionEvent {
                    from: tr.from.clone(),
                    event: tr.event.clone(),
                });
            }
            if !seen_pairs.insert((tr.from.as_str(), tr.event.as_str())) {
                violations.push(StateMachineViolation::NonDeterministicTransition {
                    from: tr.from.clone(),
                    event: tr.event.clone(),
                });
            }
        }

        // Bounded BFS reachability mirroring Lean `reachableLoop`.
        if state_set.contains(spec.initial.as_str()) {
            let mut visited = BTreeSet::new();
            visited.insert(spec.initial.as_str());
            for _ in 0..spec.states.len() {
                let mut next = visited.clone();
                for tr in &spec.transitions {
                    if visited.contains(tr.from.as_str()) && state_set.contains(tr.to.as_str()) {
                        next.insert(tr.to.as_str());
                    }
                }
                if next.len() == visited.len() {
                    break;
                }
                visited = next;
            }
            for st in &spec.states {
                if !visited.contains(st.as_str()) {
                    violations.push(StateMachineViolation::UnreachableState(st.clone()));
                }
            }
        }

        for st in &spec.states {
            if !terminal_set.contains(st.as_str())
                && !spec.transitions.iter().any(|t| t.from == *st)
            {
                violations.push(StateMachineViolation::DeadlockNonTerminal(st.clone()));
            }
        }

        if violations.is_empty() {
            let initial = spec.initial.clone();
            Ok(Self { spec, current: initial })
        } else {
            Err(violations)
        }
    }

    pub fn spec(&self) -> &CustomStateMachineSpec {
        &self.spec
    }

    pub fn current_state(&self) -> &str {
        &self.current
    }

    pub fn is_terminal(&self) -> bool {
        self.spec.terminal_states.iter().any(|t| t == &self.current)
    }

    pub fn can_step(&self, event: &str) -> bool {
        self.spec
            .transitions
            .iter()
            .any(|t| t.from == self.current && t.event == event)
    }

    pub fn allowed_events(&self) -> Vec<&str> {
        self.spec
            .transitions
            .iter()
            .filter(|t| t.from == self.current)
            .map(|t| t.event.as_str())
            .collect()
    }

    /// Attempts a single deterministic transition; returns `Some(new_state)` if valid.
    pub fn step(&mut self, event: &str) -> Option<&str> {
        let next = self
            .spec
            .transitions
            .iter()
            .find(|t| t.from == self.current && t.event == event)
            .map(|t| t.to.clone())?;
        self.current = next;
        Some(self.current.as_str())
    }

    /// Runs an arbitrary trace of events (unmatched events leave state unchanged, preserving
    /// state closure per `run_trace_preserves_state_closure`).
    pub fn run_trace(&mut self, events: &[&str]) -> &str {
        for ev in events {
            let _ = self.step(ev);
        }
        self.current.as_str()
    }

    /// Emits a checked FerroUI XAML `<VisualStateGroup>` fragment directly from this verified
    /// custom state machine (guaranteed unique states, XML-safe identifiers, and closed transitions).
    pub fn to_xaml_visual_state_group(&self) -> String {
        let mut out = format!("<VisualStateGroup x:Name=\"{}\">\n", self.spec.group_name);
        for st in &self.spec.states {
            out.push_str(&format!("  <VisualState x:Name=\"{st}\" />\n"));
        }
        out.push_str("  <VisualStateGroup.Transitions>\n");
        for tr in &self.spec.transitions {
            let dur = format_millis_timespan(tr.duration_ms);
            out.push_str(&format!(
                "    <VisualTransition From=\"{}\" To=\"{}\" GeneratedDuration=\"{dur}\" />\n",
                tr.from, tr.to
            ));
        }
        out.push_str("  </VisualStateGroup.Transitions>\n");
        out.push_str("</VisualStateGroup>");
        out
    }

    /// Constructs and attaches this verified custom machine's `VisualStateGroup` to `template_root`.
    pub fn attach_visual_states(&self, template_root: &Control) -> Ref<VisualStateGroup> {
        let group = VisualStateGroup::new();
        group.set_name(self.spec.group_name.as_str());
        for state_name in &self.spec.states {
            group.states().add(VisualState::with_name(state_name.as_str()));
        }
        for tr in &self.spec.transitions {
            let vt = VisualTransition::new();
            vt.set_from(tr.from.as_str());
            vt.set_to(tr.to.as_str());
            vt.set_generated_duration(SignedDuration::from_milliseconds(tr.duration_ms as f64));
            group.transitions().add(vt);
        }
        VisualStateManager::get_visual_state_groups(template_root).add(group.clone());
        group
    }

    /// Atomically advances this verified custom machine and calls `VisualStateManager::go_to_state`.
    pub fn step_visual_state(&mut self, control: &Control, event: &str, use_transitions: bool) -> Option<&str> {
        let next = self
            .spec
            .transitions
            .iter()
            .find(|t| t.from == self.current && t.event == event)
            .map(|t| t.to.clone())?;
        if VisualStateManager::go_to_state(control, next.as_str(), use_transitions) {
            self.current = next;
            Some(self.current.as_str())
        } else {
            None
        }
    }
}

/// Orthogonal multi-group active state table mirroring Lean `updateGroupState` /
/// `lookupGroupState` (`orthogonal_group_update_preserves_other_groups`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrthogonalGroupStateMap {
    active: BTreeMap<String, String>,
}

impl OrthogonalGroupStateMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_group_state(&mut self, group: impl Into<String>, state: impl Into<String>) {
        self.active.insert(group.into(), state.into());
    }

    pub fn get_group_state(&self, group: &str) -> Option<&str> {
        self.active.get(group).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.active.len()
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }
}

/// Exact WinUI `VisualTransition` specificity score (`visual_transition_score_strict_hierarchy`).
pub const fn visual_transition_score(match_from: bool, match_to: bool) -> u32 {
    (if match_from { 1 } else { 0 }) + (if match_to { 2 } else { 0 })
}

/// Constructs a real FerroUI [`VisualStateGroup`] (with all Lean-verified [`VisualState`]s and
/// [`VisualTransition`]s) and attaches it directly to `template_root` via [`VisualStateManager`].
pub fn attach_verified_visual_states(
    template_root: &Control,
    desc: &StateMachineDesc,
) -> Ref<VisualStateGroup> {
    let group = VisualStateGroup::new();
    group.set_name(desc.group_name);
    for &state_name in desc.states {
        group.states().add(VisualState::with_name(state_name));
    }
    for tr in desc.transitions {
        let vt = VisualTransition::new();
        vt.set_from(tr.from);
        vt.set_to(tr.to);
        vt.set_generated_duration(SignedDuration::from_milliseconds(tr.duration_ms as f64));
        group.transitions().add(vt);
    }
    VisualStateManager::get_visual_state_groups(template_root).add(group.clone());
    group
}

/// Drives FerroUI's [`VisualStateManager::go_to_state`] strictly through Lean-certified
/// transitions from a [`StateMachineDesc`], returning `Some(next_state)` iff both the proof
/// table and the live FerroUI `VisualStateManager` accept the transition.
pub fn go_to_verified_state(
    control: &Control,
    desc: &StateMachineDesc,
    current_state: &str,
    event: &str,
    use_transitions: bool,
) -> Option<&'static str> {
    let rule = desc
        .transitions
        .iter()
        .find(|t| t.from == current_state && t.event == event)?;
    if VisualStateManager::go_to_state(control, rule.to, use_transitions) {
        Some(rule.to)
    } else {
        None
    }
}
