//! Direct code generation for Rust (`ferroui_motion` compositor builder) and FerroUI XAML
//! (`Style.Animations` markup).

use crate::animation::{default_base_for_property, MotionAnimation};
use crate::timeline::{MotionTimeline, TimePosition, TimelineEntry};
use crate::timer::{LoopSpec, MotionDefaults, ParamValue};
use crate::value::{MotionValue, PropertyValueSpec};

/// Generates clean, idiomatic Rust code constructing a `MotionAnimation` for `ferroui-motion`.
pub fn export_animation_rust(animation: &MotionAnimation, defaults: &MotionDefaults) -> String {
    let resolved = animation.params.resolve(defaults, 0, 1);
    let mut out = String::new();
    out.push_str("use ferroui_motion::*;\n\n");
    out.push_str(&format!(
        "let animation = MotionAnimation::new({:?}, {:?})\n",
        animation.id, animation.selector
    ));
    out.push_str(&format!("    .with_duration({:.1})\n", resolved.duration_ms));
    if resolved.delay_ms > 0.0 {
        out.push_str(&format!("    .with_delay({:.1})\n", resolved.delay_ms));
    }
    out.push_str(&format!("    .with_ease({})\n", resolved.ease.to_rust_code()));
    for track in &animation.tracks {
        match &track.value {
            PropertyValueSpec::FromTo { from, to } => {
                out.push_str(&format!(
                    "    .with_track(PropertyTrack::from_to({:?}, {}, {}))\n",
                    track.property,
                    rust_value_literal(from),
                    rust_value_literal(to),
                ));
            }
            PropertyValueSpec::Literal(to) => {
                out.push_str(&format!(
                    "    .with_track(PropertyTrack::to({:?}, {}))\n",
                    track.property,
                    rust_value_literal(to),
                ));
            }
            PropertyValueSpec::Stagger(spec) => {
                out.push_str(&format!(
                    "    .with_track(PropertyTrack {{ property: {:?}.into(), value: PropertyValueSpec::Stagger({}), ..PropertyTrack::to({:?}, MotionValue::Number(0.0)) }})\n",
                    track.property,
                    spec.to_rust_code(),
                    track.property,
                ));
            }
            PropertyValueSpec::Random(spec) => {
                out.push_str(&format!(
                    "    .with_track(PropertyTrack {{ property: {:?}.into(), value: PropertyValueSpec::Random({}), ..PropertyTrack::to({:?}, MotionValue::Number(0.0)) }})\n",
                    track.property,
                    spec.to_rust_code(),
                    track.property,
                ));
            }
            PropertyValueSpec::Keyframes(keys) => {
                let items = keys
                    .iter()
                    .map(|k| format!("MotionKeyframe::new({:.3}, {})", k.progress, rust_value_literal(&k.value)))
                    .collect::<Vec<_>>()
                    .join(", ");
                out.push_str(&format!(
                    "    .with_track(PropertyTrack::keyframes({:?}, vec![{items}]))\n",
                    track.property
                ));
            }
            PropertyValueSpec::Relative { op, value } => {
                out.push_str(&format!(
                    "    .with_track(PropertyTrack {{ property: {:?}.into(), value: PropertyValueSpec::Relative {{ op: RelativeOp::{op:?}, value: {value:.3} }}, ..PropertyTrack::to({:?}, MotionValue::Number(0.0)) }})\n",
                    track.property, track.property
                ));
            }
        }
    }
    out.push_str(";\n");
    out
}

/// Generates clean Rust code for a `MotionTimeline` and all its child animations & labels.
pub fn export_timeline_rust(timeline: &MotionTimeline) -> String {
    let mut out = String::new();
    out.push_str("use ferroui_motion::*;\n\n");
    out.push_str(&format!(
        "let mut timeline = MotionTimeline::new({:?});\n",
        timeline.id
    ));
    for entry in &timeline.entries {
        match entry {
            TimelineEntry::Label { id, position } => {
                out.push_str(&format!(
                    "timeline.add_label({:?}, {});\n",
                    id,
                    rust_time_position_literal(position)
                ));
            }
            TimelineEntry::Callback { id, position } => {
                out.push_str(&format!(
                    "timeline.add_callback({:?}, {});\n",
                    id,
                    rust_time_position_literal(position)
                ));
            }
            TimelineEntry::Animation {
                position,
                animation,
            } => {
                let resolved = animation.params.resolve(&timeline.defaults, 0, 1);
                out.push_str(&format!(
                    "timeline.add_animation(\n    MotionAnimation::new({:?}, {:?})\n        .with_duration({:.1})\n",
                    animation.id, animation.selector, resolved.duration_ms
                ));
                if resolved.delay_ms > 0.0 {
                    out.push_str(&format!("        .with_delay({:.1})\n", resolved.delay_ms));
                }
                out.push_str(&format!("        .with_ease({})\n", resolved.ease.to_rust_code()));
                for track in &animation.tracks {
                    match &track.value {
                        PropertyValueSpec::FromTo { from, to } => {
                            out.push_str(&format!(
                                "        .with_track(PropertyTrack::from_to({:?}, {}, {}))\n",
                                track.property,
                                rust_value_literal(from),
                                rust_value_literal(to),
                            ));
                        }
                        PropertyValueSpec::Literal(to) => {
                            out.push_str(&format!(
                                "        .with_track(PropertyTrack::to({:?}, {}))\n",
                                track.property,
                                rust_value_literal(to),
                            ));
                        }
                        PropertyValueSpec::Keyframes(keys) => {
                            let items = keys
                                .iter()
                                .map(|k| {
                                    format!(
                                        "MotionKeyframe::new({:.3}, {})",
                                        k.progress,
                                        rust_value_literal(&k.value)
                                    )
                                })
                                .collect::<Vec<_>>()
                                .join(", ");
                            out.push_str(&format!(
                                "        .with_track(PropertyTrack::keyframes({:?}, vec![{items}]))\n",
                                track.property
                            ));
                        }
                        PropertyValueSpec::Stagger(spec) => {
                            out.push_str(&format!(
                                "        .with_track(PropertyTrack {{ property: {:?}.into(), value: PropertyValueSpec::Stagger({}), ..PropertyTrack::to({:?}, MotionValue::Number(0.0)) }})\n",
                                track.property,
                                spec.to_rust_code(),
                                track.property
                            ));
                        }
                        PropertyValueSpec::Random(spec) => {
                            out.push_str(&format!(
                                "        .with_track(PropertyTrack {{ property: {:?}.into(), value: PropertyValueSpec::Random({}), ..PropertyTrack::to({:?}, MotionValue::Number(0.0)) }})\n",
                                track.property,
                                spec.to_rust_code(),
                                track.property
                            ));
                        }
                        PropertyValueSpec::Relative { op, value } => {
                            out.push_str(&format!(
                                "        .with_track(PropertyTrack {{ property: {:?}.into(), value: PropertyValueSpec::Relative {{ op: RelativeOp::{op:?}, value: {value:.3} }}, ..PropertyTrack::to({:?}, MotionValue::Number(0.0)) }})\n",
                                track.property, track.property
                            ));
                        }
                    }
                }
                out.push_str(&format!(
                    "    ,\n    {},\n);\n",
                    rust_time_position_literal(position)
                ));
            }
        }
    }
    out
}

/// Exports every non-muted child animation of a `MotionTimeline` as FerroUI XAML `<Style.Animations>` blocks.
pub fn export_timeline_xaml(timeline: &MotionTimeline) -> String {
    let mut out = String::new();
    let spans = timeline.resolve_spans();
    for (entry, span) in timeline.entries.iter().zip(spans.iter()) {
        let TimelineEntry::Animation { animation, .. } = entry else {
            continue;
        };
        if span.muted {
            continue;
        }
        let mut adjusted = animation.as_ref().clone();
        adjusted.params.delay = ParamValue::Override(crate::timer::TimingValue::Number(span.start_ms));
        out.push_str(&export_animation_xaml(&adjusted, &timeline.defaults));
        out.push('\n');
    }
    out
}

/// Exports a `MotionAnimation` as native FerroUI XAML `<Style><Style.Animations>...</Style.Animations></Style>`.
pub fn export_animation_xaml(animation: &MotionAnimation, defaults: &MotionDefaults) -> String {
    let resolved = animation.params.resolve(defaults, 0, 1);
    let dur_secs = (resolved.duration_ms / 1000.0).max(0.001);
    let delay_attr = if resolved.delay_ms > 0.0 {
        format!(" Delay=\"{}\"", format_timespan(resolved.delay_ms / 1000.0))
    } else {
        String::new()
    };
    let iter_attr = match resolved.loop_spec {
        LoopSpec::Once => String::new(),
        LoopSpec::Count(extra) => format!(" IterationCount=\"{}\"", extra + 1),
        LoopSpec::Infinite => " IterationCount=\"INFINITE\"".into(),
    };
    let dir_attr = match (resolved.alternate, resolved.reversed) {
        (false, false) => "",
        (false, true) => " PlaybackDirection=\"Reverse\"",
        (true, false) => " PlaybackDirection=\"Alternate\"",
        (true, true) => " PlaybackDirection=\"AlternateReverse\"",
    };

    let mut out = String::new();
    out.push_str(&format!(
        "<Style Selector=\"{}\">\n",
        escape_xml_attr(&animation.selector)
    ));
    out.push_str("  <Style.Animations>\n");
    out.push_str(&format!(
        "    <!-- Motion: {} -->\n",
        escape_xml_comment(&animation.id)
    ));
    out.push_str(&format!(
        "    <Animation Duration=\"{}\"{delay_attr}{iter_attr}{dir_attr} Easing=\"{}\">\n",
        format_timespan(dur_secs),
        escape_xml_attr(&resolved.ease.to_xaml_easing())
    ));

    // Group keyframes by cue percentage
    let mut cues: std::collections::BTreeMap<u32, Vec<(String, String, Option<String>)>> =
        std::collections::BTreeMap::new();
    for track in &animation.tracks {
        if track.muted {
            continue;
        }
        let base = default_base_for_property(&track.property);
        let keys = track.value.resolve_keyframes(&base, 0, 1);
        for key in keys {
            let pct = (key.progress * 100.0).round().clamp(0.0, 100.0) as u32;
            let spline = key.ease.as_ref().and_then(|e| match e {
                crate::eases::MotionEase::CubicBezier { x1, y1, x2, y2 } => {
                    Some(format!("{x1:.4},{y1:.4},{x2:.4},{y2:.4}"))
                }
                _ => None,
            });
            cues.entry(pct).or_default().push((
                xaml_property_name(&track.property),
                key.value.display_text(),
                spline,
            ));
        }
    }

    for (pct, setters) in cues {
        let spline_attr = setters
            .iter()
            .find_map(|(_, _, s)| s.as_ref())
            .map(|s| format!(" KeySpline=\"{s}\""))
            .unwrap_or_default();
        out.push_str(&format!("      <KeyFrame Cue=\"{pct}%\"{spline_attr}>\n"));
        for (prop, val, _) in setters {
            out.push_str(&format!(
                "        <Setter Property=\"{}\" Value=\"{}\" />\n",
                escape_xml_attr(&prop),
                escape_xml_attr(&val),
            ));
        }
        out.push_str("      </KeyFrame>\n");
    }

    out.push_str("    </Animation>\n");
    out.push_str("  </Style.Animations>\n");
    out.push_str("</Style>\n");
    out
}

fn escape_xml_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_xml_comment(value: &str) -> String {
    let mut sanitized = value.replace("--", "- -");
    while sanitized.ends_with('-') {
        sanitized.pop();
    }
    sanitized
}

fn rust_time_position_literal(position: &TimePosition) -> String {
    match position {
        TimePosition::Append => "TimePosition::Append".into(),
        TimePosition::Absolute(ms) => format!("TimePosition::Absolute({ms:.3})"),
        TimePosition::RelativeAdd(ms) => format!("TimePosition::RelativeAdd({ms:.3})"),
        TimePosition::RelativeSub(ms) => format!("TimePosition::RelativeSub({ms:.3})"),
        TimePosition::RelativeMul(factor) => format!("TimePosition::RelativeMul({factor:.3})"),
        TimePosition::PreviousStart => "TimePosition::PreviousStart".into(),
        TimePosition::PreviousEnd => "TimePosition::PreviousEnd".into(),
        TimePosition::Label { name, offset_ms } => format!(
            "TimePosition::Label {{ name: {name:?}.into(), offset_ms: {offset_ms:.3} }}"
        ),
        TimePosition::Stagger(spec) => format!("TimePosition::Stagger({})", spec.to_rust_code()),
    }
}

fn xaml_property_name(prop: &str) -> String {
    match prop {
        "opacity" => "Opacity".into(),
        "x" | "translateX" | "Translation.X" => "TranslateTransform.X".into(),
        "y" | "translateY" | "Translation.Y" => "TranslateTransform.Y".into(),
        "scaleX" | "Scale.X" => "ScaleTransform.ScaleX".into(),
        "scaleY" | "Scale.Y" => "ScaleTransform.ScaleY".into(),
        "rotate" | "rotateZ" | "RotationAngle" => "RotateTransform.Angle".into(),
        "width" => "Width".into(),
        "height" => "Height".into(),
        other => other.to_owned(),
    }
}

fn format_timespan(secs: f64) -> String {
    let total_ms = (secs * 1000.0).round() as u64;
    let hours = total_ms / 3_600_000;
    let mins = (total_ms / 60_000) % 60;
    let s = (total_ms / 1000) % 60;
    let ms = total_ms % 1000;
    if ms == 0 {
        format!("{hours:02}:{mins:02}:{s:02}")
    } else {
        format!("{hours:02}:{mins:02}:{s:02}.{ms:03}")
    }
}

fn rust_value_literal(value: &MotionValue) -> String {
    match value {
        MotionValue::Number(v) => format!("MotionValue::Number({v:.3})"),
        MotionValue::Unit { value, unit } => {
            format!("MotionValue::Unit {{ value: {value:.3}, unit: ValueUnit::{unit:?} }}")
        }
        MotionValue::Vec2([x, y]) => format!("MotionValue::Vec2([{x:.3}, {y:.3}])"),
        MotionValue::Vec3([x, y, z]) => format!("MotionValue::Vec3([{x:.3}, {y:.3}, {z:.3}])"),
        MotionValue::Vec4([x, y, z, w]) => {
            format!("MotionValue::Vec4([{x:.3}, {y:.3}, {z:.3}, {w:.3}])")
        }
        MotionValue::Color(c) => format!("MotionValue::color_hex({:?})", c.to_hex()),
        MotionValue::Discrete(s) => format!("MotionValue::Discrete({s:?}.into())"),
    }
}
