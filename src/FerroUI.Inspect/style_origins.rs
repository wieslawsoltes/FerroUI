//! Computed bounds, full affine transforms, and style origin cascade inspection.

use crate::target::{
    collect_popup_roots, is_sensitive_password_property, should_redact_password,
};
use crate::{boxed, display_value, property_name, rect, source, Inspector};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::diagnostics::{
    FerroObjectDiagnosticExtensions, ValueContributorKind, ValueContributorState,
};
use ferroui_base::input::InputElement;
use ferroui_base::layout::Layoutable;
use ferroui_base::styling::{ControlTheme, Style};
use ferroui_base::{
    FerroObject, FerroProperty, Matrix, Rect, Ref, StyledElement, Thickness, TypeInfo, Visual,
};
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::{Border, TopLevel};
use serde_json::{json, Value};
use std::collections::HashSet;

fn thickness_json(t: Thickness) -> Value {
    json!({
        "left": t.left,
        "top": t.top,
        "right": t.right,
        "bottom": t.bottom,
    })
}

fn scale_rect(r: Rect, scale: f64) -> Rect {
    Rect::new(r.x * scale, r.y * scale, r.width * scale, r.height * scale)
}

fn matrix_json(m: Matrix) -> Value {
    json!([m.m11, m.m12, m.m21, m.m22, m.m31, m.m32])
}

/// Classifies a ValueStore frame into a canonical CSS/FerroUI origin label.
pub(crate) fn classify_frame_origin(kind: &str, priority: &str, has_style_source: bool, is_theme: bool) -> &'static str {
    if priority == "Animation" {
        return "animation";
    }
    if priority == "LocalValue" || kind == "Local" {
        return "local";
    }
    if is_theme {
        return "theme";
    }
    if kind.contains("Template") || priority == "Template" {
        return "template";
    }
    if kind.contains("Theme") {
        return "theme";
    }
    if has_style_source {
        return "style";
    }
    if kind.contains("Style") || priority.contains("Style") {
        return "user-agent";
    }
    "regular"
}

impl Inspector {
    /// Computes comprehensive local, window-space, and physical-pixel layout boxes,
    /// DPI scaling, margin/padding/border thickness, affine transform matrix, and layout
    /// validity state for `object`.
    pub fn computed_bounds(
        &mut self,
        object: &Ref<FerroObject>,
        explicit_window: Option<&Ref<TopLevel>>,
    ) -> Result<Value, String> {
        let target = Self::visual_object(object);
        let visual = target
            .cast::<Visual>()
            .ok_or("Node is not a visual")?;
        let node_id = self.node_id(&target);

        let attached_top = explicit_window
            .cloned()
            .or_else(|| TopLevel::get_top_level(Some(&visual)));
        let window_id = attached_top
            .as_ref()
            .map(|top| self.node_id(&top.clone().upcast::<FerroObject>()));
        let dpi_scale = attached_top
            .as_ref()
            .map_or(1.0, |top| top.render_scaling().max(0.1));

        let local_bounds = visual.bounds();
        let local_border = Rect::from_size(local_bounds.size());
        let margin = visual.get_value(Layoutable::margin_property());
        let padding = visual.get_value(TemplatedControl::padding_property());
        let border_thickness = visual
            .cast::<Border>()
            .map(|b| b.border_thickness())
            .or_else(|| {
                visual
                    .cast::<TemplatedControl>()
                    .map(|c| c.border_thickness())
            })
            .unwrap_or_default();
        let local_padding = local_border.deflate_thickness(border_thickness);
        let local_content = local_padding.deflate_thickness(padding);
        let local_margin = local_border.inflate_thickness(margin);

        let mut in_popup = false;
        let mut transform_to_window: Option<Matrix> = None;
        if let Some(top) = &attached_top {
            let root_visual = top.clone().upcast::<Visual>();
            if let Some(m) = visual.transform_to_visual(&root_visual) {
                transform_to_window = Some(m);
            } else {
                for popup in collect_popup_roots(top) {
                    if let Some(m) = visual.transform_to_visual(&popup.visual) {
                        transform_to_window =
                            Some(m * Matrix::create_translation(popup.offset_x, popup.offset_y));
                        in_popup = true;
                        break;
                    }
                }
            }
        } else if let Some(root) = visual.visual_root() {
            transform_to_window = visual.transform_to_visual(&root);
        }

        let (window_boxes, physical_boxes) = match transform_to_window {
            Some(m) => {
                let win_border = local_border.transform_to_aabb(m);
                let win_padding = local_padding.transform_to_aabb(m);
                let win_content = local_content.transform_to_aabb(m);
                let win_margin = local_margin.transform_to_aabb(m);
                let win = json!({
                    "bounds": rect(win_border),
                    "content": rect(win_content),
                    "padding": rect(win_padding),
                    "border": rect(win_border),
                    "margin": rect(win_margin),
                });
                let phys = json!({
                    "bounds": rect(scale_rect(win_border, dpi_scale)),
                    "content": rect(scale_rect(win_content, dpi_scale)),
                    "padding": rect(scale_rect(win_padding, dpi_scale)),
                    "border": rect(scale_rect(win_border, dpi_scale)),
                    "margin": rect(scale_rect(win_margin, dpi_scale)),
                });
                (win, phys)
            }
            None => (Value::Null, Value::Null),
        };

        let layout = visual.cast::<Layoutable>();
        let desired_size = layout.as_ref().map(|l| l.desired_size()).unwrap_or_default();
        let is_measure_valid = layout.as_ref().is_some_and(|l| l.is_measure_valid());
        let is_arrange_valid = layout.as_ref().is_some_and(|l| l.is_arrange_valid());
        let is_hit_test_visible = target
            .cast::<InputElement>()
            .map_or(true, |ie| ie.is_hit_test_visible());

        let name = target
            .cast::<StyledElement>()
            .and_then(|el| el.name());

        Ok(json!({
            "node_id": node_id,
            "type": target.get_type().name(),
            "name": name,
            "window_id": window_id,
            "attached": attached_top.is_some(),
            "in_popup": in_popup,
            "dpi_scale": dpi_scale,
            "dpi": { "x": 96.0 * dpi_scale, "y": 96.0 * dpi_scale },
            "local": {
                "bounds": rect(local_bounds),
                "content": rect(local_content),
                "padding": rect(local_padding),
                "border": rect(local_border),
                "margin": rect(local_margin),
            },
            "window": window_boxes,
            "physical": physical_boxes,
            "thickness": {
                "margin": thickness_json(margin),
                "padding": thickness_json(padding),
                "border": thickness_json(border_thickness),
            },
            "transform_to_window": transform_to_window.map(matrix_json),
            "layout": {
                "desired_size": { "width": desired_size.width, "height": desired_size.height },
                "is_measure_valid": is_measure_valid,
                "is_arrange_valid": is_arrange_valid,
                "is_visible": visual.is_visible(),
                "is_effectively_visible": visual.is_effectively_visible(),
                "is_hit_test_visible": is_hit_test_visible,
                "opacity": visual.opacity(),
                "z_index": visual.z_index(),
                "clip_to_bounds": visual.clip_to_bounds(),
            },
            "source": source::location(&target),
        }))
    }

    /// Explains every style/theme/template/local frame and per-property effective origin
    /// cascade (with XAML/RSX source locations and inherited ancestor rules) for `object`.
    pub fn style_origins(
        &mut self,
        object: &Ref<FerroObject>,
        filter_properties: Option<&[String]>,
        include_inactive: bool,
        include_inherited: bool,
    ) -> Result<Value, String> {
        let target = Self::visual_object(object);
        let node_id = self.node_id(&target);
        let styled = target.cast::<StyledElement>();
        let type_name = target.get_type().name();
        let redact = styled
            .as_ref()
            .is_some_and(|el| should_redact_password(el, type_name));

        let mut classes = Vec::new();
        let mut pseudo_classes = Vec::new();
        if let Some(el) = &styled {
            for cls in el.classes().snapshot().iter() {
                if cls.starts_with(':') {
                    pseudo_classes.push(cls.clone());
                } else {
                    classes.push(cls.clone());
                }
            }
        }
        let theme_variant = styled
            .as_ref()
            .and_then(|el| el.actual_theme_variant())
            .map(|v| format!("{:?}", v.key()))
            .unwrap_or_else(|| "Default".to_owned());

        let mut touched_properties: HashSet<String> = HashSet::new();
        let mut frames = Vec::new();
        for frame in target.get_value_store_diagnostic().applied_frames() {
            if !include_inactive && !frame.is_active() {
                continue;
            }
            let src_obj = frame.source().and_then(|s| ValueTypes::as_object(&*s));
            let is_style = src_obj
                .as_ref()
                .and_then(|s| s.cast::<Style>())
                .is_some();
            let is_theme = src_obj
                .as_ref()
                .and_then(|s| s.cast::<ControlTheme>())
                .is_some();
            let selector = src_obj
                .as_ref()
                .and_then(|s| s.cast::<Style>())
                .and_then(|s| s.selector())
                .map(|s| s.to_string_with_owner(None))
                .or_else(|| {
                    src_obj.as_ref().and_then(|s| s.cast::<ControlTheme>()).map(|t| {
                        format!(
                            "Theme {}",
                            t.target_type().map(TypeInfo::name).unwrap_or_default()
                        )
                    })
                });
            let frame_source = src_obj.as_ref().and_then(|s| source::location(s));
            let kind = format!("{:?}", frame.type_());
            let priority = format!("{:?}", frame.priority());
            let origin = classify_frame_origin(&kind, &priority, is_style || frame_source.is_some(), is_theme);

            let mut setters = Vec::new();
            for v in frame.values() {
                let prop_name = property_name(v.property);
                if let Some(filter) = filter_properties {
                    if !filter.iter().any(|wanted| wanted == &prop_name) {
                        continue;
                    }
                }
                touched_properties.insert(prop_name.clone());
                let value_json = if redact && is_sensitive_password_property(&prop_name) {
                    let raw = display_value(v.value.as_ref());
                    if raw.is_empty() {
                        Value::String(String::new())
                    } else {
                        Value::String("[redacted]".into())
                    }
                } else {
                    boxed(v.value)
                };
                setters.push(json!({
                    "property": prop_name,
                    "value": value_json,
                }));
            }

            frames.push(json!({
                "kind": kind,
                "origin": origin,
                "selector": selector,
                "active": frame.is_active(),
                "priority": priority,
                "source": frame_source,
                "setters": setters,
            }));
        }

        // Determine which properties to trace for per-property effective origins.
        let props_to_trace: Vec<&'static FerroProperty> = if let Some(filter) = filter_properties {
            let mut out = Vec::new();
            for wanted in filter {
                if let Ok(prop) = Self::property(&target, wanted) {
                    out.push(prop);
                }
            }
            out
        } else {
            Self::properties(&target)
                .into_iter()
                .filter(|info| {
                    touched_properties.contains(&info.name)
                        || info.is_local()
                        || info.has_binding
                        || info.overridden_current_value
                        || info.priority.is_some_and(|p| {
                            !matches!(p, ferroui_base::data::BindingPriority::Unset)
                        })
                })
                .take(256)
                .map(|info| info.property)
                .collect()
        };

        let mut properties = Vec::with_capacity(props_to_trace.len());
        for prop in props_to_trace {
            let prop_name = property_name(prop);
            let Ok(trace) = Self::property_trace(&target, &prop_name) else {
                continue;
            };
            let is_secret = redact && is_sensitive_password_property(&prop_name);
            let effective_entry = trace
                .contributors
                .iter()
                .find(|c| c.state == ValueContributorState::Effective)
                .or_else(|| trace.contributors.first());
            let effective_origin = effective_entry.map_or("default", |c| c.kind_name());
            let effective_priority = effective_entry
                .map(|c| c.priority_name())
                .unwrap_or_else(|| "Unset".into());
            let effective_label = effective_entry
                .map(|c| c.label.clone())
                .unwrap_or_else(|| "Type default".into());
            let effective_source = effective_entry.and_then(|c| c.source_location());
            let effective_value = if is_secret && !trace.effective.is_empty() {
                "[redacted]".to_owned()
            } else {
                trace.effective.clone()
            };

            let contributors: Vec<Value> = trace
                .contributors
                .iter()
                .map(|entry| {
                    let val = if is_secret {
                        entry.value.as_ref().map(|v| {
                            if v.is_empty() {
                                String::new()
                            } else {
                                "[redacted]".into()
                            }
                        })
                    } else {
                        entry.value.clone()
                    };
                    let source_node_id = if entry.kind == ValueContributorKind::Inherited {
                        entry.source.as_ref().map(|s| self.node_id(s))
                    } else {
                        None
                    };
                    let mut obj = json!({
                        "kind": entry.kind_name(),
                        "state": entry.state_name(),
                        "priority": entry.priority_name(),
                        "label": entry.label,
                        "value": val,
                        "binding": entry.binding,
                        "source": entry.source_location(),
                    });
                    if let Some(sid) = source_node_id {
                        obj["source_node_id"] = json!(sid);
                    }
                    obj
                })
                .collect();

            properties.push(json!({
                "property": prop_name,
                "value": effective_value,
                "value_type": trace.value_type,
                "read_only": trace.read_only,
                "origin": effective_origin,
                "priority": effective_priority,
                "label": effective_label,
                "source": effective_source,
                "contributors": contributors,
            }));
        }

        // Collect ancestor inherited styles when requested (matching CSS cascade semantics).
        let mut inherited = Vec::new();
        if include_inherited {
            let mut ancestor = styled
                .as_ref()
                .and_then(|el| el.parent())
                .map(Ref::upcast::<FerroObject>)
                .or_else(|| {
                    target
                        .cast::<Visual>()
                        .and_then(|v| v.visual_parent())
                        .map(Ref::upcast::<FerroObject>)
                });
            let mut depth = 0usize;
            while let Some(anc) = ancestor {
                if depth >= 32 {
                    break;
                }
                depth += 1;
                let anc_id = self.node_id(&anc);
                let anc_styled = anc.cast::<StyledElement>();
                let anc_type = anc.get_type().name();
                let anc_redact = anc_styled
                    .as_ref()
                    .is_some_and(|el| should_redact_password(el, anc_type));
                let mut anc_props = Vec::new();
                for prop_info in Self::properties(&anc) {
                    if !prop_info.property.inherits() {
                        continue;
                    }
                    if let Some(filter) = filter_properties {
                        if !filter.iter().any(|w| w == &prop_info.name) {
                            continue;
                        }
                    }
                    if matches!(
                        prop_info.priority,
                        None | Some(ferroui_base::data::BindingPriority::Unset)
                    ) {
                        continue;
                    }
                    let priority_name = prop_info.priority_name();
                    let val = if anc_redact && is_sensitive_password_property(&prop_info.name) {
                        let raw = display_value(Some(&prop_info.value));
                        if raw.is_empty() {
                            Value::String(String::new())
                        } else {
                            Value::String("[redacted]".into())
                        }
                    } else {
                        boxed(Some(prop_info.value))
                    };
                    anc_props.push(json!({
                        "property": prop_info.name,
                        "value": val,
                        "priority": priority_name,
                    }));
                }
                if !anc_props.is_empty() {
                    inherited.push(json!({
                        "node_id": anc_id,
                        "type": anc_type,
                        "name": anc_styled.as_ref().and_then(|el| el.name()),
                        "source": source::location(&anc),
                        "properties": anc_props,
                    }));
                }
                ancestor = anc_styled
                    .and_then(|el| el.parent())
                    .map(Ref::upcast::<FerroObject>)
                    .or_else(|| {
                        anc.cast::<Visual>()
                            .and_then(|v| v.visual_parent())
                            .map(Ref::upcast::<FerroObject>)
                    });
            }
        }

        Ok(json!({
            "node_id": node_id,
            "type": type_name,
            "name": styled.as_ref().and_then(|el| el.name()),
            "theme_variant": theme_variant,
            "classes": classes,
            "pseudo_classes": pseudo_classes,
            "source": source::location(&target),
            "frames": frames,
            "properties": properties,
            "inherited": inherited,
        }))
    }
}
