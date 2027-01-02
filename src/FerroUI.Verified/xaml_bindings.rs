//! Opt-in XAML attached properties (`VerifiedSpec.*`), proof-checked static XAML validation,
//! and live FerroUI visual-tree verification (`VerifiedXamlBinder`) generated directly from
//! Lean 4 specifications.
//!
//! Directly mirrors and enforces `FerroLean.Src.FerroUIVerified.BindingCodegenPart01`.

use crate::convergence::{verify_layout_convergence, ConvergenceStatus, LayoutConvergenceSpec};
use crate::focus::{VerifiedFocusRouter, VerifiedNavMode};
use crate::layout::{verify_panel_children_non_overlapping, GridCellSpec, LayoutViolation};
use crate::verified_bindings::{
    find_state_machine_desc, LAYOUT_MAX_PASSES, VALID_FOCUS_SPEC_IDS, VALID_LAYOUT_SPEC_IDS,
    VALID_STATE_MACHINE_SPEC_IDS,
};
use ferroui_base::input::InputElement;
use ferroui_base::layout::Layoutable;
use ferroui_base::metadata::{MarkupAssembly, XmlnsDefinition, FERRO_XML_NAMESPACE};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, ferro_properties, instantiate, AttachedProperty, FerroObject,
    FerroObjectImpl, FerroProperty, Ref, Size, StaticType, TypeInfo, Visual,
};
use ferroui_controls::{ContentControl, Control, Decorator, Panel, VisualStateManager};
use std::collections::BTreeSet;
use std::fmt;

/// Opt-in XAML attached-property owner registered in FerroUI's default XML namespace
/// (`https://github.com/ferroui`).
///
/// Declares:
/// - `VerifiedSpec.LayoutInvariant` (`Option<String>`)
/// - `VerifiedSpec.MaxLayoutPasses` (`i32`, default `10`)
/// - `VerifiedSpec.FocusRouting` (`Option<String>`)
/// - `VerifiedSpec.StateMachine` (`Option<String>`)
/// - `VerifiedSpec.SpecDigest` (`Option<String>`)
#[repr(C)]
pub struct VerifiedSpec {
    base: FerroObject,
}

ferro_class!(VerifiedSpec: FerroObject);
ferro_class_info!(VerifiedSpec {
    new: VerifiedSpec::new,
    markup: {
        namespace: "FerroUI.Verified",
        methods: [
            static fn GetLayoutInvariant(Ref<Control>) -> Option<String> =>
                |element: Ref<Control>| VerifiedSpec::get_layout_invariant(&element),
            static fn SetLayoutInvariant(Ref<Control>, Option<String>) =>
                |element: Ref<Control>, value: Option<String>| VerifiedSpec::set_layout_invariant(&element, value),
            static fn GetMaxLayoutPasses(Ref<Control>) -> i32 =>
                |element: Ref<Control>| VerifiedSpec::get_max_layout_passes(&element),
            static fn SetMaxLayoutPasses(Ref<Control>, i32) =>
                |element: Ref<Control>, value: i32| VerifiedSpec::set_max_layout_passes(&element, value),
            static fn GetFocusRouting(Ref<Control>) -> Option<String> =>
                |element: Ref<Control>| VerifiedSpec::get_focus_routing(&element),
            static fn SetFocusRouting(Ref<Control>, Option<String>) =>
                |element: Ref<Control>, value: Option<String>| VerifiedSpec::set_focus_routing(&element, value),
            static fn GetStateMachine(Ref<Control>) -> Option<String> =>
                |element: Ref<Control>| VerifiedSpec::get_state_machine(&element),
            static fn SetStateMachine(Ref<Control>, Option<String>) =>
                |element: Ref<Control>, value: Option<String>| VerifiedSpec::set_state_machine(&element, value),
            static fn GetSpecDigest(Ref<Control>) -> Option<String> =>
                |element: Ref<Control>| VerifiedSpec::get_spec_digest(&element),
            static fn SetSpecDigest(Ref<Control>, Option<String>) =>
                |element: Ref<Control>, value: Option<String>| VerifiedSpec::set_spec_digest(&element, value),
        ],
    },
});
ferro_impl_classes!(VerifiedSpec: FerroObjectImpl);

ferro_properties! { impl VerifiedSpec {
    pub fn layout_invariant_property() -> AttachedProperty<Option<String>> {
        FerroProperty::register_attached::<VerifiedSpec, Control, Option<String>>("LayoutInvariant", None)
    }

    pub fn max_layout_passes_property() -> AttachedProperty<i32> {
        FerroProperty::register_attached::<VerifiedSpec, Control, i32>("MaxLayoutPasses", LAYOUT_MAX_PASSES as i32)
    }

    pub fn focus_routing_property() -> AttachedProperty<Option<String>> {
        FerroProperty::register_attached::<VerifiedSpec, Control, Option<String>>("FocusRouting", None)
    }

    pub fn state_machine_property() -> AttachedProperty<Option<String>> {
        FerroProperty::register_attached::<VerifiedSpec, Control, Option<String>>("StateMachine", None)
    }

    pub fn spec_digest_property() -> AttachedProperty<Option<String>> {
        FerroProperty::register_attached::<VerifiedSpec, Control, Option<String>>("SpecDigest", None)
    }
} }

impl VerifiedSpec {
    pub fn construct() -> Self {
        Self { base: FerroObject::construct() }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    pub fn get_layout_invariant(element: &Control) -> Option<String> {
        element.get_value(Self::layout_invariant_property())
    }

    pub fn set_layout_invariant(element: &Control, value: Option<String>) {
        element.set_value(Self::layout_invariant_property(), value);
    }

    pub fn get_max_layout_passes(element: &Control) -> i32 {
        element.get_value(Self::max_layout_passes_property())
    }

    pub fn set_max_layout_passes(element: &Control, value: i32) {
        element.set_value(Self::max_layout_passes_property(), value);
    }

    pub fn get_focus_routing(element: &Control) -> Option<String> {
        element.get_value(Self::focus_routing_property())
    }

    pub fn set_focus_routing(element: &Control, value: Option<String>) {
        element.set_value(Self::focus_routing_property(), value);
    }

    pub fn get_state_machine(element: &Control) -> Option<String> {
        element.get_value(Self::state_machine_property())
    }

    pub fn set_state_machine(element: &Control, value: Option<String>) {
        element.set_value(Self::state_machine_property(), value);
    }

    pub fn get_spec_digest(element: &Control) -> Option<String> {
        element.get_value(Self::spec_digest_property())
    }

    pub fn set_spec_digest(element: &Control, value: Option<String>) {
        element.set_value(Self::spec_digest_property(), value);
    }
}

/// Markup assembly metadata registering `FerroUI.Verified` types in FerroUI's default XML
/// namespace (`https://github.com/ferroui`).
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.Verified",
    crate_name: "ferroui_verified",
    xmlns_definitions: &[XmlnsDefinition {
        xml_namespace: FERRO_XML_NAMESPACE,
        namespace: "FerroUI.Verified",
    }],
    xmlns_prefixes: &[],
    metadata: &[],
};

const NAMESPACES: &[(&str, &str)] = &[("ferroui_verified", "FerroUI.Verified")];
const TYPES: &[&TypeInfo] = &[<VerifiedSpec as StaticType>::TYPE];

/// Registers `FerroUI.Verified` attached properties in FerroUI's type and markup tables.
pub fn register_markup_types() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ferroui_controls::register_types();
        TypeInfo::register_namespaces(NAMESPACES);
        TypeInfo::register_table(TYPES);
        MarkupAssembly::register_table(&ASSEMBLY);
    });
}

/// Violation detected while statically checking a XAML document against Lean-verified specs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XamlSpecViolation {
    XmlParseError(String),
    UnknownLayoutSpec(String),
    IncompatibleLayoutElement {
        spec_id: String,
        element_tag: String,
    },
    InvalidMaxLayoutPasses(String),
    UnknownFocusSpec(String),
    UnknownStateMachineSpec(String),
    IncompatibleTabNavigationMode {
        spec_id: String,
        found_mode: Option<String>,
    },
    InvalidGridCellAttribute {
        attribute: String,
        value: String,
    },
    GridCellOutOfBounds {
        cell_index: usize,
        row_end: usize,
        col_end: usize,
        rows: usize,
        cols: usize,
    },
    OverlappingGridCells {
        first_index: usize,
        second_index: usize,
    },
    DuplicateVisualStateGroup(String),
    DuplicateVisualState {
        group_name: String,
        state_name: String,
    },
    MissingVisualStateGroup {
        spec_id: String,
        group_name: String,
    },
    MissingRequiredVisualState {
        spec_id: String,
        group_name: String,
        state_name: String,
    },
    UndeclaredVisualTransitionEndpoint {
        group_name: String,
        endpoint: String,
    },
    DisallowedVisualTransition {
        spec_id: String,
        group_name: String,
        from: String,
        to: String,
    },
}

impl fmt::Display for XamlSpecViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::XmlParseError(e) => write!(f, "XAML XML parse error: {e}"),
            Self::UnknownLayoutSpec(s) => write!(f, "unknown VerifiedSpec.LayoutInvariant '{s}'"),
            Self::IncompatibleLayoutElement { spec_id, element_tag } => {
                write!(f, "layout spec '{spec_id}' is not compatible with element <{element_tag}>")
            }
            Self::InvalidMaxLayoutPasses(v) => {
                write!(f, "invalid VerifiedSpec.MaxLayoutPasses '{v}' (expected 1..={LAYOUT_MAX_PASSES})")
            }
            Self::UnknownFocusSpec(s) => write!(f, "unknown VerifiedSpec.FocusRouting '{s}'"),
            Self::UnknownStateMachineSpec(s) => write!(f, "unknown VerifiedSpec.StateMachine '{s}'"),
            Self::IncompatibleTabNavigationMode { spec_id, found_mode } => {
                write!(f, "focus spec '{spec_id}' is incompatible with KeyboardNavigation.TabNavigation={found_mode:?}")
            }
            Self::InvalidGridCellAttribute { attribute, value } => {
                write!(f, "invalid Grid attribute {attribute}='{value}'")
            }
            Self::GridCellOutOfBounds { cell_index, row_end, col_end, rows, cols } => {
                write!(
                    f,
                    "Grid cell #{cell_index} spans to ({row_end}, {col_end}) outside declared {rows}x{cols} track definitions"
                )
            }
            Self::OverlappingGridCells { first_index, second_index } => {
                write!(f, "verified Grid has overlapping cells #{first_index} and #{second_index}")
            }
            Self::DuplicateVisualStateGroup(g) => {
                write!(f, "duplicate VisualStateGroup x:Name='{g}'")
            }
            Self::DuplicateVisualState { group_name, state_name } => {
                write!(f, "VisualStateGroup '{group_name}' declares duplicate VisualState '{state_name}'")
            }
            Self::MissingVisualStateGroup { spec_id, group_name } => {
                write!(f, "VerifiedSpec.StateMachine='{spec_id}' requires VisualStateGroup '{group_name}'")
            }
            Self::MissingRequiredVisualState { spec_id, group_name, state_name } => {
                write!(f, "VisualStateGroup '{group_name}' for spec '{spec_id}' is missing state '{state_name}'")
            }
            Self::UndeclaredVisualTransitionEndpoint { group_name, endpoint } => {
                write!(f, "VisualStateGroup '{group_name}' has VisualTransition referencing undeclared state '{endpoint}'")
            }
            Self::DisallowedVisualTransition { spec_id, group_name, from, to } => {
                write!(
                    f,
                    "VisualStateGroup '{group_name}' for spec '{spec_id}' declares disallowed transition '{from}' -> '{to}'"
                )
            }
        }
    }
}

impl std::error::Error for XamlSpecViolation {}

/// Summary report produced by [`VerifiedXamlBinder::validate_xaml_document`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VerifiedXamlReport {
    pub layout_specs_checked: usize,
    pub focus_specs_checked: usize,
    pub state_machine_specs_checked: usize,
    pub visual_state_groups_checked: usize,
    pub grid_cells_checked: usize,
}

/// Violation detected when enforcing attached `VerifiedSpec.*` invariants on a live FerroUI visual tree.
#[derive(Clone, Debug, PartialEq)]
pub enum LiveTreeViolation {
    ConvergenceFailed {
        control_type: String,
        status: ConvergenceStatus,
        passes_executed: u32,
        max_passes: u32,
    },
    InvalidMaxLayoutPasses {
        control_type: String,
        value: i32,
    },
    LayoutInvariantFailed {
        control_type: String,
        spec_id: String,
        violation: LayoutViolation,
    },
    FocusModeIncompatible {
        control_type: String,
        spec_id: String,
        actual_mode: VerifiedNavMode,
    },
    FocusCycleIrreversible {
        control_type: String,
        spec_id: String,
    },
    StateMachineGroupMissing {
        control_type: String,
        spec_id: String,
        group_name: String,
    },
    StateMachineStateMissing {
        control_type: String,
        spec_id: String,
        group_name: String,
        state_name: String,
    },
    StateMachineTransitionDisallowed {
        control_type: String,
        spec_id: String,
        group_name: String,
        from: String,
        to: String,
    },
}

impl fmt::Display for LiveTreeViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConvergenceFailed { control_type, status, passes_executed, max_passes } => {
                write!(
                    f,
                    "{control_type}: layout convergence failed ({status:?}, passes={passes_executed}/{max_passes})"
                )
            }
            Self::InvalidMaxLayoutPasses { control_type, value } => {
                write!(f, "{control_type}: invalid VerifiedSpec.MaxLayoutPasses={value}")
            }
            Self::LayoutInvariantFailed { control_type, spec_id, violation } => {
                write!(f, "{control_type} ({spec_id}): {violation}")
            }
            Self::FocusModeIncompatible { control_type, spec_id, actual_mode } => {
                write!(f, "{control_type} ({spec_id}): incompatible TabNavigation={actual_mode:?}")
            }
            Self::FocusCycleIrreversible { control_type, spec_id } => {
                write!(f, "{control_type} ({spec_id}): Cycle focus navigation failed reversibility check")
            }
            Self::StateMachineGroupMissing { control_type, spec_id, group_name } => {
                write!(f, "{control_type} ({spec_id}): missing live VisualStateGroup '{group_name}'")
            }
            Self::StateMachineStateMissing { control_type, spec_id, group_name, state_name } => {
                write!(f, "{control_type} ({spec_id}): VisualStateGroup '{group_name}' missing state '{state_name}'")
            }
            Self::StateMachineTransitionDisallowed { control_type, spec_id, group_name, from, to } => {
                write!(
                    f,
                    "{control_type} ({spec_id}): VisualStateGroup '{group_name}' has disallowed transition '{from}' -> '{to}'"
                )
            }
        }
    }
}

impl std::error::Error for LiveTreeViolation {}

/// Summary report produced by [`VerifiedXamlBinder::verify_live_control_tree`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveTreeReport {
    pub controls_inspected: usize,
    pub panels_verified: usize,
    pub focus_scopes_verified: usize,
    pub state_machines_verified: usize,
    pub root_passes_executed: u32,
}

fn focus_spec_allows_mode(spec_id: &str, mode: Option<VerifiedNavMode>) -> bool {
    match spec_id {
        "ModalContainedCycle" => matches!(mode, Some(VerifiedNavMode::Cycle) | Some(VerifiedNavMode::Contained)),
        "ContainedTabScope" => matches!(mode, Some(VerifiedNavMode::Contained) | Some(VerifiedNavMode::Cycle)),
        "SingleEntryOnce" => matches!(mode, Some(VerifiedNavMode::Once)),
        "KeyboardTunnelBubbleImeSafe" => true,
        _ => false,
    }
}

fn layout_spec_allows_tag(spec_id: &str, tag: &str) -> bool {
    match spec_id {
        "NonOverlappingStack" => tag == "StackPanel",
        "NonOverlappingDock" => tag == "DockPanel",
        "NonOverlappingGrid" => tag == "Grid",
        "NonOverlappingWrap" => tag == "WrapPanel",
        "NonOverlappingAndConvergent" => true,
        _ => false,
    }
}

struct ParsedVisualStateGroup {
    name: String,
    states: BTreeSet<String>,
    transitions: Vec<(Option<String>, Option<String>)>,
}

/// Static & live-tree XAML binding validator backed directly by Lean-generated spec tables.
pub struct VerifiedXamlBinder;

impl VerifiedXamlBinder {
    /// Returns the Lean-generated checked `<VisualStateGroup>` XAML fragment for `spec_id`.
    pub fn checked_visual_state_group_xaml(spec_id: &str) -> Option<&'static str> {
        find_state_machine_desc(spec_id).map(|d| d.xaml_visual_state_group)
    }

    /// Validates an arbitrary XAML document against all Lean-verified layout, convergence,
    /// focus/keyboard routing, and state-machine invariants.
    pub fn validate_xaml_document(xaml: &str) -> Result<VerifiedXamlReport, Vec<XamlSpecViolation>> {
        let doc = match roxmltree::Document::parse(xaml) {
            Ok(d) => d,
            Err(err) => return Err(vec![XamlSpecViolation::XmlParseError(err.to_string())]),
        };

        let mut report = VerifiedXamlReport::default();
        let mut violations = Vec::new();
        let mut requested_state_machines: Vec<String> = Vec::new();
        let mut groups_found: Vec<ParsedVisualStateGroup> = Vec::new();
        let mut group_names_seen = BTreeSet::new();

        for node in doc.descendants().filter(|n| n.is_element()) {
            let tag = node.tag_name().name();

            // 1. Validate VerifiedSpec.* attributes on every element.
            if let Some(layout_spec) = attr_by_suffix(node, "VerifiedSpec.LayoutInvariant") {
                if !VALID_LAYOUT_SPEC_IDS.contains(&layout_spec) {
                    violations.push(XamlSpecViolation::UnknownLayoutSpec(layout_spec.to_string()));
                } else if !layout_spec_allows_tag(layout_spec, tag) {
                    violations.push(XamlSpecViolation::IncompatibleLayoutElement {
                        spec_id: layout_spec.to_string(),
                        element_tag: tag.to_string(),
                    });
                } else {
                    report.layout_specs_checked += 1;
                    if (layout_spec == "NonOverlappingGrid" || layout_spec == "NonOverlappingAndConvergent")
                        && tag == "Grid"
                    {
                        let (cells, cell_errs) = extract_grid_cells(node);
                        violations.extend(cell_errs);
                        report.grid_cells_checked += cells.len();

                        let (row_defs, col_defs) = extract_grid_track_counts(node);
                        for (idx, cell) in cells.iter().enumerate() {
                            let row_end = cell.row.saturating_add(cell.row_span);
                            let col_end = cell.col.saturating_add(cell.col_span);
                            if (row_defs > 0 && row_end > row_defs) || (col_defs > 0 && col_end > col_defs) {
                                violations.push(XamlSpecViolation::GridCellOutOfBounds {
                                    cell_index: idx,
                                    row_end,
                                    col_end,
                                    rows: row_defs,
                                    cols: col_defs,
                                });
                            }
                        }
                        for i in 0..cells.len() {
                            for j in (i + 1)..cells.len() {
                                if !cells[i].is_disjoint_from(cells[j]) {
                                    violations.push(XamlSpecViolation::OverlappingGridCells {
                                        first_index: i,
                                        second_index: j,
                                    });
                                }
                            }
                        }
                    }
                }
            }

            if let Some(max_passes_raw) = attr_by_suffix(node, "VerifiedSpec.MaxLayoutPasses") {
                match max_passes_raw.trim().parse::<u32>() {
                    Ok(v) if (1..=LAYOUT_MAX_PASSES).contains(&v) => {}
                    _ => violations.push(XamlSpecViolation::InvalidMaxLayoutPasses(max_passes_raw.to_string())),
                }
            }

            if let Some(focus_spec) = attr_by_suffix(node, "VerifiedSpec.FocusRouting") {
                if !VALID_FOCUS_SPEC_IDS.contains(&focus_spec) {
                    violations.push(XamlSpecViolation::UnknownFocusSpec(focus_spec.to_string()));
                } else {
                    report.focus_specs_checked += 1;
                    let nav_attr = attr_by_suffix(node, "KeyboardNavigation.TabNavigation");
                    let parsed_mode = nav_attr.and_then(VerifiedNavMode::from_xaml_name);
                    if !focus_spec_allows_mode(focus_spec, parsed_mode) {
                        violations.push(XamlSpecViolation::IncompatibleTabNavigationMode {
                            spec_id: focus_spec.to_string(),
                            found_mode: nav_attr.map(str::to_owned),
                        });
                    }
                }
            }

            if let Some(sm_spec) = attr_by_suffix(node, "VerifiedSpec.StateMachine") {
                if !VALID_STATE_MACHINE_SPEC_IDS.contains(&sm_spec) {
                    violations.push(XamlSpecViolation::UnknownStateMachineSpec(sm_spec.to_string()));
                } else {
                    report.state_machine_specs_checked += 1;
                    requested_state_machines.push(sm_spec.to_string());
                }
            }

            // 2. Validate every <VisualStateGroup> for unique names, unique states & closed transitions.
            if tag == "VisualStateGroup" {
                report.visual_state_groups_checked += 1;
                let group_name = xaml_name_attr(node).unwrap_or("(unnamed)").to_string();
                if !group_names_seen.insert(group_name.clone()) {
                    violations.push(XamlSpecViolation::DuplicateVisualStateGroup(group_name.clone()));
                }
                let mut declared = BTreeSet::new();
                for child in node.descendants().filter(|n| n.is_element() && n.tag_name().name() == "VisualState") {
                    if let Some(sname) = xaml_name_attr(child) {
                        if !declared.insert(sname.to_string()) {
                            violations.push(XamlSpecViolation::DuplicateVisualState {
                                group_name: group_name.clone(),
                                state_name: sname.to_string(),
                            });
                        }
                    }
                }
                let mut transitions = Vec::new();
                for tr in node.descendants().filter(|n| n.is_element() && n.tag_name().name() == "VisualTransition") {
                    let from_opt = tr.attribute("From").filter(|s| !s.is_empty()).map(str::to_owned);
                    let to_opt = tr.attribute("To").filter(|s| !s.is_empty()).map(str::to_owned);
                    if let Some(ref from) = from_opt {
                        if !declared.contains(from.as_str()) {
                            violations.push(XamlSpecViolation::UndeclaredVisualTransitionEndpoint {
                                group_name: group_name.clone(),
                                endpoint: from.clone(),
                            });
                        }
                    }
                    if let Some(ref to) = to_opt {
                        if !declared.contains(to.as_str()) {
                            violations.push(XamlSpecViolation::UndeclaredVisualTransitionEndpoint {
                                group_name: group_name.clone(),
                                endpoint: to.clone(),
                            });
                        }
                    }
                    transitions.push((from_opt, to_opt));
                }
                groups_found.push(ParsedVisualStateGroup {
                    name: group_name,
                    states: declared,
                    transitions,
                });
            }
        }

        // 3. Cross-check every requested VerifiedSpec.StateMachine against declared VisualStateGroups:
        //    group MUST exist, MUST declare every Lean-verified state, and every explicit
        //    (From, To) VisualTransition MUST be permitted by the certified transition table.
        for sm_id in &requested_state_machines {
            if let Some(desc) = find_state_machine_desc(sm_id) {
                match groups_found.iter().find(|g| g.name == desc.group_name) {
                    None => {
                        violations.push(XamlSpecViolation::MissingVisualStateGroup {
                            spec_id: sm_id.clone(),
                            group_name: desc.group_name.to_string(),
                        });
                    }
                    Some(group) => {
                        for &required_state in desc.states {
                            if !group.states.contains(required_state) {
                                violations.push(XamlSpecViolation::MissingRequiredVisualState {
                                    spec_id: sm_id.clone(),
                                    group_name: desc.group_name.to_string(),
                                    state_name: required_state.to_string(),
                                });
                            }
                        }
                        for (from_opt, to_opt) in &group.transitions {
                            if let (Some(from), Some(to)) = (from_opt, to_opt) {
                                let allowed = desc.transitions.iter().any(|t| t.from == from && t.to == to);
                                if !allowed {
                                    violations.push(XamlSpecViolation::DisallowedVisualTransition {
                                        spec_id: sm_id.clone(),
                                        group_name: desc.group_name.to_string(),
                                        from: from.clone(),
                                        to: to.clone(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        if violations.is_empty() {
            Ok(report)
        } else {
            Err(violations)
        }
    }

    /// End-to-end live FerroUI visual-tree verification: runs bounded Measure/Arrange convergence
    /// on `root` (respecting `VerifiedSpec.MaxLayoutPasses`), then traverses every descendant
    /// [`Control`] to enforce attached `VerifiedSpec.LayoutInvariant`, `VerifiedSpec.FocusRouting`,
    /// and `VerifiedSpec.StateMachine` invariants against the live arranged panels,
    /// `KeyboardNavigation`, and `VisualStateManager` groups.
    pub fn verify_live_control_tree(
        root: &Ref<Control>,
        available: Size,
    ) -> Result<LiveTreeReport, Vec<LiveTreeViolation>> {
        let mut violations = Vec::new();
        let mut report = LiveTreeReport::default();

        let max_passes_i32 = VerifiedSpec::get_max_layout_passes(root);
        let max_passes = if (1..=LAYOUT_MAX_PASSES as i32).contains(&max_passes_i32) {
            max_passes_i32 as u32
        } else {
            violations.push(LiveTreeViolation::InvalidMaxLayoutPasses {
                control_type: "RootControl".into(),
                value: max_passes_i32,
            });
            LAYOUT_MAX_PASSES
        };

        let layout_root: Ref<Control> = if Visual::visual_children_count(&**root) == 0 {
            if let Some(cc) = root.clone().downcast::<ContentControl>().ok() {
                cc.content()
                    .and_then(|c| Control::from_boxed(&c))
                    .unwrap_or_else(|| root.clone())
            } else {
                root.clone()
            }
        } else {
            root.clone()
        };

        let root_lay: Ref<Layoutable> = layout_root.clone().upcast();
        let conv = verify_layout_convergence(
            &root_lay,
            available,
            LayoutConvergenceSpec {
                max_passes,
                verify_fixed_point: true,
            },
        );
        report.root_passes_executed = conv.passes_executed;
        if conv.status != ConvergenceStatus::Converged {
            violations.push(LiveTreeViolation::ConvergenceFailed {
                control_type: "RootControl".into(),
                status: conv.status,
                passes_executed: conv.passes_executed,
                max_passes,
            });
        }

        // Collect all Control nodes reachable via visual children OR logical ContentControl /
        // Decorator / Panel ownership (so untemplated UserControl roots are verified end-to-end).
        let mut controls: Vec<Ref<Control>> = Vec::new();
        let mut seen_visuals: Vec<Ref<Visual>> = Vec::new();
        let mut stack: Vec<Ref<Visual>> = vec![root.clone().upcast()];
        while let Some(vis) = stack.pop() {
            if seen_visuals.iter().any(|existing| existing.ptr_eq(&vis)) {
                continue;
            }
            seen_visuals.push(vis.clone());
            let mut next_children: Vec<Ref<Visual>> = Vec::new();
            if let Some(children) = vis.visual_children_snapshot() {
                for ch in children.iter() {
                    next_children.push(ch.clone());
                }
            }
            if let Ok(ctrl) = vis.downcast::<Control>() {
                if let Ok(cc) = ctrl.clone().downcast::<ContentControl>() {
                    if let Some(child_ctrl) = cc.content().and_then(|c| Control::from_boxed(&c)) {
                        let child_vis: Ref<Visual> = child_ctrl.upcast();
                        if !next_children.iter().any(|v| v.ptr_eq(&child_vis)) {
                            next_children.push(child_vis);
                        }
                    }
                }
                if let Ok(dec) = ctrl.clone().downcast::<Decorator>() {
                    if let Some(child_ctrl) = dec.child() {
                        let child_vis: Ref<Visual> = child_ctrl.upcast();
                        if !next_children.iter().any(|v| v.ptr_eq(&child_vis)) {
                            next_children.push(child_vis);
                        }
                    }
                }
                if let Ok(panel) = ctrl.clone().downcast::<Panel>() {
                    for child_ctrl in panel.children().snapshot().iter() {
                        let child_vis: Ref<Visual> = child_ctrl.clone().upcast();
                        if !next_children.iter().any(|v| v.ptr_eq(&child_vis)) {
                            next_children.push(child_vis);
                        }
                    }
                }
                controls.push(ctrl);
            }
            for ch in next_children.into_iter().rev() {
                stack.push(ch);
            }
        }

        // Collect all live VisualStateGroups present anywhere in this control tree.
        let mut live_groups: Vec<(String, BTreeSet<String>, Vec<(String, String)>)> = Vec::new();
        for ctrl in &controls {
            let groups = VisualStateManager::get_visual_state_groups(ctrl);
            for g in groups.snapshot().iter() {
                let gname = g.name();
                let mut states = BTreeSet::new();
                for st in g.states().snapshot().iter() {
                    let sn = st.name();
                    if !sn.is_empty() {
                        states.insert(sn);
                    }
                }
                let mut transitions = Vec::new();
                for tr in g.transitions().snapshot().iter() {
                    let from = tr.from();
                    let to = tr.to();
                    if !from.is_empty() && !to.is_empty() {
                        transitions.push((from, to));
                    }
                }
                live_groups.push((gname, states, transitions));
            }
        }

        for ctrl in &controls {
            report.controls_inspected += 1;
            let obj: Ref<FerroObject> = ctrl.clone().upcast();
            let ctrl_type = obj.get_type().name().to_string();

            let mp = VerifiedSpec::get_max_layout_passes(ctrl);
            if !(1..=LAYOUT_MAX_PASSES as i32).contains(&mp) {
                violations.push(LiveTreeViolation::InvalidMaxLayoutPasses {
                    control_type: ctrl_type.clone(),
                    value: mp,
                });
            }

            if let Some(layout_spec) = VerifiedSpec::get_layout_invariant(ctrl) {
                if let Ok(panel) = ctrl.clone().downcast::<Panel>() {
                    report.panels_verified += 1;
                    if let Err(violation) = verify_panel_children_non_overlapping(&panel) {
                        violations.push(LiveTreeViolation::LayoutInvariantFailed {
                            control_type: ctrl_type.clone(),
                            spec_id: layout_spec,
                            violation,
                        });
                    }
                }
            }

            if let Some(focus_spec) = VerifiedSpec::get_focus_routing(ctrl) {
                report.focus_scopes_verified += 1;
                let input_el: Ref<InputElement> = ctrl.clone().upcast();
                let actual_mode = VerifiedNavMode::of_element(&input_el);
                if !focus_spec_allows_mode(&focus_spec, Some(actual_mode)) {
                    violations.push(LiveTreeViolation::FocusModeIncompatible {
                        control_type: ctrl_type.clone(),
                        spec_id: focus_spec.clone(),
                        actual_mode,
                    });
                }
                if matches!(actual_mode, VerifiedNavMode::Cycle) {
                    let vis: Ref<Visual> = ctrl.clone().upcast();
                    let router = VerifiedFocusRouter::from_visual_tree(&vis, 1, 1, Some(true));
                    if !router.verify_cycle_reversibility(Some(1)) {
                        violations.push(LiveTreeViolation::FocusCycleIrreversible {
                            control_type: ctrl_type.clone(),
                            spec_id: focus_spec,
                        });
                    }
                }
            }

            if let Some(sm_spec) = VerifiedSpec::get_state_machine(ctrl) {
                if let Some(desc) = find_state_machine_desc(&sm_spec) {
                    report.state_machines_verified += 1;
                    match live_groups.iter().find(|(g, _, _)| g == desc.group_name) {
                        None => {
                            violations.push(LiveTreeViolation::StateMachineGroupMissing {
                                control_type: ctrl_type.clone(),
                                spec_id: sm_spec,
                                group_name: desc.group_name.to_string(),
                            });
                        }
                        Some((_, states, transitions)) => {
                            for &req in desc.states {
                                if !states.contains(req) {
                                    violations.push(LiveTreeViolation::StateMachineStateMissing {
                                        control_type: ctrl_type.clone(),
                                        spec_id: sm_spec.clone(),
                                        group_name: desc.group_name.to_string(),
                                        state_name: req.to_string(),
                                    });
                                }
                            }
                            for (from, to) in transitions {
                                let allowed = desc.transitions.iter().any(|t| t.from == from && t.to == to);
                                if !allowed {
                                    violations.push(LiveTreeViolation::StateMachineTransitionDisallowed {
                                        control_type: ctrl_type.clone(),
                                        spec_id: sm_spec.clone(),
                                        group_name: desc.group_name.to_string(),
                                        from: from.clone(),
                                        to: to.clone(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        if violations.is_empty() {
            Ok(report)
        } else {
            Err(violations)
        }
    }
}

fn attr_by_suffix<'a>(node: roxmltree::Node<'a, 'a>, local_name: &str) -> Option<&'a str> {
    node.attributes().find(|a| a.name() == local_name).map(|a| a.value())
}

fn xaml_name_attr<'a>(node: roxmltree::Node<'a, 'a>) -> Option<&'a str> {
    node.attributes().find(|a| a.name() == "Name").map(|a| a.value())
}

fn extract_grid_track_counts(grid_node: roxmltree::Node<'_, '_>) -> (usize, usize) {
    let mut rows = 0usize;
    let mut cols = 0usize;
    for child in grid_node.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "Grid.RowDefinitions" => {
                rows = child
                    .children()
                    .filter(|n| n.is_element() && n.tag_name().name() == "RowDefinition")
                    .count();
            }
            "Grid.ColumnDefinitions" => {
                cols = child
                    .children()
                    .filter(|n| n.is_element() && n.tag_name().name() == "ColumnDefinition")
                    .count();
            }
            _ => {}
        }
    }
    (rows, cols)
}

fn parse_grid_index_attr(
    node: roxmltree::Node<'_, '_>,
    attr: &str,
    default: usize,
    require_nonzero: bool,
    errors: &mut Vec<XamlSpecViolation>,
) -> usize {
    match attr_by_suffix(node, attr) {
        None => default,
        Some(raw) => match raw.trim().parse::<usize>() {
            Ok(v) if !require_nonzero || v > 0 => v,
            _ => {
                errors.push(XamlSpecViolation::InvalidGridCellAttribute {
                    attribute: attr.to_string(),
                    value: raw.to_string(),
                });
                default
            }
        },
    }
}

fn extract_grid_cells(grid_node: roxmltree::Node<'_, '_>) -> (Vec<GridCellSpec>, Vec<XamlSpecViolation>) {
    let mut cells = Vec::new();
    let mut errors = Vec::new();
    for child in grid_node.children().filter(|n| n.is_element()) {
        let tag = child.tag_name().name();
        if tag.contains('.') {
            continue;
        }
        let row = parse_grid_index_attr(child, "Grid.Row", 0, false, &mut errors);
        let col = parse_grid_index_attr(child, "Grid.Column", 0, false, &mut errors);
        let row_span = parse_grid_index_attr(child, "Grid.RowSpan", 1, true, &mut errors);
        let col_span = parse_grid_index_attr(child, "Grid.ColumnSpan", 1, true, &mut errors);
        cells.push(GridCellSpec::new(row, col, row_span, col_span));
    }
    (cells, errors)
}

#[cfg(feature = "xaml")]
pub mod runtime_loader {
    //! Live runtime XAML loading combined with Lean-verified static & live-tree checking (feature `xaml`).

    use super::{
        register_markup_types, LiveTreeReport, LiveTreeViolation, VerifiedXamlBinder, VerifiedXamlReport,
        XamlSpecViolation,
    };
    use ferroui_base::{Ref, Size};
    use ferroui_controls::Control;
    use ferroui_markup_xaml::XamlLoadError;
    use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
    use std::fmt;

    /// Error returned when static Lean-spec validation, live XAML loading, or live visual-tree
    /// verification fails.
    #[derive(Debug)]
    pub enum VerifiedXamlLoadError {
        SpecViolations(Vec<XamlSpecViolation>),
        XamlLoad(XamlLoadError),
        RootNotControl(String),
        LiveTreeViolations(Vec<LiveTreeViolation>),
    }

    impl fmt::Display for VerifiedXamlLoadError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Self::SpecViolations(vs) => {
                    write!(f, "XAML failed {} Lean-verified spec check(s): ", vs.len())?;
                    for (i, v) in vs.iter().enumerate() {
                        if i > 0 {
                            write!(f, "; ")?;
                        }
                        write!(f, "{v}")?;
                    }
                    Ok(())
                }
                Self::XamlLoad(err) => write!(f, "FerroRuntimeXamlLoader error: {err:?}"),
                Self::RootNotControl(ty) => write!(f, "XAML root element '{ty}' is not a FerroUI Control"),
                Self::LiveTreeViolations(vs) => {
                    write!(f, "Live control tree failed {} verified invariant(s): ", vs.len())?;
                    for (i, v) in vs.iter().enumerate() {
                        if i > 0 {
                            write!(f, "; ")?;
                        }
                        write!(f, "{v}")?;
                    }
                    Ok(())
                }
            }
        }
    }

    impl std::error::Error for VerifiedXamlLoadError {}

    /// Validates `xaml` against Lean-verified specs first, registers `FerroUI.Verified`
    /// attached properties, and loads the live FerroUI [`Control`] through `FerroRuntimeXamlLoader`.
    pub fn load_and_verify_xaml(xaml: &str) -> Result<(Ref<Control>, VerifiedXamlReport), VerifiedXamlLoadError> {
        let report = VerifiedXamlBinder::validate_xaml_document(xaml)
            .map_err(VerifiedXamlLoadError::SpecViolations)?;
        ferroui_markup_xaml::register_types();
        register_markup_types();
        FerroRuntimeXamlLoader::register();
        let boxed = FerroRuntimeXamlLoader::parse(xaml, None).map_err(VerifiedXamlLoadError::XamlLoad)?;
        let type_name = boxed.type_name().to_string();
        let control = Control::from_boxed(&boxed)
            .ok_or(VerifiedXamlLoadError::RootNotControl(type_name))?;
        Ok((control, report))
    }

    /// End-to-end checked XAML loader: statically verifies `xaml`, instantiates the live control
    /// tree via `FerroRuntimeXamlLoader`, runs bounded Measure/Arrange convergence at `available`,
    /// and verifies every attached `VerifiedSpec.*` invariant on the live control tree.
    pub fn load_and_verify_xaml_with_layout(
        xaml: &str,
        available: Size,
    ) -> Result<(Ref<Control>, VerifiedXamlReport, LiveTreeReport), VerifiedXamlLoadError> {
        let (control, static_report) = load_and_verify_xaml(xaml)?;
        let live_report = VerifiedXamlBinder::verify_live_control_tree(&control, available)
            .map_err(VerifiedXamlLoadError::LiveTreeViolations)?;
        Ok((control, static_report, live_report))
    }
}
