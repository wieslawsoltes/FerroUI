//! The galleries and menus for charts: their kinds, elements, layouts, colors and styles.

use super::gallery::{Choice, Gallery};
use crate::canvas::brush;
use crate::commands::EditorCommand as C;
use crate::editor::menus::Entry;
use crate::editor::PresentationEditor;
use ferroui_controls_office::{chart_colors, chart_elements, chart_families, chart_layouts, chart_part_name};
use ferroui_controls_office::{chart_styles, chart_tile, colors_tile, extended_chart_families, sample_chart};
use ferroui_controls_office::{ChartChoice, Tile};
use ferroui_drawingml::color::{DrawingColor, SchemeColor};
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::{ChartFamily, ChartKind, ChartSpace, Defaults, Part, Place, ScatterLines, Stacking};
use ferroui_presentation::edit::Editor;
use ferroui_presentation::render::SlideChart;
use std::rc::Rc;

/// The size of the pictures of kinds, and of those of the chart itself.
const KIND: (f64, f64) = (66.0, 50.0);
const LARGE: (f64, f64) = (116.0, 84.0);

fn change(editor: &mut Editor, name: &'static str, choice: &ChartChoice) -> bool {
    let Some(chart) = editor.laid_chart() else { return false };
    editor.change_selected_chart(name, |markup| choice.apply(&chart.space, markup))
}

/// Every kind of chart as a picture of it.
fn kinds(editor: &Editor, run: fn(&mut Editor, ChartKind)) -> (Gallery, Vec<ChartKind>) {
    let mut gallery = Gallery::new(KIND, 7);
    let mut all = Vec::new();
    for family in chart_families().into_iter().chain(extended_chart_families()) {
        let choice = |kind: ChartKind| {
            let (renderer, context) = (Rc::clone(editor.renderer()), Rc::clone(&editor.laid().context));
            let tile = chart_tile(kind.name(), 3.0, move |size| {
                Some(renderer.draw_chart_sample(&context, &sample_chart(kind, false)?, size))
            });
            Choice::new(tile.name, tile.draw, move |editor: &mut Editor| run(editor, kind))
        };
        gallery = gallery.part(family.name, family.kinds.iter().copied().map(choice).collect());
        all.extend(family.kinds);
    }
    (gallery, all)
}

pub(super) fn insert_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let insert = |editor: &mut Editor, kind: ChartKind| {
        editor.insert_chart(kind);
    };
    let gallery = editor.session()?.read(|editor| kinds(editor, insert)).0.without_preview();
    // The chart has sample data, so the next step is to type one's own.
    Some(gallery.after(|editor| {
        editor.open_chart_data();
    }))
}

pub(super) fn kind_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let set = |editor: &mut Editor, kind: ChartKind| {
        editor.change_selected_chart("Chart Type", |chart| chart.set_kind(kind));
    };
    editor.session()?.read(|editor| {
        let now = editor.chart_kind(editor.selected_chart()?);
        let (gallery, all) = kinds(editor, set);
        Some(gallery.selected(all.iter().position(|kind| Some(*kind) == now)))
    })
}

/// The chart with a choice made, when a tile shows it first.
fn seen(editor: &Editor, chart: &Rc<SlideChart>, choice: &ChartChoice) -> Tile {
    let (renderer, context) = (Rc::clone(editor.renderer()), Rc::clone(&editor.laid().context));
    let (markup, chart, own) =
        (editor.selected_chart().and_then(|id| editor.chart_markup(id)), Rc::clone(chart), choice.clone());
    // The texts are as large as on the slide, in a chart with the form of the tile.
    let scale = (chart.drawing.size.width / LARGE.0).clamp(3.0, 6.0);
    let ground = editor.laid().context.theme_context().resolve(&DrawingColor::scheme(SchemeColor::Background1));
    let ground = brush(ground.to_color().to_uint32());
    let tile = chart_tile(choice.name.clone(), scale, move |size| {
        let mut markup = markup.clone()?;
        own.apply(&chart.space, &mut ChartEditor::new(&mut markup, Place::Slide).ok()?);
        let space = ChartSpace::read(&markup, Defaults::Later).ok()?;
        Some(renderer.draw_chart_sample(&context, &space, size))
    });
    // A chart without a ground is seen on that of the slide.
    let chart = tile.draw;
    Tile::new(tile.name, move |context, area| {
        context.draw_rectangle(Some(&ground), None, area.inflate(-1.0), 2.0, 2.0, &Default::default());
        chart(context, area);
    })
}

fn pictures(
    editor: &PresentationEditor,
    name: &'static str,
    choices: fn(&ChartSpace) -> Vec<ChartChoice>,
) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let chart = editor.laid_chart()?;
        let choice = |choice: ChartChoice| {
            let tile = seen(editor, &chart, &choice);
            Choice::new(tile.name, tile.draw, move |editor: &mut Editor| {
                change(editor, name, &choice);
            })
        };
        let choices: Vec<Choice> = choices(&chart.space).into_iter().map(choice).collect();
        (!choices.is_empty()).then(|| Gallery::new(LARGE, 4).part("", choices))
    })
}

pub(super) fn layout_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    pictures(editor, "Chart Layout", chart_layouts)
}

pub(super) fn style_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    pictures(editor, "Chart Style", chart_styles)
}

pub(super) fn color_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let chart = editor.laid_chart()?;
        let laid = editor.laid();
        let theme = laid.context.theme_context();
        let all = chart_colors(&chart.space);
        let selected = all.iter().position(|(_, choice)| choice.is_on);
        let mut groups = [Vec::new(), Vec::new()];
        for (colors, choice) in all {
            let tile = colors_tile(choice.name.clone(), colors, &|color| theme.resolve(color));
            let is_one = matches!(colors, ferroui_openxml_charts::ChartColors::Shades(_));
            groups[usize::from(is_one)].push(Choice::new(tile.name, tile.draw, move |editor: &mut Editor| {
                change(editor, "Chart Colors", &choice);
            }));
        }
        let [several, one] = groups;
        let gallery = Gallery::new((150.0, 26.0), 1).part("Colorful", several).part("Monochromatic", one);
        Some(gallery.selected(selected))
    })
}

fn entry(name: &'static str, choice: ChartChoice) -> Entry {
    let run = {
        let choice = choice.clone();
        move |this: &PresentationEditor| {
            if let Some(session) = this.session() {
                session.edit(|editor| change(editor, name, &choice));
            }
        }
    };
    Entry::Other(choice.name, choice.is_on, Rc::new(run))
}

/// A menu for each element that the chart can have.
pub(crate) fn elements(editor: &PresentationEditor) -> Vec<Entry> {
    let all = editor.session().and_then(|session| {
        session.read(|editor| Some(chart_elements(&editor.laid_chart()?.space, editor.chart_part())))
    });
    let menu = |element: ferroui_controls_office::ChartElement| {
        let mut entries = Vec::new();
        for choice in element.choices {
            if choice.begins_group {
                entries.push(Entry::Line);
            }
            entries.push(entry(element.name, choice));
        }
        Entry::Menu(element.name, entries)
    };
    all.unwrap_or_default().into_iter().map(menu).collect()
}

/// The parts of the chart, to select one that is hard to hit.
pub(crate) fn parts(editor: &PresentationEditor) -> Vec<Entry> {
    let Some(session) = editor.session() else { return Vec::new() };
    session.read(|editor| {
        let Some(chart) = editor.laid_chart() else { return Vec::new() };
        let now = editor.chart_part().unwrap_or(Part::ChartArea);
        let entry = |part: Part| {
            let run = move |this: &PresentationEditor| {
                if let Some(session) = this.session() {
                    session.edit(|editor| editor.select_chart_part(Some(part).filter(|part| *part != Part::ChartArea)));
                }
            };
            Entry::Other(chart_part_name(&chart.space, part), part == now, Rc::new(run))
        };
        editor.chart_parts().into_iter().map(entry).collect()
    })
}

/// The kinds that one series of a chart can have beside others, and its axes.
pub(crate) fn series_kinds(editor: &PresentationEditor) -> Vec<Entry> {
    const KINDS: [ChartKind; 8] = [
        ChartKind::Column(Stacking::None),
        ChartKind::Column(Stacking::Stacked),
        ChartKind::Line { stacking: Stacking::None, has_markers: false },
        ChartKind::Line { stacking: Stacking::None, has_markers: true },
        ChartKind::Area(Stacking::None),
        ChartKind::Area(Stacking::Stacked),
        ChartKind::Bar(Stacking::None),
        ChartKind::Scatter { lines: ScatterLines::None, has_markers: true },
    ];
    let Some(session) = editor.session() else { return Vec::new() };
    session.read(|editor| {
        let now = editor.chart_series_kind().filter(|(_, kind, _)| kind.can_combine());
        let Some((index, now, is_secondary)) = now else { return Vec::new() };
        let set = |name: &str, is_on: bool, kind: ChartKind, is_secondary: bool| {
            let run = move |this: &PresentationEditor| {
                if let Some(session) = this.session() {
                    session.edit(|editor| editor.set_chart_series_kind(index, kind, is_secondary));
                }
            };
            Entry::Other(name.to_owned(), is_on, Rc::new(run))
        };
        // Only kinds that go up and down are seen together.
        let fits = |kind: &&ChartKind| (kind.family() == ChartFamily::Bar) == (now.family() == ChartFamily::Bar);
        let kinds = KINDS.iter().filter(fits).map(|kind| set(kind.name(), *kind == now, *kind, is_secondary));
        let axis = set("Secondary Axis", is_secondary, now, !is_secondary);
        kinds.chain([Entry::Line, axis]).collect()
    })
}

/// The entries of the context menu of a chart.
pub(crate) fn chart_menu(editor: &PresentationEditor) -> Vec<Entry> {
    let mut menu = Vec::new();
    let status = editor.status().and_then(|status| status.chart);
    if status.is_some_and(|chart| chart.has_title_text) {
        menu.push(C::EditChartTitle.into());
    }
    let series = series_kinds(editor);
    if !series.is_empty() {
        menu.push(Entry::Menu("Series Chart Type", series));
    }
    menu.push(Entry::Menu("Chart Elements", elements(editor)));
    menu.push(Entry::Menu("Select", parts(editor)));
    menu.push(Entry::Line);
    menu.extend([C::EditChartData.into(), C::SwitchRowColumn.into(), Entry::Line]);
    menu
}
