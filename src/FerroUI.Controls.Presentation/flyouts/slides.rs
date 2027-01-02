//! Galleries for slides: layouts, themes, backgrounds and transitions.

use super::gallery::{Choice, Gallery};
use super::sample::{scene_tile, sheet_tile};
use crate::canvas::{brush, pen};
use crate::commands::EditorCommand as C;
use crate::editor::{FormatSection, PresentationEditor};
use crate::show::ShowPreview;
use ferroui_base::media::{DrawingContext, FlowDirection, FontFamily, FormattedText, Typeface};
use ferroui_base::utilities::Locale;
use ferroui_base::{Point, Rect, Size};
use ferroui_controls_office::{DrawTile, Tile, TileLabels};
use ferroui_drawingml::color::{ColorContext, ColorMap, ColorScheme, DrawingColor, SchemeColor, SchemeSlot};
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::theme::FontScheme;
use ferroui_presentation::edit::{BackgroundTone, Editor};
use ferroui_presentation::model::{Design, DesignColors, DesignFonts, Presentation, SheetRef};
use ferroui_presentation::render::{LaidShape, LaidSheet, SlideRenderer};
use ferroui_presentation::transition::{Frame, Transition, TransitionKind};
use std::rc::Rc;

/// The size of the picture of a slide.
const SLIDE: (f64, f64) = (112.0, 66.0);

/// Outlines the placeholders of a layout.
fn outline_placeholders(context: &mut DrawingContext, sheet: &LaidSheet, scale: f64) {
    let pen = pen(0xA080_8080, 1.0 / scale.max(0.001));
    let is_seen = |kind: ferroui_presentation::model::PlaceholderKind| !kind.is_footer();
    for laid in &sheet.shapes {
        if laid.shape.placeholder.as_ref().is_some_and(|placeholder| is_seen(placeholder.kind)) {
            context.draw_rectangle(None, Some(&pen), laid.bounds(), 0.0, 0.0, &Default::default());
        }
    }
}

/// The layouts of all masters. `run` gets the master and the layout.
fn layouts(editor: &Editor, run: impl Fn(&mut Editor, usize, usize) + Clone + 'static) -> Gallery {
    let document = editor.document();
    let renderer = editor.renderer();
    let mut gallery = Gallery::new(SLIDE, 3).labels(TileLabels::Below(20.0));
    for master in 0..document.master_count() {
        let choices = (0..document.layout_count(master)).filter_map(|layout| {
            let name = document.layout(master, layout)?.name.clone();
            let view = SheetRef::Layout(master, layout);
            let copy: Presentation = document.clone();
            let draw = sheet_tile(renderer, move || Some((copy.clone(), view)), outline_placeholders, false);
            let run = run.clone();
            Some(Choice::new(name, draw, move |editor| run(editor, master, layout)))
        });
        let choices = choices.collect();
        let title = document.theme(master).name().to_owned();
        gallery = gallery.part(if title.is_empty() { "Layouts".to_owned() } else { title }, choices);
    }
    gallery
}

pub(super) fn layout_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let (session, current) = (editor.session()?, editor.status()?.layout);
    session.read(|editor| {
        let set = |editor: &mut Editor, master, layout| {
            editor.set_layout(master, layout);
        };
        let before = |master: usize| (0..master).map(|master| editor.document().layout_count(master)).sum::<usize>();
        let selected = current.map(|(master, layout)| before(master) + layout);
        Some(layouts(editor, set).selected(selected).rows(&[C::ResetSlide]))
    })
}

pub(super) fn new_slide_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let add = |editor: &mut Editor, master, layout| {
        editor.new_slide(Some((master, layout)));
    };
    let gallery = editor.session()?.read(|editor| layouts(editor, add));
    Some(gallery.without_preview().rows(&[C::DuplicateSlide, C::SlidesFromOutline]))
}

/// Draws a text that starts at a point.
pub(super) fn write(context: &mut DrawingContext, text: &str, font: &str, size: f64, argb: u32, at: Point) {
    let family = Typeface::from(FontFamily::new(font));
    let brush = Some(brush(argb));
    let text = FormattedText::new(text, Locale::UNKNOWN, FlowDirection::LeftToRight, family, size, brush);
    context.draw_text(&text, at);
}

fn argb(colors: &ColorScheme, slot: SchemeSlot) -> u32 {
    let context = ColorContext { scheme: colors, map: &ColorMap::default(), placeholder: None };
    let color = DrawingColor::scheme(SchemeColor::Slot(slot));
    color.resolve(&context).to_color().to_uint32()
}

const ACCENTS: [SchemeSlot; 6] = [
    SchemeSlot::Accent1,
    SchemeSlot::Accent2,
    SchemeSlot::Accent3,
    SchemeSlot::Accent4,
    SchemeSlot::Accent5,
    SchemeSlot::Accent6,
];

/// The color that titles have on a sheet.
fn title_color(sheet: &LaidSheet) -> u32 {
    let is_title = |laid: &&Rc<LaidShape>| laid.shape.placeholder.as_ref().is_some_and(|it| it.kind.is_title());
    let title = sheet.shapes.iter().find(is_title).and_then(|laid| laid.text.as_ref());
    let own = title.and_then(|text| match &text.layout.paragraphs.first()?.runs.first()?.fill {
        Some(Fill::Solid(color)) => Some(color.clone()),
        _ => None,
    });
    let color = own.unwrap_or_else(|| DrawingColor::scheme(SchemeColor::Text1));
    color.resolve(&sheet.context.theme_context().colors(None)).to_color().to_uint32()
}

/// Draws the letters of the headings and the accents of a theme over its background.
fn theme_picture(context: &mut DrawingContext, sheet: &LaidSheet, _scale: f64) {
    let theme = &sheet.context.theme;
    let (width, height) = (sheet.size.width, sheet.size.height);
    let at = Point::new(width * 0.09, height * 0.22);
    write(context, "Aa", &theme.fonts.major.latin, height * 0.36, title_color(sheet), at);
    for (index, slot) in ACCENTS.into_iter().enumerate() {
        let side = width * 0.075;
        let rect = Rect::new(width * 0.09 + index as f64 * side * 1.15, height * 0.76, side, height * 0.07);
        context.draw_rectangle(Some(&brush(argb(&theme.colors, slot))), None, rect, 0.0, 0.0, &Default::default());
    }
}

/// A tile with the sheet of a presentation, such as its first slide. `make` is called when the tile
/// is first seen.
pub fn slide_tile(
    renderer: &Rc<SlideRenderer>,
    name: impl Into<String>,
    make: impl Fn() -> Option<(Presentation, SheetRef)> + 'static,
) -> Tile {
    Tile { name: name.into(), draw: sheet_tile(renderer, make, |_, _, _| {}, false) }
}

pub(super) fn theme_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let session = editor.session()?;
    session.read(|editor| {
        let renderer = editor.renderer();
        let document = editor.document();
        let (size, master) = (document.slide_size(), editor.master());
        let own: Presentation = document.clone();
        let theme = document.theme(master);
        let picture = sheet_tile(renderer, move || Some((own.clone(), SheetRef::Master(master))), theme_picture, true);
        let current = Choice::new(if theme.name().is_empty() { "This theme" } else { theme.name() }, picture, |_| {});
        let choices = Design::all().iter().map(|design| {
            let make = move || {
                let document = design.build_with_size(size);
                // The layout of a title is what one sees first of a design.
                (document.layout_count(0) > 0).then_some((document, SheetRef::Layout(0, 0)))
            };
            let draw = sheet_tile(renderer, make, theme_picture, true);
            Choice::new(design.name, draw, move |editor: &mut Editor| {
                editor.apply_design(&design.build_with_size(size), false);
            })
        });
        let gallery = Gallery::new(SLIDE, 4)
            .labels(TileLabels::Below(18.0))
            .part("This Presentation", vec![current])
            .part("Designs", choices.collect())
            .selected(Some(0))
            .row("Browse for Themes…", "Open", true, |editor| {
                editor.browse_for_theme();
            })
            .row("Save Current Theme…", "SaveAs", true, |editor| {
                editor.execute(C::SaveTheme);
            });
        Some(gallery)
    })
}

fn color_tile(colors: ColorScheme) -> DrawTile {
    const SLOTS: [SchemeSlot; 4] = [SchemeSlot::Light1, SchemeSlot::Dark1, SchemeSlot::Light2, SchemeSlot::Dark2];
    let all: Vec<u32> = SLOTS.into_iter().chain(ACCENTS).map(|slot| argb(&colors, slot)).collect();
    Rc::new(move |context: &mut DrawingContext, rect: Rect| {
        let width = (rect.width - 6.0) / all.len() as f64;
        for (index, color) in all.iter().enumerate() {
            let part = Rect::new(rect.x + 4.0 + index as f64 * width, rect.y + 5.0, width, rect.height - 10.0);
            context.draw_rectangle(Some(&brush(*color)), None, part, 0.0, 0.0, &Default::default());
        }
        let frame = Rect::new(rect.x + 4.0, rect.y + 5.0, width * all.len() as f64, rect.height - 10.0);
        context.draw_rectangle(None, Some(&pen(0x6080_8080, 1.0)), frame, 0.0, 0.0, &Default::default());
    })
}

pub(super) fn color_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let current = editor.document().theme(editor.master()).colors.clone();
        let all: Vec<ColorScheme> = DesignColors::all().iter().map(DesignColors::scheme).collect();
        let selected = all.iter().position(|scheme| *scheme == current);
        let choices = all.into_iter().map(|scheme| {
            Choice::new(scheme.name.clone(), color_tile(scheme.clone()), move |editor| {
                editor.set_theme_colors(&scheme);
            })
        });
        let gallery = Gallery::new((136.0, 26.0), 1).labels(TileLabels::Beside(96.0));
        Some(gallery.part("", choices.collect()).selected(selected))
    })
}

pub(super) fn font_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let current = editor.document().theme(editor.master()).fonts.clone();
        let all: Vec<FontScheme> = DesignFonts::all().iter().map(DesignFonts::scheme).collect();
        let is_same = |scheme: &FontScheme| {
            (&scheme.major.latin, &scheme.minor.latin) == (&current.major.latin, &current.minor.latin)
        };
        let selected = all.iter().position(is_same);
        let choices = all.into_iter().map(|scheme| {
            let (major, minor) = (scheme.major.latin.clone(), scheme.minor.latin.clone());
            let fonts = if major == minor { major.clone() } else { format!("{major} / {minor}") };
            let name = format!("{}\n{fonts}", scheme.name);
            let draw: DrawTile = Rc::new(move |context: &mut DrawingContext, rect: Rect| {
                let page = rect.inflate(-3.0);
                context.draw_rectangle(Some(&brush(0xFFFF_FFFF)), None, page, 2.0, 2.0, &Default::default());
                write(context, "A", &major, 24.0, 0xFF26_2626, Point::new(page.x + 7.0, page.y + 1.0));
                write(context, "a", &minor, 18.0, 0xFF26_2626, Point::new(page.x + 27.0, page.y + 8.0));
            });
            Choice::new(name, draw, move |editor| {
                editor.set_theme_fonts(&scheme);
            })
        });
        let gallery = Gallery::new((50.0, 42.0), 1).labels(TileLabels::Beside(190.0));
        Some(gallery.part("", choices.collect()).selected(selected))
    })
}

pub(super) fn background_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let session = editor.session()?;
    let gallery = session.read(|editor| {
        let view = match editor.view() {
            view @ (SheetRef::Slide(_) | SheetRef::Layout(..) | SheetRef::Master(_)) => view,
            _ => SheetRef::Master(editor.master()),
        };
        let mut choices = Vec::new();
        for style in 0..3 {
            for tone in BackgroundTone::ALL {
                // A small editor of its own makes the slide for the picture.
                let (renderer, document) = (Rc::clone(editor.renderer()), editor.document().clone());
                let make = move || {
                    let mut editor = Editor::new(Rc::clone(&renderer), document.clone());
                    editor.set_view(view);
                    editor.set_background_style(tone, style, false);
                    Some((editor.document().clone(), view))
                };
                let draw = sheet_tile(editor.renderer(), make, theme_picture, true);
                let name = format!("Style {}", choices.len() + 1);
                choices.push(Choice::new(name, draw, move |editor| {
                    editor.set_background_style(tone, style, false);
                }));
            }
        }
        Gallery::new((92.0, 54.0), 4).part("", choices)
    });
    let format = |editor: &PresentationEditor| {
        if let Some(session) = editor.session() {
            session.edit(|editor| editor.select(ferroui_presentation::edit::Selection::default()));
        }
        editor.show_format(FormatSection::Background);
    };
    Some(gallery.row("Format Background…", "FormatPane", true, format).row(
        "Reset Slide Background",
        "ResetSlide",
        true,
        |editor| {
            if let Some(session) = editor.session() {
                session.edit(|editor| editor.set_background(None, false));
            }
        },
    ))
}

/// The moment of a transition that its picture shows.
fn transition_scene(kind: TransitionKind, size: Size) -> Scene {
    let render = ferroui_base::platform::render_interface();
    let page = |back: u32, front: u32| {
        let rectangle = |rect: Rect, argb: u32| {
            let mut scene = Scene::new();
            scene.geometry(&render.create_rectangle_geometry(rect), Some(brush(argb)), None);
            Rc::new(scene)
        };
        let middle = Rect::new(size.width * 0.28, size.height * 0.3, size.width * 0.44, size.height * 0.4);
        Frame::new(rectangle(Rect::from_size(size), back), rectangle(middle, front))
    };
    let (from, to) = (page(0xFFC9_CED6, 0xFFF4_F5F7), page(0xFF2B_7CD3, 0xFFFF_FFFF));
    match kind {
        TransitionKind::None => Scene::clone(&page(0xFFF0_F1F3, 0xFFF0_F1F3).whole),
        // Nothing moves from one of these to the other, so the picture shows that it fades.
        TransitionKind::Morph(_) => TransitionKind::Fade { through_black: false }.draw(&*render, size, &from, &to, 0.5),
        TransitionKind::Random => {
            TransitionKind::Comb(ferroui_presentation::reveal::Axis::Vertical).draw(&*render, size, &from, &to, 0.5)
        }
        // These are dark in the middle.
        TransitionKind::Shred { .. } | TransitionKind::Honeycomb => kind.draw(&*render, size, &from, &to, 0.2),
        kind => kind.draw(&*render, size, &from, &to, 0.45),
    }
}

fn set_transition(kind: TransitionKind) -> impl Fn(&mut Editor) + 'static {
    move |editor: &mut Editor| {
        editor.change_transition(false, |transition| {
            let new = Transition::new(kind);
            (transition.kind, transition.duration) = (new.kind, new.duration);
        });
    }
}

/// The variants of a transition; those of the kind that a slide has.
fn variants(kind: TransitionKind) -> Option<&'static Vec<TransitionKind>> {
    TransitionKind::all().iter().find(|variants| variants.contains(&kind))
}

fn play_transition(editor: &PresentationEditor) {
    editor.play(ShowPreview::Transition);
}

pub(super) fn transition_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let current = editor.status()?.transition.kind;
    let all = TransitionKind::all();
    let size = Size::new(52.0, 30.0);
    let choices = all.iter().map(|variants| {
        let kind = variants[0];
        Choice::new(kind.name(), scene_tile(move || transition_scene(kind, size), size), set_transition(kind))
    });
    let selected = all.iter().position(|variants| variants.contains(&current));
    let gallery = Gallery::new((70.0, 38.0), 8).labels(TileLabels::Below(18.0)).without_preview();
    Some(gallery.part("", choices.collect()).selected(selected).rows(&[C::TransitionToAll]).after(play_transition))
}

pub(super) fn transition_options(editor: &PresentationEditor) -> Option<Gallery> {
    let current = editor.status()?.transition.kind;
    let all = variants(current).filter(|variants| variants.len() > 1)?;
    let size = Size::new(52.0, 30.0);
    let choices = all.iter().map(|kind| {
        let (kind, name) = (*kind, kind.option_name());
        let duration = move |editor: &mut Editor| {
            editor.change_transition(false, |transition| transition.kind = kind);
        };
        Choice::new(name, scene_tile(move || transition_scene(kind, size), size), duration)
    });
    let selected = all.iter().position(|kind| *kind == current);
    let gallery = Gallery::new((58.0, 36.0), 1).labels(TileLabels::Beside(150.0)).without_preview();
    Some(gallery.part("", choices.collect()).selected(selected).after(play_transition))
}

/// Whether the transition of the slide has more than one variant.
pub(super) fn has_transition_options(kind: TransitionKind) -> bool {
    variants(kind).is_some_and(|variants| variants.len() > 1)
}
