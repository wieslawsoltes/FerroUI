//! What the editor does with slicers: inserting them, their settings, and the tables they filter.

use super::dialogs::Question;
use super::SpreadsheetEditor;
use crate::forms::{is_on, text_of, Form};
use crate::grid::SpreadsheetGrid;
use ferroui_openxml::units::{emu_to_pixels, EMU_PER_INCH};
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, DrawingContent};
use ferroui_spreadsheet_core::edit::SlicerTarget;
use ferroui_spreadsheet_core::pivot::PivotCache;
use ferroui_spreadsheet_core::slicer::{CrossFilter, Slicer, SlicerCache, SlicerSource};
use ferroui_spreadsheet_core::{SheetId, Workbook};
use ferroui_spreadsheet_rendering::anchor_at;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

/// The size of a new slicer, and how far the next one is from it.
const WIDTH: i64 = 2 * EMU_PER_INCH;
const HEIGHT: i64 = 2_524_125;
const STEP: f64 = 28.0;

/// What the commands for slicers say of the selected one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlicerStatus {
    /// Some of its items are left out.
    pub is_filtered: bool,
    /// A click adds items to the chosen ones.
    pub adds: bool,
    /// It filters pivot tables, and not a table.
    pub is_of_pivot: bool,
    /// The name of its style; `None` for the usual one.
    pub style: Option<Arc<str>>,
}

impl SlicerStatus {
    pub(super) fn of(grid: &SpreadsheetGrid, workbook: &Workbook) -> Option<Self> {
        let (id, slicer) = grid.selected_slicer()?;
        let cache = workbook.slicer_cache(&slicer.cache)?;
        Some(Self {
            is_filtered: grid.painted_slicer(id).is_some_and(|painted| painted.is_filtered()),
            adds: grid.slicer_adds(id),
            is_of_pivot: matches!(cache.source, SlicerSource::Pivot { .. }),
            style: slicer.style.clone(),
        })
    }
}

/// A pivot table, as the lists of connections name it.
type PivotPlace = (SheetId, Arc<str>);

fn title_of(workbook: &Workbook, (sheet, name): &PivotPlace) -> String {
    format!("{name} ({})", workbook.sheet(*sheet).map_or("", |sheet| &*sheet.name))
}

/// The captions of the slicers of a cache.
fn captions(workbook: &Workbook, cache: &SlicerCache) -> String {
    let drawings = workbook.sheets().flat_map(|sheet| sheet.drawings.iter());
    let captions = drawings.filter_map(|drawing| match &drawing.content {
        DrawingContent::Slicer(slicer) if slicer.cache == cache.name => Some(slicer.caption.to_string()),
        _ => None,
    });
    let captions: BTreeSet<String> = captions.collect();
    if captions.is_empty() {
        return cache.source_name.to_string();
    }
    captions.into_iter().collect::<Vec<_>>().join(", ")
}

impl SpreadsheetEditor {
    /// Leaves only some of the items of a slicer, by their places; without one everything is shown.
    pub(super) fn slice(&self, cache: &Arc<str>, items: &[usize]) -> bool {
        let Some(session) = self.session() else { return false };
        let (cache, items, environment) = (cache.clone(), items.to_vec(), session.environment());
        // The slicer stays selected, and not the pivot table that was changed last.
        self.last_pivot.take();
        self.edit_covering("Slicer", move |workbook, covers| workbook.slice(&cache, &items, covers, &environment))
    }

    /// The pivot table or the table of the active cell, with the fields that slicers can be for.
    fn sliceable(&self) -> Option<Vec<(String, SlicerTarget)>> {
        let status = self.status()?;
        if let Some(pivot) = &status.pivot {
            let (table, records) = (pivot.table(), &pivot.cache);
            let usable = |records: &PivotCache, field: usize| records.fields[field].formula.is_none();
            let fields = (0..records.fields.len()).filter(|field| usable(records, *field)).map(|field| {
                let (field, name) = (field as u32, table.name.clone());
                (table.field_name(records, field).to_string(), SlicerTarget::Pivot { sheet: pivot.sheet, name, field })
            });
            return Some(fields.collect());
        }
        let (sheet, table) = (status.sheet, status.table?);
        let columns = table.columns.iter().enumerate();
        let target = |column: usize| SlicerTarget::Table { sheet, table: table.id, column: column as u32 };
        Some(columns.map(|(at, column)| (column.name.to_string(), target(at))).collect())
    }

    /// Asks for the fields that get a slicer each.
    pub fn show_insert_slicers(&self) -> bool {
        let Some(fields) = self.sliceable().filter(|_| !self.is_read_only()) else { return false };
        let names: Vec<&String> = fields.iter().map(|(name, _)| name).collect();
        let form = Form::new();
        let checks = form.checks(&names, |_| false, 320.0);
        self.ask(Question::new("Insert Slicers", form).answer("OK", move |this| {
            let chosen = checks.chosen();
            let targets: Vec<SlicerTarget> = chosen.iter().map(|at| fields[*at as usize].1.clone()).collect();
            targets.is_empty() || this.insert_slicers(&targets)
        }))
    }

    /// Inserts slicers in the middle of what is seen, one beside the other, and selects the last one.
    pub fn insert_slicers(&self, targets: &[SlicerTarget]) -> bool {
        let Some((session, layout)) = self.session().zip(self.grid().layout()) else { return false };
        if self.is_read_only() {
            return false;
        }
        let (Some(columns), Some(rows)) = (layout.columns.last(), layout.rows.last()) else { return false };
        let scale = layout.sheet.scale.pixels();
        let (width, height) = (emu_to_pixels(WIDTH) * scale, emu_to_pixels(HEIGHT) * scale);
        let step = STEP * scale;
        let spread = step * targets.len().saturating_sub(1) as f64;
        let middle =
            |from: i64, length: i64, size: f64| (from as f64 + (length as f64 - size - spread) / 2.0).max(from as f64 + 8.0);
        let (left, top) = (middle(columns.origin, columns.length, width), middle(rows.origin, rows.length, height));
        let like = Anchor::between_cells(AnchorBehavior::Move);
        let sheet = session.active_sheet();
        let made = session.edit("Insert Slicer", None, |workbook| {
            let mut made = Vec::new();
            for (index, target) in targets.iter().enumerate() {
                let by = step * index as f64;
                let area = [left + by, top + by, left + by + width, top + by + height];
                made.push(workbook.insert_slicer(sheet, target, anchor_at(&layout.sheet, &like, area))?);
            }
            Ok(made)
        });
        let Some(made) = made else { return false };
        if let Some(last) = made.last() {
            self.grid().select_drawings(&[*last]);
        }
        self.focus_cells();
        true
    }

    /// Changes the selected slicers.
    pub(crate) fn change_slicers(&self, step: &'static str, change: impl Fn(&mut Slicer)) -> bool {
        self.change_drawings(step, |drawing| {
            if let DrawingContent::Slicer(slicer) = &mut drawing.content {
                change(Arc::make_mut(slicer));
            }
        })
    }

    /// The selected slicer with its filter.
    fn slicer_and_cache(&self) -> Option<(u32, Arc<Slicer>, Arc<SlicerCache>)> {
        let (session, (id, slicer)) = self.session().filter(|_| !self.is_read_only()).zip(self.grid().selected_slicer())?;
        let cache = session.read_workbook(|workbook| workbook.slicer_cache(&slicer.cache).cloned())?;
        Some((id, slicer, cache))
    }

    /// Asks for the name, the header and the order of the selected slicer.
    pub fn show_slicer_settings(&self) -> bool {
        let Some((id, slicer, cache)) = self.slicer_and_cache() else { return false };
        let Some(session) = self.session() else { return false };
        let sheet = session.active_sheet();
        let name = session.read_sheet(|_, sheet| {
            let drawing = sheet.drawings.iter().find(|drawing| drawing.id == id);
            drawing.map(|drawing| drawing.name.to_string()).unwrap_or_default()
        });
        let form = Form::new();
        form.note(&format!("Source Name: {}\nName to use in formulas: {}", cache.source_name, cache.name));
        let name = form.text("Name", &name.unwrap_or_default());
        form.heading("Header");
        let shows_header = form.check("Display header", slicer.shows_header);
        let caption = form.text("Caption", &slicer.caption);
        form.heading("Item Sorting and Filtering");
        let order = form.radio(&["Ascending (A to Z)", "Descending (Z to A)"], usize::from(cache.is_descending));
        let by_lists = form.check("Use Custom Lists when sorting", cache.uses_custom_lists);
        let hides = form.check("Hide items with no data", cache.hides_items_without_data);
        let marks = form.check("Visually indicate items with no data", cache.cross_filter != CrossFilter::None);
        let last = form.check("Show items with no data last", cache.cross_filter == CrossFilter::DataFirst);
        let is_of_pivot = matches!(cache.source, SlicerSource::Pivot { .. });
        let deleted = is_of_pivot.then(|| form.check("Show items deleted from the data source", cache.shows_deleted));
        // What is hidden is neither marked nor sorted.
        let update = {
            let (hides, marks, last) = (hides.downgrade(), marks.downgrade(), last.downgrade());
            move || {
                let (Some(hides), Some(marks), Some(last)) = (hides.upgrade(), marks.upgrade(), last.upgrade()) else {
                    return;
                };
                marks.set_is_enabled(!is_on(&hides));
                last.set_is_enabled(!is_on(&hides) && is_on(&marks));
            }
        };
        update();
        let update = Rc::new(update);
        for check in [&hides, &marks] {
            let update = update.clone();
            check.is_checked_changed(move |_, _| update());
        }
        let first = caption.clone();
        self.ask(Question::new("Slicer Settings", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let (name, caption): (Arc<str>, Arc<str>) = (text_of(&name).trim().into(), text_of(&caption).into());
            if name.is_empty() {
                this.tell("Slicer Settings", "Enter a name for the slicer.");
                return false;
            }
            let (shows_header, is_descending) = (is_on(&shows_header), order.index() == 1);
            let cross_filter = match (is_on(&marks), is_on(&last)) {
                (false, _) => CrossFilter::None,
                (true, true) => CrossFilter::DataFirst,
                (true, false) => CrossFilter::InPlace,
            };
            session
                .edit("Slicer Settings", None, |workbook| {
                    workbook.change_drawings(sheet, &[id], |drawing| {
                        drawing.name.clone_from(&name);
                        if let DrawingContent::Slicer(slicer) = &mut drawing.content {
                            let slicer = Arc::make_mut(slicer);
                            (slicer.caption, slicer.shows_header) = (caption.clone(), shows_header);
                        }
                    })?;
                    workbook.change_slicer_cache(&cache.name, |cache| {
                        cache.is_descending = is_descending;
                        cache.uses_custom_lists = is_on(&by_lists);
                        cache.hides_items_without_data = is_on(&hides);
                        cache.cross_filter = cross_filter;
                        cache.shows_deleted = deleted.as_ref().map_or(cache.shows_deleted, |check| is_on(check));
                    })
                })
                .is_some()
        }))
    }

    /// Asks for the pivot tables that the selected slicer filters.
    pub fn show_slicer_connections(&self) -> bool {
        let Some((_, slicer, cache)) = self.slicer_and_cache() else { return false };
        let Some(session) = self.session() else { return false };
        let (tables, sliced, titles) = session.read_workbook(|workbook| {
            let tables = workbook.sliceable_pivots(&cache.name);
            let titles: Vec<String> = tables.iter().map(|table| title_of(workbook, table)).collect();
            (tables, workbook.sliced_pivots(&cache.name), titles)
        });
        if tables.is_empty() {
            return false;
        }
        let form = Form::new();
        form.note("Select PivotTable reports to connect to this filter");
        let checks = form.checks(&titles, |at| sliced.contains(&tables[at]), 300.0);
        let title = format!("Report Connections ({})", slicer.caption);
        self.ask(Question::new(&title, form).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let chosen: Vec<PivotPlace> = checks.chosen().into_iter().map(|at| tables[at as usize].clone()).collect();
            let (cache, environment) = (cache.name.clone(), session.environment());
            this.last_pivot.take();
            this.edit_covering("Report Connections", move |workbook, covers| {
                workbook.connect_slicer(&cache, &chosen, covers, &environment)
            });
            true
        }))
    }

    /// Asks which slicers filter the pivot table of the active cell.
    pub fn show_pivot_connections(&self) -> bool {
        let Some((session, pivot)) = self.session().zip(self.active_pivot()) else { return false };
        let place: PivotPlace = (pivot.sheet, pivot.table().name.clone());
        let (caches, titles, is_sliced) = session.read_workbook(|workbook| {
            let is_usable = |cache: &&Arc<SlicerCache>| {
                matches!(&cache.source, SlicerSource::Pivot { cache, .. } if *cache == pivot.cache.id)
            };
            let caches: Vec<Arc<SlicerCache>> = workbook.slicer_caches.iter().filter(is_usable).cloned().collect();
            let titles: Vec<String> = caches.iter().map(|cache| captions(workbook, cache)).collect();
            let is_sliced: Vec<bool> =
                caches.iter().map(|cache| workbook.sliced_pivots(&cache.name).contains(&place)).collect();
            (caches, titles, is_sliced)
        });
        if caches.is_empty() {
            self.tell("Filter Connections", "There are no slicers for the data of this PivotTable report.");
            return true;
        }
        let form = Form::new();
        form.note("Select filters to connect to this PivotTable");
        let checks = form.checks(&titles, |at| is_sliced[at], 300.0);
        let title = format!("Filter Connections ({})", place.1);
        self.ask(Question::new(&title, form).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let chosen = checks.chosen();
            let changed: Vec<(Arc<str>, bool)> = (0..caches.len())
                .map(|at| (caches[at].name.clone(), chosen.contains(&(at as u32)), is_sliced[at]))
                .filter(|(_, is_wanted, is_sliced)| is_wanted != is_sliced)
                .map(|(name, is_wanted, _)| (name, is_wanted))
                .collect();
            if changed.is_empty() {
                return true;
            }
            let (place, environment) = (place.clone(), session.environment());
            *this.last_pivot.borrow_mut() = Some(place.clone());
            this.edit_covering("Filter Connections", move |workbook, covers| {
                for (cache, is_wanted) in &changed {
                    let mut tables = workbook.sliced_pivots(cache);
                    tables.retain(|table| *table != place);
                    if *is_wanted {
                        tables.push(place.clone());
                    }
                    workbook.connect_slicer(cache, &tables, covers, &environment)?;
                }
                Ok(())
            });
            true
        }))
    }

    /// Inserts a slicer for a field of the pivot table of the active cell.
    pub(super) fn add_as_slicer(&self, field: u32) -> bool {
        let Some(pivot) = self.active_pivot() else { return false };
        let target = SlicerTarget::Pivot { sheet: pivot.sheet, name: pivot.table().name.clone(), field };
        self.insert_slicers(&[target])
    }

    /// Lets a click on the selected slicer add items to the chosen ones, or not.
    pub(super) fn toggle_slicer_adds(&self) -> bool {
        let grid = self.grid();
        let Some((id, _)) = grid.selected_slicer() else { return false };
        grid.set_slicer_adds(id, !grid.slicer_adds(id));
        true
    }

    pub(super) fn clear_slicer(&self) -> bool {
        let grid = self.grid();
        grid.selected_slicer().is_some_and(|(id, _)| grid.clear_slicer(id))
    }

    /// The columns, and the height and the width of a button of the first selected slicer.
    pub(super) fn slicer_numbers(&self) -> Option<[f64; 3]> {
        let grid = self.grid();
        let painted = grid.selected_drawings().into_iter().find_map(|id| grid.painted_slicer(id))?;
        let size = painted.button_size();
        Some([f64::from(painted.slicer.columns), self.to_shown(size.height), self.to_shown(size.width)])
    }

    pub(super) fn set_slicer_columns(&self, columns: u32) -> bool {
        self.change_slicers("Slicer Columns", |slicer| slicer.columns = columns.clamp(1, Slicer::MOST_COLUMNS))
    }

    pub(super) fn set_slicer_button_height(&self, pixels: f64) -> bool {
        let height = (pixels * 9_525.0).round().max(0.0) as i64;
        self.change_slicers("Slicer Button Height", |slicer| slicer.row_height = height)
    }

    /// Makes the slicers as wide as their buttons need.
    pub(super) fn set_slicer_button_width(&self, pixels: f64) -> bool {
        let grid = self.grid();
        let widths = grid.selected_drawings().into_iter().filter_map(|id| Some((id, grid.painted_slicer(id)?.width_for(pixels))));
        let widths: Vec<(u32, f64)> = widths.collect();
        grid.set_drawing_widths("Slicer Button Width", &widths);
        !widths.is_empty()
    }
}
