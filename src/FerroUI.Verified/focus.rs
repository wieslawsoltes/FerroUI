//! Verified focus navigation, modal focus containment, keyboard routing, IME protection,
//! live FerroUI `KeyboardNavigation` / `KeyModifiers` integration, and ProGPU modifier remapping.
//!
//! Directly mirrors and enforces `FerroLean.Src.FerroUIVerified.FocusKeyboardRouting`
//! and `FerroLean.Interconnected.VerifiedSpecsEndToEndBridge`.

use crate::verified_bindings::{
    ModalDialogEvent, ModalDialogState, NAV_MODE_CONTAINED, NAV_MODE_CONTINUE, NAV_MODE_CYCLE, NAV_MODE_LOCAL,
    NAV_MODE_NONE, NAV_MODE_ONCE,
};
use ferroui_base::input::{InputElement, KeyModifiers, KeyboardNavigation, KeyboardNavigationMode};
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

    /// Reads the live FerroUI `KeyboardNavigation.TabNavigation` mode attached to `element`.
    pub fn of_element(element: &InputElement) -> Self {
        Self::from(KeyboardNavigation::get_tab_navigation(element))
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
/// or live FerroUI [`InputElement`] / [`Visual`] trees.
#[derive(Clone, Debug, Default)]
pub struct VerifiedFocusRouter {
    nodes: Vec<FocusNode>,
}

impl VerifiedFocusRouter {
    pub fn new(nodes: Vec<FocusNode>) -> Self {
        Self { nodes }
    }

    pub fn nodes(&self) -> &[FocusNode] {
        &self.nodes
    }

    /// Snapshots live FerroUI [`InputElement`] eligibility, tab-stop, visual-tree attachment,
    /// and tab-index state. When `in_tree_override` is `None`, queries
    /// `Visual::is_attached_to_visual_tree` directly.
    pub fn from_ferroui_elements(
        elements: &[Ref<InputElement>],
        scope_id: u32,
        modal_id: u32,
        in_tree_override: Option<bool>,
    ) -> Self {
        let mut nodes = Vec::with_capacity(elements.len());
        for (idx, el) in elements.iter().enumerate() {
            let in_tree = in_tree_override.unwrap_or_else(|| Visual::is_attached_to_visual_tree(&**el));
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

    /// Walks a live FerroUI [`Visual`] subtree in pre-order, collecting every descendant
    /// [`InputElement`] into a [`VerifiedFocusRouter`].
    pub fn from_visual_tree(
        root: &Visual,
        scope_id: u32,
        modal_id: u32,
        in_tree_override: Option<bool>,
    ) -> Self {
        let mut elements = Vec::new();
        let mut stack: Vec<Ref<Visual>> = Vec::new();
        if let Some(children) = root.visual_children_snapshot() {
            for ch in children.iter().rev() {
                stack.push(ch.clone());
            }
        }
        while let Some(vis) = stack.pop() {
            if let Some(children) = vis.visual_children_snapshot() {
                for ch in children.iter().rev() {
                    stack.push(ch.clone());
                }
            }
            if let Ok(input_el) = vis.downcast::<InputElement>() {
                elements.push(input_el);
            }
        }
        Self::from_ferroui_elements(&elements, scope_id, modal_id, in_tree_override)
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

/// Coupled Modal Dialog + Focus Trap controller directly realizing
/// `FerroLean.Interconnected.VerifiedSpecsEndToEndBridge.verified_modal_dialog_state_enforces_focus_trap`.
///
/// Focus containment to `modal_surface_id` is activated automatically iff the dialog state is
/// [`ModalDialogState::Open`], and tab navigation uses [`VerifiedNavMode::Cycle`] while trapped.
#[derive(Clone, Debug)]
pub struct VerifiedModalFocusController {
    dialog_state: ModalDialogState,
    modal_surface_id: u32,
    router: VerifiedFocusRouter,
    focused_id: Option<u32>,
}

impl VerifiedModalFocusController {
    pub fn new(modal_surface_id: u32, router: VerifiedFocusRouter) -> Self {
        Self {
            dialog_state: ModalDialogState::initial(),
            modal_surface_id,
            router,
            focused_id: None,
        }
    }

    pub const fn dialog_state(&self) -> ModalDialogState {
        self.dialog_state
    }

    pub const fn modal_surface_id(&self) -> u32 {
        self.modal_surface_id
    }

    pub const fn focused_id(&self) -> Option<u32> {
        self.focused_id
    }

    /// Active modal surface filter: `Some(modal_surface_id)` iff `dialog_state == Open`.
    pub const fn active_modal(&self) -> Option<u32> {
        if self.dialog_state.is_focus_trap_active() {
            Some(self.modal_surface_id)
        } else {
            None
        }
    }

    /// Dispatches a Lean-verified [`ModalDialogEvent`]. Entering `Open` automatically focuses
    /// the first eligible modal candidate if current focus lies outside the modal surface.
    pub fn dispatch_dialog_event(&mut self, event: ModalDialogEvent) -> Option<ModalDialogState> {
        let next = self.dialog_state.step(event)?;
        self.dialog_state = next;
        if let Some(modal_id) = self.active_modal() {
            let candidates = self.router.eligible_tab_candidates(Some(modal_id));
            let still_inside = self
                .focused_id
                .is_some_and(|fid| candidates.iter().any(|c| c.id == fid));
            if !still_inside {
                self.focused_id = candidates.first().map(|c| c.id);
            }
        }
        Some(next)
    }

    /// Steps focus using `Cycle` when trapped in an open modal dialog, or `mode` otherwise.
    pub fn step_tab(&mut self, non_modal_mode: VerifiedNavMode, forward: bool) -> Option<u32> {
        let active_modal = self.active_modal();
        let mode = if active_modal.is_some() {
            VerifiedNavMode::Cycle
        } else {
            non_modal_mode
        };
        let next = self.router.step_tab(mode, forward, active_modal, self.focused_id);
        if next.is_some() {
            self.focused_id = next;
        }
        next
    }

    /// Routes a keyboard event through the Lean-verified IME/Tunnel/Bubble/Shortcut/Nav pipeline.
    pub fn route_key(&self, shortcuts: &[KeyShortcutSpec], input: KeyRoutingInput) -> KeyRouteOutcome {
        route_key_event(shortcuts, input)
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

/// Exact 6-bit modifier bit remapping between FerroUI `KeyModifiers`
/// (`1=Alt, 2=Ctrl, 4=Shift, 8=Meta, 16=Caps, 32=Num`) and ProGPU `ProGpuModifiers`
/// (`1=Shift, 2=Ctrl, 4=Alt, 8=Super, 16=Caps, 32=Num`) — proved an involution on `Fin 64`
/// in both ProGPU and FerroUI Lean suites.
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

/// Remaps a live FerroUI [`KeyModifiers`] value into ProGPU's 6-bit `ProGpuModifiers` bitmask.
pub const fn remap_ferro_key_modifiers(mods: KeyModifiers) -> u8 {
    remap_progpu_modifiers((mods.bits() & 0x3F) as u8)
}

/// Remaps a ProGPU 6-bit `ProGpuModifiers` bitmask back into FerroUI's [`KeyModifiers`] (low 4 bits).
pub const fn progpu_modifiers_to_ferro(progpu_bits: u8) -> KeyModifiers {
    KeyModifiers::from_bits_truncate((remap_progpu_modifiers(progpu_bits) & 0x0F) as i32)
}
