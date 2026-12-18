//! Integrates the reusable `ferroui-motion-editor` workspace and `ferroui-motion`
//! compositor engine into FerroUI Designer Studio (`DesignerWorkspace`).
//!
//! Provides bidirectional synchronization:
//! - Document -> MotionEngine: Projects authored XAML/RSX `AnimationProgram`s and named
//!   controls into a live `MotionEngine` with timelines, tracks, keyframes, easings, springs,
//!   and scene setters.
//! - MotionEditor -> Document: On save (`SAVE` / `Cmd+S`), writes edited timing, easing/spring,
//!   loop/direction, and keyframe updates back into the Designer document through
//!   `DesignerSession::update_animation_program` with full transactional undo/redo support.

use crate::DesignerWorkspace;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::{CornerRadius, Thickness};
use ferroui_controls::{Border, Button, ContentControl, Control, StackPanel};
use ferroui_designer_animation::{
    AnimationValue, Easing as DesignerEasing, Keyframe as DesignerKeyframe, PlaybackDirection,
    Repeat, Track as DesignerTrack,
};
use ferroui_designer_core::NodeId;
use ferroui_motion::{
    default_base_for_property, LoopSpec, MotionAnimation, MotionColor, MotionEase, MotionEngine,
    MotionKeyframe, MotionSetter, MotionTimeline, MotionValue, ParamValue, PropertyTrack,
    SpringConfig, TimePosition, TimelineEntry,
};
use ferroui_motion_editor::{ActivePopup, MotionEditorSession, MotionEditorWorkspace};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

const SEGMENT_PALETTE: [u32; 5] = [0x67C568, 0x4EB8D4, 0x9D7CE8, 0xE8A849, 0xE86A8C];

#[derive(Default)]
pub(super) struct MotionStudioUi {
    visible: Cell<bool>,
    editor: RefCell<Option<Rc<MotionEditorWorkspace>>>,
    synced_revision: Cell<u64>,
    program_nodes: RefCell<BTreeMap<String, NodeId>>,
}

impl DesignerWorkspace {
    pub(super) fn connect_motion_studio(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.root
            .get_control::<Button>("MotionStudioToggle")
            .click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let next = !this.is_motion_studio_visible();
                    this.set_motion_studio_visible(next);
                }
            });
    }

    /// Returns whether the integrated compositor Motion Editor workspace is currently active.
    pub fn is_motion_studio_visible(&self) -> bool {
        self.motion_studio.visible.get()
    }

    /// Shows or hides the integrated reusable Motion Editor inside Designer Studio.
    pub fn set_motion_studio_visible(self: &Rc<Self>, visible: bool) {
        self.motion_studio.visible.set(visible);
        self.root
            .get_control::<Button>("MotionStudioToggle")
            .classes()
            .set("active", visible);
        let host = self.root.get_control::<ContentControl>("MotionStudioHost");
        host.set_is_visible(visible);
        if visible {
            self.ensure_motion_editor();
            self.sync_motion_studio_from_document(true);
        }
    }

    /// Returns the embedded reusable `MotionEditorWorkspace` if initialized.
    pub fn motion_editor(&self) -> Option<Rc<MotionEditorWorkspace>> {
        self.motion_studio.editor.borrow().clone()
    }

    /// Opens a specific visual editor popup (Ease/Spring, Stagger, Random, Scroll) inside Motion Studio.
    pub fn open_motion_popup(self: &Rc<Self>, popup: ActivePopup) {
        self.set_motion_studio_visible(true);
        if let Some(editor) = self.motion_editor() {
            editor.open_popup(popup);
        }
    }

    /// Commits current Motion Editor edits back into the Designer document's `AnimationProgram`s
    /// through `DesignerSession`'s transactional undo/redo pipeline.
    pub fn commit_motion_studio_edits(self: &Rc<Self>) -> usize {
        let Some(editor) = self.motion_editor() else {
            return 0;
        };
        let motion_session = editor.session().borrow().clone();
        let updated = self.apply_motion_session_to_document(&motion_session);
        editor.session().borrow_mut().engine.mark_saved();
        editor.refresh();
        updated
    }

    fn ensure_motion_editor(self: &Rc<Self>) {
        if self.motion_studio.editor.borrow().is_some() {
            return;
        }
        let engine = self.project_document_to_motion_engine();
        let editor = MotionEditorWorkspace::new(engine);

        // Bind SAVE button back to bidirectional Designer document XAML synchronization
        let weak = Rc::downgrade(self);
        editor.on_save(move |motion_session| {
            if let Some(this) = weak.upgrade() {
                let updated = this.apply_motion_session_to_document(motion_session);
                this.status.set_text(Some(&format!(
                    "Motion Studio synced {updated} animation program(s) to document source"
                )));
            }
        });

        // Live Studio status readout on playhead scrub / parameter edits
        let weak = Rc::downgrade(self);
        editor.on_change(move |motion_session| {
            if let Some(this) = weak.upgrade() {
                let dirty = motion_session.engine.dirty_count();
                let suffix = if dirty > 0 {
                    format!(" · {dirty} unsaved")
                } else {
                    String::new()
                };
                this.status.set_text(Some(&format!(
                    "Motion Studio · {:.0} ms · {:.2}×{suffix}",
                    motion_session.playhead_ms, motion_session.playback_rate
                )));
            }
        });

        let host = self.root.get_control::<ContentControl>("MotionStudioHost");
        host.set_content(Some(Control::boxed(editor.control())));
        *self.motion_studio.editor.borrow_mut() = Some(editor);
    }

    fn apply_motion_session_to_document(
        self: &Rc<Self>,
        motion_session: &MotionEditorSession,
    ) -> usize {
        let map = self.motion_studio.program_nodes.borrow().clone();
        if map.is_empty() {
            return 0;
        }
        let saved = motion_session.engine.saved_snapshot();

        let collect_timeline_anims = |timelines: &[MotionTimeline]| {
            let mut out: BTreeMap<String, (MotionAnimation, ferroui_motion::MotionDefaults)> =
                BTreeMap::new();
            for tl in timelines {
                let spans = tl.resolve_spans();
                for (entry, span) in tl.entries.iter().zip(spans.iter()) {
                    if let TimelineEntry::Animation { animation, .. } = entry {
                        let mut anim = animation.as_ref().clone();
                        anim.params.delay = ParamValue::Override(
                            ferroui_motion::TimingValue::Number(span.start_ms),
                        );
                        out.insert(anim.id.clone(), (anim, tl.defaults.clone()));
                    }
                }
            }
            out
        };

        let active_tl_anims = collect_timeline_anims(&motion_session.engine.active.timelines);
        let saved_tl_anims = collect_timeline_anims(&saved.timelines);
        let active_standalone: BTreeMap<&str, &MotionAnimation> = motion_session
            .engine
            .active
            .animations
            .iter()
            .map(|a| (a.id.as_str(), a))
            .collect();
        let saved_standalone: BTreeMap<&str, &MotionAnimation> = saved
            .animations
            .iter()
            .map(|a| (a.id.as_str(), a))
            .collect();

        let mut edited_anims: BTreeMap<String, (MotionAnimation, ferroui_motion::MotionDefaults)> =
            BTreeMap::new();
        for label in map.keys() {
            let selected_standalone = motion_session.selected_object.as_ref().is_some_and(|obj| {
                obj.kind == ferroui_motion::MotionObjectKind::Animation && obj.id == *label
            });
            let tl_entry = active_tl_anims.get(label);
            let tl_changed = tl_entry != saved_tl_anims.get(label);
            let standalone_entry = active_standalone.get(label.as_str()).copied();
            let standalone_changed =
                standalone_entry != saved_standalone.get(label.as_str()).copied();

            let chosen = if standalone_changed && (!tl_changed || selected_standalone) {
                standalone_entry
                    .map(|a| (a.clone(), motion_session.engine.active.defaults.clone()))
                    .or_else(|| tl_entry.cloned())
            } else if tl_changed {
                tl_entry.cloned().or_else(|| {
                    standalone_entry
                        .map(|a| (a.clone(), motion_session.engine.active.defaults.clone()))
                })
            } else if selected_standalone {
                standalone_entry
                    .map(|a| (a.clone(), motion_session.engine.active.defaults.clone()))
                    .or_else(|| tl_entry.cloned())
            } else {
                tl_entry.cloned().or_else(|| {
                    standalone_entry
                        .map(|a| (a.clone(), motion_session.engine.active.defaults.clone()))
                })
            };

            if let Some(pair) = chosen {
                edited_anims.insert(label.clone(), pair);
            }
        }

        let mut updated_count = 0usize;
        {
            let mut session = self.session.borrow_mut();
            for (label, node_id) in map {
                let Some((anim, defaults)) = edited_anims.get(&label) else {
                    continue;
                };
                let existing_tl = session
                    .animation_programs()
                    .iter()
                    .find(|p| p.id == node_id)
                    .and_then(|p| p.timeline.clone());
                let Some(mut target_tl) = existing_tl else {
                    continue;
                };
                let resolved = anim.params.resolve(defaults, 0, 1);
                target_tl.duration = (resolved.duration_ms / 1000.0).max(0.01);
                target_tl.delay = (resolved.delay_ms / 1000.0).max(0.0);
                target_tl.easing = convert_motion_easing_to_designer(&resolved.ease);
                target_tl.repeat = match resolved.loop_spec {
                    LoopSpec::Once => Repeat::Count(1),
                    LoopSpec::Count(extra) => Repeat::Count(u64::from(extra) + 1),
                    LoopSpec::Infinite => Repeat::Infinite,
                };
                target_tl.playback_direction = match (resolved.alternate, resolved.reversed) {
                    (false, false) => PlaybackDirection::Normal,
                    (false, true) => PlaybackDirection::Reverse,
                    (true, false) => PlaybackDirection::Alternate,
                    (true, true) => PlaybackDirection::AlternateReverse,
                };

                // Update matching tracks' keyframes and mute flags, and drop tracks removed in the editor
                let default_target = target_tl
                    .tracks
                    .first()
                    .map_or(0, |t| t.target);
                target_tl.tracks.retain(|existing| {
                    anim.tracks
                        .iter()
                        .any(|mt| mt.property.eq_ignore_ascii_case(&existing.property))
                });
                for motion_track in &anim.tracks {
                    let base = default_base_for_property(&motion_track.property);
                    let keys = motion_track.editable_keyframes(&base);
                    let converted_keys: Vec<DesignerKeyframe> = keys
                        .iter()
                        .map(|k| DesignerKeyframe {
                            time: k.progress * target_tl.duration,
                            value: convert_motion_value_to_designer(&k.value),
                            easing: k
                                .ease
                                .as_ref()
                                .map(convert_motion_easing_to_designer)
                                .unwrap_or(DesignerEasing::Linear),
                        })
                        .collect();
                    if let Some(existing) = target_tl
                        .tracks
                        .iter_mut()
                        .find(|t| t.property.eq_ignore_ascii_case(&motion_track.property))
                    {
                        existing.muted = motion_track.muted;
                        existing.keyframes = converted_keys;
                    } else {
                        let mut new_track =
                            DesignerTrack::new(default_target, motion_track.property.clone());
                        new_track.muted = motion_track.muted;
                        new_track.keyframes = converted_keys;
                        target_tl.tracks.push(new_track);
                    }
                }

                if session.update_animation_program(node_id, target_tl).is_ok() {
                    updated_count += 1;
                }
            }
            let rev = session.document().revision();
            self.motion_studio.synced_revision.set(rev);
        }
        if updated_count > 0 {
            self.refresh(true);
        }
        updated_count
    }

    /// Projects the active Designer document's XAML/RSX animation programs into `MotionEngine`.
    pub(super) fn sync_motion_studio_from_document(self: &Rc<Self>, force: bool) {
        if !self.is_motion_studio_visible() {
            return;
        }
        let rev = self.session.borrow().document().revision();
        if !force && self.motion_studio.synced_revision.get() == rev {
            return;
        }
        self.motion_studio.synced_revision.set(rev);
        if let Some(editor) = self.motion_editor() {
            let engine = self.project_document_to_motion_engine();
            editor.set_engine(engine);
            let stage = self.build_motion_stage_preview();
            editor.set_stage_content(Some(stage));
            editor.refresh();
        }
    }

    fn project_document_to_motion_engine(&self) -> MotionEngine {
        let session = self.session.borrow();
        let mut engine = MotionEngine::new();
        let mut node_map = BTreeMap::new();

        // Project named document controls as live Setter targets
        let doc = session.document();
        let ast = doc.ast();
        let mut setter_count = 0usize;
        for node in ast.nodes() {
            if setter_count >= 32 {
                break;
            }
            if !node.is_element() {
                continue;
            }
            if let Some(name) = node.attribute("Name").or_else(|| node.attribute("x:Name")) {
                let mut setter = MotionSetter::new(
                    format!("{} pose", name),
                    format!("{}#{}", node.name, name),
                );
                if let Some(opacity) = node
                    .attribute("Opacity")
                    .and_then(|v| v.parse::<f64>().ok())
                {
                    setter.set("opacity", MotionValue::Number(opacity));
                } else {
                    setter.set("opacity", MotionValue::Number(1.0));
                }
                if let Some(bg) = node.attribute("Background").and_then(MotionColor::parse_hex) {
                    setter.set("background", MotionValue::Color(bg));
                }
                if let Some(w) = node.attribute("Width").and_then(|v| v.parse::<f64>().ok()) {
                    setter.set("width", MotionValue::Number(w));
                }
                if let Some(h) = node.attribute("Height").and_then(|v| v.parse::<f64>().ok()) {
                    setter.set("height", MotionValue::Number(h));
                }
                engine.register_setter(setter);
                setter_count += 1;
            }
        }

        // Project every authored AnimationProgram into a synchronized Master Timeline + standalone animations
        let programs = session.animation_programs();
        let doc_title = session
            .document_uri()
            .rsplit('/')
            .next()
            .unwrap_or("Document")
            .to_owned();
        let mut master = MotionTimeline::new(format!("{doc_title} · Motion")).with_color(0x8F8C3B);

        for (index, program) in programs.iter().enumerate() {
            let color = SEGMENT_PALETTE[index % SEGMENT_PALETTE.len()];
            let base_label = if program.name.trim().is_empty() {
                format!("Program {}", index + 1)
            } else {
                program.name.clone()
            };
            let mut label = base_label.clone();
            let mut suffix = 2usize;
            while node_map.contains_key(&label) {
                label = format!("{base_label} ({suffix})");
                suffix += 1;
            }
            node_map.insert(label.clone(), program.id);
            let selector = if program.selector.trim().is_empty() {
                "Control".to_owned()
            } else {
                program.selector.clone()
            };

            let (duration_ms, delay_ms, ease, repeat, direction, tracks) =
                if let Some(tl) = &program.timeline {
                    let dur = (tl.duration * 1000.0).max(100.0);
                    let del = (tl.delay * 1000.0).max(0.0);
                    let ease = convert_designer_easing(&tl.easing);
                    let mut converted_tracks = Vec::new();
                    for track in &tl.tracks {
                        let keys: Vec<MotionKeyframe> = track
                            .keyframes
                            .iter()
                            .map(|kf| {
                                let p = (kf.time / tl.duration.max(0.001)).clamp(0.0, 1.0);
                                let mut mk = MotionKeyframe::new(p, convert_designer_value(&kf.value));
                                if !matches!(kf.easing, DesignerEasing::Linear) {
                                    mk.ease = Some(convert_designer_easing(&kf.easing));
                                }
                                mk
                            })
                            .collect();
                        let mut prop_track = PropertyTrack::keyframes(&track.property, keys);
                        prop_track.muted = track.muted;
                        converted_tracks.push(prop_track);
                    }
                    (dur, del, ease, tl.repeat, tl.playback_direction, converted_tracks)
                } else {
                    (
                        1000.0,
                        0.0,
                        MotionEase::cubic_bezier(0.22, 1.0, 0.36, 1.0),
                        Repeat::Count(1),
                        PlaybackDirection::Normal,
                        vec![PropertyTrack::from_to(
                            "opacity",
                            MotionValue::Number(0.0),
                            MotionValue::Number(1.0),
                        )],
                    )
                };

            let mut anim = MotionAnimation::new(label.clone(), selector)
                .with_duration(duration_ms)
                .with_delay(delay_ms)
                .with_ease(ease)
                .with_color(color);
            anim.params.loop_spec = match repeat {
                Repeat::Infinite => ParamValue::Override(LoopSpec::Infinite),
                Repeat::Count(n) if n > 1 => {
                    ParamValue::Override(LoopSpec::Count((n - 1).min(u64::from(u32::MAX)) as u32))
                }
                _ => ParamValue::Inherited,
            };
            anim.params.alternate = match direction {
                PlaybackDirection::Alternate | PlaybackDirection::AlternateReverse => {
                    ParamValue::Override(true)
                }
                _ => ParamValue::Inherited,
            };
            anim.params.reversed = match direction {
                PlaybackDirection::Reverse | PlaybackDirection::AlternateReverse => {
                    ParamValue::Override(true)
                }
                _ => ParamValue::Inherited,
            };
            for t in tracks {
                anim.tracks.push(t);
            }

            engine.register_animation(anim.clone());
            master.add_animation(anim, TimePosition::Absolute(delay_ms));
        }

        if !master.entries.is_empty() {
            engine.register_timeline(master);
        } else {
            let root_tag = ast
                .node(ast.root())
                .map(|n| n.name.clone())
                .unwrap_or_else(|| "Control".to_owned());
            let seed = MotionAnimation::new("Intro reveal", root_tag)
                .with_duration(800.0)
                .with_ease(MotionEase::cubic_bezier(0.22, 1.0, 0.36, 1.0))
                .with_color(SEGMENT_PALETTE[0])
                .with_track(PropertyTrack::from_to(
                    "opacity",
                    MotionValue::Number(0.0),
                    MotionValue::Number(1.0),
                ))
                .with_track(PropertyTrack::from_to(
                    "y",
                    MotionValue::Number(18.0),
                    MotionValue::Number(0.0),
                ));
            master.add_animation(seed.clone(), TimePosition::Absolute(0.0));
            engine.register_animation(seed);
            engine.register_timeline(master);
        }

        *self.motion_studio.program_nodes.borrow_mut() = node_map;
        engine.mark_saved();
        engine
    }

    fn build_motion_stage_preview(&self) -> ferroui_base::Ref<Control> {
        let session = self.session.borrow();
        let doc_name = session
            .document_uri()
            .rsplit('/')
            .next()
            .unwrap_or("Untitled.xaml")
            .to_owned();
        let program_count = session.animation_programs().len();
        let ast = session.document().ast();
        let mut named_badges: Vec<(String, u32)> = Vec::new();
        for node in ast.nodes() {
            if !node.is_element() || named_badges.len() >= 3 {
                continue;
            }
            if let Some(name) = node.attribute("Name").or_else(|| node.attribute("x:Name")) {
                let accent = node
                    .attribute("Background")
                    .and_then(MotionColor::parse_hex)
                    .map(|c| c.to_ferroui_color().to_uint32())
                    .unwrap_or(0xFF28_3448);
                named_badges.push((format!("{}#{}", node.name, name), accent));
            }
        }
        drop(session);

        let card = Border::new();
        card.set_width(376.0);
        card.set_height(210.0);
        card.set_horizontal_alignment(HorizontalAlignment::Center);
        card.set_vertical_alignment(VerticalAlignment::Center);
        card.set_corner_radius(CornerRadius::uniform(12.0));
        card.set_background(Some(ferroui_motion_editor::theme::brush(0xFF1B_2230)));
        card.set_border_brush(Some(ferroui_motion_editor::theme::brush(0xFF4E_B8D4)));
        card.set_border_thickness(Thickness::uniform(1.5));
        card.set_padding(Thickness::uniform(18.0));

        let stack = StackPanel::new();
        stack.set_spacing(8.0);
        stack.set_orientation(Orientation::Vertical);
        stack.children().add(
            ferroui_motion_editor::theme::studio_heading(&format!("Live Stage · {doc_name}"))
                .upcast::<Control>(),
        );
        let sub = ferroui_motion_editor::theme::studio_label(
            &format!("{program_count} authored program(s) · bidirectional XAML ↔ Compositor sync"),
            10.5,
            ferroui_motion_editor::theme::TEXT_SECONDARY,
        );
        sub.set_text_wrapping(ferroui_base::media::TextWrapping::Wrap);
        stack.children().add(sub.upcast::<Control>());

        if !named_badges.is_empty() {
            let chip_row = StackPanel::new();
            chip_row.set_orientation(Orientation::Horizontal);
            chip_row.set_spacing(6.0);
            for (label, bg) in named_badges {
                let chip = Border::new();
                chip.set_background(Some(ferroui_motion_editor::theme::brush(bg)));
                chip.set_border_brush(Some(ferroui_motion_editor::theme::brush(0xFF47_5569)));
                chip.set_border_thickness(Thickness::uniform(1.0));
                chip.set_corner_radius(CornerRadius::uniform(4.0));
                chip.set_padding(Thickness::symmetric(7.0, 3.0));
                chip.set_child(Some(
                    ferroui_motion_editor::theme::studio_label(
                        &label,
                        9.5,
                        ferroui_motion_editor::theme::TEXT_PRIMARY,
                    )
                    .upcast::<Control>(),
                ));
                chip_row.children().add(chip.upcast::<Control>());
            }
            stack.children().add(chip_row.upcast::<Control>());
        }

        card.set_child(Some(stack.upcast::<Control>()));
        card.upcast::<Control>()
    }
}

fn convert_designer_easing(easing: &DesignerEasing) -> MotionEase {
    match easing {
        DesignerEasing::Linear => MotionEase::LinearSimple(),
        DesignerEasing::CubicBezier { x1, y1, x2, y2 } => {
            MotionEase::cubic_bezier(*x1, *y1, *x2, *y2)
        }
        DesignerEasing::Spring {
            mass,
            stiffness,
            damping,
            initial_velocity,
        } => MotionEase::Spring(SpringConfig::physics(
            *mass,
            *stiffness,
            *damping,
            *initial_velocity,
        )),
        DesignerEasing::Named(name) => {
            MotionEase::parse(name).unwrap_or_else(MotionEase::OutQuad)
        }
    }
}

fn convert_motion_easing_to_designer(ease: &MotionEase) -> DesignerEasing {
    match ease {
        MotionEase::Linear(stops) if stops.len() <= 2 => DesignerEasing::Linear,
        MotionEase::CubicBezier { x1, y1, x2, y2 } => DesignerEasing::CubicBezier {
            x1: *x1,
            y1: *y1,
            x2: *x2,
            y2: *y2,
        },
        MotionEase::Spring(cfg) => DesignerEasing::Spring {
            mass: cfg.mass,
            stiffness: cfg.stiffness,
            damping: cfg.damping,
            initial_velocity: cfg.velocity,
        },
        other => DesignerEasing::Named(other.to_xaml_easing()),
    }
}

fn convert_designer_value(value: &AnimationValue) -> MotionValue {
    match value {
        AnimationValue::Number(v) => MotionValue::Number(*v),
        AnimationValue::Color { r, g, b, a } => MotionValue::Color(MotionColor {
            r: *r / 255.0,
            g: *g / 255.0,
            b: *b / 255.0,
            a: *a / 255.0,
        }),
        AnimationValue::Point { x, y } | AnimationValue::Vector { x, y } => {
            MotionValue::Vec2([*x, *y])
        }
        AnimationValue::Size { width, height } => MotionValue::Vec2([*width, *height]),
        AnimationValue::Discrete(s) => MotionValue::Discrete(s.clone()),
        other => MotionValue::Discrete(format!("{other:?}")),
    }
}

fn convert_motion_value_to_designer(value: &MotionValue) -> AnimationValue {
    match value {
        MotionValue::Number(v) | MotionValue::Unit { value: v, .. } => AnimationValue::Number(*v),
        MotionValue::Color(c) => AnimationValue::Color {
            r: (c.r.clamp(0.0, 1.0) * 255.0).round(),
            g: (c.g.clamp(0.0, 1.0) * 255.0).round(),
            b: (c.b.clamp(0.0, 1.0) * 255.0).round(),
            a: (c.a.clamp(0.0, 1.0) * 255.0).round(),
        },
        MotionValue::Vec2([x, y]) => AnimationValue::Point { x: *x, y: *y },
        MotionValue::Discrete(s) => AnimationValue::Discrete(s.clone()),
        other => AnimationValue::Discrete(other.display_text()),
    }
}
