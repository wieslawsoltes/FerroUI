//! `SlideShowTransition` and `SoundEffect`

use crate::place::SheetPlace;
use crate::powerpoint::{failed, only_for};
use crate::{common, host_object, mixed, presentations, slides, Member, PowerPoint, MIXED};
use ferroui_presentation::edit::{sound_title, SoundChoice, SoundFile};
use ferroui_presentation::reveal::{Axis, Reveal, Side};
use ferroui_presentation::show::SOUNDS;
use ferroui_presentation::transition::{Direction, MorphBy, Transition, TransitionKind, TransitionSound};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, Library, Object, Outcome, Value};
use std::rc::Rc;

/// `SlideShowTransition`, of one sheet or of several.
struct SlideShowTransition(Vec<SheetPlace>);
host_object!(SlideShowTransition, "SlideShowTransition");

impl Member for SlideShowTransition {
    fn app(&self) -> &PowerPoint {
        self.0[0].app()
    }

    fn parent(&self) -> Object {
        slides::sheet_object(&self.0[0])
    }
}

/// The object for sheets, of which there must be one at least.
pub(crate) fn object(places: Vec<SheetPlace>) -> Object {
    Object::new(SlideShowTransition(places))
}

const SIDES: [Side; 4] = [Side::Left, Side::Top, Side::Right, Side::Bottom];
const CORNERS: [(bool, bool); 4] = [(true, true), (false, true), (true, false), (false, false)];

/// Each kind with its number of `PpEntryEffect`. Where a number has two names, the usual one comes
/// first.
fn effects() -> Vec<(i32, TransitionKind)> {
    use TransitionKind as Kind;
    let corner = |(is_left, is_top)| Direction::Corner { is_left, is_top };
    let mut all = vec![
        (0, Kind::None),
        (257, Kind::Cut { through_black: false }),
        (258, Kind::Cut { through_black: true }),
        (513, Kind::Random),
        (769, Kind::Reveal(Reveal::Blinds(Axis::Horizontal))),
        (770, Kind::Reveal(Reveal::Blinds(Axis::Vertical))),
        (1025, Kind::Reveal(Reveal::Checkerboard(Axis::Horizontal))),
        (1026, Kind::Reveal(Reveal::Checkerboard(Axis::Vertical))),
        (1537, Kind::Reveal(Reveal::Dissolve)),
        (1793, Kind::Fade { through_black: true }),
        (2305, Kind::Reveal(Reveal::RandomBars(Axis::Horizontal))),
        (2306, Kind::Reveal(Reveal::RandomBars(Axis::Vertical))),
        (3073, Kind::Reveal(Reveal::Box { is_out: true })),
        (3074, Kind::Reveal(Reveal::Box { is_out: false })),
        (3585, Kind::Reveal(Reveal::Barn { line: Axis::Horizontal, is_out: true })),
        (3586, Kind::Reveal(Reveal::Barn { line: Axis::Horizontal, is_out: false })),
        (3587, Kind::Reveal(Reveal::Barn { line: Axis::Vertical, is_out: true })),
        (3588, Kind::Reveal(Reveal::Barn { line: Axis::Vertical, is_out: false })),
        (3845, Kind::Reveal(Reveal::Circle { is_out: true })),
        (3846, Kind::Reveal(Reveal::Diamond { is_out: true })),
        (3847, Kind::Comb(Axis::Horizontal)),
        (3848, Kind::Comb(Axis::Vertical)),
        (3849, Kind::Fade { through_black: false }),
        (3849, Kind::Reveal(Reveal::Fade)),
        (3850, Kind::Newsflash),
        (3851, Kind::Reveal(Reveal::Plus { is_out: true })),
        (3852, Kind::Push(Side::Bottom)),
        (3853, Kind::Push(Side::Left)),
        (3854, Kind::Push(Side::Right)),
        (3855, Kind::Push(Side::Top)),
        (3856, Kind::Reveal(Reveal::Wedge)),
        (3862, Kind::Reveal(Reveal::Wheel { spokes: 1, is_backward: true })),
        (3867, Kind::Ripple(None)),
        (3868, Kind::Ripple(Some(corner((false, true))))),
        (3869, Kind::Ripple(Some(corner((true, true))))),
        (3870, Kind::Ripple(Some(corner((true, false))))),
        (3871, Kind::Ripple(Some(corner((false, false))))),
        (3884, Kind::Doors(Axis::Vertical)),
        (3885, Kind::Doors(Axis::Horizontal)),
        (3886, Kind::Window(Axis::Vertical)),
        (3887, Kind::Window(Axis::Horizontal)),
        (3888, Kind::Warp { is_out: false }),
        (3889, Kind::Warp { is_out: true }),
        (3898, Kind::Honeycomb),
        (3909, Kind::Flash),
        (3938, Kind::Curtains),
        (3941, Kind::Prestige),
        (3942, Kind::Fracture),
        (3943, Kind::Crush),
        (3954, Kind::Morph(MorphBy::Object)),
        (3955, Kind::Morph(MorphBy::Word)),
        (3956, Kind::Morph(MorphBy::Character)),
    ];
    for (at, side) in (0..).zip(SIDES) {
        let prism = |is_content, is_inverted| Kind::Prism { to: side, is_content, is_inverted };
        all.extend([
            (1281 + at, Kind::Cover(Direction::Side(side))),
            (2049 + at, Kind::Uncover(Direction::Side(side))),
            (2817 + at, Kind::Reveal(Reveal::Wipe(side.opposite()))),
            (3863 + at, Kind::Vortex(side)),
            (3872 + at, Kind::Glitter { to: side, is_hexagon: false }),
            (3876 + at, Kind::Glitter { to: side, is_hexagon: true }),
            (3914 + at, prism(false, false)),
            (3918 + at, prism(true, false)),
            (3922 + at, prism(false, true)),
            (3926 + at, prism(true, true)),
            (3930 + at, Kind::Pan(side)),
        ]);
    }
    for (at, (is_left, is_top)) in (0..).zip(CORNERS) {
        let strips = Kind::Reveal(Reveal::Strips { to_left: is_left, to_bottom: !is_top });
        all.extend([
            (1285 + at, Kind::Cover(corner((is_left, is_top)))),
            (2053 + at, Kind::Uncover(corner((is_left, is_top)))),
            (2565 + at, strips),
            (2561 + at, strips),
        ]);
    }
    for (at, spokes) in (0..).zip([1, 2, 3, 4, 8]) {
        all.push((3857 + at, Kind::Reveal(Reveal::Wheel { spokes, is_backward: false })));
    }
    for (at, to_right) in (0..).zip([false, true]) {
        all.extend([
            (3880 + at, Kind::Gallery { to_right }),
            (3882 + at, Kind::Conveyor { to_right }),
            (3894 + at, Kind::SlowReveal { to_right, through_black: false }),
            (3896 + at, Kind::SlowReveal { to_right, through_black: true }),
            (3899 + at, Kind::Ferris { to_right }),
            (3901 + 2 * at, Kind::Switch { to_right }),
            (3905 + 2 * at, Kind::Flip { to_right }),
            (3934 + at, Kind::FallOver { to_right }),
            (3936 + at, Kind::Drape { to_right }),
            (3939 + at, Kind::Wind { to_right }),
            (3944 + at, Kind::PeelOff { to_right }),
            (3946 + at, Kind::PageCurl { is_double: true, to_right }),
            (3948 + at, Kind::PageCurl { is_double: false, to_right }),
            (3950 + at, Kind::Airplane { to_right }),
            (3952 + at, Kind::Origami { to_right }),
        ]);
    }
    // Here the second one is the way out.
    for (at, is_out) in (0..).zip([false, true]) {
        all.extend([
            (3890 + at, Kind::FlyThrough { is_out, has_bounce: false }),
            (3892 + at, Kind::FlyThrough { is_out, has_bounce: true }),
            (3910 + at, Kind::Shred { is_rectangle: false, is_out }),
            (3912 + at, Kind::Shred { is_rectangle: true, is_out }),
        ]);
    }
    all
}

/// The number of `PpEntryEffect` for a transition.
pub(crate) fn number_of(kind: TransitionKind) -> i32 {
    effects().into_iter().find(|effect| effect.1 == kind).map_or(MIXED, |effect| effect.0)
}

/// The transition for a number of `PpEntryEffect`.
pub(crate) fn kind_of(number: i32) -> Option<TransitionKind> {
    effects().into_iter().find(|effect| effect.0 == number).map(|effect| effect.1)
}

impl SlideShowTransition {
    fn all(&self) -> Outcome<Vec<Transition>> {
        self.0.iter().map(|place| Ok(Transition::of_sheet(&*place.get()?))).collect()
    }

    /// What all of them say; `None` where they differ.
    fn common<T: PartialEq>(&self, read: impl Fn(&Transition) -> T) -> Outcome<Option<T>> {
        let mut all = self.all()?.into_iter().map(|own| read(&own));
        let first = all.next();
        Ok(first.filter(|first| all.all(|other| other == *first)))
    }

    fn change(&self, change: impl Fn(&mut Transition)) -> Outcome<()> {
        self.0.iter().try_for_each(|place| {
            place.change(|sheet| {
                let mut own = Transition::of_sheet(sheet);
                change(&mut own);
                own.set_on(sheet);
            })
        })
    }
}

/// `PpTransitionSpeed` with the times that it stands for, in milliseconds.
const SPEEDS: [(i32, f64); 3] = [(3, 500.0), (2, 750.0), (1, 2_000.0)];

fn seconds(time: Option<f64>) -> Value {
    Value::Single(time.map_or(f64::from(MIXED), |time| time / 1_000.0) as f32)
}

/// A time in seconds as milliseconds.
pub(crate) fn time(call: &mut Call<'_>) -> Outcome<f64> {
    let value = call.number(0)?;
    if (0.0..=86_400.0).contains(&value) {
        Ok(value * 1_000.0)
    } else {
        Err(Fault::argument())
    }
}

/// Who has a sound: a transition, an effect, or the action of a shape.
pub(crate) trait SoundOwner {
    fn place(&self) -> &SheetPlace;
    fn parent(&self) -> Object;
    fn sound(&self) -> Outcome<Option<TransitionSound>>;
    fn set_sound(&self, sound: &SoundChoice) -> Outcome<()>;
}

/// `SoundEffect`
pub(crate) struct SoundEffect(pub Rc<dyn SoundOwner>);
host_object!(SoundEffect, "SoundEffect");

impl Member for SoundEffect {
    fn app(&self) -> &PowerPoint {
        self.0.place().app()
    }

    fn parent(&self) -> Object {
        self.0.parent()
    }
}

impl SoundOwner for SlideShowTransition {
    fn place(&self) -> &SheetPlace {
        &self.0[0]
    }

    fn parent(&self) -> Object {
        object(self.0.clone())
    }

    fn sound(&self) -> Outcome<Option<TransitionSound>> {
        Ok(Transition::of_sheet(&*self.0[0].get()?).sound)
    }

    fn set_sound(&self, sound: &SoundChoice) -> Outcome<()> {
        let slides = self.0.iter().map(SheetPlace::slide).collect::<Outcome<Vec<_>>>()?;
        let place = &self.0[0];
        place.deck.edit(|editor| editor.on_slides(&slides, |editor| editor.set_transition_sound(sound))).map(drop)
    }
}

impl SoundEffect {
    fn name(&self) -> Outcome<String> {
        Ok(match self.0.sound()? {
            Some(TransitionSound::Play { name, .. }) => sound_title(&name),
            Some(TransitionSound::Stop) => "[Stop Previous Sound]".into(),
            None => "[No Sound]".into(),
        })
    }
}

/// A sound from a file.
pub(crate) fn sound_of_file(call: &mut Call<'_>) -> Outcome<SoundChoice> {
    let path = call.string(0)?;
    let data = presentations::read_file(call.machine, &path)?;
    if !data.starts_with(b"RIFF") {
        return Err(failed(format_args!("SoundEffect.ImportFromFile : The file {path} is not a sound.")));
    }
    let name = path.rsplit(['/', '\\']).next().unwrap_or("sound.wav").to_owned();
    Ok(SoundChoice::File(SoundFile { data: data.into(), name, content_type: "audio/wav".into() }))
}

fn add_sounds(library: &mut Library) {
    library.class::<SoundEffect>("SoundEffect", |class| {
        common(class);
        class
            .get("Name As String", |_, this| Ok(Value::text(this.name()?)))
            .is_default()
            .set("Name(Value As String)", |call, this| {
                let name = call.string(0)?;
                let known = SOUNDS.iter().find(|sound| sound.name.eq_ignore_ascii_case(&name));
                let known = known.ok_or_else(|| failed("SoundEffect.Name : Invalid sound name."))?;
                this.0.set_sound(&SoundChoice::BuiltIn(known.name))
            })
            .get("Type As PpSoundEffectType", |_, this| {
                Ok(Value::Long(match this.0.sound()? {
                    None => 0,
                    Some(TransitionSound::Stop) => 1,
                    Some(TransitionSound::Play { .. }) => 2,
                }))
            })
            .set("Type(Value As PpSoundEffectType)", |call, this| match call.long(0)? {
                0 => this.0.set_sound(&SoundChoice::None),
                1 => this.0.set_sound(&SoundChoice::StopPrevious),
                _ => Err(Fault::argument()),
            })
            .method("ImportFromFile(FullName As String)", |call, this| this.0.set_sound(&sound_of_file(call)?))
            .method("Play", |_, _| Ok(()));
    });
}

fn add_times(class: &mut ClassBuilder<'_, SlideShowTransition>) {
    class
        .get("AdvanceOnClick As MsoTriState", |_, this| Ok(mixed(this.common(|own| own.on_click)?)))
        .set("AdvanceOnClick(Value As MsoTriState)", |call, this| {
            let is_on = call.flag(0)?;
            this.change(|own| own.on_click = is_on)
        })
        .get("AdvanceOnTime As MsoTriState", |_, this| Ok(mixed(this.common(|own| own.after.is_some())?)))
        .set("AdvanceOnTime(Value As MsoTriState)", |call, this| {
            let is_on = call.flag(0)?;
            this.change(|own| own.after = is_on.then(|| own.after.unwrap_or(0.0)))
        })
        .get("AdvanceTime As Single", |_, this| Ok(seconds(this.common(|own| own.after.unwrap_or(0.0))?)))
        .set("AdvanceTime(Value As Single)", |call, this| {
            let after = time(call)?;
            this.change(|own| own.after = Some(after))
        })
        .get("Duration As Single", |_, this| Ok(seconds(this.common(|own| own.duration)?)))
        .set("Duration(Value As Single)", |call, this| {
            let duration = time(call)?;
            this.change(|own| own.duration = duration)
        })
        .get("Speed As PpTransitionSpeed", |_, this| {
            let speed =
                |own: &Transition| SPEEDS.iter().find(|speed| own.duration <= speed.1).map_or(1, |speed| speed.0);
            Ok(Value::Long(this.common(speed)?.unwrap_or(MIXED)))
        })
        .set("Speed(Value As PpTransitionSpeed)", |call, this| {
            let speed = call.long(0)?;
            let duration = SPEEDS.iter().find(|known| known.0 == speed).ok_or_else(Fault::argument)?.1;
            this.change(|own| own.duration = duration)
        });
}

pub(crate) fn add(library: &mut Library) {
    library.class::<SlideShowTransition>("SlideShowTransition", |class| {
        common(class);
        add_times(class);
        class
            .get("EntryEffect As PpEntryEffect", |_, this| {
                Ok(Value::Long(this.common(|own| number_of(own.kind))?.unwrap_or(MIXED)))
            })
            .set("EntryEffect(Value As PpEntryEffect)", |call, this| {
                let kind = kind_of(call.long(0)?).ok_or_else(Fault::argument)?;
                this.change(|own| {
                    if own.kind != kind {
                        own.kind = kind;
                        own.duration = kind.usual_duration();
                    }
                })
            })
            .get("Hidden As MsoTriState", |_, this| {
                let all = this.0.iter().map(|place| Ok(place.get()?.is_hidden())).collect::<Outcome<Vec<_>>>()?;
                Ok(mixed(Some(all[0]).filter(|first| all.iter().all(|other| other == first))))
            })
            .set("Hidden(Value As MsoTriState)", |call, this| {
                let is_hidden = call.flag(0)?;
                this.0.iter().try_for_each(|place| {
                    place.slide().map_err(|_| only_for("a slide"))?;
                    place.change(|sheet| sheet.set_hidden(is_hidden))
                })
            })
            .get("LoopSoundUntilNext As MsoTriState", |_, this| {
                let loops = |own: &Transition| matches!(own.sound, Some(TransitionSound::Play { is_looped: true, .. }));
                Ok(mixed(this.common(loops)?))
            })
            .set("LoopSoundUntilNext(Value As MsoTriState)", |call, this| {
                let is_on = call.flag(0)?;
                this.change(|own| {
                    if let Some(TransitionSound::Play { is_looped, .. }) = &mut own.sound {
                        *is_looped = is_on;
                    }
                })
            })
            .get("SoundEffect As SoundEffect", |_, this| {
                Ok(Object::new(SoundEffect(Rc::new(SlideShowTransition(this.0.clone())))).into())
            });
    });
    add_sounds(library);
}
