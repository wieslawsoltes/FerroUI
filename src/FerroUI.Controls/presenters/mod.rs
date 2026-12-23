//! Presenters: the controls that display the content of templated controls.

mod content_presenter;
mod i_content_presenter_host;

pub use content_presenter::ContentPresenter;
pub use i_content_presenter_host::{as_content_presenter_host, register_content_presenter_host, IContentPresenterHost};

#[cfg(test)]
mod content_presenter_tests_in_template;
#[cfg(test)]
mod content_presenter_tests_layout;
#[cfg(test)]
mod content_presenter_tests_standalone;
#[cfg(test)]
mod content_presenter_tests_unrooted;

mod scroll_content_presenter;
mod scroll_content_presenter_overscroll;
pub use scroll_content_presenter::ScrollContentPresenter;
#[cfg(test)]
mod scroll_content_presenter_tests;
#[cfg(test)]
mod scroll_content_presenter_tests_i_logical_scrollable;
#[cfg(test)]
mod scroll_content_presenter_tests_overscroll;

pub(crate) mod text_presenter;
mod text_presenter_styles;
mod text_presenter_paragraphs;
pub use text_presenter::{TextPresenter, TextPresenterImpl, TextPresenterImplExt, TextPresenterVTable, TextStyleOverrides};
#[cfg(test)]
mod content_presenter_text_tests;
#[cfg(test)]
mod text_presenter_tests;
#[cfg(test)]
mod text_presenter_paragraph_tests;

mod items_presenter;
pub(crate) mod panel_container_generator;

pub use items_presenter::ItemsPresenter;

#[cfg(test)]
mod items_presenter_tests;

mod table_view_cells_presenter;
mod table_view_column_headers_presenter;
pub(crate) mod table_view_layout_helper;

pub use table_view_cells_presenter::TableViewCellsPresenter;
pub use table_view_column_headers_presenter::TableViewColumnHeadersPresenter;

#[cfg(test)]
mod table_view_layout_helper_tests;
