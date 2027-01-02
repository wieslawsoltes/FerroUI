//! The pane with the animation effects of a slide, in the order they come.

use super::form::{button, label, Form, Number};
use super::rows::Rows;
use super::Pane;
use crate::commands::EditorCommand;
use crate::editor::PresentationEditor;
use crate::session::PresentationSession;
use crate::util::solid;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::{Color, TextTrimming};
use ferroui_base::reactive::Subscription;
use ferroui_base::{CornerRadius, Ref, Thickness, WeakRef};
use ferroui_controls::{Border, Control, Dock, DockPanel, StackPanel};
use ferroui_controls_office::format::palette_color;
use ferroui_drawingml::color::{DrawingColor, SchemeColor, SchemeSlot};
use ferroui_presentation::edit::{sound_title, Editor, Selection, SoundChoice};
use ferroui_presentation::show::SOUNDS;
use ferroui_presentation::timing::{
    AfterAnimation, Effect, EffectClass, Interaction, Iterate, Preset, Repeat, Target, Trigger,
};
use ferroui_presentation::transition::TransitionSound;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// An effect as its row shows it.
#[derive(Clone, PartialEq)]
struct Row {
    /// The click that starts it, from 1; 0 for one before the first click.
    click: usize,
    /// What starts it when it does not wait for the slide to go on.
    starts: Option<String>,
    trigger: Trigger,
    class: EffectClass,
    name: String,
    target: String,
    /// When it begins after the click and how long it takes, in seconds.
    begin: f64,
    duration: f64,
    /// The longest time after a click on the slide, for the scale of the bars.
    scale: f64,
}

pub(super) struct AnimationPane {
    form: Form,
    control: Ref<Control>,
    editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>>,
    changes: RefCell<Option<Subscription>>,
}

impl Pane for AnimationPane {
    fn control(&self) -> Ref<Control> {
        self.control.clone()
    }

    fn set_editor(&self, editor: Option<&PresentationEditor>) {
        *self.editor.borrow_mut() = editor.map(|editor| editor.to_ref().downgrade());
        let session = editor.and_then(|editor| editor.session());
        *self.changes.borrow_mut() = session.as_ref().map(|session| {
            let form = self.form.clone();
            session.changed(move |_| form.update())
        });
        self.form.set_session(session.as_ref());
    }
}

fn color_of(class: EffectClass) -> Color {
    match class {
        EffectClass::Entrance => Color::from_rgb(0x2E, 0x9E, 0x4F),
        EffectClass::Exit => Color::from_rgb(0xD1, 0x3A, 0x3A),
        EffectClass::Emphasis => Color::from_rgb(0xE0, 0xA0, 0x10),
        EffectClass::Path | EffectClass::Verb | EffectClass::Media => Color::from_rgb(0x2B, 0x7C, 0xD3),
    }
}

/// What an effect is on: the name of the shape, with the text of the paragraph.
fn target_name(editor: &Editor, target: &Target) -> String {
    let sheet = editor.sheet();
    let shape = target.shape().and_then(|id| sheet.shape(id));
    let name = shape.map_or_else(|| "Slide".to_owned(), |shape| shape.name.to_string());
    let Target::Paragraphs(_, first, _) = target else { return name };
    let text = shape.and_then(|shape| shape.text.as_ref()).and_then(|text| {
        let paragraph = text.paragraphs.get(*first as usize)?;
        Some(paragraph.text().chars().take(40).collect::<String>())
    });
    text.filter(|text| !text.trim().is_empty()).unwrap_or(name)
}

/// What the effects of an interaction wait for.
fn start_of(editor: &Editor, interaction: &Interaction) -> String {
    let shape = target_name(editor, &Target::Shape(interaction.shape));
    match &interaction.bookmark {
        Some(bookmark) => format!("at the bookmark {bookmark} of {shape}"),
        None => format!("on click of {shape}"),
    }
}

fn rows_of(editor: &Editor) -> Vec<Row> {
    let timing = editor.timing();
    let (mut click, mut begin, mut end) = (0, 0.0, 0.0_f64);
    let mut rows = Vec::new();
    let waiting = timing.interactions.iter().flat_map(|interaction| {
        let starts = start_of(editor, interaction);
        interaction.effects.iter().map(move |effect| (effect, Some(starts.clone())))
    });
    for (effect, starts) in timing.effects.iter().map(|effect| (effect, None)).chain(waiting) {
        match effect.trigger {
            Trigger::Click => {
                click += 1;
                (begin, end) = (0.0, 0.0);
            }
            Trigger::After => begin = end,
            Trigger::With => {}
        }
        let start = begin + effect.delay / 1_000.0;
        let duration = effect.whole_duration(1).unwrap_or_else(|| effect.duration()) / 1_000.0;
        end = end.max(start + duration);
        rows.push(Row {
            click,
            starts,
            trigger: effect.trigger,
            class: effect.class,
            name: effect.name().to_owned(),
            target: target_name(editor, &effect.target),
            begin: start,
            duration,
            scale: 1.0,
        });
    }
    let scale = rows.iter().map(|row| row.begin + row.duration).fold(1.0_f64, f64::max);
    rows.iter_mut().for_each(|row| row.scale = scale);
    rows
}

/// The width of the time line.
const LINE: f64 = 80.0;

fn make_row(row: &Row) -> Ref<Control> {
    let panel = DockPanel::new();
    let line = Border::new();
    let scale = LINE / row.scale.max(0.01);
    line.set_width((row.duration * scale).max(3.0));
    line.set_height(10.0);
    line.set_margin(Thickness::new(row.begin * scale, 0.0, 0.0, 0.0));
    line.set_horizontal_alignment(HorizontalAlignment::Left);
    line.set_background(Some(solid(color_of(row.class))));
    line.set_corner_radius(CornerRadius::uniform(2.0));
    let track = Border::new();
    track.set_width(LINE + 3.0);
    track.set_child(Some(line.upcast::<Control>()));
    DockPanel::set_dock(&track, Dock::Right);
    panel.children().add(track);
    let order = label(&match (row.trigger, &row.starts) {
        (Trigger::Click, Some(_)) => "»".to_owned(),
        (Trigger::Click, None) => row.click.to_string(),
        (Trigger::With, _) => String::new(),
        (Trigger::After, _) => "◷".to_owned(),
    });
    order.set_width(22.0);
    DockPanel::set_dock(&order, Dock::Left);
    panel.children().add(order);
    let star = label("★");
    star.set_foreground(Some(solid(color_of(row.class))));
    star.set_width(20.0);
    DockPanel::set_dock(&star, Dock::Left);
    panel.children().add(star);
    let name = label(&row.target);
    name.set_text_wrapping(ferroui_base::media::TextWrapping::NoWrap);
    name.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    panel.children().add(name);
    let starts = row.starts.as_ref().map_or_else(String::new, |starts| format!(", {starts}"));
    ferroui_controls::ToolTip::set_tip(&panel, Some(Rc::new(format!("{}: {}{starts}", row.name, row.target))));
    let name = format!("{} {}{starts}", row.name, row.target);
    ferroui_controls::automation::AutomationProperties::set_name(&panel, Some(&name));
    panel.set_vertical_alignment(VerticalAlignment::Center);
    panel.upcast()
}

const REPEATS: [(&str, Repeat); 7] = [
    ("(none)", Repeat::Times(1.0)),
    ("2", Repeat::Times(2.0)),
    ("3", Repeat::Times(3.0)),
    ("4", Repeat::Times(4.0)),
    ("5", Repeat::Times(5.0)),
    ("10", Repeat::Times(10.0)),
    ("Until End of Slide", Repeat::Forever),
];

const TRIGGERS: [Trigger; 3] = [Trigger::Click, Trigger::With, Trigger::After];

impl AnimationPane {
    pub fn create() -> Rc<dyn Pane> {
        let form = Form::new();
        let editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>> = Rc::default();
        let chosen = Rc::new(Cell::new(None::<usize>));
        let tools = StackPanel::new();
        tools.set_orientation(Orientation::Horizontal);
        tools.set_spacing(6.0);
        let owner = Rc::clone(&editor);
        tools.children().add(button("▶ Play", move || {
            if let Some(editor) = owner.borrow().as_ref().and_then(WeakRef::upgrade) {
                editor.execute(EditorCommand::PreviewAnimations);
            }
        }));
        for (text, by) in [("▲", -1_isize), ("▼", 1)] {
            let (form, chosen) = (form.clone(), Rc::clone(&chosen));
            tools.children().add(button(text, move || {
                let (Some(session), Some(index)) = (form.session(), chosen.get()) else { return };
                let is_moved = session.edit(|editor| {
                    editor.change_timing("Move Animation", |timing| {
                        let to = index.saturating_add_signed(by);
                        if index < timing.effects.len() && to < timing.effects.len() {
                            timing.effects.swap(index, to);
                            chosen.set(Some(to));
                        }
                    })
                });
                if is_moved {
                    form.update();
                }
            }));
        }
        {
            let (form, chosen) = (form.clone(), Rc::clone(&chosen));
            tools.children().add(button("Remove", move || {
                let (Some(session), Some(mut index)) = (form.session(), chosen.take()) else { return };
                session.edit(|editor| {
                    editor.change_timing("Remove Animation", |timing| {
                        if index < timing.effects.len() {
                            timing.effects.remove(index);
                            return;
                        }
                        index -= timing.effects.len();
                        for interaction in &mut timing.interactions {
                            if index < interaction.effects.len() {
                                interaction.effects.remove(index);
                                return;
                            }
                            index -= interaction.effects.len();
                        }
                    })
                });
            }));
        }

        let (own, pick) = (form.clone(), Rc::clone(&chosen));
        let rows = Rows::new(make_row, move |chosen| {
            let Some(&index) = chosen.first() else { return };
            pick.set(Some(index));
            let Some(session) = own.session() else { return };
            session.edit(|editor| {
                let shape = editor.timing().all().nth(index).and_then(|effect| effect.target.shape());
                if let Some(shape) = shape {
                    editor.select(Selection::shape(shape));
                }
            });
            own.update();
        });
        let empty = label("The slide has no animations. Select something on it and add an effect.");
        form.add(empty.clone());
        form.add(rows.list.clone());
        let current = Rc::clone(&chosen);
        form.on_update(move |editor| {
            let all = rows_of(editor);
            let timing = editor.timing();
            let shapes = &editor.selection().shapes;
            let is_own = |effect: &Effect| effect.target.shape().is_some_and(|shape| shapes.contains(&shape));
            // The effects of what is selected on the slide.
            let index = current.get().filter(|index| timing.all().nth(*index).is_some_and(is_own));
            current.set(index.or_else(|| timing.all().position(is_own)));
            empty.set_is_visible(all.is_empty());
            rows.list.set_is_visible(!all.is_empty());
            rows.set(all, current.get().as_slice());
        });
        add_details(&form, &chosen, &editor);
        let (top, content) = (tools.upcast(), form.panel().clone().upcast());
        let control = super::frame("Animation", &editor, Some(top), content).upcast();
        Rc::new(Self { form, control, editor, changes: RefCell::default() })
    }
}

type Owner = Rc<RefCell<Option<WeakRef<PresentationEditor>>>>;
/// Changes the chosen effect.
type Change = dyn Fn(&mut Editor, &dyn Fn(&mut Effect));

fn add_details(form: &Form, chosen: &Rc<Cell<Option<usize>>>, owner: &Owner) {
    let index = Rc::clone(chosen);
    let get = Rc::new(move |editor: &Editor| editor.timing().all().nth(index.get()?).cloned());
    let index = Rc::clone(chosen);
    let change: Rc<Change> = Rc::new(move |editor: &mut Editor, change: &dyn Fn(&mut Effect)| {
        let Some(index) = index.get() else { return };
        editor.change_timing("Animation", |timing| {
            if let Some(effect) = timing.effect_mut(index) {
                change(effect);
            }
        });
    });
    let read = Rc::clone(&get);
    let part = form.group(move |editor| read(editor).is_some());
    part.heading("Effect");
    let name = label("");
    name.set_text_wrapping(ferroui_base::media::TextWrapping::Wrap);
    let (read, own, index) = (Rc::clone(&get), name.clone(), Rc::clone(chosen));
    part.add(name);
    part.on_update(move |editor| {
        let effect = read(editor);
        let name = effect.as_ref().map_or("Custom", Effect::name);
        // Those after the ones in the order of the slide wait for something else.
        let timing = editor.timing();
        let mut later = index.get().and_then(|index| index.checked_sub(timing.effects.len()));
        let found = timing.interactions.iter().find(|interaction| match &mut later {
            Some(left) if *left < interaction.effects.len() => true,
            Some(left) => {
                *left -= interaction.effects.len();
                false
            }
            None => false,
        });
        let starts = found.map(|interaction| format!(", {}", start_of(editor, interaction)));
        own.set_text(Some(&format!("{name}{}", starts.unwrap_or_default())));
    });
    let (read, write) = (Rc::clone(&get), Rc::clone(&change));
    part.choice(
        "Start",
        &["On Click", "With Previous", "After Previous"],
        move |editor| {
            let trigger = read(editor)?.trigger;
            TRIGGERS.iter().position(|known| *known == trigger)
        },
        move |editor, index| write(editor, &|effect| effect.trigger = TRIGGERS[index.min(2)]),
    );
    let (read, write) = (Rc::clone(&get), Rc::clone(&change));
    part.number(
        "Duration",
        Number::SECONDS.from(0.01, 3_600.0),
        move |editor| Some(read(editor)?.duration() / 1_000.0),
        move |editor, seconds| write(editor, &|effect| effect.set_duration(seconds * 1_000.0)),
    );
    let (read, write) = (Rc::clone(&get), Rc::clone(&change));
    part.number(
        "Delay",
        Number::SECONDS,
        move |editor| Some(read(editor)?.delay / 1_000.0),
        move |editor, seconds| write(editor, &|effect| effect.delay = seconds * 1_000.0),
    );
    let (read, write) = (Rc::clone(&get), Rc::clone(&change));
    let names = REPEATS.map(|(name, _)| name);
    part.choice(
        "Repeat",
        &names,
        move |editor| {
            let repeat = read(editor)?.repeat;
            REPEATS.iter().position(|(_, known)| *known == repeat)
        },
        move |editor, index| write(editor, &|effect| effect.repeat = REPEATS[index.min(REPEATS.len() - 1)].1),
    );
    // The variants are others for each effect.
    let options = ferroui_controls::ComboBox::new();
    options.set_horizontal_alignment(HorizontalAlignment::Stretch);
    let read = Rc::clone(&get);
    let has_options = part
        .group(move |editor| read(editor).as_ref().and_then(Preset::of).is_some_and(|preset| preset.options.len() > 1));
    has_options.row("Options", options.clone());
    let shown = Rc::new(Cell::new(None::<(EffectClass, i32)>));
    let is_updating = Rc::new(Cell::new(false));
    let (own, read, kind, updating) = (options.clone(), Rc::clone(&get), Rc::clone(&shown), Rc::clone(&is_updating));
    has_options.on_update(move |editor| {
        let Some(effect) = read(editor) else { return };
        let Some(preset) = Preset::of(&effect) else { return };
        updating.set(true);
        if kind.replace(Some((preset.class, preset.id))) != Some((preset.class, preset.id)) {
            own.items().clear();
            for option in preset.options {
                own.items().add(Some(Rc::new(option.name())));
            }
        }
        let index = preset.options.iter().position(|option| option.subtype() == effect.subtype);
        own.set_selected_index(index.map_or(-1, |index| index as i32));
        updating.set(false);
    });
    let (own, write) = (form.clone(), Rc::clone(&change));
    options.selection_changed(move |sender, _| {
        let Some(session) = own.session().filter(|_| !is_updating.get()) else { return };
        let Some(index) = sender.downcast_ref::<ferroui_controls::ComboBox>().map(|options| options.selected_index())
        else {
            return;
        };
        session.edit(|editor| {
            write(editor, &|effect| {
                let preset = Preset::of(effect);
                let Some((preset, option)) =
                    preset.and_then(|preset| Some((preset, *preset.options.get(usize::try_from(index).ok()?)?)))
                else {
                    return;
                };
                let mut other = preset.build(&effect.target, Some(option), effect.trigger);
                other.set_duration(effect.duration());
                (other.delay, other.repeat, other.group) = (effect.delay, effect.repeat, effect.group);
                (other.auto_reverse, other.rewinds) = (effect.auto_reverse, effect.rewinds);
                (other.acceleration, other.deceleration) = (effect.acceleration, effect.deceleration);
                other.set_bounce(effect.bounce());
                other.iterate = effect.iterate;
                (other.afterwards, other.sound) = (effect.afterwards.clone(), effect.sound.clone());
                *effect = other;
            });
        });
    });
    let read = Rc::clone(&get);
    let colored = part.group(move |editor| read(editor).is_some_and(|effect| effect.color().is_some()));
    let (read, write) = (Rc::clone(&get), Rc::clone(&change));
    colored.color(
        "Color",
        None,
        move |editor| Some(palette_color::<PresentationSession>(editor, read(editor)?.color()?, None)),
        move |editor, color| {
            if let Some(color) = color.to_drawing() {
                write(editor, &|effect| effect.set_color(&color));
            }
        },
    );
    add_ease(&part, &get, &change);
    add_sound(&part, chosen, owner);
    let (read, write) = (Rc::clone(&get), Rc::clone(&change));
    part.choice(
        "After Animation",
        &["Don't Dim", "Dim to Color", "Hide on Next Click", "Hide After Animation"],
        move |editor| {
            Some(match read(editor)?.after_animation() {
                AfterAnimation::Nothing => 0,
                AfterAnimation::Color(_) => 1,
                AfterAnimation::HideAtClick => 2,
                AfterAnimation::Hide => 3,
            })
        },
        move |editor, index| {
            let after = match index {
                0 => AfterAnimation::Nothing,
                1 => AfterAnimation::Color(DrawingColor::scheme(SchemeColor::Slot(SchemeSlot::Accent2))),
                2 => AfterAnimation::HideAtClick,
                _ => AfterAnimation::Hide,
            };
            write(editor, &|effect| effect.set_after_animation(&after));
        },
    );
    let read = Rc::clone(&get);
    let after = move |editor: &Editor| match read(editor)?.after_animation() {
        AfterAnimation::Color(color) => Some(color),
        _ => None,
    };
    let (is_dimmed, write) = (after.clone(), Rc::clone(&change));
    part.group(move |editor| is_dimmed(editor).is_some()).color(
        "Dim to",
        None,
        move |editor| Some(palette_color::<PresentationSession>(editor, &after(editor)?, None)),
        move |editor, color| {
            if let Some(color) = color.to_drawing() {
                write(editor, &|effect| effect.set_after_animation(&AfterAnimation::Color(color.clone())));
            }
        },
    );
    let (read, text) = (Rc::clone(&get), Rc::clone(&get));
    let texts = part.group(move |editor| {
        let shape = text(editor).and_then(|effect| editor.sheet().shape(effect.target.shape()?).cloned());
        shape.is_some_and(|shape| shape.text.as_ref().is_some_and(|text| !text.is_empty()))
    });
    let write = Rc::clone(&change);
    texts.choice(
        "Animate Text",
        &["All at Once", "By Word", "By Letter"],
        move |editor| Some(read(editor)?.iterate.map_or(0, |iterate| 1 + usize::from(iterate.by_letter))),
        move |editor, index| {
            write(editor, &|effect| {
                let old = effect.iterate.unwrap_or(Iterate {
                    by_letter: false,
                    interval: 0.1,
                    is_relative: true,
                    is_backward: false,
                });
                effect.iterate = (index > 0).then_some(Iterate { by_letter: index == 2, ..old });
            });
        },
    );
    let read = Rc::clone(&get);
    let parts = texts.group(move |editor| {
        read(editor).is_some_and(|effect| effect.iterate.is_some_and(|iterate| iterate.is_relative))
    });
    let (read, write) = (Rc::clone(&get), Rc::clone(&change));
    parts.number(
        "Delay Between",
        Number::PERCENT.from(0.0, 1_000.0),
        move |editor| Some(read(editor)?.iterate?.interval * 100.0),
        move |editor, percent| {
            write(editor, &|effect| {
                if let Some(iterate) = &mut effect.iterate {
                    iterate.interval = percent / 100.0;
                }
            });
        },
    );
    let (read, write) = (Rc::clone(&get), Rc::clone(&change));
    part.check(
        "Auto-reverse",
        move |editor| Some(read(editor)?.auto_reverse),
        move |editor, value| write(editor, &|effect| effect.auto_reverse = value),
    );
    part.check(
        "Rewind when done playing",
        move |editor| Some(get(editor)?.rewinds),
        move |editor, value| change(editor, &|effect| effect.rewinds = value),
    );
}

/// How what moves, turns or gets another size gets going and comes to its end.
fn add_ease(part: &Form, get: &Rc<impl Fn(&Editor) -> Option<Effect> + 'static>, change: &Rc<Change>) {
    let read = Rc::clone(get);
    let part = part.group(move |editor| read(editor).is_some_and(|effect| effect.can_bounce()));
    type Get = fn(&Effect) -> f64;
    type Set = fn(&mut Effect, f64);
    let parts: [(&'static str, Get, Set); 3] = [
        ("Smooth Start", |effect| effect.acceleration, |effect, part| effect.acceleration = part),
        (
            "Smooth End",
            |effect| effect.deceleration,
            |effect, part| {
                effect.set_bounce(0.0);
                effect.deceleration = part;
            },
        ),
        ("Bounce End", Effect::bounce, Effect::set_bounce),
    ];
    for (name, own, set) in parts {
        let (read, write) = (Rc::clone(get), Rc::clone(change));
        part.number(
            name,
            Number::SECONDS,
            move |editor| read(editor).map(|effect| own(&effect) * effect.duration() / 1_000.0),
            move |editor, seconds| {
                write(editor, &|effect| {
                    let duration = effect.duration().max(1.0);
                    set(effect, (seconds * 1_000.0 / duration).clamp(0.0, 1.0));
                });
            },
        );
    }
}

/// The sound of an effect: one that comes with the application, or a file.
fn add_sound(part: &Form, chosen: &Rc<Cell<Option<usize>>>, owner: &Owner) {
    let index = Rc::clone(chosen);
    let sound_of = move |editor: &Editor| editor.timing().all().nth(index.get()?).map(|effect| effect.sound.clone());
    let mut names = vec!["[No Sound]", "[Stop Previous Sound]"];
    names.extend(SOUNDS.iter().map(|sound| sound.name));
    let (read, index) = (sound_of.clone(), Rc::clone(chosen));
    part.choice(
        "Sound",
        &names,
        move |editor| match read(editor)? {
            None => Some(0),
            Some(TransitionSound::Stop) => Some(1),
            Some(TransitionSound::Play { name, .. }) => {
                let title = sound_title(&name);
                SOUNDS.iter().position(|sound| sound.name == title).map(|at| at + 2)
            }
        },
        move |editor, choice| {
            let Some(index) = index.get() else { return };
            let sound = match choice {
                0 => SoundChoice::None,
                1 => SoundChoice::StopPrevious,
                _ => SoundChoice::BuiltIn(SOUNDS[(choice - 2).min(SOUNDS.len() - 1)].name),
            };
            editor.set_effect_sound(index, &sound);
        },
    );
    let (owner, index) = (Rc::clone(owner), Rc::clone(chosen));
    let other = button("Other Sound…", move || {
        let editor = owner.borrow().as_ref().and_then(WeakRef::upgrade);
        if let (Some(editor), Some(index)) = (editor, index.get()) {
            editor.choose_sound(move |editor, sound| editor.set_effect_sound(index, &sound));
        }
    });
    part.add(other);
    // The name of a file is in no list.
    let name = label("");
    part.add(name.clone());
    part.on_update(move |editor| {
        let own = match sound_of(editor).flatten() {
            Some(TransitionSound::Play { name, .. }) => Some(sound_title(&name)),
            _ => None,
        };
        let own = own.filter(|own| SOUNDS.iter().all(|sound| sound.name != *own));
        name.set_is_visible(own.is_some());
        name.set_text(own.as_deref());
    });
}
