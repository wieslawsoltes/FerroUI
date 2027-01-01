use crate::i_headered::{register_headered, IHeadered};
use crate::primitives::HeaderedContentControl;
use crate::templates::IDataTemplate;
use crate::utils::debug_display::{append_optional_boxed_value, build_base_debug_display};
use crate::table_view_binding_probe::TableViewBindingAccessor;
use crate::table_view_source::TableViewSortKey;
use crate::{AssignedBinding, ContentControl, GridLength, GridUnitType, TableView, TableViewSortCycle, TableViewSortDirection};
use ferroui_base::data::{BindingBase, ReflectionBinding};
use ferroui_base::layout::{HorizontalAlignment, Layoutable};
use ferroui_base::styling::ControlTheme;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, ferro_properties, instantiate, BoxedValue, DirectProperty,
    FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Nullable, Ref, StyledElement, StyledElementImpl,
    StyledProperty, StyledPropertyMetadata, StyledPropertyOptions, Visual, WeakRef,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The edge of a table a column stays at while the rows scroll horizontally (WinUI's
/// `FrozenEdge` of a column, `TableViewFrozenEdge`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum TableViewFrozenEdge {
    /// The column scrolls with the others (the default).
    #[default]
    None = 0,
    /// The column stays at the leading edge, after the other leading columns.
    Leading = 1,
    /// The column stays at the trailing edge, before the other trailing columns.
    Trailing = 2,
}

ferroui_base::ferro_markup_enum!(TableViewFrozenEdge { None, Leading, Trailing }, { namespace: "FerroUI.Controls" });

/// Defines a column in a [`TableView`].
#[repr(C)]
pub struct TableViewColumn {
    base: StyledElement,
    /// The table view the column belongs to. The column does not own it (it
    /// is its logical parent), so the reference is weak.
    table_view: RefCell<Option<WeakRef<TableView>>>,
    actual_width: Cell<f64>,
    can_user_effectively_resize: Cell<bool>,
    can_user_effectively_sort: Cell<bool>,
}

ferro_class!(TableViewColumn: StyledElement);
ferro_class_info!(TableViewColumn {
    new: TableViewColumn::new,
    markup: {
        property_attributes: [
            CellTemplate: [InheritDataTypeFromItems("ItemsSource", AncestorType = type(Ref<TableView>))],
            Binding: [InheritDataTypeFromItems("ItemsSource", AncestorType = type(Ref<TableView>))],
            CellToolTipBinding: [InheritDataTypeFromItems("ItemsSource", AncestorType = type(Ref<TableView>))],
            CellEditingTemplate: [InheritDataTypeFromItems("ItemsSource", AncestorType = type(Ref<TableView>))],
        ],
    },
});
ferro_impl_classes!(TableViewColumn: StyledElementImpl);

#[ferroui_base::ferro_override]
impl FerroObjectImpl for TableViewColumn {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);

        let property = change.property();

        if property == Self::width_property().as_property()
            || property == Self::is_visible_property().as_property()
            || property == Self::min_width_property().as_property()
            || property == Self::max_width_property().as_property()
        {
            if let Some(table_view) = this.table_view() {
                table_view.on_columns_size_changed();
            }
        }

        if property == Self::can_user_resize_property().as_property() {
            this.update_can_user_effectively_resize();
        } else if property == Self::can_sort_property().as_property() {
            this.update_can_user_effectively_sort();
        } else if property == Self::sort_direction_property().as_property() {
            if let Some(table_view) = this.table_view() {
                table_view.refresh_column_headers(&this.to_ref());
            }
        } else if property == Self::frozen_edge_property().as_property() {
            if let Some(table_view) = this.table_view() {
                table_view.refresh_column_headers(&this.to_ref());
                table_view.refresh_column_cells(&this.to_ref());
                table_view.on_columns_size_changed();
            }
        } else {
            if Self::is_header_property(property) {
                if let Some(table_view) = this.table_view() {
                    table_view.refresh_column_headers(&this.to_ref());
                }
            }
            if Self::is_cell_property(property) {
                if let Some(table_view) = this.table_view() {
                    table_view.refresh_column_cells(&this.to_ref());
                }
            }
        }
    }
}

ferro_properties! {
    impl TableViewColumn {
        /// Defines the `IsVisible` property.
        pub fn is_visible_property() -> StyledProperty<bool> {
            Visual::is_visible_property().add_owner::<TableViewColumn>()
        }

        /// Defines the `HeaderTheme` property.
        pub fn header_theme_property() -> StyledProperty<Option<Ref<ControlTheme>>> {
            FerroProperty::register::<TableViewColumn, _>("HeaderTheme", None)
        }

        /// Defines the `HeaderTemplate` property.
        pub fn header_template_property() -> StyledProperty<Option<Rc<dyn IDataTemplate>>> {
            HeaderedContentControl::header_template_property().add_owner::<TableViewColumn>()
        }

        /// Defines the `Header` property.
        pub fn header_property() -> StyledProperty<Option<BoxedValue>> {
            HeaderedContentControl::header_property().add_owner::<TableViewColumn>()
        }

        /// Defines the `Width` property.
        pub fn width_property() -> StyledProperty<GridLength> {
            FerroProperty::register::<TableViewColumn, _>("Width", GridLength::new(1.0, GridUnitType::Star))
        }

        /// Defines the `MinWidth` property.
        pub fn min_width_property() -> StyledProperty<f64> {
            Layoutable::min_width_property().add_owner::<TableViewColumn>()
        }

        /// Defines the `MaxWidth` property.
        pub fn max_width_property() -> StyledProperty<f64> {
            Layoutable::max_width_property().add_owner::<TableViewColumn>()
        }

        /// Defines the `CellTheme` property.
        pub fn cell_theme_property() -> StyledProperty<Option<Ref<ControlTheme>>> {
            FerroProperty::register::<TableViewColumn, _>("CellTheme", None)
        }

        /// Defines the `CellTemplate` property.
        pub fn cell_template_property() -> StyledProperty<Option<Rc<dyn IDataTemplate>>> {
            FerroProperty::register::<TableViewColumn, _>("CellTemplate", None)
        }

        /// Defines the `Binding` property.
        pub fn binding_property() -> StyledProperty<Option<AssignedBinding>> {
            FerroProperty::register_with::<TableViewColumn, _>(
                "Binding",
                StyledPropertyOptions::new(None).assign_binding(true),
            )
        }

        /// Defines the `CanUserResize` property.
        pub fn can_user_resize_property() -> StyledProperty<Option<bool>> {
            FerroProperty::register::<TableViewColumn, _>("CanUserResize", None)
        }

        /// Defines the `CanSort` property (WinUI).
        pub fn can_sort_property() -> StyledProperty<Option<bool>> {
            FerroProperty::register::<TableViewColumn, _>("CanSort", None)
        }

        /// Defines the `SortCycle` property (WinUI).
        pub fn sort_cycle_property() -> StyledProperty<TableViewSortCycle> {
            FerroProperty::register::<TableViewColumn, _>("SortCycle", TableViewSortCycle::AscendingDescendingNone)
        }

        /// Defines the `SortDirection` property (WinUI).
        pub fn sort_direction_property() -> StyledProperty<TableViewSortDirection> {
            FerroProperty::register::<TableViewColumn, _>("SortDirection", TableViewSortDirection::None)
        }

        /// Defines the `SortMemberPath` property (WinUI).
        pub fn sort_member_path_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<TableViewColumn, _>("SortMemberPath", None)
        }

        /// Defines the `FrozenEdge` property (WinUI): the edge the column stays at while the rows
        /// scroll horizontally.
        pub fn frozen_edge_property() -> StyledProperty<TableViewFrozenEdge> {
            FerroProperty::register::<TableViewColumn, _>("FrozenEdge", TableViewFrozenEdge::None)
        }

        /// Defines the `HeaderToolTip` property (WinUI).
        pub fn header_tool_tip_property() -> StyledProperty<Option<BoxedValue>> {
            FerroProperty::register::<TableViewColumn, _>("HeaderToolTip", None)
        }

        /// Defines the `CellToolTipBinding` property (WinUI).
        pub fn cell_tool_tip_binding_property() -> StyledProperty<Option<AssignedBinding>> {
            FerroProperty::register_with::<TableViewColumn, _>(
                "CellToolTipBinding",
                StyledPropertyOptions::new(None).assign_binding(true),
            )
        }

        /// Defines the `IsReadOnly` property (WinUI): a read-only column is not edited.
        pub fn is_read_only_property() -> StyledProperty<bool> {
            FerroProperty::register::<TableViewColumn, _>("IsReadOnly", false)
        }

        /// Defines the `CellEditingTemplate` property (WinUI): the editor of a cell.
        pub fn cell_editing_template_property() -> StyledProperty<Option<Rc<dyn IDataTemplate>>> {
            FerroProperty::register::<TableViewColumn, _>("CellEditingTemplate", None)
        }

        /// Defines the `CanUserEffectivelySort` property (WinUI).
        pub fn can_user_effectively_sort_property() -> DirectProperty<TableViewColumn, bool> {
            FerroProperty::register_direct::<TableViewColumn, _>(
                "CanUserEffectivelySort",
                |o| o.can_user_effectively_sort(),
                None,
                false,
            )
        }

        /// Defines the `HorizontalContentAlignment` property.
        pub fn horizontal_content_alignment_property() -> StyledProperty<HorizontalAlignment> {
            ContentControl::horizontal_content_alignment_property()
                .add_owner_with::<TableViewColumn>(StyledPropertyMetadata::new(Some(HorizontalAlignment::Left)))
        }

        /// Defines the `TableView` property.
        ///
        /// The column does not own its table view: the value is held weakly
        /// and read as a handle.
        pub fn table_view_property() -> DirectProperty<TableViewColumn, Option<Ref<TableView>>> {
            FerroProperty::register_direct::<TableViewColumn, _>("TableView", |o| o.table_view(), None, None)
        }

        /// Defines the `ActualWidth` property.
        pub fn actual_width_property() -> DirectProperty<TableViewColumn, f64> {
            FerroProperty::register_direct::<TableViewColumn, _>("ActualWidth", |o| o.actual_width(), None, 0.0)
        }

        /// Defines the `CanUserEffectivelyResize` property.
        pub fn can_user_effectively_resize_property() -> DirectProperty<TableViewColumn, bool> {
            FerroProperty::register_direct::<TableViewColumn, _>(
                "CanUserEffectivelyResize",
                |o| o.can_user_effectively_resize(),
                None,
                false,
            )
        }
    }
}

impl TableViewColumn {
    fn static_constructor() {
        register_headered::<TableViewColumn>();
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: StyledElement::construct(),
            table_view: RefCell::new(None),
            actual_width: Cell::new(f64::NAN),
            can_user_effectively_resize: Cell::new(false),
            can_user_effectively_sort: Cell::new(false),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Gets or sets whether the column is visible. The default is true.
    pub fn is_visible(&self) -> bool {
        self.get_value(Self::is_visible_property())
    }

    pub fn set_is_visible(&self, value: bool) {
        self.set_value(Self::is_visible_property(), value)
    }

    /// Gets or sets the theme to apply to the header. It must target
    /// [`TableViewColumnHeader`](crate::TableViewColumnHeader).
    pub fn header_theme(&self) -> Option<Ref<ControlTheme>> {
        self.get_value(Self::header_theme_property())
    }

    pub fn set_header_theme(&self, value: impl Into<Nullable<ControlTheme>>) {
        self.set_value(Self::header_theme_property(), value.into().0)
    }

    /// Gets or sets the data template used to display the header.
    pub fn header_template(&self) -> Option<Rc<dyn IDataTemplate>> {
        self.get_value(Self::header_template_property())
    }

    pub fn set_header_template(&self, value: Option<Rc<dyn IDataTemplate>>) {
        self.set_value(Self::header_template_property(), value)
    }

    /// Gets or sets the column header content.
    pub fn header(&self) -> Option<BoxedValue> {
        self.get_value(Self::header_property())
    }

    pub fn set_header(&self, value: Option<BoxedValue>) {
        self.set_value(Self::header_property(), value)
    }

    /// Gets or sets the column width. Supports pixel, star (*) and auto
    /// sizing.
    pub fn width(&self) -> GridLength {
        self.get_value(Self::width_property())
    }

    /// The minimum column width, in device independent pixels. The default is 0. Applies to
    /// pixel, star and auto sizing and to interactive resizing, must be finite and non-negative,
    /// and takes precedence over [`max_width`](Self::max_width) if the limits conflict.
    pub fn min_width(&self) -> f64 {
        self.get_value(Self::min_width_property())
    }

    pub fn set_min_width(&self, value: f64) {
        self.set_value(Self::min_width_property(), value)
    }

    /// The maximum column width, in device independent pixels; infinity by default. Star columns
    /// redistribute space when a column reaches a limit; they can leave unused space if all
    /// maxima are reached, or overflow if their minima exceed the available space.
    pub fn max_width(&self) -> f64 {
        self.get_value(Self::max_width_property())
    }

    pub fn set_max_width(&self, value: f64) {
        self.set_value(Self::max_width_property(), value)
    }

    pub(crate) fn clamp_width(&self, width: f64) -> f64 {
        self.min_width().max(self.max_width().min(width))
    }

    pub fn set_width(&self, value: GridLength) {
        self.set_value(Self::width_property(), value)
    }

    /// Gets or sets the theme to apply to the cells. It must target
    /// [`TableViewCell`](crate::TableViewCell).
    pub fn cell_theme(&self) -> Option<Ref<ControlTheme>> {
        self.get_value(Self::cell_theme_property())
    }

    pub fn set_cell_theme(&self, value: impl Into<Nullable<ControlTheme>>) {
        self.set_value(Self::cell_theme_property(), value.into().0)
    }

    /// Gets or sets the data template used to display cell content. When
    /// set, the whole row data item is passed as the template's data
    /// context.
    ///
    /// This property takes priority over [`binding`](Self::binding).
    pub fn cell_template(&self) -> Option<Rc<dyn IDataTemplate>> {
        self.get_value(Self::cell_template_property())
    }

    pub fn set_cell_template(&self, value: Option<Rc<dyn IDataTemplate>>) {
        self.set_value(Self::cell_template_property(), value)
    }

    /// Gets or sets a binding that retrieves the cell value from the row
    /// data item. Use this for simple property display, such as a binding to
    /// the `Name` property of the items.
    pub fn binding(&self) -> Option<AssignedBinding> {
        self.get_value(Self::binding_property())
    }

    pub fn set_binding(&self, value: Option<AssignedBinding>) {
        self.set_value(Self::binding_property(), value)
    }

    /// Gets or sets whether the column can be resized. Set to `None` to use
    /// the value of [`TableView::can_user_resize_columns`]. The default is
    /// `None`.
    pub fn can_user_resize(&self) -> Option<bool> {
        self.get_value(Self::can_user_resize_property())
    }

    pub fn set_can_user_resize(&self, value: Option<bool>) {
        self.set_value(Self::can_user_resize_property(), value)
    }

    /// Gets or sets whether a click on the header sorts the rows by the column (WinUI's
    /// `CanSort`). Set to `None` to use the value of [`TableView::can_user_sort_columns`]. The
    /// default is `None`.
    pub fn can_sort(&self) -> Option<bool> {
        self.get_value(Self::can_sort_property())
    }

    pub fn set_can_sort(&self, value: Option<bool>) {
        self.set_value(Self::can_sort_property(), value)
    }

    /// Gets or sets the directions a click on the header goes through (WinUI's `SortCycle`).
    pub fn sort_cycle(&self) -> TableViewSortCycle {
        self.get_value(Self::sort_cycle_property())
    }

    pub fn set_sort_cycle(&self, value: TableViewSortCycle) {
        self.set_value(Self::sort_cycle_property(), value)
    }

    /// Gets the direction the rows are sorted by this column in (WinUI's `SortDirection`),
    /// [`None`](TableViewSortDirection::None) when they are not sorted by it. The table sets it
    /// when it sorts; to sort, use [`TableView::sort`].
    pub fn sort_direction(&self) -> TableViewSortDirection {
        self.get_value(Self::sort_direction_property())
    }

    pub fn set_sort_direction(&self, value: TableViewSortDirection) {
        self.set_value(Self::sort_direction_property(), value)
    }

    /// Gets or sets the path of the property of the items the column sorts by (WinUI's
    /// `SortMemberPath`). `None`, the default, sorts by the value of
    /// [`binding`](Self::binding), or by the item itself without a binding.
    pub fn sort_member_path(&self) -> Option<String> {
        self.get_value(Self::sort_member_path_property())
    }

    pub fn set_sort_member_path(&self, value: Option<String>) {
        self.set_value(Self::sort_member_path_property(), value)
    }

    /// Gets or sets the tool tip of the header (WinUI's `HeaderToolTip`).
    pub fn header_tool_tip(&self) -> Option<BoxedValue> {
        self.get_value(Self::header_tool_tip_property())
    }

    pub fn set_header_tool_tip(&self, value: Option<BoxedValue>) {
        self.set_value(Self::header_tool_tip_property(), value)
    }

    /// Gets or sets a binding that selects the tool tip of a cell from the row data item (WinUI's
    /// `CellToolTipBinding`).
    pub fn cell_tool_tip_binding(&self) -> Option<AssignedBinding> {
        self.get_value(Self::cell_tool_tip_binding_property())
    }

    pub fn set_cell_tool_tip_binding(&self, value: Option<AssignedBinding>) {
        self.set_value(Self::cell_tool_tip_binding_property(), value)
    }

    /// Gets whether a click on the header sorts the rows: [`can_sort`](Self::can_sort), or
    /// [`TableView::can_user_sort_columns`] when it is `None`.
    pub fn can_user_effectively_sort(&self) -> bool {
        self.can_user_effectively_sort.get()
    }

    pub(crate) fn update_can_user_effectively_sort(&self) {
        let value = self
            .can_sort()
            .or_else(|| self.table_view().map(|table_view| table_view.can_user_sort_columns()))
            .unwrap_or(false);
        if self.set_and_raise_cell(
            Self::can_user_effectively_sort_property(),
            &self.can_user_effectively_sort,
            value,
        ) {
            if let Some(table_view) = self.table_view() {
                table_view.refresh_column_headers(&self.to_ref());
            }
        }
    }

    /// The value of an item the column sorts by: the property at
    /// [`sort_member_path`](Self::sort_member_path), the value of [`binding`](Self::binding), or
    /// the item itself.
    pub(crate) fn sort_key(&self) -> TableViewSortKey {
        let binding: Option<Rc<dyn BindingBase>> = match self.sort_member_path() {
            Some(path) if !path.is_empty() => Some(ReflectionBinding::new(&path)),
            _ => self.binding().map(|binding| binding.0.clone()),
        };
        match binding {
            Some(binding) => {
                let accessor = TableViewBindingAccessor::new(&*binding);
                Rc::new(move |item: &Option<BoxedValue>| accessor.read(item))
            }
            None => Rc::new(|item: &Option<BoxedValue>| item.clone()),
        }
    }

    /// Gets or sets the horizontal alignment of the content within a cell.
    pub fn horizontal_content_alignment(&self) -> HorizontalAlignment {
        self.get_value(Self::horizontal_content_alignment_property())
    }

    pub fn set_horizontal_content_alignment(&self, value: HorizontalAlignment) {
        self.set_value(Self::horizontal_content_alignment_property(), value)
    }

    /// Gets the [`TableView`] associated with this column.
    pub fn table_view(&self) -> Option<Ref<TableView>> {
        self.table_view.borrow().as_ref().and_then(WeakRef::upgrade)
    }

    pub(crate) fn set_table_view(&self, value: Option<Ref<TableView>>) {
        let old_value = self.table_view();
        if old_value == value {
            return;
        }

        *self.table_view.borrow_mut() = value.as_ref().map(Ref::downgrade);
        self.raise_direct_property_changed(Self::table_view_property(), &old_value, &value);
        self.update_can_user_effectively_resize();
        self.update_can_user_effectively_sort();
    }

    /// Gets the actual width of the column, in device independent pixels.
    /// If the column hasn't yet been measured, returns NaN.
    pub fn actual_width(&self) -> f64 {
        self.actual_width.get()
    }

    pub(crate) fn set_actual_width(&self, value: f64) {
        // A NaN equals a NaN for the change detection of the reference.
        if value.is_nan() && self.actual_width.get().is_nan() {
            return;
        }

        self.set_and_raise_cell(Self::actual_width_property(), &self.actual_width, value);
    }

    /// Gets whether the column can be effectively resized. The value of
    /// this property depends on both [`can_user_resize`](Self::can_user_resize)
    /// and [`TableView::can_user_resize_columns`].
    pub fn can_user_effectively_resize(&self) -> bool {
        self.can_user_effectively_resize.get()
    }

    pub(crate) fn set_can_user_effectively_resize(&self, value: bool) {
        self.set_and_raise_cell(
            Self::can_user_effectively_resize_property(),
            &self.can_user_effectively_resize,
            value,
        );
    }

    /// The edge the column stays at while the rows scroll horizontally.
    pub fn frozen_edge(&self) -> TableViewFrozenEdge {
        self.get_value(Self::frozen_edge_property())
    }

    /// Sets the edge the column stays at while the rows scroll horizontally.
    pub fn set_frozen_edge(&self, value: TableViewFrozenEdge) {
        self.set_value(Self::frozen_edge_property(), value);
    }

    /// Gets or sets whether the cells of the column are not edited (WinUI's `IsReadOnly` of a
    /// column). The default is `false`; the table edits only while its own
    /// [`TableView::is_read_only`] is `false`.
    pub fn is_read_only(&self) -> bool {
        self.get_value(Self::is_read_only_property())
    }

    pub fn set_is_read_only(&self, value: bool) {
        self.set_value(Self::is_read_only_property(), value);
    }

    /// Gets or sets the template of the editor of a cell (WinUI's `CellEditingTemplate`), whose
    /// data context is the item of the row. It replaces the text box of a
    /// [`TableViewTextColumn`](crate::TableViewTextColumn); a column with neither is not edited.
    /// Its bindings should write on commit (`UpdateSourceTrigger=Explicit`): the commit updates
    /// the sources of the bindings of the editable properties of its controls.
    pub fn cell_editing_template(&self) -> Option<Rc<dyn IDataTemplate>> {
        self.get_value(Self::cell_editing_template_property())
    }

    pub fn set_cell_editing_template(&self, value: Option<Rc<dyn IDataTemplate>>) {
        self.set_value(Self::cell_editing_template_property(), value);
    }

    /// Whether the cells of the column can be edited: the column is not read-only and has an
    /// editor, its `CellEditingTemplate` or the text box of a text column with a binding.
    pub(crate) fn is_editable(&self) -> bool {
        !self.is_read_only() && (self.cell_editing_template().is_some() || self.has_text_editor())
    }

    /// Whether the column edits its cells with the built-in text box: a text column with a
    /// binding and no `CellEditingTemplate`.
    pub(crate) fn has_text_editor(&self) -> bool {
        self.cell_editing_template().is_none()
            && self.binding().is_some()
            && self.to_ref().is::<crate::TableViewTextColumn>()
    }

    /// Reads and writes the value the binding of the column selects from an item (the value a
    /// text cell edits).
    pub(crate) fn edit_accessor(&self) -> Option<TableViewBindingAccessor> {
        self.binding().map(|binding| TableViewBindingAccessor::new(&*binding.0))
    }

    /// The name of the property of an item the column edits, for the validation of the item:
    /// [`sort_member_path`](Self::sort_member_path), or the last step of the path of a
    /// reflection binding against the item.
    pub(crate) fn edited_property_name(&self) -> Option<String> {
        if let Some(path) = self.sort_member_path().filter(|path| !path.is_empty()) {
            return Some(path.rsplit('.').next().unwrap_or(&path).to_string());
        }
        let binding = self.binding()?;
        let reflection = binding.0.as_any()?.downcast_ref::<ReflectionBinding>()?;
        let path = reflection.path();
        (!path.is_empty()).then(|| path.rsplit('.').next().unwrap_or(&path).to_string())
    }

    fn is_cell_property(property: &'static FerroProperty) -> bool {
        property == Self::cell_theme_property().as_property()
            || property == Self::cell_template_property().as_property()
            || property == Self::binding_property().as_property()
            || property == Self::horizontal_content_alignment_property().as_property()
            || property == Self::is_visible_property().as_property()
            || property == Self::cell_tool_tip_binding_property().as_property()
    }

    fn is_header_property(property: &'static FerroProperty) -> bool {
        property == Self::header_theme_property().as_property()
            || property == Self::header_template_property().as_property()
            || property == Self::header_property().as_property()
            || property == Self::horizontal_content_alignment_property().as_property()
            || property == Self::is_visible_property().as_property()
            || property == Self::header_tool_tip_property().as_property()
    }

    pub(crate) fn update_can_user_effectively_resize(&self) {
        let value = self
            .can_user_resize()
            .or_else(|| self.table_view().map(|table_view| table_view.can_user_resize_columns()))
            .unwrap_or(true);
        self.set_can_user_effectively_resize(value);
    }

    /// The text that describes the column in diagnostics.
    pub(crate) fn debug_display(&self) -> String {
        let mut builder = String::new();
        self.build_debug_display(&mut builder, true);
        builder
    }

    /// Appends the text that describes the column in diagnostics: the name
    /// of its class, its name and, with the content, its header.
    pub(crate) fn build_debug_display(&self, builder: &mut String, include_content: bool) {
        build_base_debug_display(self, builder);

        if include_content {
            append_optional_boxed_value(builder, "Header", self.header().as_ref(), include_content);
        }
    }
}

impl IHeadered for TableViewColumn {
    fn header(&self) -> Option<BoxedValue> {
        TableViewColumn::header(self)
    }

    fn set_header(&self, value: Option<BoxedValue>) {
        TableViewColumn::set_header(self, value)
    }
}
