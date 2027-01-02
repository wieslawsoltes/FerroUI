//! The galleries and menus for charts: their kinds, elements, layouts, colors and styles.

use super::gallery::{Choice, Gallery};
use crate::canvas::brush;
use crate::charts::{change_chart, insert_chart};
use crate::menus::Entry;
use crate::panes::WordPane;
use crate::session::WordSession;
use crate::word_editor::WordEditor;
use ferroui_controls_office::{
    chart_colors, chart_elements, chart_families, chart_layouts, chart_part_name, chart_styles,
    chart_tile, colors_tile, extended_chart_families, sample_chart, ChartChoice, ChartElement,
    Tile,
};
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::{
    ChartColors, ChartFamily, ChartKind, ChartSpace, Defaults, Part, Place, ScatterLines, Stacking,
};
use ferroui_word_layout::DocumentChart;
use ferroui_word_model::edit::Editor;
use std::rc::Rc;

/// The size of the pictures of kinds, and of those of the chart itself. A row of them fits into a
/// flyout.
const KIND: (f64, f64) = (61.0, 46.0);
const LARGE: (f64, f64) = (106.0, 78.0);

/// Every kind of chart as a picture of it.
fn kinds(session: &Rc<WordSession>, run: fn(&mut Editor, ChartKind)) -> (Gallery, Vec<ChartKind>) {
    let mut gallery = Gallery::new(KIND, 7);
    let mut all = Vec::new();
    for family in chart_families()
        .into_iter()
        .chain(extended_chart_families())
    {
        let choice = |kind: ChartKind| {
            let session = session.clone();
            let tile = chart_tile(kind.name(), 3.0, move |size| {
                let space = sample_chart(kind, false)?;
                Some(session.layout(|layout, painter| painter.draw_chart(layout, &space, size)))
            });
            Choice::new(tile.name, tile.draw, move |editor| run(editor, kind))
        };
        let choices = family.kinds.iter().copied().map(choice).collect();
        gallery = gallery.part(family.name, choices);
        all.extend(family.kinds);
    }
    (gallery, all)
}

pub(super) fn insert_gallery(session: &Rc<WordSession>) -> Gallery {
    let insert = |editor: &mut Editor, kind: ChartKind| {
        insert_chart(editor, kind);
    };
    let gallery = kinds(session, insert).0.without_preview();
    gallery.after(|editor, _| {
        editor.show_pane(WordPane::ChartData, true);
    })
}

pub(super) fn kind_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    session.selected_chart()?;
    let now = session.chart_kind();
    let set = |editor: &mut Editor, kind: ChartKind| {
        change_chart(editor, |_, chart| chart.set_kind(kind));
    };
    let (gallery, all) = kinds(session, set);
    Some(gallery.selected(all.iter().position(|kind| Some(*kind) == now)))
}

/// The chart with a choice made, when a tile shows it first.
fn seen(session: &Rc<WordSession>, chart: &Rc<DocumentChart>, choice: &ChartChoice) -> Tile {
    let (session, chart, choice) = (session.clone(), chart.clone(), choice.clone());
    // The texts are as large as on the page, in a chart with the form of the tile.
    let scale = (chart.drawing.size.width / LARGE.0).clamp(3.0, 6.0);
    let tile = chart_tile(choice.name.clone(), scale, move |size| {
        let mut markup = session.read(|editor| {
            let at = editor.selected_object()?;
            editor.document().chart_at(&at)
        })?;
        choice.apply(
            &chart.space,
            &mut ChartEditor::new(&mut markup, Place::Document).ok()?,
        );
        let space = ChartSpace::read(&markup, Defaults::Later).ok()?;
        Some(session.layout(|layout, painter| painter.draw_chart(layout, &space, size)))
    });
    // A chart without a ground is seen on that of the page.
    let (chart, ground) = (tile.draw, brush(0xFFFF_FFFF));
    Tile::new(tile.name, move |context, area| {
        let paper = area.inflate(-1.0);
        context.draw_rectangle(Some(&ground), None, paper, 2.0, 2.0, &Default::default());
        chart(context, area);
    })
}

fn run(choice: ChartChoice) -> impl Fn(&mut Editor) {
    move |editor| {
        change_chart(editor, |space, chart| choice.apply(space, chart));
    }
}

fn pictures(
    session: &Rc<WordSession>,
    choices: fn(&ChartSpace) -> Vec<ChartChoice>,
) -> Option<Gallery> {
    let chart = session.selected_chart()?;
    let choice = |choice: ChartChoice| {
        let tile = seen(session, &chart, &choice);
        Choice::new(tile.name, tile.draw, run(choice))
    };
    let choices: Vec<Choice> = choices(&chart.space).into_iter().map(choice).collect();
    (!choices.is_empty()).then(|| Gallery::new(LARGE, 4).part("", choices))
}

pub(super) fn layout_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    pictures(session, chart_layouts)
}

pub(super) fn style_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    pictures(session, chart_styles)
}

pub(super) fn color_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    let chart = session.selected_chart()?;
    let all = chart_colors(&chart.space);
    let selected = all.iter().position(|(_, choice)| choice.is_on);
    let theme = crate::colors::Colors::of(session);
    let mut groups = [Vec::new(), Vec::new()];
    for (colors, choice) in all {
        let tile = colors_tile(choice.name.clone(), colors, &|color| theme.rgba(color));
        let is_one = matches!(colors, ChartColors::Shades(_));
        groups[usize::from(is_one)].push(Choice::new(tile.name, tile.draw, run(choice)));
    }
    let [several, one] = groups;
    let gallery = Gallery::new((150.0, 26.0), 1)
        .part("Colorful", several)
        .part("Monochromatic", one);
    Some(gallery.selected(selected))
}

/// An entry that makes a choice for the selected chart.
fn entry(choice: ChartChoice) -> Entry {
    let (name, is_on) = (choice.name.clone(), choice.is_on);
    let act = move |this: &WordEditor| {
        if this.is_read_only() {
            return;
        }
        if let Some(session) = this.session() {
            session.change_chart(|space, chart| choice.apply(space, chart));
        }
        this.canvas().focus();
    };
    Entry::Other(name, is_on, Rc::new(act))
}

/// A menu for each element that the chart can have.
pub(crate) fn elements(session: &WordSession) -> Vec<Entry> {
    let Some(chart) = session.selected_chart() else {
        return Vec::new();
    };
    let menu = |element: ChartElement| {
        let mut entries = Vec::new();
        for choice in element.choices {
            if choice.begins_group {
                entries.push(Entry::Line);
            }
            entries.push(entry(choice));
        }
        Entry::Menu(element.name, entries)
    };
    let all = chart_elements(&chart.space, session.chart_part());
    all.into_iter().map(menu).collect()
}

/// The parts of the chart, to select one that is hard to hit.
pub(crate) fn parts(session: &WordSession) -> Vec<Entry> {
    let Some(chart) = session.selected_chart() else {
        return Vec::new();
    };
    let now = session.chart_part().unwrap_or(Part::ChartArea);
    let entry = |part: Part| {
        let act = move |this: &WordEditor| {
            if let Some(session) = this.session() {
                session.select_chart_part(Some(part));
            }
            this.canvas().focus();
        };
        let name = chart_part_name(&chart.space, part);
        Entry::Other(name, part == now, Rc::new(act))
    };
    session.chart_parts().into_iter().map(entry).collect()
}

/// The kinds that one series of a chart can have beside others, and its axes.
pub(crate) fn series_kinds(session: &WordSession) -> Vec<Entry> {
    const KINDS: [ChartKind; 8] = [
        ChartKind::Column(Stacking::None),
        ChartKind::Column(Stacking::Stacked),
        ChartKind::Line {
            stacking: Stacking::None,
            has_markers: false,
        },
        ChartKind::Line {
            stacking: Stacking::None,
            has_markers: true,
        },
        ChartKind::Area(Stacking::None),
        ChartKind::Area(Stacking::Stacked),
        ChartKind::Bar(Stacking::None),
        ChartKind::Scatter {
            lines: ScatterLines::None,
            has_markers: true,
        },
    ];
    let now = session.chart_series_kind();
    let Some((index, now, is_secondary)) = now.filter(|(_, kind, _)| kind.can_combine()) else {
        return Vec::new();
    };
    let set = |name: &str, is_on: bool, kind: ChartKind, is_secondary: bool| {
        let act = move |this: &WordEditor| {
            if this.is_read_only() {
                return;
            }
            if let Some(session) = this.session() {
                session.set_chart_series_kind(index, kind, is_secondary);
            }
        };
        Entry::Other(name.to_owned(), is_on, Rc::new(act))
    };
    // Only kinds that go the same way are seen together.
    let fits = |kind: &&ChartKind| {
        (kind.family() == ChartFamily::Bar) == (now.family() == ChartFamily::Bar)
    };
    let kinds = KINDS
        .iter()
        .filter(fits)
        .map(|kind| set(kind.name(), *kind == now, *kind, is_secondary));
    let axis = set("Secondary Axis", is_secondary, now, !is_secondary);
    kinds.chain([Entry::Line, axis]).collect()
}
