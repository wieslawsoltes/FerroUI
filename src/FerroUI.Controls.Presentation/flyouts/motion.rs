//! Galleries for the animations of shapes.

use super::gallery::{Choice, Gallery};
use super::sample::{inside, scene_tile, Samples};
use crate::commands::EditorCommand as C;
use crate::editor::PresentationEditor;
use crate::show::ShowPreview;
use ferroui_base::media::imaging::BitmapBlendingMode;
use ferroui_base::Size;
use ferroui_controls_office::TileLabels;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::drawing::{Group, Layer, Scene};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::Geometry;
use ferroui_presentation::edit::{Editor, EffectBuild};
use ferroui_presentation::model::Shape;
use ferroui_presentation::timing::{
    Effect, EffectClass, EffectOption, MediaCommand, Moment, Preset, Target, Timeline, Trigger,
};
use std::rc::Rc;
use std::sync::Arc;

const AREA: Size = Size { width: 64.0, height: 42.0 };

const CLASSES: [(EffectClass, &str, u32); 4] = [
    (EffectClass::Entrance, "Entrance", 0x3C_9D4E),
    (EffectClass::Emphasis, "Emphasis", 0xE0_A030),
    (EffectClass::Exit, "Exit", 0xD0_4A3C),
    (EffectClass::Path, "Motion Paths", 0x2B_7CD3),
];

/// A star for each class of effects.
fn stars(editor: &Editor) -> Rc<Samples> {
    Samples::new(editor, AREA, |_, _| {
        let star = |(_, _, color): &(EffectClass, &str, u32)| {
            let mut place = inside(AREA, 9.0);
            (place.x, place.width) = (place.x + (place.width - place.height) / 2, place.height);
            let mut shape = Shape::new(Geometry::of_name("star5"), place);
            let properties = shape.properties_mut();
            properties.fill = Some(Fill::Solid(DrawingColor::rgb(*color)));
            properties.line = Some(Arc::new(Line::none()));
            shape
        };
        CLASSES.iter().map(star).collect()
    })
}

/// The signs of players, one for each of the commands for sounds and videos.
fn signs(editor: &Editor) -> Rc<Samples> {
    Samples::new(editor, AREA, |_, _| {
        // A triangle that points to the right, two lines that stand, and a square.
        let sign = |(name, turn): (&str, f64)| {
            let mut place = inside(AREA, 9.0);
            (place.x, place.width) = (place.x + (place.width - place.height) / 2, place.height);
            let mut shape = Shape::new(Geometry::of_name(name), place);
            if let Some(mut transform) = shape.transform() {
                transform.rotation = (turn * 60_000.0) as i32;
                shape.set_transform(Some(transform));
            }
            let properties = shape.properties_mut();
            properties.fill = Some(Fill::Solid(DrawingColor::rgb(0x2B_7CD3)));
            properties.line = Some(Arc::new(Line::none()));
            shape
        };
        [("triangle", 90.0), ("mathEqual", 90.0), ("rect", 0.0)].into_iter().map(sign).collect()
    })
}

/// The star in the middle of an effect, over a pale one where it is without the effect.
fn effect_scene(stars: &Samples, class: usize, preset: &Preset, option: Option<EffectOption>) -> Scene {
    let mut scene = Scene::new();
    let Some(laid) = stars.sheet().shapes.get(class) else { return scene };
    let layer = Layer { blend: BitmapBlendingMode::SourceOver, opacity: 0.18 };
    let pale = Group { layer: Some(layer), transform: Some(laid.to_sheet()), ..Group::default() };
    scene.group(Group { content: stars.renderer.scene(laid), ..pale });
    let effect = preset.build(&Target::Shape(laid.shape.id), option, Trigger::Click);
    let part = match preset.class {
        EffectClass::Exit => 0.4,
        EffectClass::Entrance => 0.6,
        _ => 0.5,
    };
    let elapsed = [effect.duration().max(1.0) * part];
    let timeline = Timeline::new(&[effect], None);
    let base = |target: &Target| stars.renderer.base(stars.sheet(), target);
    let states: Vec<_> = timeline.at(Moment { elapsed: &elapsed }, &base).into_iter().collect();
    scene.append(&stars.renderer.drawn_look(stars.sheet(), laid, &states));
    scene
}

fn play(editor: &PresentationEditor) {
    editor.play(ShowPreview::Animations);
}

/// All effects, for the selected shapes. With `adds` the shapes keep those they have.
pub(super) fn effect_gallery(editor: &PresentationEditor, adds: bool) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let stars = stars(editor);
        let mut gallery = Gallery::new((72.0, 44.0), 8).labels(TileLabels::Below(18.0)).without_preview();
        let current = editor.selected_effects();
        let (mut selected, mut count) = (None, 0);
        if !adds {
            let none = Choice::new("None", scene_tile(Scene::new, AREA), |editor: &mut Editor| {
                editor.animate(None, None, false);
            });
            gallery = gallery.part("", vec![none]);
            (selected, count) = (current.is_empty().then_some(0), 1);
        }
        if !editor.selected_media().is_empty() {
            let signs = signs(editor);
            let choices = MediaCommand::ALL.into_iter().enumerate().map(|(index, command)| {
                if current.first().and_then(Effect::media_command) == Some(command) && !adds {
                    selected = Some(count);
                }
                count += 1;
                let signs = Rc::clone(&signs);
                let scene = move || {
                    let mut scene = Scene::new();
                    if let Some(laid) = signs.sheet().shapes.get(index) {
                        scene.append(&signs.renderer.drawn_look(signs.sheet(), laid, &[]));
                    }
                    scene
                };
                Choice::new(command.name(), scene_tile(scene, AREA), move |editor: &mut Editor| {
                    editor.animate_media(command, adds);
                })
            });
            gallery = gallery.part("Media", choices.collect());
        }
        for (index, (class, title, _)) in CLASSES.into_iter().enumerate() {
            let choices: Vec<Choice> = Preset::all()
                .iter()
                .filter(|preset| preset.class == class)
                .map(|preset| {
                    if current.first().is_some_and(|it| (it.class, it.preset) == (preset.class, preset.id)) && !adds {
                        selected = Some(count);
                    }
                    count += 1;
                    let stars = Rc::clone(&stars);
                    let draw = scene_tile(move || effect_scene(&stars, index, preset, None), AREA);
                    Choice::new(preset.name, draw, move |editor: &mut Editor| {
                        editor.animate(Some(preset), None, adds);
                    })
                })
                .collect();
            gallery = gallery.part(title, choices);
        }
        Some(gallery.selected(selected).rows(&[C::AnimationPane]).after(play))
    })
}

/// The variants of the effect that the selected shapes have, and how their text comes.
pub(super) fn effect_options(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let effect = editor.selected_effects().into_iter().next()?;
        let preset = Preset::of(&effect)?;
        let stars = stars(editor);
        let class = CLASSES.iter().position(|(class, ..)| *class == preset.class)?;
        let mut gallery = Gallery::new((58.0, 36.0), 1).labels(TileLabels::Beside(150.0)).without_preview();
        let mut selected = None;
        let has_options = preset.options.len() > 1;
        if has_options {
            selected = preset.options.iter().position(|option| option.subtype() == effect.subtype);
            let choices = preset.options.iter().map(|option| {
                let (option, stars) = (*option, Rc::clone(&stars));
                let draw = scene_tile(move || effect_scene(&stars, class, preset, Some(option)), AREA);
                Choice::new(option.name(), draw, move |editor: &mut Editor| {
                    editor.set_effect_option(option);
                })
            });
            gallery = gallery.part("Direction", choices.collect());
        }
        let (builds, now) = (editor.effect_builds(), editor.effect_build());
        let has_builds = builds.len() > 1;
        for build in builds.into_iter().filter(|_| has_builds) {
            let text = if now == Some(build) { format!("{} ✓", build.name()) } else { build.name().to_owned() };
            let run = move |editor: &PresentationEditor| {
                if let Some(session) = editor.session() {
                    session.edit(|editor| editor.set_effect_build(build));
                }
                play(editor);
            };
            let icon = match build {
                EffectBuild::AsOne => "TextBox",
                EffectBuild::Paragraphs => "Bullets",
                EffectBuild::Chart(_) => "Chart",
                EffectBuild::Nodes | EffectBuild::Levels => "SmartArt",
            };
            gallery = gallery.row(&text, icon, true, run);
        }
        (has_options || has_builds).then(|| gallery.selected(selected).after(play))
    })
}
