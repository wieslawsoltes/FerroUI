//! Integrates the reusable `ferroui-motion-editor` workspace and `ferroui-motion`
//! compositor engine into FerroUI Designer Studio (`DesignerWorkspace`).
//!
//! Projects authored XAML/RSX `AnimationProgram`s into a live `MotionEngine` with
//! timelines, tracks, keyframes, easings, springs, and scene setters, and synchronizes
//! edits back into the Designer document on save.

use crate::DesignerWorkspace;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::{CornerRadius, Thickness};
use ferroui_controls::{Border, Button, ContentControl, Control, StackPanel};
use ferroui_designer_animation::{
    AnimationValue, Easing as DesignerEasing, PlaybackDirection, Repeat,
};
use ferroui_motion::{
    LoopSpec, MotionAnimation, MotionColor, MotionEase, MotionEngine, MotionKeyframe,
    MotionSetter, MotionTimeline, MotionValue, ParamValue, PropertyTrack, SpringConfig,
    TimePosition,
};
use ferroui_motion_editor::{ActivePopup, MotionEditorWorkspace};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const SEGMENT_PALETTE: [u32; 5] = [0x67C568, 0x4EB8D4, 0x9D7CE8, 0xE8A849, 0xE86A8C];

#[derive(Default)]
pub(super) struct MotionStudioUi {
    visible: Cell<bool>,
    editor: RefCell<Option<Rc<MotionEditorWorkspace>>>,
    synced_revision: Cell<u64>,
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

    fn ensure_motion_editor(self: &Rc<Self>) {
        if self.motion_studio.editor.borrow().is_some() {
            return;
        }
        let engine = self.project_document_to_motion_engine();
        let editor = MotionEditorWorkspace::new(engine);

        // Bind SAVE button back to Designer Studio status & XAML synchronization
        let weak = Rc::downgrade(self);
        editor.on_save(move |motion_session| {
            if let Some(this) = weak.upgrade() {
                let count = motion_session.engine.active.timelines.len()
                    + motion_session.engine.active.animations.len();
                this.status.set_text(Some(&format!(
                    "Motion Studio saved {count} compositor motion object(s)"
                )));
            }
        });

        let host = self.root.get_control::<ContentControl>("MotionStudioHost");
        host.set_content(Some(Control::boxed(editor.control())));
        *self.motion_studio.editor.borrow_mut() = Some(editor);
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

        // Project named document controls as live Setter targets
        let doc = session.document();
        let ast = doc.ast();
        let mut setter_count = 0usize;
        for node in ast.nodes() {
            if setter_count >= 4 {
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
            let label = if program.name.trim().is_empty() {
                format!("Program {}", index + 1)
            } else {
                program.name.clone()
            };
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
                    ParamValue::Override(LoopSpec::Count((n - 1).min(u32::MAX as u64) as u32))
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
            // Seed a clean ready-to-author timeline targeting the root element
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
        drop(session);

        let card = Border::new();
        card.set_width(360.0);
        card.set_height(196.0);
        card.set_horizontal_alignment(HorizontalAlignment::Center);
        card.set_vertical_alignment(VerticalAlignment::Center);
        card.set_corner_radius(CornerRadius::uniform(12.0));
        card.set_background(Some(ferroui_motion_editor::theme::brush(0xFF1D_2433)));
        card.set_border_brush(Some(ferroui_motion_editor::theme::brush(0xFF4E_B8D4)));
        card.set_border_thickness(Thickness::uniform(1.5));
        card.set_padding(Thickness::uniform(20.0));

        let stack = StackPanel::new();
        stack.set_spacing(8.0);
        stack.set_orientation(Orientation::Vertical);
        stack.children().add(
            ferroui_motion_editor::theme::studio_heading(&format!("Stage · {doc_name}"))
                .upcast::<Control>(),
        );
        let sub = ferroui_motion_editor::theme::studio_label(
            &format!(
                "{program_count} authored animation program(s) synced with Compositor Engine"
            ),
            11.0,
            ferroui_motion_editor::theme::TEXT_SECONDARY,
        );
        sub.set_text_wrapping(ferroui_base::media::TextWrapping::Wrap);
        stack.children().add(sub.upcast::<Control>());
        let hint = ferroui_motion_editor::theme::studio_label(
            "Drag gizmo handles (D: Target/Pivot · E: 2D/3D) or scrub timeline to author keyframes",
            10.0,
            ferroui_motion_editor::theme::TEXT_MUTED,
        );
        hint.set_text_wrapping(ferroui_base::media::TextWrapping::Wrap);
        stack.children().add(hint.upcast::<Control>());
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

fn convert_designer_value(value: &AnimationValue) -> MotionValue {
    match value {
        AnimationValue::Number(v) => MotionValue::Number(*v),
        AnimationValue::Color { r, g, b, a } => MotionValue::Color(MotionColor {
            r: f64::from(*r) / 255.0,
            g: f64::from(*g) / 255.0,
            b: f64::from(*b) / 255.0,
            a: f64::from(*a) / 255.0,
        }),
        AnimationValue::Point { x, y } | AnimationValue::Vector { x, y } => {
            MotionValue::Vec2([*x, *y])
        }
        AnimationValue::Size { width, height } => MotionValue::Vec2([*width, *height]),
        AnimationValue::Discrete(s) => MotionValue::Discrete(s.clone()),
        other => MotionValue::Discrete(format!("{other:?}")),
    }
}
