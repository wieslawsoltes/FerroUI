//! Opt-in XAML attached properties (`VerifiedSpec.*`) and proof-checked XAML binding
//! validation (`VerifiedXamlBinder`) generated directly from Lean 4 specifications.
//!
//! Directly mirrors and enforces `FerroLean.Src.FerroUIVerified.BindingCodegenPart01`.

use crate::focus::VerifiedNavMode;
use crate::layout::{arrange_grid, GridCellSpec};
use crate::verified_bindings::{
    find_state_machine_desc, LAYOUT_MAX_PASSES, VALID_FOCUS_SPEC_IDS, VALID_LAYOUT_SPEC_IDS,
    VALID_STATE_MACHINE_SPEC_IDS, VERIFIED_XAML_NAMESPACE,
};
use ferroui_base::metadata::{MarkupAssembly, XmlnsDefinition};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, ferro_properties, instantiate, AttachedProperty, FerroObject,
    FerroObjectImpl, FerroProperty, Ref, StaticType, TypeInfo,
};
use ferroui_controls::Control;
use std::collections::BTreeSet;
use std::fmt;

/// Opt-in XAML attached-property owner (`xmlns:verify="using:FerroUI.Verified"`).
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

/// Markup assembly metadata registering `FerroUI.Verified` types for XAML (`using:FerroUI.Verified`).
pub static ASSEMBLY: MarkupAssembly = MarkupAssembly {
    name: "FerroUI.Verified",
    crate_name: "ferroui_verified",
    xmlns_definitions: &[XmlnsDefinition {
        xml_namespace: VERIFIED_XAML_NAMESPACE,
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
    InvalidMaxLayoutPasses(String),
    UnknownFocusSpec(String),
    UnknownStateMachineSpec(String),
    IncompatibleTabNavigationMode {
        spec_id: String,
        found_mode: Option<String>,
    },
    OverlappingGridCells {
        first_index: usize,
        second_index: usize,
    },
    DuplicateVisualState {
        group_name: String,
        state_name: String,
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
}

impl fmt::Display for XamlSpecViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::XmlParseError(e) => write!(f, "XAML XML parse error: {e}"),
            Self::UnknownLayoutSpec(s) => write!(f, "unknown VerifiedSpec.LayoutInvariant '{s}'"),
            Self::InvalidMaxLayoutPasses(v) => {
                write!(f, "invalid VerifiedSpec.MaxLayoutPasses '{v}' (expected 1..={LAYOUT_MAX_PASSES})")
            }
            Self::UnknownFocusSpec(s) => write!(f, "unknown VerifiedSpec.FocusRouting '{s}'"),
            Self::UnknownStateMachineSpec(s) => write!(f, "unknown VerifiedSpec.StateMachine '{s}'"),
            Self::IncompatibleTabNavigationMode { spec_id, found_mode } => {
                write!(f, "focus spec '{spec_id}' is incompatible with KeyboardNavigation.TabNavigation={found_mode:?}")
            }
            Self::OverlappingGridCells { first_index, second_index } => {
                write!(f, "verified Grid has overlapping cells #{first_index} and #{second_index}")
            }
            Self::DuplicateVisualState { group_name, state_name } => {
                write!(f, "VisualStateGroup '{group_name}' declares duplicate VisualState '{state_name}'")
            }
            Self::MissingRequiredVisualState { spec_id, group_name, state_name } => {
                write!(f, "VisualStateGroup '{group_name}' for spec '{spec_id}' is missing state '{state_name}'")
            }
            Self::UndeclaredVisualTransitionEndpoint { group_name, endpoint } => {
                write!(f, "VisualStateGroup '{group_name}' has VisualTransition referencing undeclared state '{endpoint}'")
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

/// Static & runtime XAML binding validator backed directly by Lean-generated spec tables.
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
        let mut groups_found: Vec<(String, BTreeSet<String>)> = Vec::new();

        for node in doc.descendants().filter(|n| n.is_element()) {
            // 1. Validate VerifiedSpec.* attributes on every element.
            if let Some(layout_spec) = attr_by_suffix(node, "VerifiedSpec.LayoutInvariant") {
                if !VALID_LAYOUT_SPEC_IDS.contains(&layout_spec) {
                    violations.push(XamlSpecViolation::UnknownLayoutSpec(layout_spec.to_string()));
                } else {
                    report.layout_specs_checked += 1;
                    if (layout_spec == "NonOverlappingGrid" || layout_spec == "NonOverlappingAndConvergent")
                        && node.tag_name().name() == "Grid"
                    {
                        let cells = extract_grid_cells(node);
                        report.grid_cells_checked += cells.len();
                        let rows = vec![10u32; 64];
                        let cols = vec![10u32; 64];
                        if let Err(crate::layout::LayoutViolation::OverlappingGridCells {
                            first_index,
                            second_index,
                            ..
                        }) = arrange_grid(&rows, &cols, &cells)
                        {
                            violations.push(XamlSpecViolation::OverlappingGridCells { first_index, second_index });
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
                    let ok = match focus_spec {
                        "ModalContainedCycle" => matches!(
                            parsed_mode,
                            Some(VerifiedNavMode::Cycle) | Some(VerifiedNavMode::Contained)
                        ),
                        "ContainedTabScope" => matches!(
                            parsed_mode,
                            Some(VerifiedNavMode::Contained) | Some(VerifiedNavMode::Cycle)
                        ),
                        "SingleEntryOnce" => matches!(parsed_mode, Some(VerifiedNavMode::Once)),
                        "KeyboardTunnelBubbleImeSafe" => true,
                        _ => false,
                    };
                    if !ok {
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

            // 2. Validate every <VisualStateGroup> for unique states & closed transitions.
            if node.tag_name().name() == "VisualStateGroup" {
                report.visual_state_groups_checked += 1;
                let group_name = xaml_name_attr(node).unwrap_or("(unnamed)").to_string();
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
                for tr in node.descendants().filter(|n| n.is_element() && n.tag_name().name() == "VisualTransition") {
                    if let Some(from) = tr.attribute("From").filter(|s| !s.is_empty()) {
                        if !declared.contains(from) {
                            violations.push(XamlSpecViolation::UndeclaredVisualTransitionEndpoint {
                                group_name: group_name.clone(),
                                endpoint: from.to_string(),
                            });
                        }
                    }
                    if let Some(to) = tr.attribute("To").filter(|s| !s.is_empty()) {
                        if !declared.contains(to) {
                            violations.push(XamlSpecViolation::UndeclaredVisualTransitionEndpoint {
                                group_name: group_name.clone(),
                                endpoint: to.to_string(),
                            });
                        }
                    }
                }
                groups_found.push((group_name, declared));
            }
        }

        // 3. Cross-check every requested VerifiedSpec.StateMachine against declared VisualStateGroups.
        for sm_id in &requested_state_machines {
            if let Some(desc) = find_state_machine_desc(sm_id) {
                if let Some((_, declared)) = groups_found.iter().find(|(g, _)| g == desc.group_name) {
                    for &required_state in desc.states {
                        if !declared.contains(required_state) {
                            violations.push(XamlSpecViolation::MissingRequiredVisualState {
                                spec_id: sm_id.clone(),
                                group_name: desc.group_name.to_string(),
                                state_name: required_state.to_string(),
                            });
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

fn extract_grid_cells(grid_node: roxmltree::Node<'_, '_>) -> Vec<GridCellSpec> {
    let mut cells = Vec::new();
    for child in grid_node.children().filter(|n| n.is_element()) {
        let tag = child.tag_name().name();
        if tag.contains('.') {
            continue;
        }
        let row = attr_by_suffix(child, "Grid.Row").and_then(|v| v.parse().ok()).unwrap_or(0);
        let col = attr_by_suffix(child, "Grid.Column").and_then(|v| v.parse().ok()).unwrap_or(0);
        let row_span = attr_by_suffix(child, "Grid.RowSpan").and_then(|v| v.parse().ok()).unwrap_or(1);
        let col_span = attr_by_suffix(child, "Grid.ColumnSpan").and_then(|v| v.parse().ok()).unwrap_or(1);
        cells.push(GridCellSpec::new(row, col, row_span, col_span));
    }
    cells
}

#[cfg(feature = "xaml")]
pub mod runtime_loader {
    //! Live runtime XAML loading combined with Lean-verified spec checking (feature `xaml`).

    use super::{register_markup_types, VerifiedXamlBinder, VerifiedXamlReport, XamlSpecViolation};
    use ferroui_base::Ref;
    use ferroui_controls::Control;
    use ferroui_markup_xaml::XamlLoadError;
    use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;

    /// Error returned when either static Lean-spec validation or live XAML loading fails.
    #[derive(Debug)]
    pub enum VerifiedXamlLoadError {
        SpecViolations(Vec<XamlSpecViolation>),
        XamlLoad(XamlLoadError),
        RootNotControl(String),
    }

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
}
