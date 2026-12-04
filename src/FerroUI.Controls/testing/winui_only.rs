//! The controls of this crate that only the WinUI theme and the themes derived from it (macOS 26,
//! Material) style (docs/porting/winui-controls.md, section 5.1): the WinUI controls FerroUI ports
//! as controls, whose templates are ported from WinUI into `ferroui-themes-winui` and adapted by
//! the derived themes. The Fluent and the Simple themes have no control theme for them, and their
//! tests check that they have none; the table of section 5.1 lists the same controls
//! (`winui_only_tests`).

use crate::{
    AnnotatedScrollBar, AutoSuggestBox, BreadcrumbBar, BreadcrumbBarItem, ContentDialog, Frame, GridView,
    GridViewHeaderItem, GridViewItem, InfoBadge, InfoBar, ListView, ListViewHeaderItem, ListViewItem, NavigationView,
    NavigationViewItem, NavigationViewItemHeader, NavigationViewItemSeparator, NumberBox, PagerControl,
    PersonPicture, Pivot, PivotHeaderItem, PivotItem, ProgressRing, RadioButtons, RatingControl, RichEditBox,
    ScrollView, SemanticZoom, SwipeControl, TabView, TabViewItem, TabViewListView, TitleBar,
};
use ferroui_base::TypeInfo;

/// The controls only the WinUI theme and the themes derived from it style, each with the reason.
pub const WINUI_ONLY_CONTROLS: &[(&TypeInfo, &str)] = &[
    (InfoBar::TYPE, "WinUI's InfoBar: its template is converted from InfoBar.xaml into the WinUI theme and its derived themes"),
    (InfoBadge::TYPE, "WinUI's InfoBadge: its template is converted from InfoBadge_themeresources.xaml into the WinUI theme and its derived themes"),
    (ProgressRing::TYPE, "WinUI's ProgressRing: its template (arcs for the Lottie player) is in the WinUI-derived themes only"),
    (NumberBox::TYPE, "WinUI's NumberBox: its template is converted from WinUI's NumberBox.xaml into the WinUI theme and its derived themes"),
    (AutoSuggestBox::TYPE, "WinUI's AutoSuggestBox: its template is converted from WinUI's DefaultAutoSuggestBoxStyle into the WinUI theme and its derived themes"),
    (RadioButtons::TYPE, "WinUI's RadioButtons: its template and items panel are converted from WinUI's RadioButtons.xaml into the WinUI theme and its derived themes"),
    (RatingControl::TYPE, "WinUI's RatingControl: its template is converted from WinUI's RatingControl.xaml into the WinUI theme and its derived themes"),
    (PersonPicture::TYPE, "WinUI's PersonPicture: its template is converted from WinUI's PersonPicture.xaml into the WinUI theme and its derived themes"),
    (PagerControl::TYPE, "WinUI's PagerControl: its template is converted from WinUI's PagerControl.xaml into the WinUI theme and its derived themes"),
    (Frame::TYPE, "WinUI's Frame: its template is converted from the Frame style of WinUI's generic.xaml into the WinUI theme and its derived themes"),
    (NavigationView::TYPE, "WinUI's NavigationView: its template is converted from WinUI's NavigationView.xaml into the WinUI theme and its derived themes"),
    (NavigationViewItem::TYPE, "WinUI's NavigationViewItem: its template is converted from NavigationView.xaml with the item presenter styles into the WinUI theme and its derived themes"),
    (NavigationViewItemHeader::TYPE, "WinUI's NavigationViewItemHeader: its template is converted from WinUI's NavigationView.xaml into the WinUI theme and its derived themes"),
    (NavigationViewItemSeparator::TYPE, "WinUI's NavigationViewItemSeparator: its template is converted from WinUI's NavigationView.xaml into the WinUI theme and its derived themes"),
    (RichEditBox::TYPE, "WinUI's RichEditBox: its template is ported from WinUI's RichEditBox_themeresources.xaml into the WinUI theme (docs/porting/winui-rich-text.md, decision D4)"),
    (TitleBar::TYPE, "WinUI's TitleBar: its template is converted from WinUI's TitleBar.xaml into the WinUI theme and its derived themes"),
    (ListView::TYPE, "WinUI's ListView: its template is ported from the ListView style of WinUI's generic.xaml into the WinUI theme and its derived themes"),
    (
        ListViewHeaderItem::TYPE,
        "WinUI's ListViewHeaderItem: its template is ported from generic.xaml into the WinUI-derived themes",
    ),
    (ListViewItem::TYPE, "WinUI's ListViewItem: its implicit theme is DefaultListViewItemStyle of the WinUI theme and its derived themes"),
    (GridView::TYPE, "WinUI's GridView: its template is ported from the GridView style of WinUI's generic.xaml into the WinUI theme and its derived themes"),
    (
        GridViewHeaderItem::TYPE,
        "WinUI's GridViewHeaderItem: its template is ported from generic.xaml into the WinUI-derived themes",
    ),
    (GridViewItem::TYPE, "WinUI's GridViewItem: its template is ported from WinUI's GridViewItem_themeresources.xaml into the WinUI theme and its derived themes"),
    (Pivot::TYPE, "WinUI's Pivot: its template is ported from WinUI's Pivot_themeresources.xaml into the WinUI theme and its derived themes"),
    (PivotItem::TYPE, "WinUI's PivotItem: its template is ported from WinUI's Pivot_themeresources.xaml into the WinUI theme and its derived themes"),
    (PivotHeaderItem::TYPE, "WinUI's PivotHeaderItem: its template is ported from WinUI's Pivot_themeresources.xaml into the WinUI theme and its derived themes"),
    (SwipeControl::TYPE, "WinUI's SwipeControl: its template is converted from WinUI's SwipeControl.xaml into the WinUI theme and its derived themes"),
    (ContentDialog::TYPE, "WinUI's ContentDialog: its template is ported from WinUI's ContentDialog.xaml into the WinUI theme and its derived themes"),
    (TabView::TYPE, "WinUI's TabView: its template is ported from WinUI's TabView.xaml into the WinUI theme"),
    (TabViewItem::TYPE, "WinUI's TabViewItem: its template is ported from WinUI's TabView.xaml into the WinUI theme"),
    (TabViewListView::TYPE, "WinUI's TabViewListView: its template is ported from WinUI's TabView.xaml into the WinUI theme"),
    (ScrollView::TYPE, "WinUI's ScrollView: its template is converted from WinUI's ScrollView.xaml into the WinUI theme and its derived themes"),
    (AnnotatedScrollBar::TYPE, "WinUI's AnnotatedScrollBar: its template is converted from WinUI's AnnotatedScrollBar.xaml into the WinUI theme and its derived themes"),
    (SemanticZoom::TYPE, "WinUI's SemanticZoom: its template is ported from the SemanticZoom style of WinUI's generic.xaml into the WinUI theme and its derived themes"),
    (BreadcrumbBar::TYPE, "WinUI's BreadcrumbBar: its template is converted from WinUI's BreadcrumbBar.xaml into the WinUI theme and its derived themes"),
    (BreadcrumbBarItem::TYPE, "WinUI's BreadcrumbBarItem: its template is converted from WinUI's BreadcrumbBar.xaml into the WinUI theme and its derived themes"),
];

/// Whether only the WinUI theme and the themes derived from it style `control`.
pub fn is_winui_only(control: &TypeInfo) -> bool {
    WINUI_ONLY_CONTROLS.iter().any(|(candidate, _)| std::ptr::eq(*candidate, control))
}

#[cfg(test)]
mod winui_only_tests {
    use super::WINUI_ONLY_CONTROLS;

    /// The table of section 5.1 of docs/porting/winui-controls.md names the same controls.
    #[test]
    fn the_documentation_lists_the_same_controls() {
        let doc = include_str!("../../../docs/porting/winui-controls.md");
        let start = doc.find("<!-- winui-only:begin -->").expect("the begin marker of the table");
        let end = doc.find("<!-- winui-only:end -->").expect("the end marker of the table");
        let documented: Vec<&str> = doc[start..end]
            .lines()
            .filter_map(|line| line.strip_prefix("| `"))
            .filter_map(|line| line.split('`').next())
            .collect();
        let listed: Vec<&str> = WINUI_ONLY_CONTROLS.iter().map(|(control, _)| control.name()).collect();
        assert_eq!(listed, documented);
    }
}
