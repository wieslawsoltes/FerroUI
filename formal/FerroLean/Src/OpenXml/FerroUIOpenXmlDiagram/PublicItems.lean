/-!
  # FerroUI.OpenXml.Diagram: the public items of its files

  An inventory: which public types and functions a file has, or which ones it has for its own crate
  when none is public. It says nothing about what they do; the laws about that are in the other files
  of this directory.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXmlDiagram.PublicItems

/-- `drawing.rs`: its 2 public items have different names. -/
theorem drawing_public_items : ([
    "read", "write"] : List String).Nodup := by
  decide

/-- `lib.rs`: its 1 public item has a name. -/
theorem lib_public_items : ([
    "Diagram"] : List String).Nodup := by
  decide

/-- `package.rs`: its 4 public items have different names. -/
theorem package_public_items : ([
    "Diagram::read", "Diagram::add_to", "Diagram::add_picture", "Diagram::update"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `edit/mod.rs`: its 32 public items have different names. -/
theorem edit_mod_public_items : ([
    "OutlineEntry", "NodePlace", "ShapeChange", "DataModel::empty", "Diagram::create", "Diagram::outline",
    "Diagram::set_outline", "Diagram::add_node", "Diagram::delete_node", "Diagram::delete_branch",
    "Diagram::promote", "Diagram::demote", "Diagram::move_up", "Diagram::move_down", "Diagram::text",
    "Diagram::set_text", "Diagram::set_text_body", "Diagram::keep_text_size", "Diagram::set_layout",
    "Diagram::set_layout_definition", "Diagram::set_style", "Diagram::set_colors", "Diagram::is_reversed",
    "Diagram::can_be_reversed", "Diagram::set_reversed", "Diagram::branch_layout", "Diagram::set_branch_layout",
    "Diagram::picture", "Diagram::can_have_picture", "Diagram::set_picture", "Diagram::change_shape",
    "Diagram::reset_shapes"] : List String).Nodup := by
  decide

/-- `edit/rebuild.rs`: its 7 public items have different names. -/
theorem edit_rebuild_public_items : ([
    "LayoutNode::variables", "Diagram::finish", "Diagram::name_definitions", "Diagram::presentation_of",
    "Diagram::root_point", "Diagram::root_variables", "Diagram::set_variable"] : List String).Nodup := by
  decide

/-- `gallery/colors.rs`: its 1 public item has a name. -/
theorem gallery_colors_public_items : ([
    "colors"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `gallery/mod.rs`: its 25 public items have different names. -/
theorem gallery_mod_public_items : ([
    "LayoutCategory", "LayoutCategory::name", "LayoutCategory::type_name", "LayoutKind", "LayoutKind::short_id",
    "LayoutKind::name", "LayoutKind::categories", "LayoutKind::id", "LayoutKind::category",
    "LayoutKind::from_id", "LayoutKind::usual_levels", "LayoutKind::definition", "StyleKind", "StyleKind::name",
    "StyleKind::id", "StyleKind::is_solid", "StyleKind::from_id", "StyleKind::definition", "ColorsKind",
    "ColorsKind::all", "ColorsKind::id", "ColorsKind::from_id", "ColorsKind::accent", "ColorsKind::name",
    "ColorsKind::definition"] : List String).Nodup := by
  decide

/-- `gallery/notation.rs`: its 1 public item has a name. -/
theorem gallery_notation_public_items : ([
    "layout_node"] : List String).Nodup := by
  decide

/-- `gallery/styles.rs`: its 1 public item has a name. -/
theorem gallery_styles_public_items : ([
    "style"] : List String).Nodup := by
  decide

/-- `layout/connector.rs`: its 6 public items have different names. -/
theorem layout_connector_public_items : ([
    "Placed", "Placed::center", "ConnectorShape", "Connector", "Solver::share_distances", "Solver::connector"] : List String).Nodup := by
  decide

/-- `layout/cycle.rs`: its 4 public items have different names. -/
theorem layout_cycle_public_items : ([
    "reach", "Solver::is_round", "Solver::cycle", "Solver::circle"] : List String).Nodup := by
  decide

/-- `layout/hierarchy.rs`: its 2 public items have different names. -/
theorem layout_hierarchy_public_items : ([
    "Solver::hierarchy_root", "Solver::hierarchy_child"] : List String).Nodup := by
  decide

/-- `layout/linear.rs`: its 5 public items have different names. -/
theorem layout_linear_public_items : ([
    "Solver::placed_children", "Solver::line_scale", "Solver::composite", "Solver::linear", "Solver::snake"] : List String).Nodup := by
  decide

/-- `layout/mod.rs`: its 3 public items have different names. -/
theorem layout_mod_public_items : ([
    "ShapeSource", "DiagramLayout", "Diagram::layout"] : List String).Nodup := by
  decide

/-- `layout/output.rs`: its 3 public items have different names. -/
theorem layout_output_public_items : ([
    "LabelPlaces", "label_places", "shapes"] : List String).Nodup := by
  decide

/-- `layout/pyramid.rs`: its 1 public item has a name. -/
theorem layout_pyramid_public_items : ([
    "Solver::pyramid"] : List String).Nodup := by
  decide

set_option maxRecDepth 4000 in
/-- `layout/solve.rs`: its 33 public items have different names. -/
theorem layout_solve_public_items : ([
    "Length2", "Value", "PresentationNode::is_endless", "PresentationNode::custom_scale",
    "PresentationNode::grows", "Solver", "Solver::new", "Solver::node", "Solver::value", "Solver::is_given",
    "Solver::extent", "Solver::set", "Solver::font_group", "Solver::font_sizes", "Solver::insets",
    "Solver::apply", "Solver::apply_behind", "Solver::solve", "Solver::arrange", "Solver::attempt",
    "Solver::saved", "Solver::restore_part", "Solver::restore", "Solver::is_text_turned",
    "Solver::text_quarters", "Solver::text_area", "Solver::quarter_turns", "Solver::geometry",
    "Solver::fit_group", "step_down", "finite", "is_vertical", "alignment"] : List String).Nodup := by
  decide

/-- `layout/text.rs`: its 9 public items have different names. -/
theorem layout_text_public_items : ([
    "FontSizes", "FontSizes::new", "NodeText", "TextRoom", "NodeText::new", "NodeText::is_empty",
    "NodeText::measure", "NodeText::fits", "NodeText::write"] : List String).Nodup := by
  decide

/-- `layout/tree.rs`: its 12 public items have different names. -/
theorem layout_tree_public_items : ([
    "Custom", "PresentationNode", "PresentationNode::kind", "PresentationNode::parameter",
    "PresentationNode::has_visible_shape", "Resolved", "Tree", "Tree::new", "Tree::rules_for",
    "Tree::rule_targets", "Tree::siblings", "is_form"] : List String).Nodup := by
  decide

/-- `model/colors.rs`: its 8 public items have different names. -/
theorem model_colors_public_items : ([
    "ColorList", "LabelColors", "ColorsDefinition", "ColorsDefinition::parse", "ColorsDefinition::read",
    "ColorsDefinition::id", "ColorsDefinition::element", "ColorsDefinition::label"] : List String).Nodup := by
  decide

/-- `model/data.rs`: its 19 public items have different names. -/
theorem model_data_public_items : ([
    "Point", "Point::new", "Point::is_node", "Point::property", "Point::keeps_text_size", "Point::set_property",
    "Connection", "Connection::new", "DataModel", "DataModel::parse", "DataModel::read", "DataModel::write",
    "DataModel::document", "DataModel::document_mut", "DataModel::point", "DataModel::point_mut",
    "DataModel::index", "DataModel::drawing_relationship", "DataModel::set_drawing_relationship"] : List String).Nodup := by
  decide

/-- `model/layout.rs`: its 23 public items have different names. -/
theorem model_layout_public_items : ([
    "AxisStep", "AxisStep::new", "Algorithm", "Algorithm::parameter", "ShapeTemplate", "Target", "Constraint",
    "Rule", "Variables", "Variables::read", "Variables::inherit", "ForEach", "Condition", "Branch", "Choose",
    "LayoutItem", "LayoutNode", "LayoutDefinition", "LayoutDefinition::parse", "LayoutDefinition::read",
    "LayoutDefinition::id", "LayoutDefinition::element", "LayoutDefinition::sample_data"] : List String).Nodup := by
  decide

/-- `model/mod.rs`: its 2 public items have different names. -/
theorem model_mod_public_items : ([
    "Category", "Description"] : List String).Nodup := by
  decide

/-- `model/style.rs`: its 8 public items have different names. -/
theorem model_style_public_items : ([
    "LabelStyle", "StyleDefinition", "StyleDefinition::parse", "StyleDefinition::read", "StyleDefinition::id",
    "StyleDefinition::element", "StyleDefinition::label", "plain"] : List String).Nodup := by
  decide

/-- `model/values.rs`: its 17 public items have different names. -/
theorem model_values_public_items : ([
    "PointKind", "ConnectionKind", "AlgorithmKind", "AxisKind", "ElementKind", "Relationship",
    "ConstraintOperator", "ConstraintOperator::is_plain", "Function", "ConditionOperator", "VariableKind",
    "HierarchyBranch", "ChildOrder", "ConstraintKind", "ParameterKind", "ColorMethod", "HueDirection"] : List String).Nodup := by
  decide

end FerroLean.Src.OpenXml.FerroUIOpenXmlDiagram.PublicItems
