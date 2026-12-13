import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S6bDockAndGridPart2 : List LawEntry := [
  { theoremName := "FerroLean.TreeDataGrid.Root.tdg_selection_mode_three_bit_lattice_laws"
    subsystem   := "TreeDataGrid SelectionMode"
    sourceFile  := "src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/tree_data_grid_selection_mode.rs"
    sourceLines := "L10-L65"
    summary     := "TreeDataGridSelectionMode 3 bits (ROW=1, CELL=2, MULTIPLE=4) are pairwise disjoint and contains forms a reflexive transitive preorder." },
  { theoremName := "FerroLean.TreeDataGrid.Presentation.cell_model_pool_bounded_lru_and_conservation"
    subsystem   := "TreeDataGrid CellModelPool"
    sourceFile  := "src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/presentation/cell_model_pool.rs"
    sourceLines := "L31-L120"
    summary     := "CellModelPool enforces count <= 256 on every add with exact cell conservation new_count + evicted == old_count + 1." },
  { theoremName := "FerroLean.TreeDataGrid.Automation.tdg_checkbox_next_value_period2_and_three_state_cycle"
    subsystem   := "TreeDataGrid CheckBox Peer"
    sourceFile  := "src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/automation/peers/tree_data_grid_check_box_cell_automation_peer.rs"
    sourceLines := "L73-L110"
    summary     := "CheckBox next_value has period 2 on two-state booleans and forms an exact 3-cycle (false -> true -> None -> false) in three-state mode." },
  { theoremName := "FerroLean.TreeDataGrid.Selection.tdg_inclusive_count_nonzero_sign_preserving_abs_succ"
    subsystem   := "TreeDataGrid Cell Selection"
    sourceFile  := "src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/selection/tree_data_grid_cell_selection_interaction.rs"
    sourceLines := "L102-L141"
    summary     := "TreeDataGrid inclusive_count(d) is always non-zero, preserves sign of d, and has |inclusive_count(d)| = |d| + 1." },
  { theoremName := "FerroLean.TreeDataGrid.MarkupTypes.tdg_parse_option_to_result_lift_preserves_value"
    subsystem   := "TreeDataGrid MarkupTypes"
    sourceFile  := "src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/markup_types/columns.rs"
    sourceLines := "L352-L390"
    summary     := "TreeDataGrid markup parsers lift Option<T> to Result<T, E> with is_ok <-> is_some and register 10 distinct declarative types." },
  { theoremName := "FerroLean.TreeDataGrid.Converters.tdg_indent_converter_linear_and_zero_margins"
    subsystem   := "TreeDataGrid IndentConverter"
    sourceFile  := "src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/converters/indent_converter.rs"
    sourceLines := "L25-L49"
    summary     := "IndentConverter maps Some k to Thickness(20*k, 0, 0, 0) linearly and None to (0, 0, 0, 0)." },
  { theoremName := "FerroLean.TreeDataGrid.CoreUtils.sort_helper_midpoint_in_range_and_insertion_complement"
    subsystem   := "TreeDataGrid SortHelper"
    sourceFile  := "src/TreeDataGrid/FerroUI.TreeDataGrid.Core/utils/sort_helper.rs"
    sourceLines := "L12-L80"
    summary     := "SortHelper binary_search midpoint lo + (hi-lo)/2 stays in [lo, hi] overflow-free and miss complement -(lo+1) round-trips uniquely." }
]

end FerroLean.Registry
