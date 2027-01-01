use crate::primitives::{RangeBase, SelectingItemsControl, TemplatedControlImpl, ToggleButton};
use crate::table_view::{set_presentation_pseudo_classes, CELL_PRESENTATION_PSEUDO_CLASSES};
use crate::{
    ContentControl, ContentControlImpl, Control, ControlImpl, TableView, TableViewColumn, TableViewRow, TextBox, ToolTip,
};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::data::{BindingBase, BindingOperations, CompiledBinding};
use ferroui_base::input::{
    InputElement, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, PointerPressedEventArgs,
};
use ferroui_base::interactivity::{InteractiveImpl, RoutedEventHandlerToken};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, ferro_properties, instantiate, BoxedValue, DirectProperty,
    FerroObject, FerroObjectImpl, FerroProperty, Ref, StyledElement, StyledElementImpl, Visual, VisualImpl,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

ferroui_base::ferro_thread_local! {
    /// The binding of the content of a cell to the item of its row (the
    /// data context of the cell).
    static ROW_BINDING: Rc<CompiledBinding> = CompiledBinding::empty();
}

/// The binding of the content of a cell of `column` to the item of its row.
fn row_binding(column: &TableViewColumn) -> Rc<dyn BindingBase> {
    #[cfg(feature = "language-binding")]
    if let Some(binding) = crate::language_binding::item_binding(column) {
        return binding;
    }
    let _ = column;
    ROW_BINDING.with(Rc::clone)
}

/// Represents a single cell in a [`TableViewRow`](crate::TableViewRow).
#[repr(C)]
pub struct TableViewCell {
    base: ContentControl,
    column: RefCell<Option<Ref<TableViewColumn>>>,
    /// Whether the tool tip is bound to the `CellToolTipBinding` of the column (WinUI).
    has_column_tool_tip: Cell<bool>,
    /// The editor while the cell is edited (WinUI's in-place editing).
    editor: RefCell<Option<CellEditor>>,
}

/// The editor of a cell being edited.
enum CellEditor {
    /// The text box of a text column, with the handler of its lost focus.
    Text(Ref<TextBox>, RoutedEventHandlerToken),
    /// The `CellEditingTemplate` of the column.
    Template,
}

ferro_class!(TableViewCell: ContentControl);
ferro_class_info!(TableViewCell {
    new: TableViewCell::new,
    markup: {
        attributes: [PseudoClasses(":frozen", ":editing", ":noverticalgridlines", ":compact", ":comfortable")],
    },
});
ferro_impl_classes!(
    TableViewCell: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl,
    TemplatedControlImpl,
    ContentControlImpl
);

#[ferroui_base::ferro_override]
impl InputElementImpl for TableViewCell {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);

        let Some(table_view) = this.table_view() else { return };
        // The cell a press lands on is the current cell, the one F2 edits.
        table_view.set_current_cell(this);
        if !e.handled()
            && !this.is_editing()
            && e.click_count() == 2
            && e.get_current_point(Some(this)).properties.is_left_button_pressed
            && table_view.begin_edit_cell(this)
        {
            e.set_handled(true);
        }
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);

        // An open editor owns the keys: Enter commits, Escape cancels, and the rows are not
        // navigated.
        if e.handled() || !this.is_editing() {
            return;
        }
        let Some(table_view) = this.table_view() else { return };
        match e.key {
            Key::Enter => {
                table_view.commit_edit();
                e.set_handled(true);
            }
            Key::Escape => {
                table_view.cancel_edit();
                e.set_handled(true);
            }
            Key::Up | Key::Down | Key::PageUp | Key::PageDown => e.set_handled(true),
            _ => {}
        }
    }
}

ferro_properties! {
    impl TableViewCell {
        /// Defines the `Column` property.
        pub fn column_property() -> DirectProperty<TableViewCell, Option<Ref<TableViewColumn>>> {
            FerroProperty::register_direct::<TableViewCell, _>("Column", |o| o.column(), None, None)
        }
    }
}

impl TableViewCell {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: ContentControl::construct(),
            column: RefCell::new(None),
            has_column_tool_tip: Cell::new(false),
            editor: RefCell::new(None),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Gets the column associated with this cell.
    pub fn column(&self) -> Option<Ref<TableViewColumn>> {
        self.column.borrow().clone()
    }

    pub(crate) fn set_column(&self, value: Option<Ref<TableViewColumn>>) {
        let old_value = self.column();
        if !self.set_and_raise(Self::column_property(), &self.column, value.clone()) {
            return;
        }

        if let Some(old_value) = &old_value {
            // A cell that is recycled or loses its column while it is edited abandons the edit.
            if self.is_editing() {
                if let Some(table_view) = old_value.table_view() {
                    table_view.abandon_edit(self);
                }
                self.remove_editor();
            }
            self.clear_properties();
        }

        if let Some(value) = value {
            self.set_properties(&value);
        }
    }

    fn clear_properties(&self) {
        self.update_presentation_pseudo_classes(None);
        if self.has_column_tool_tip.replace(false) {
            self.clear_value(ToolTip::tip_property());
        }
        self.clear_value(Visual::is_visible_property());
        self.clear_value(Visual::z_index_property());
        self.pseudo_classes().set(":frozen", false);
        self.clear_value(ContentControl::horizontal_content_alignment_property());
        let clear = || {
            self.clear_value(StyledElement::theme_property());
            self.clear_value(ContentControl::content_template_property());
            self.clear_value(ContentControl::content_property());
        };
        #[cfg(feature = "language-binding")]
        crate::language_binding::clear_content(self, clear);
        #[cfg(not(feature = "language-binding"))]
        clear();
    }

    fn set_properties(&self, column: &TableViewColumn) {
        // We don't bind the various properties here.
        // First, it's pretty rare for a column's properties to change after
        // the initial setup.
        // Second, we have additional logic depending on whether a cell
        // template is specified.
        // Instead, values are updated manually via `refresh`.

        self.set_value(Visual::is_visible_property(), column.is_visible());
        // A frozen cell draws above the cells that scroll under it (WinUI's `FrozenEdge`).
        let frozen = column.frozen_edge() != crate::TableViewFrozenEdge::None;
        self.pseudo_classes().set(":frozen", frozen);
        if frozen {
            self.set_value(Visual::z_index_property(), 1);
        } else {
            self.clear_value(Visual::z_index_property());
        }
        self.set_value(ContentControl::horizontal_content_alignment_property(), column.horizontal_content_alignment());

        let give = || {
            self.set_value(StyledElement::theme_property(), column.cell_theme());

            // A cell with a template shows the item of the row.
            let cell_template = column.cell_template();
            let binding = if cell_template.is_some() { None } else { column.binding() };
            self.set_value(ContentControl::content_template_property(), cell_template);
            let content_property = ContentControl::content_property().as_property();
            match binding {
                Some(binding) => self.bind_binding(content_property, &*binding),
                None => self.bind_binding(content_property, &*row_binding(column)),
            };
        };
        #[cfg(feature = "language-binding")]
        {
            use crate::language_binding::Copied;
            let values = [
                (StyledElement::theme_property().as_property(), TableViewColumn::cell_theme_property().as_property()),
                (ContentControl::content_template_property().as_property(), TableViewColumn::cell_template_property().as_property()),
            ];
            crate::language_binding::copy_values(self, &values.map(|(property, from)| Copied::of(property, Some((column, from)))), give);
        }
        #[cfg(not(feature = "language-binding"))]
        give();

        match column.cell_tool_tip_binding() {
            Some(binding) => {
                self.bind_binding(ToolTip::tip_property().as_property(), &*binding);
                self.has_column_tool_tip.set(true);
            }
            None if self.has_column_tool_tip.replace(false) => self.clear_value(ToolTip::tip_property()),
            None => {}
        }

        self.update_presentation_pseudo_classes(column.table_view().as_deref());
    }

    /// Sets the pseudo-classes of the presentation options of `table_view`, the table of the
    /// column (WinUI's `GridLinesVisibility` and `Density`): `:noverticalgridlines`, `:compact`
    /// and `:comfortable`, which the control theme of the cell styles; `None` clears them.
    pub(crate) fn update_presentation_pseudo_classes(&self, table_view: Option<&TableView>) {
        set_presentation_pseudo_classes(self, table_view, &CELL_PRESENTATION_PSEUDO_CLASSES);
    }

    pub(crate) fn refresh(&self) {
        if self.is_editing() {
            return;
        }
        if let Some(column) = self.column() {
            self.set_properties(&column);
        }
    }

    /// The table of the column of the cell.
    pub(crate) fn table_view(&self) -> Option<Ref<TableView>> {
        self.column().and_then(|column| column.table_view())
    }

    /// Gets whether the cell is being edited (WinUI's in-place editing); the cell then has the
    /// pseudo-class `:editing`.
    pub fn is_editing(&self) -> bool {
        self.editor.borrow().is_some()
    }

    /// The row the cell belongs to.
    pub(crate) fn row(&self) -> Option<Ref<TableViewRow>> {
        self.find_ancestor_of_type::<TableViewRow>(false)
    }

    /// Presents the editor of `column` for `item`: the `CellEditingTemplate`, or a text box with
    /// the text of the value, all of it selected so that the first key replaces it.
    pub(crate) fn begin_editor(&self, column: &TableViewColumn, item: &Option<BoxedValue>) {
        let content = ContentControl::content_property();
        let content_template = ContentControl::content_template_property();
        if let Some(template) = column.cell_editing_template() {
            // The template edits the item of the row. The display binding goes with the local
            // value: kept, a change of the item (a commit the item rejects writes it) would put
            // the value back in place of the editor.
            self.clear_local_value_and_binding(content);
            self.set_value(content, item.clone());
            self.set_value(content_template, Some(template));
            *self.editor.borrow_mut() = Some(CellEditor::Template);
        } else {
            let value = column.edit_accessor().and_then(|accessor| accessor.read(item));
            let text = value
                .as_ref()
                .map(|value| ValueTypes::try_to_string(&**value).unwrap_or_else(|| ValueTypes::to_display_string(Some(value))))
                .unwrap_or_default();
            let text_box = TextBox::new();
            text_box.set_text(Some(&text));
            // Moving the focus off the editor commits.
            let weak = self.to_ref().downgrade();
            let token = text_box.add_handler(InputElement::lost_focus_event(), move |_, _| {
                let Some(this) = weak.upgrade() else { return };
                if let Some(table_view) = this.table_view() {
                    table_view.commit_edit_of(&this);
                }
            });
            self.clear_local_value_and_binding(content);
            self.set_value(content_template, None);
            self.set_value(content, Some(Control::boxed(&text_box)));
            text_box.select_all();
            *self.editor.borrow_mut() = Some(CellEditor::Text(text_box.clone(), token));
            text_box.focus();
        }
        self.pseudo_classes().set(":editing", true);
    }

    /// The text of the text box of the editor.
    pub(crate) fn editor_text(&self) -> Option<String> {
        match &*self.editor.borrow() {
            Some(CellEditor::Text(text_box, _)) => Some(text_box.text().unwrap_or_default()),
            _ => None,
        }
    }

    /// Writes the values of the controls of a `CellEditingTemplate` to their sources: the
    /// bindings of their editable properties (the text of a text box, the state of a toggle
    /// button, the selection of a selector, the value of a range) are updated.
    pub(crate) fn update_editor_sources(&self) {
        let properties: [&'static FerroProperty; 5] = [
            TextBox::text_property().as_property(),
            ToggleButton::is_checked_property().as_property(),
            SelectingItemsControl::selected_item_property().as_property(),
            SelectingItemsControl::selected_index_property().as_property(),
            RangeBase::value_property().as_property(),
        ];
        for visual in self.get_visual_descendants() {
            let object: &FerroObject = &visual;
            for property in properties {
                if let Some(expression) = BindingOperations::get_binding_expression_base(object, property) {
                    expression.update_source();
                }
            }
        }
    }

    /// Closes the editor and presents the value again.
    pub(crate) fn end_editor(&self) {
        self.remove_editor();
        if let Some(column) = self.column() {
            self.set_properties(&column);
        }
    }

    fn remove_editor(&self) {
        let editor = self.editor.borrow_mut().take();
        if let Some(CellEditor::Text(text_box, token)) = editor {
            text_box.remove_handler(InputElement::lost_focus_event(), token);
        }
        self.pseudo_classes().set(":editing", false);
    }
}
