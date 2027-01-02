//! Verified focus navigation, modal focus containment, keyboard routing, IME protection,
//! and ProGPU modifier remapping.
//!
//! Directly mirrors and enforces `FerroLean.Src.FerroUIVerified.FocusKeyboardRouting`
//! and `FerroLean.Interconnected.VerifiedSpecsEndToEndBridge`.

use crate::verified_bindings::{
    NAV_MODE_CONTAINED, NAV_MODE_CONTINUE, NAV_MODE_CYCLE, NAV_MODE_LOCAL, NAV_MODE_NONE, NAV_MODE_ONCE,
};
use ferroui_base::input::{InputElement, KeyboardNavigationMode};
use ferroui_base::{Ref, Visual};

/// Exact mirror of Lean `NavMode` and `ferroui_base::input::KeyboardNavigationMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VerifiedNavMode {
    Continue,
    Cycle,
    Contained,
    Once,
    None,
    Local,
}

impl VerifiedNavMode {
    pub const fn to_nat(self) -> u32 {
        match self {
            Self::Continue => NAV_MODE_CONTINUE,
            Self::Cycle => NAV_MODE_CYCLE,
            Self::Contained => NAV_MODE_CONTAINED,
            Self::Once => NAV_MODE_ONCE,
            Self::None => NAV_MODE_NONE,
            Self::Local => NAV_MODE_LOCAL,
        }
    }

    pub const fn from_nat(tag: u32) -> Option<Self> {
        match tag {
            NAV_MODE_CONTINUE => Some(Self::Continue),
            NAV_MODE_CYCLE => Some(Self::Cycle),
            NAV_MODE_CONTAINED => Some(Self::Contained),
            NAV_MODE_ONCE => Some(Self::Once),
            NAV_MODE_NONE => Some(Self::None),
            NAV_MODE_LOCAL => Some(Self::Local),
            _ => None,
        }
    }

    pub fn from_xaml_name(name: &str) -> Option<Self> {
        match name {
            "Continue" => Some(Self::Continue),
            "Cycle" => Some(Self::Cycle),
            "Contained" => Some(Self::Contained),
            "Once" => Some(Self::Once),
            "None" => Some(Self::None),
            "Local" => Some(Self::Local),
            _ => None,
        }
    }
}

impl From<KeyboardNavigationMode> for VerifiedNavMode {
    fn from(mode: KeyboardNavigationMode) -> Self {
        match mode {
            KeyboardNavigationMode::Continue => Self::Continue,
            KeyboardNavigationMode::Cycle => Self::Cycle,
            KeyboardNavigationMode::Contained => Self::Contained,
            KeyboardNavigationMode::Once => Self::Once,
            KeyboardNavigationMode::None => Self::None,
            KeyboardNavigationMode::Local => Self::Local,
        }
    }
}

/// Candidate focusable UI node mirroring Lean `FocusNode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FocusNode {
    pub id: u32,
    pub tab_index: i32,
    pub tree_order: u32,
    pub focusable: bool,
    pub is_tab_stop: bool,
    pub enabled: bool,
    pub visible: bool,
    pub in_tree: bool,
    pub scope_id: u32,
    pub modal_id: u32,
}

impl FocusNode {
    /// Exact mirror of Lean `isFocusEligible`.
    pub const fn is_focus_eligible(self) -> bool {
        self.focusable && self.enabled && self.visible && self.in_tree
    }

    /// Exact mirror of Lean `modalAllows`.
    pub const fn modal_allows(self, active_modal: Option<u32>) -> bool {
        match active_modal {
            None => true,
            Some(m) => self.modal_id == m,
        }
    }

    /// Exact mirror of Lean `isTabCandidate`.
    pub const fn is_tab_candidate(self, active_modal: Option<u32>) -> bool {
        self.is_focus_eligible() && self.is_tab_stop && self.modal_allows(active_modal)
    }
}

/// Exact mirror of Lean `tabStepIndex` (`cycle_mode_wraps_never_escapes_and_reversible`,
/// `contained_none_once_mode_laws`, `tab_step_index_in_bounds`).
pub const fn tab_step_index(
    mode: VerifiedNavMode,
    forward: bool,
    len: usize,
    cur_idx: Option<usize>,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match mode {
        VerifiedNavMode::None => None,
        VerifiedNavMode::Once => match cur_idx {
            None => Some(0),
            Some(_) => None,
        },
        VerifiedNavMode::Cycle => match cur_idx {
            None => Some(if forward { 0 } else { len - 1 }),
            Some(i) => {
                if i < len {
                    if forward {
                        Some((i + 1) % len)
                    } else {
                        Some((i + len - 1) % len)
                    }
                } else {
                    None
                }
            }
        },
        VerifiedNavMode::Contained | VerifiedNavMode::Continue | VerifiedNavMode::Local => match cur_idx {
            None => Some(if forward { 0 } else { len - 1 }),
            Some(i) => {
                if i < len {
                    if forward {
                        if i + 1 < len { Some(i + 1) } else { None }
                    } else if i > 0 {
                        Some(i - 1)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
        },
    }
}

/// Deterministic, Lean-verified focus router operating over either abstract [`FocusNode`]s
/// or live FerroUI [`InputElement`] trees.
#[derive(Clone, Debug, Default)]
pub struct VerifiedFocusRouter {
    nodes: Vec<FocusNode>,
}

impl VerifiedFocusRouter {
    pub fn new(nodes: Vec<FocusNode>) -> Self {
        Self { nodes }
    }

    /// Snapshots live FerroUI [`InputElement`] eligibility, tab-stop, and tab-index state.
    pub fn from_ferroui_elements(
        elements: &[Ref<InputElement>],
        scope_id: u32,
        modal_id: u32,
        in_tree_override: Option<bool>,
    ) -> Self {
        let mut nodes = Vec::with_capacity(elements.len());
        for (idx, el) in elements.iter().enumerate() {
            let in_tree = in_tree_override.unwrap_or_else(|| Visual::is_visible(&**el));
            nodes.push(FocusNode {
                id: idx as u32,
                tab_index: el.tab_index(),
                tree_order: idx as u32,
                focusable: el.focusable(),
                is_tab_stop: el.is_tab_stop(),
                enabled: el.is_effectively_enabled(),
                visible: Visual::is_visible(&**el),
                in_tree,
                scope_id,
                modal_id,
            });
        }
        Self { nodes }
    }

    /// Returns deterministically ordered eligible tab candidates filtered by `active_modal`.
    pub fn eligible_tab_candidates(&self, active_modal: Option<u32>) -> Vec<FocusNode> {
        let mut out: Vec<FocusNode> = self
            .nodes
            .iter()
            .copied()
            .filter(|n| n.is_tab_candidate(active_modal))
            .collect();
        out.sort_by_key(|n| (n.tab_index, n.tree_order));
        out
    }

    /// Steps focus in `mode` (`forward = true` for `Tab`, `false` for `Shift+Tab`), guaranteeing
    /// the target is eligible, a tab stop, and strictly contained in `active_modal`.
    pub fn step_tab(
        &self,
        mode: VerifiedNavMode,
        forward: bool,
        active_modal: Option<u32>,
        current_id: Option<u32>,
    ) -> Option<u32> {
        let candidates = self.eligible_tab_candidates(active_modal);
        let cur_idx = current_id.and_then(|cid| candidates.iter().position(|n| n.id == cid));
        let next_idx = tab_step_index(mode, forward, candidates.len(), cur_idx)?;
        Some(candidates[next_idx].id)
    }

    /// Verifies that every candidate in `Cycle` mode wraps forward and reverses cleanly backward.
    pub fn verify_cycle_reversibility(&self, active_modal: Option<u32>) -> bool {
        let candidates = self.eligible_tab_candidates(active_modal);
        let len = candidates.len();
        if len == 0 {
            return true;
        }
        for i in 0..len {
            let fwd = tab_step_index(VerifiedNavMode::Cycle, true, len, Some(i));
            let back = fwd.and_then(|j| tab_step_index(VerifiedNavMode::Cycle, false, len, Some(j)));
            if back != Some(i) {
                return false;
            }
        }
        true
    }
}

/// Keyboard shortcut specification mirroring Lean `KeyShortcutSpec`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyShortcutSpec {
    pub shortcut_id: u32,
    pub key_code: u32,
    pub modifier_mask: u32,
}

impl KeyShortcutSpec {
    pub const fn matches(self, key_code: u32, modifier_mask: u32) -> bool {
        self.key_code == key_code && self.modifier_mask == modifier_mask
    }
}

/// Keyboard routing packet mirroring Lean `KeyRoutingInput`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyRoutingInput {
    pub is_composing: bool,
    pub key_code: u32,
    pub modifier_mask: u32,
    pub tunnel_handled: bool,
    pub bubble_handled: bool,
    pub is_nav_key: bool,
}

/// Keyboard routing outcome mirroring Lean `KeyRouteOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyRouteOutcome {
    ImeProcessed,
    HandledInTunnel,
    HandledInBubble,
    ShortcutInvoked(u32),
    FocusNavigationInvoked,
    Unhandled,
}

/// Exact mirror of Lean `routeKeyEvent` (`ime_composition_blocks_shortcuts_and_navigation`,
/// `handled_tunnel_suppresses_bubble_and_navigation`, `shortcut_modifier_mask_exact`).
pub fn route_key_event(shortcuts: &[KeyShortcutSpec], input: KeyRoutingInput) -> KeyRouteOutcome {
    if input.is_composing {
        return KeyRouteOutcome::ImeProcessed;
    }
    if input.tunnel_handled {
        return KeyRouteOutcome::HandledInTunnel;
    }
    if input.bubble_handled {
        return KeyRouteOutcome::HandledInBubble;
    }
    if let Some(found) = shortcuts.iter().find(|s| s.matches(input.key_code, input.modifier_mask)) {
        return KeyRouteOutcome::ShortcutInvoked(found.shortcut_id);
    }
    if input.is_nav_key {
        KeyRouteOutcome::FocusNavigationInvoked
    } else {
        KeyRouteOutcome::Unhandled
    }
}

/// Exact mirror of Lean `handledEventsTooFires`.
pub const fn handled_events_too_fires(input: KeyRoutingInput) -> bool {
    !input.is_composing
}

/// Exact 6-bit modifier bit remapping between FerroUI `KeyModifiers` and ProGPU `ProGpuModifiers`
/// (proved an involution on `Fin 64` in both ProGPU and FerroUI Lean suites).
pub const fn remap_progpu_modifiers(raw: u8) -> u8 {
    let mut out: u8 = 0;
    if (raw & 1) != 0 { out |= 4; }
    if (raw & 2) != 0 { out |= 2; }
    if (raw & 4) != 0 { out |= 1; }
    if (raw & 8) != 0 { out |= 8; }
    if (raw & 16) != 0 { out |= 16; }
    if (raw & 32) != 0 { out |= 32; }
    out
}
