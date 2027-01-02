//! The look of the small charts in cells.

use super::gallery::{palette, Choice, Gallery};
use super::sample::{CellSamples, Form};
use super::EditorFlyout;
use crate::colors::{from_palette, to_palette};
use crate::editor::menus::Entry;
use crate::editor::SpreadsheetEditor;
use ferroui_base::{IntoRef, Ref};
use ferroui_controls::Control;
use ferroui_controls_office::PaletteColor;
use ferroui_spreadsheet_core::drawing::{Sparkline, SparklineGroup, SparklineKind, SparklineLimit};
use ferroui_spreadsheet_core::style::Color;
use ferroui_spreadsheet_core::{CellRef, CellValue, EditError, RangeRef, SheetId, Workbook};
use std::rc::Rc;
use std::sync::Arc;

/// The group of the first small chart that is selected.
pub(super) fn group_of(editor: &SpreadsheetEditor) -> Option<Arc<SparklineGroup>> {
    let session = editor.session()?;
    let selection = session.selection();
    session.read_sheet(|_, sheet| {
        let is_selected = |sparkline: &&Sparkline| selection.iter().any(|range| range.contains(sparkline.cell));
        sheet.sparklines.iter().find(is_selected).map(|sparkline| sparkline.group.clone())
    })?
}

/// Changes the groups of the selected small charts.
fn change(
    run: impl Fn(&mut SparklineGroup) + 'static,
) -> impl Fn(&mut Workbook, SheetId, &[RangeRef]) -> Result<(), EditError> + 'static {
    move |workbook: &mut Workbook, sheet, ranges: &[RangeRef]| workbook.change_sparklines(sheet, ranges, &run)
}

/// The colors of a style: the line, and the points that are marked.
fn set_style(group: &mut SparklineGroup, (line, points): (Color, Color)) {
    group.color = line;
    (group.negative_color, group.markers_color) = (points, points);
    (group.first_color, group.last_color) = (points, points);
    (group.high_color, group.low_color) = (points, points);
}

/// Six rows of the accents of the theme, each with another tone.
fn styles() -> Vec<(Color, Color)> {
    let accent = |index: u8, tint: f64| Color::theme(4 + index % 6, tint);
    // How dark the line and the points are, and which accent the points have after that of the line.
    let rows = [(-0.5, 0.0, 1), (-0.25, 0.0, 1), (0.0, -0.25, 0), (0.4, -0.5, 0), (-0.5, 0.4, 0), (0.0, 0.0, 3)];
    let row = |(line, points, by): (f64, f64, u8)| (0..6).map(move |index| (accent(index, line), accent(index + by, points)));
    rows.into_iter().flat_map(row).collect()
}

const VALUES: [f64; 7] = [2.0, 5.0, 3.0, -2.0, 4.0, 1.0, 6.0];

pub(super) fn style_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let (session, group) = (editor.session()?, group_of(editor)?);
    let styles = styles();
    let now = styles.iter().position(|(line, points)| (group.color, group.high_color) == (*line, *points));
    let (seen, like) = (styles.clone(), SparklineGroup { dates: None, ..SparklineGroup::clone(&group) });
    let form = Form { size: (64.0, 30.0), columns: 1, rows: 1 };
    let samples = CellSamples::new(&session, form, styles.len(), move |workbook, id, index, range| {
        let Some(sheet) = workbook.sheet_mut(id) else { return };
        // The values are beside the tile.
        let row = range.start.row;
        for (column, value) in VALUES.iter().enumerate() {
            sheet.cells.set_value(CellRef::new(row, 2 + column as u32), &CellValue::Number(*value));
        }
        let mut group = like.clone();
        set_style(&mut group, seen[index]);
        let last = CellRef::new(row, 1 + VALUES.len() as u32);
        // The sample has room for it, so there is nothing that could fail.
        let _ = workbook.set_sparklines(id, range, (id, RangeRef::new(CellRef::new(row, 2), last)), group);
    });
    let choices = styles.into_iter().enumerate().map(|(index, colors)| {
        let name = format!("Sparkline Style {}", index + 1);
        Choice::new(name, samples.tile(index), change(move |group| set_style(group, colors)))
    });
    Some(Gallery::new("Sparkline Style", (68.0, 34.0), 6).part("", choices.collect()).selected(now))
}

fn entry(name: &str, is_on: bool, run: impl Fn(&mut SparklineGroup) + 'static) -> Entry {
    let change = Rc::new(change(run));
    let run = move |editor: &SpreadsheetEditor| {
        let change = Rc::clone(&change);
        editor.edit("Sparkline", false, move |workbook, sheet, ranges| change(workbook, sheet, ranges));
    };
    Entry::Other(name.to_owned(), is_on, Rc::new(run))
}

/// What is marked, and the kinds.
pub(super) fn marker_menu(editor: &SpreadsheetEditor) -> Vec<Entry> {
    let Some(group) = group_of(editor) else { return Vec::new() };
    let kind = |name, kind| entry(name, group.kind == kind, move |group| group.kind = kind);
    let mut entries = vec![
        kind("Line", SparklineKind::Line),
        kind("Column", SparklineKind::Column),
        kind("Win/Loss", SparklineKind::WinLoss),
        Entry::Line,
    ];
    type Mark = (&'static str, fn(&mut SparklineGroup) -> &mut bool);
    let marks: [Mark; 6] = [
        ("High Point", |group| &mut group.show_high),
        ("Low Point", |group| &mut group.show_low),
        ("Negative Points", |group| &mut group.show_negative),
        ("First Point", |group| &mut group.show_first),
        ("Last Point", |group| &mut group.show_last),
        ("Markers", |group| &mut group.show_markers),
    ];
    let mut own = SparklineGroup::clone(&group);
    entries.extend(marks.map(|(name, flag)| {
        let is_on = *flag(&mut own);
        entry(name, is_on, move |group| *flag(group) = !is_on)
    }));
    entries
}

pub(super) fn axis_menu(editor: &SpreadsheetEditor) -> Vec<Entry> {
    let Some(group) = group_of(editor) else { return Vec::new() };
    let (shown, mirrored) = (group.show_axis, group.right_to_left);
    let mut entries = vec![
        entry("Show Axis", shown, move |group| group.show_axis = !shown),
        entry("Plot Data Right-to-Left", mirrored, move |group| group.right_to_left = !mirrored),
    ];
    type Limit = (&'static str, fn(&mut SparklineGroup) -> &mut SparklineLimit);
    let limits: [Limit; 2] = [("Minimum Value", |group| &mut group.minimum), ("Maximum Value", |group| &mut group.maximum)];
    let mut own = SparklineGroup::clone(&group);
    for (name, limit) in limits {
        let now = *limit(&mut own);
        let choice = |name, value: SparklineLimit| entry(name, now == value, move |group| *limit(group) = value);
        let choices =
            [("Automatic for Each Sparkline", SparklineLimit::Individual), ("Same for All Sparklines", SparklineLimit::Group)];
        entries.push(Entry::Line);
        entries.push(Entry::Menu(name, choices.map(|(name, value)| choice(name, value)).into()));
    }
    entries
}

pub(super) fn color_palette(editor: &SpreadsheetEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let group = group_of(editor)?;
    let now = editor.session()?.read_workbook(|workbook| to_palette(group.color, |color| workbook.palette.resolve(color)));
    let run = |color: PaletteColor| change(move |group| group.color = from_palette(color).unwrap_or(Color::Automatic));
    let show = move |color, workbook: &mut Workbook, sheet, ranges: &[RangeRef]| run(color)(workbook, sheet, ranges);
    let pick = move |editor: &SpreadsheetEditor, color| {
        editor.remember_choice(EditorFlyout::SparklineColor, color);
        let run = run(color);
        editor.edit("Sparkline Color", false, move |workbook, sheet, ranges| run(workbook, sheet, ranges));
    };
    Some(palette(editor, None, Some(now), done, show, pick).into_ref())
}
