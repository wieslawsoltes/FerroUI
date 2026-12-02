use crate::presenters::TableViewCellsPresenter;
use crate::primitives::{TemplateAppliedEventArgs, TemplatedControlImpl, TemplatedControlImplExt};
use crate::{ContentControlImpl, ControlImpl, ListBoxItem, TableViewColumn};
use ferroui_base::collections::FerroList;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use crate::primitives::TemplatedControl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::IBrush;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElementImpl,
    VisualImpl,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const PART_CELLS_PRESENTER: &str = "PART_CellsPresenter";

/// A row container in a [`TableView`](crate::TableView).
#[repr(C)]
pub struct TableViewRow {
    base: ListBoxItem,
    cells_presenter: RefCell<Option<Ref<TableViewCellsPresenter>>>,
    columns: RefCell<Option<FerroList<Ref<TableViewColumn>>>>,
    /// Whether the background is the one the table set (`RowBackground`,
    /// `AlternatingRowBackground`), so that the table clears only its own.
    has_table_background: Cell<bool>,
}

ferro_class!(TableViewRow: ListBoxItem);
ferro_class_info!(TableViewRow {
    new: TableViewRow::new,
    markup: {
        attributes: [TemplatePart("PART_CellsPresenter", type(Ref<TableViewCellsPresenter>))],
    },
});
ferro_impl_classes!(
    TableViewRow: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl,
    ContentControlImpl
);

impl TemplatedControlImpl for TableViewRow {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        Self::parent_on_apply_template(this, e);

        if let Some(cells_presenter) = this.cells_presenter.take() {
            debug_assert!(cells_presenter.row().is_some_and(|row| row.ptr_eq(&this.to_ref())));
            cells_presenter.remove_cells();
            cells_presenter.set_row(None);
        }

        let cells_presenter = e.name_scope().find_as::<TableViewCellsPresenter>(PART_CELLS_PRESENTER);
        *this.cells_presenter.borrow_mut() = cells_presenter.clone();

        if let Some(cells_presenter) = cells_presenter {
            debug_assert!(cells_presenter.row().is_none());
            cells_presenter.set_row(Some(&this.to_ref()));
            cells_presenter.rebuild_cells();
        }
    }
}

impl TableViewRow {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct() -> Self {
        Self {
            base: ListBoxItem::construct(),
            cells_presenter: RefCell::new(None),
            columns: RefCell::new(None),
            has_table_background: Cell::new(false),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// The columns of the table view the row belongs to.
    pub(crate) fn columns(&self) -> Option<FerroList<Ref<TableViewColumn>>> {
        self.columns.borrow().clone()
    }

    pub(crate) fn set_columns(&self, value: Option<FerroList<Ref<TableViewColumn>>>) {
        *self.columns.borrow_mut() = value;
    }

    /// Sets the background the table gives the row, or clears the one it gave.
    pub(crate) fn set_table_background(&self, value: Option<Rc<dyn IBrush>>) {
        match value {
            Some(brush) => {
                self.set_value(TemplatedControl::background_property(), Some(brush));
                self.has_table_background.set(true);
            }
            None if self.has_table_background.replace(false) => {
                self.clear_value(TemplatedControl::background_property());
            }
            None => {}
        }
    }

    fn cells_presenter(&self) -> Option<Ref<TableViewCellsPresenter>> {
        self.cells_presenter.borrow().clone()
    }

    pub(crate) fn clear_cells(&self) {
        if let Some(cells_presenter) = self.cells_presenter() {
            cells_presenter.clear_cells();
        }
    }

    pub(crate) fn invalidate_cells_measure(&self) {
        if let Some(cells_presenter) = self.cells_presenter() {
            cells_presenter.invalidate_measure();
        }
    }

    /// The cells of the row, in the order of the columns.
    pub(crate) fn cells(&self) -> Vec<Ref<crate::TableViewCell>> {
        self.cells_presenter()
            .map(|presenter| presenter.children().snapshot().iter().filter_map(|child| child.cast::<crate::TableViewCell>()).collect())
            .unwrap_or_default()
    }

    pub(crate) fn rebuild_cells(&self) {
        if let Some(cells_presenter) = self.cells_presenter() {
            cells_presenter.rebuild_cells();
        }
    }

    pub(crate) fn refresh_cell(&self, column_index: usize) {
        if let Some(cells_presenter) = self.cells_presenter() {
            cells_presenter.refresh_cell(column_index);
        }
    }
}
