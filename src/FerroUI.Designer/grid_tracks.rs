use crate::{DesignerSession, NodeId};
use ferroui_base::data::BindingOperations;
use ferroui_base::{FerroObject, FerroProperty, Ref};
use ferroui_controls::{ColumnDefinition, Grid, RowDefinition};
use ferroui_designer_tools::{
    Axis, GridTrackChange, GridTrackLengthEdit, GridTrackPlacement,
    plan_grid_track_change_with_placements, plan_grid_track_lengths,
};
use std::collections::BTreeMap;

impl DesignerSession {
    /// Edit definitions and affected child cells in a single ordinary source transaction.
    pub fn edit_grid_tracks(
        &mut self,
        panel: NodeId,
        axis: Axis,
        change: GridTrackChange,
    ) -> Result<(), String> {
        if let GridTrackChange::Set { index, length } = change {
            return self.edit_grid_track_lengths(
                panel,
                &[GridTrackLengthEdit {
                    axis,
                    index,
                    length,
                }],
            );
        }
        let grid = self.grid_track_owner(panel)?;
        self.ensure_authored_grid_axis(panel, &grid, axis)?;
        let (position, span) = match axis {
            Axis::Vertical => (
                Grid::row_property().as_property(),
                Grid::row_span_property().as_property(),
            ),
            Axis::Horizontal => (
                Grid::column_property().as_property(),
                Grid::column_span_property().as_property(),
            ),
        };
        let mut placements = BTreeMap::new();
        for child in grid.children().snapshot().iter() {
            let id = self
                .preview
                .source_id(child)
                .ok_or("A generated Grid child has no authored layout; edit its source")?;
            if property_bound(child, position) || property_bound(child, span) {
                return Err(
                    "A Grid child has a bound cell or span; edit its source before changing tracks"
                        .into(),
                );
            }
            let (index, span) = match axis {
                Axis::Vertical => (Grid::get_row(child), Grid::get_row_span(child)),
                Axis::Horizontal => (Grid::get_column(child), Grid::get_column_span(child)),
            };
            placements.insert(
                id,
                GridTrackPlacement {
                    index: index.max(0) as usize,
                    span: span.max(1) as usize,
                },
            );
        }
        let edits = plan_grid_track_change_with_placements(
            self.document(),
            panel,
            axis,
            change,
            &placements,
        )
        .map_err(|error| error.to_string())?;
        if !edits.is_empty() {
            self.apply("Edit Grid tracks", edits)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    /// Assign one or more track lengths together without changing child placements.
    pub fn edit_grid_track_lengths(
        &mut self,
        panel: NodeId,
        tracks: &[GridTrackLengthEdit],
    ) -> Result<(), String> {
        let grid = self.grid_track_owner(panel)?;
        let edits = plan_grid_track_lengths(self.document(), panel, tracks)
            .map_err(|error| error.to_string())?;
        for axis in [Axis::Vertical, Axis::Horizontal] {
            if tracks.iter().any(|track| track.axis == axis) {
                self.ensure_authored_grid_axis(panel, &grid, axis)?;
            }
        }
        for track in tracks {
            if grid_track_length_bound(&grid, track.axis, track.index) {
                return Err("A selected Grid track length is bound; edit its source".into());
            }
        }
        self.apply_grid_source("Edit Grid track lengths", edits)
    }

    pub(crate) fn grid_track_owner(&self, panel: NodeId) -> Result<Ref<Grid>, String> {
        self.ensure_writable().map_err(|error| error.to_string())?;
        if !self.can_manipulate() {
            return Err("Grid editing requires a successful current preview".into());
        }
        self.ensure_layer_manipulable(panel)?;
        self.preview
            .visual(panel)
            .and_then(|visual| visual.cast::<Grid>())
            .filter(|grid| !grid.is_items_host())
            .ok_or_else(|| "Select an authored Grid with a live preview".into())
    }

    pub(crate) fn ensure_authored_grid_axis(
        &self,
        panel: NodeId,
        grid: &Grid,
        axis: Axis,
    ) -> Result<(), String> {
        let (collection, count) = match axis {
            Axis::Vertical => ("RowDefinitions", grid.row_definitions().count()),
            Axis::Horizontal => ("ColumnDefinitions", grid.column_definitions().count()),
        };
        let node = self
            .document()
            .ast()
            .node(panel)
            .ok_or("The Grid no longer exists")?;
        let authored = node
            .attributes
            .iter()
            .any(|attribute| attribute.name.rsplit(':').next() == Some(collection))
            || node
                .children
                .iter()
                .filter_map(|id| self.document().ast().node(*id))
                .any(|child| child.local_name().ends_with(&format!(".{collection}")));
        if !authored && count > 0 {
            return Err("Grid definitions come from a style or application factory; edit their source before changing tracks".into());
        }
        Ok(())
    }
}

pub(crate) fn grid_track_length_bound(grid: &Grid, axis: Axis, index: usize) -> bool {
    match axis {
        Axis::Vertical => grid
            .row_definitions()
            .snapshot()
            .get(index)
            .is_some_and(|definition| {
                property_bound(definition, RowDefinition::height_property().as_property())
            }),
        Axis::Horizontal => {
            grid.column_definitions()
                .snapshot()
                .get(index)
                .is_some_and(|definition| {
                    property_bound(definition, ColumnDefinition::width_property().as_property())
                })
        }
    }
}

fn property_bound(target: &FerroObject, property: &'static FerroProperty) -> bool {
    target.has_local_value_binding(property)
        || BindingOperations::get_binding_expression_base(target, property).is_some()
}
