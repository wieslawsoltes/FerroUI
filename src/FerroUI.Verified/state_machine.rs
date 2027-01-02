//! Verified state-machine runtime checks, orthogonal `VisualStateGroup` isolation,
//! and live FerroUI `VisualStateManager` bridge.
//!
//! Directly mirrors and enforces:
//! - `FerroLean.Src.FerroUIVerified.StateMachineSpecsPart01`
//! - `FerroLean.Src.FerroUIVerified.StateMachineSpecsPart02`

use crate::verified_bindings::StateMachineDesc;
use ferroui_base::animation::SignedDuration;
use ferroui_base::Ref;
use ferroui_controls::visual_state::{VisualState, VisualStateGroup, VisualStateManager, VisualTransition};
use ferroui_controls::Control;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Structural violation found when checking a user-defined state-machine specification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateMachineViolation {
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
/// and deadlock-free on all non-terminal states.
#[derive(Clone, Debug)]
pub struct VerifiedCustomMachine {
    spec: CustomStateMachineSpec,
    current: String,
}

impl VerifiedCustomMachine {
    /// Checks all five Lean `isWellFormedSpec` invariants before constructing the machine.
    pub fn try_new(spec: CustomStateMachineSpec) -> Result<Self, Vec<StateMachineViolation>> {
        let mut violations = Vec::new();
        if spec.states.is_empty() {
            violations.push(StateMachineViolation::EmptyStates);
        }

        let mut state_set = BTreeSet::new();
        for st in &spec.states {
            if !state_set.insert(st.as_str()) {
                violations.push(StateMachineViolation::DuplicateState(st.clone()));
            }
        }
        let mut event_set = BTreeSet::new();
        for ev in &spec.events {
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
