//! Typed native editors for persistent input defaults.

use crate::canvas::VisualGraphState;
use crate::data_tree::Value;
use crate::graph::NodeGraph;
use crate::node::NodeRegistry;
use crate::runtime::values_equal;
use crate::types::{NodeId, PortSpec, PortType};
use crate::validation::coerce_port_value;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::TextWrapping;
use ferroui_controls::ItemsSource;
use ferroui_view::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq)]
enum DraftKind {
    Number,
    Integer,
    Boolean,
    Text,
    Point2,
    Point3,
    Domain,
    Color,
    Unsupported,
}

impl DraftKind {
    const EDITABLE: [Self; 8] = [
        Self::Number,
        Self::Integer,
        Self::Boolean,
        Self::Text,
        Self::Point2,
        Self::Point3,
        Self::Domain,
        Self::Color,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Number => "Number",
            Self::Integer => "Integer",
            Self::Boolean => "Boolean",
            Self::Text => "Text",
            Self::Point2 => "Point 2D",
            Self::Point3 => "Point 3D",
            Self::Domain => "Domain",
            Self::Color => "Color",
            Self::Unsupported => "Connected data",
        }
    }

    fn for_port(port_type: &PortType, value: &Value) -> Self {
        match port_type {
            PortType::Float => Self::Number,
            PortType::Int => Self::Integer,
            PortType::Bool => Self::Boolean,
            PortType::String => Self::Text,
            PortType::Vec2 => Self::Point2,
            PortType::Vec3 => Self::Point3,
            PortType::Domain => Self::Domain,
            PortType::Color => Self::Color,
            PortType::Any => match value {
                Value::Float(_) => Self::Number,
                Value::Int(_) => Self::Integer,
                Value::Bool(_) => Self::Boolean,
                Value::Vec2(_) => Self::Point2,
                Value::Vec3(_) => Self::Point3,
                Value::Domain(..) => Self::Domain,
                Value::Color(_) => Self::Color,
                Value::Null | Value::String(_) => Self::Text,
                _ => Self::Unsupported,
            },
            _ => Self::Unsupported,
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Integer => "Whole number",
            Self::Point2 => "X, Y",
            Self::Point3 => "X, Y, Z",
            Self::Domain => "Start, End",
            Self::Color => "#RRGGBB or #AARRGGBB",
            _ => "Value",
        }
    }
}

fn editable_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Int(value) => value.to_string(),
        Value::Float(value) => value.to_string(),
        Value::Bool(value) => value.to_string(),
        Value::Vec2([x, y]) | Value::Domain(x, y) => format!("{x}, {y}"),
        Value::Vec3([x, y, z]) => format!("{x}, {y}, {z}"),
        Value::Color(value) => format!("#{value:08X}"),
        _ => value.short_summary(),
    }
}

fn parse_draft(kind: DraftKind, text: &str, number: f64, checked: bool) -> Result<Value, String> {
    fn coordinates<const N: usize>(text: &str) -> Result<[f64; N], String> {
        let parts = text
            .split(',')
            .map(|part| part.trim().parse::<f64>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "Enter comma-separated numbers.".to_owned())?;
        if parts.len() != N || parts.iter().any(|value| !value.is_finite()) {
            return Err(format!(
                "Enter exactly {N} finite, comma-separated numbers."
            ));
        }
        Ok(std::array::from_fn(|index| parts[index]))
    }
    Ok(match kind {
        DraftKind::Number => {
            if !number.is_finite() {
                return Err("Enter a finite number.".into());
            }
            Value::Float(number)
        }
        DraftKind::Integer => Value::Int(
            text.trim()
                .parse::<i64>()
                .map_err(|_| "Enter a whole number within the signed 64-bit range.".to_owned())?,
        ),
        DraftKind::Boolean => Value::Bool(checked),
        DraftKind::Text => Value::String(text.to_owned()),
        DraftKind::Point2 => Value::Vec2(coordinates(text)?),
        DraftKind::Point3 => Value::Vec3(coordinates(text)?),
        DraftKind::Domain => {
            let [start, end] = coordinates(text)?;
            Value::Domain(start, end)
        }
        DraftKind::Color => {
            let text = text.trim().strip_prefix('#').unwrap_or(text.trim());
            if !matches!(text.len(), 6 | 8) || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err("Enter #RRGGBB or #AARRGGBB.".into());
            }
            let value = u32::from_str_radix(text, 16)
                .map_err(|_| "Enter a hexadecimal color.".to_owned())?;
            Value::Color(if text.len() == 6 {
                value | 0xFF00_0000
            } else {
                value
            })
        }
        DraftKind::Unsupported => {
            return Err("Connect a component that produces this data type.".into())
        }
    })
}

fn apply_default(
    graph: &mut NodeGraph,
    registry: &NodeRegistry,
    id: NodeId,
    port: usize,
    value: Option<Value>,
) -> Result<bool, String> {
    let node = graph
        .nodes
        .get(&id)
        .ok_or("The component no longer exists.")?;
    let component = registry
        .get(&node.type_id)
        .ok_or("The component is not registered.")?;
    let inputs = component.inputs();
    let spec = inputs.get(port).ok_or("The input no longer exists.")?;
    let current = node
        .input_defaults
        .get(port)
        .ok_or("Invalid input metadata.")?;
    let next = value
        .as_ref()
        .map(|value| coerce_port_value(value, &spec.port_type))
        .transpose()?;
    if match (current, &next) {
        (None, None) => true,
        (Some(current), Some(next)) => values_equal(current, next),
        _ => false,
    } {
        return Ok(false);
    }
    graph.push_undo_checkpoint();
    graph.nodes.get_mut(&id).unwrap().input_defaults[port] = next;
    graph.mark_dirty(id);
    Ok(true)
}

fn commit_default(state: &VisualGraphState, id: NodeId, port: usize, value: Option<Value>) {
    batch(|| {
        if !state.is_alive() {
            return;
        }
        state.cancel_interaction();
        if !state.is_alive() {
            return;
        }
        let result = apply_default(
            &mut state.graph.borrow_mut(),
            &state.registry,
            id,
            port,
            value,
        );
        match result {
            Ok(true) => {
                state.notify_history_restored();
                if !state.is_alive() {
                    return;
                }
                // Move focus to the stable canvas before this transaction's
                // inspector rebuild removes the focused Apply button.
                crate::editor_inspector::focus_graph(state);
                if state.is_alive() {
                    state
                        .status_msg
                        .set("Input default updated · Undo restores the previous value".into());
                }
            }
            Ok(false) => {}
            Err(error) => state.status_msg.set(error),
        }
    });
}

fn input_row(
    state: &VisualGraphState,
    id: NodeId,
    port: usize,
    spec: PortSpec,
    original: Option<Value>,
    connected: bool,
) -> Element {
    let effective = original.as_ref().unwrap_or(&spec.default_value);
    let initial_kind = DraftKind::for_port(&spec.port_type, effective);
    let kind_index = signal(
        DraftKind::EDITABLE
            .iter()
            .position(|kind| *kind == initial_kind)
            .map_or(-1, |i| i as i32),
    );
    let last_kind = Cell::new(initial_kind);
    let kind = memo(move |_| {
        if let Some(kind) = usize::try_from(kind_index.get())
            .ok()
            .and_then(|index| DraftKind::EDITABLE.get(index).copied())
        {
            last_kind.set(kind);
        }
        last_kind.get()
    });
    let text = signal(editable_text(effective));
    let number = signal(
        effective
            .as_float()
            .filter(|value| value.is_finite())
            .unwrap_or(0.0),
    );
    let checked = signal(Some(effective.as_bool().unwrap_or(false)));
    let can_edit = initial_kind != DraftKind::Unsupported;
    let parse: Rc<dyn Fn() -> Result<Value, String>> = Rc::new(move || {
        parse_draft(
            kind.get(),
            &text.get(),
            number.get(),
            checked.get() == Some(true),
        )
    });
    let validate = parse.clone();
    let error = memo(move |_| validate().err());
    let changed = parse.clone();
    let saved = original.clone();
    let apply = state.clone();
    let reset = state.clone();
    let heading = format!("{} · {}", spec.name, spec.port_type.label());
    let control_name = format!("GraphInputValue{port}");
    let value_editor = if !can_edit {
        text_box()
            .is_read_only(true)
            .text(editable_text(effective))
            .text_wrapping(TextWrapping::Wrap)
            .max_height(120.0)
            .tool_tip_tip("Connect a component that produces this data type.")
            .into()
    } else {
        dynamic(move || match kind.get() {
            DraftKind::Number => number_box()
                .name(control_name.clone())
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .value(number.two_way())
                .into_element(),
            DraftKind::Boolean => check_box()
                .name(control_name.clone())
                .content("True")
                .is_checked(checked.two_way())
                .into_element(),
            kind => text_box()
                .name(control_name.clone())
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .accepts_return(kind == DraftKind::Text)
                .text_wrapping(TextWrapping::Wrap)
                .max_height(120.0)
                .text(text.two_way())
                .placeholder_text(kind.hint())
                .tool_tip_tip(kind.hint())
                .into_element(),
        })
    };
    stack_panel()
        .spacing(4.0)
        .max_width(360.0)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .child(text_block().text(heading).text_wrapping(TextWrapping::Wrap))
        .child(
            combo_box()
                .is_visible(spec.port_type == PortType::Any && can_edit)
                .width(132.0)
                .horizontal_alignment(HorizontalAlignment::Left)
                .items_source(ItemsSource::from_strs(
                    DraftKind::EDITABLE.map(DraftKind::label),
                ))
                .selected_index(kind_index.two_way())
                .tool_tip_tip("Default value type"),
        )
        .child(value_editor)
        .child(
            wrap_panel()
                .item_spacing(8.0)
                .line_spacing(8.0)
                .child(
                    button()
                        .name(format!("GraphInputApply{port}"))
                        .content("Apply")
                        .vertical_alignment(VerticalAlignment::Center)
                        .is_enabled(move || {
                            can_edit
                                && changed().is_ok_and(|next| {
                                    saved
                                        .as_ref()
                                        .is_none_or(|saved| !values_equal(saved, &next))
                                })
                        })
                        .on_click(move |_| match parse() {
                            Ok(value) => commit_default(&apply, id, port, Some(value)),
                            Err(error) => apply.status_msg.set(error),
                        }),
                )
                .child(
                    button()
                        .name(format!("GraphInputReset{port}"))
                        .content("Reset")
                        .is_enabled(original.is_some())
                        .vertical_alignment(VerticalAlignment::Center)
                        .tool_tip_tip("Restore the component's built-in default.")
                        .on_click(move |_| commit_default(&reset, id, port, None)),
                ),
        )
        .child(
            text_block()
                .is_visible(connected)
                .text("Connected · this saved default is used after disconnecting.")
                .text_wrapping(TextWrapping::Wrap),
        )
        .child(
            text_block()
                .is_visible(move || can_edit && error.get().is_some())
                .text(move || error.get().unwrap_or_default())
                .text_wrapping(TextWrapping::Wrap),
        )
        .into()
}

pub(crate) fn input_defaults(
    state: &VisualGraphState,
    id: NodeId,
    expanded: Signal<bool>,
) -> Element {
    let state = state.clone();
    dynamic(move || {
        state.topology_rev.get();
        let rows = {
            let graph = state.graph.borrow();
            let Some(node) = graph.nodes.get(&id) else {
                return Element::Empty;
            };
            let Some(component) = state.registry.get(&node.type_id) else {
                return Element::Empty;
            };
            component
                .inputs()
                .into_iter()
                .enumerate()
                .map(|(port, spec)| {
                    (
                        port,
                        spec,
                        node.input_defaults.get(port).cloned().flatten(),
                        graph
                            .wires
                            .values()
                            .any(|wire| wire.to_node == id && wire.to_port == port),
                    )
                })
                .collect::<Vec<_>>()
        };
        if rows.is_empty() {
            return Element::Empty;
        }
        let mut content = stack_panel().spacing(12.0);
        for (port, spec, original, connected) in rows {
            content = content.child(input_row(&state, id, port, spec, original, connected));
        }
        expander()
            .name("GraphInputDefaults")
            .header("Input defaults")
            .is_expanded(expanded.two_way())
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .horizontal_content_alignment(HorizontalAlignment::Stretch)
            .content(content)
            .into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::evaluate_graph;

    #[test]
    fn typed_drafts_preserve_integer_precision_and_validate_geometry_and_colors() {
        assert!(matches!(
            parse_draft(DraftKind::Integer, "9223372036854775807", 0.0, false).unwrap(),
            Value::Int(i64::MAX)
        ));
        assert!(parse_draft(DraftKind::Integer, "9223372036854775808", 0.0, false).is_err());
        assert!(parse_draft(DraftKind::Point2, "1, NaN", 0.0, false).is_err());
        assert!(parse_draft(DraftKind::Point3, "1, 2", 0.0, false).is_err());
        assert!(matches!(
            parse_draft(DraftKind::Point3, "1, -2.5, 3", 0.0, false).unwrap(),
            Value::Vec3([1.0, -2.5, 3.0])
        ));
        assert!(matches!(
            parse_draft(DraftKind::Color, "#FF8000", 0.0, false).unwrap(),
            Value::Color(0xFFFF8000)
        ));
        assert!(matches!(
            parse_draft(DraftKind::Color, "#4080A0C0", 0.0, false).unwrap(),
            Value::Color(0x4080A0C0)
        ));
        assert!(parse_draft(DraftKind::Color, "#XX8000", 0.0, false).is_err());
    }

    #[test]
    fn applying_and_resetting_input_defaults_are_atomic_undoable_edits() {
        let registry = NodeRegistry::with_standard_library();
        let mut graph = NodeGraph::new("Defaults");
        let add = graph.add_node(&registry, "math.add", 0.0, 0.0).unwrap();
        assert!(apply_default(&mut graph, &registry, add, 0, Some(Value::Float(12.25))).unwrap());
        assert!(!apply_default(&mut graph, &registry, add, 0, Some(Value::Float(12.25))).unwrap());
        assert!(
            apply_default(&mut graph, &registry, add, 1, Some(Value::Float(f64::NAN))).is_err()
        );
        evaluate_graph(&mut graph, &registry, 0.0);
        assert_eq!(
            graph.nodes[&add]
                .output_tree(0)
                .unwrap()
                .first_item()
                .unwrap()
                .as_float(),
            Some(13.25)
        );
        assert!(graph.undo());
        assert!(graph.nodes[&add].input_defaults[0].is_none());
        assert!(!graph.can_undo());
        assert!(graph.redo());
        assert!(apply_default(&mut graph, &registry, add, 0, None).unwrap());
        assert!(graph.nodes[&add].input_defaults[0].is_none());
        assert!(graph.undo());
        assert!(matches!(
            graph.nodes[&add].input_defaults[0],
            Some(Value::Float(12.25))
        ));
    }
}
