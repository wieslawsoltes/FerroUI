# WinUI controls: native ports of WinUI 3 controls

This page is the plan and the register of the WinUI 3 controls that FerroUI ports as native controls: controls of WinUI that have no counterpart among the upstream-ported controls of `ferroui-controls`, or whose contract conflicts with the counterpart. It records the decisions, the inventory, the rules that keep the upstream-ported controls unchanged, the templates and fonts, the two navigation models, and the order in which the work lands.

The work comes from pull request #286 (branch `feat/winui-gallery-compat`), which remains a draft reference and is not merged as it is. It lands as a series of small pull requests from `main` (W0 to W11, section 9); #286 is closed when the last of them is merged.

## 1. Source and pin

- **Reference:** [microsoft/microsoft-ui-xaml](https://github.com/microsoft/microsoft-ui-xaml), branch `winui3/main`, commit `7e4b0c2096be402f51cc8f7d203ebf67cff183d0` (MIT), the pin of the WinUI theme (`winui-theme.md`) and of every other WinUI port of the repository. #286 named `a71c42bd`; the sources of all its controls are byte-identical at both commits (`git diff 7e4b0c209 a71c42bd3` over the folders of section 3 is empty), so the change of pin changes no code.
- **Sources per control:** the controls of `controls/dev/<Control>/` (C++ and the `<Control>.xaml` and `<Control>_themeresources.xaml` documents), and for the controls of the framework layer (Frame, Page, SymbolIcon, FontIcon, AutoSuggestBox) `dxaml/xcp/dxaml/lib/<Control>_Partial.cpp` with the templates of `dxaml/xcp/dxaml/themes/generic.xaml`.
- **Gallery:** the sample `samples/WinUIGallery` (W10) ports pages of [microsoft/WinUI-Gallery](https://github.com/microsoft/WinUI-Gallery) at its own pin, `14061eea`, recorded in the sample's `sources.lock.json`.
- **Attribution:** the section "WinUI" of `src/FerroUI.Controls/NOTICE.md` (MIT, Copyright (c) Microsoft Corporation) names the files of each control as it lands, at the pin `7e4b0c2`; the converted templates are covered by `src/FerroUI.Themes.WinUI/NOTICE.md`.

## 2. Decisions (owner, 2026-10-24)

| # | Decision |
|---|---|
| O1 | The controls go into the core crate `ferroui-controls`, the navigation controls included, as #286 has them. Their XAML names are `FerroUI.Controls.*` in the default namespace `https://github.com/ferroui`; the types of navigation are in the namespace `FerroUI.Navigation` (module `ferroui_controls::navigation`). Repeater and Inking remain feature crates (decision D1 of 2026-10-23). |
| O2, O2b | Default templates are XAML control themes, converted from the WinUI documents at the pin with `scripts/winui-theme/convert.py` into the WinUI theme crate `ferroui-themes-winui`. No template is built in Rust, and the theme tests get no allow-list. The Fluent and Simple themes have no templates for these controls for now (section 5). |
| O3 | The behaviour code of #286 is kept for the leaf controls, with method names aligned to the C++ where they map one to one, and its differences are recorded. NavigationView lands with recorded deviations and moves onto ItemsRepeater in the follow-up F1. |
| O4 | The WinUI XAML importer and the `x:Bind` compatibility go into a new crate, `ferroui-markup-xaml-winui`. Only `xaml_error_scope` is added to `ferroui-markup-xaml`. (Since #525, X6, the importer keeps x:Bind as written and the x:Bind core of `ferroui-markup-xaml` compiles it; the crate's adapter is removed, section 10.6.) |
| O5 | `FerroObject::has_local_value` is not added to `ferroui-base`; InfoBadge tracks the priority of its own `CornerRadius` changes. |
| O6 | UI Automation reports the real `SmallChange` and `LargeChange` of a range value provider (W1). |
| O7 | The checked-in `compiled_xaml.rs` of the themes stays one file; #286's split into parts is not taken. |
| O8 | Only reviewed maps and generated reports are committed; the per-run evidence and the large regenerable inventories of #286 are not. |
| O9 | The public API is guarded repository-wide by `cargo-semver-checks` against the published 0.4.0 and by a snapshot of the default values of properties (W11); #286's name baseline (`existing_api.py`) is not taken. |
| O10 | WinUI members are added to an upstream-ported control only as opt-in members whose default keeps upstream, each with a test that the default matches upstream and a row in `DEVIATIONS.md` (section 6). |
| O11 | The symbol font is the theme resource `SymbolThemeFontFamily`, not a hard-coded font; no font is bundled (section 5.2). |
| O12 | The gallery workflow runs on narrowed paths; its rendering job runs nightly and on demand. |
| O13 | The pin is `7e4b0c2`. |

## 3. Inventory

| WinUI control and types | WinUI source | FerroUI counterpart | Treatment | PR |
|---|---|---|---|---|
| `IconSource`, `FontIconSource`, `SymbolIconSource`, `PathIconSource` | `controls/dev/IconSource` | `IconElement`, `PathIcon` (upstream) | New types; `PathIconSource` creates the existing `PathIcon`. The abstract base creates no element (WinUI's base returns null). | W4 |
| `SymbolIcon`, `Symbol` (197 values) | `dxaml/xcp/dxaml/lib/SymbolIcon_Partial.cpp`, `CSymbolIcon::ConvertSymbolValueToGlyph` | `IconElement` | New, derived from `IconElement`; the font from `SymbolThemeFontFamily`. | W4 |
| `FontIcon` | `dxaml/xcp/dxaml/lib/FontIcon_Partial.cpp` | `IconElement` | New, derived from `IconElement`; the default font from `SymbolThemeFontFamily`. | W4 |
| `InfoBar`, `InfoBarPanel`, `InfoBarTemplateSettings`, the closing and closed arguments | `controls/dev/InfoBar` | `NotificationCard` (a toast, another role) | New; `InfoBarPanel` is a structural port of `InfoBarPanel.cpp`. | W5 |
| `InfoBadge`, `InfoBadgeTemplateSettings` | `controls/dev/InfoBadge` | none | New. | W5 |
| `ProgressRing`, `ProgressRingTemplateSettings` | `controls/dev/ProgressRing` | `ProgressBar` (another control in WinUI too) | New; Value, Minimum and Maximum registered on the control as in WinUI, not through `RangeBase`. The Lottie visual is drawn with `Arc` shapes (a recorded deviation). | W5 |
| `NumberBox`, `INumberBoxNumberFormatter`, the spin button placement, validation mode and value-changed arguments | `controls/dev/NumberBox` | `NumericUpDown` (upstream; `Option<Decimal>`, TwoWay, routed `ValueChanged`) | A separate type: the value domain (`f64` with NaN), binding default, event kind, coercion policy and spinner default conflict. The expression evaluator is shared with `NumericUpDown` (W7). | W6 |
| `AutoSuggestBox`, its text-changed, suggestion-chosen and query-submitted arguments, `AutoSuggestionBoxTextChangeReason` | `dxaml/xcp/dxaml/lib/AutoSuggestBox_Partial.cpp`, `controls/dev/AutoSuggestBox` | `AutoCompleteBox` (upstream; the control filters) | A separate type: in WinUI the application filters on `TextChanged`, with a reason. | W6 |
| `RadioButtons` | `controls/dev/RadioButtons` | `RadioButton` (upstream) | New; `RadioButton` is its container, and the spacing comes from the `RadioButtonsColumnSpacing` and `RadioButtonsRowSpacing` resources. | W6 |
| `RatingControl`, `RatingItemInfo`, `RatingItemFontInfo`, `RatingItemImageInfo` | `controls/dev/RatingControl` | none | New. | W6 |
| `PersonPicture`, `PersonPictureTemplateSettings`, the contact it shows (`Contact`) | `controls/dev/PersonPicture` | none | New; `Contact` holds the members of the Windows Runtime contact the control reads (section 10.10). | G2a of #418 |
| `PagerControl`, `PagerControlTemplateSettings`, `PagerControlDisplayMode`, `PagerControlButtonVisibility`, the selected-index-changed arguments | `controls/dev/PagerControl` | `PipsPager` (upstream; WinUI's PipsPager, another control in WinUI too) | New; the number panel is an items control (section 10.9). | G2a of #418 |
| `Frame`, `FramePage` (WinUI `Page`), the navigation types (`NavigationMode`, `NavigationCacheMode`, `NavigationEventArgs`, `NavigatingCancelEventArgs`, `NavigationFailedEventArgs`, `PageStackEntry`) | `dxaml/xcp/dxaml/lib/Frame_Partial.cpp`, `Page_Partial.cpp`, `NavigationHistory.cpp` | `Page`, `NavigationPage`, `PageNavigationHost` (upstream) | Separate types (section 7). `FramePage` keeps the name `Page` for upstream; the navigation types are in `ferroui_controls::navigation`, so `navigation::NavigationEventArgs` does not collide with the upstream `NavigationEventArgs`. | W8 |
| `NavigationView`, `NavigationViewItemBase`, `NavigationViewItem`, `NavigationViewItemHeader`, `NavigationViewItemSeparator`, their events and arguments | `controls/dev/NavigationView` | `SplitView` (upstream; NavigationView builds on it), `DrawerPage` (upstream; its WinUI template is drawn after the pane of NavigationView) | New. Items are hosted without ItemsRepeater and `SelectionModel` until F1; the transitions and `NavigationViewItemPresenter` are recorded as missing. | W8 |
| Automation peers of the controls above | `controls/dev/*/*AutomationPeer.cpp` | | New peers in `ferroui_controls::automation::peers`. | W4 to W8 |
| WinUI XAML importer, `x:Bind` | (FerroUI) | | `ferroui-markup-xaml-winui` (the importer); `x:Bind` is the x:Bind core of `ferroui-markup-xaml` since #525 ([x-bind.md](x-bind.md)). | W9 |

Gallery pages that use existing FerroUI controls (FlipView as `Carousel` with `PipsPager`, `ConnectedAnimationService`) add no control. WinUI's inline ColorPicker is FerroUI's `ColorPicker` with `DisplayMode="Inline"` (#1266): the drop down stays the default, and the inline template has WinUI's layout and its `IsMoreButtonVisible`, `IsAlphaSliderVisible` and `IsAlphaTextInputVisible`. WinUI's `Orientation` (vertical by default, the editors beside the spectrum when horizontal) and `PreviousColor` (the preview split between the color and the previous color while it is set) followed in #1449, in the Fluent and the Simple template; the importer maps WinUI's `ColorPicker` to that control.

## 4. Where WinUI compatibility lives

| WinUI surface | Mechanism | Location |
|---|---|---|
| A control with no FerroUI counterpart, or with a conflicting contract | A native type with the WinUI name | `ferroui-controls` (this page) |
| A member with the same meaning and another spelling (`ColorPicker.IsColorSliderVisible` and `ColorView.IsColorSpectrumSliderVisible`) | A mapping of the importer, per document, with a diagnostic; no change of the API | `ferroui-markup-xaml-winui` |
| A capability that does not conflict with an upstream-ported control | An opt-in member of that control (section 6) | `ferroui-controls` |
| Markup semantics of WinUI only (`ThemeResource` policy, `ms-appx:` URIs) | A markup extension or attached property of the compatibility crate, reached through the prefix the importer writes; `x:Bind` and its lifecycle are the x:Bind core of the XAML library, which both dialects share ([x-bind.md](x-bind.md)) | `ferroui-markup-xaml-winui` |
| The WinUI look of the upstream-ported controls | The WinUI theme | `ferroui-themes-winui` |
| The WinUI look of the controls of this page | Control themes converted with `convert.py` | `ferroui-themes-winui` |

A separate namespace for the controls (`ferroui_controls::winui`, `FerroUI.Controls.WinUI`) is not used: the importer writes WinUI source into the default namespace.

## 5. Templates, themes and fonts

### 5.1 Templates

- Each templated control of this page gets its default template from a control theme of the WinUI theme, `src/FerroUI.Themes.WinUI/Controls/<Control>.xaml`, ported by hand from the WinUI document at the pin (`controls/dev/<Control>/<Control>.xaml`) as every control theme of the WinUI theme is: the visual states become pseudo-class selectors, and each difference is a row of `docs/porting/winui-theme/DEVIATIONS.md`. Its resources, the `<Control>_themeresources.xaml` documents, are converted by `scripts/winui-theme/convert.py` into `Resources/`: generated files, regenerated with the script, never edited by hand. A control WinUI draws in code (FontIcon, SymbolIcon, as PathIcon) gets a control theme with the visual its code builds.
- No template is built in Rust, and no template child is styled from code with resource keys or colour literals. The theme tests require a theme for every templated control registered by the theme's controls; there is no allow-list.
- **The themes derived from the WinUI theme style them too.** The macOS 26 theme (`ferroui-themes-macos`, `docs/porting/macos26-theme.md`) and the Material theme (`ferroui-themes-material`, `docs/porting/material-theme.md`) are forked from the WinUI theme and keep a control theme for every control it styles (`scripts/macos-theme/audit.py` checks it for macOS, and `scripts/themes/resource_keys.py` the resource keys of both): each control of this page gets its document in both, adapted the way the theme adapts the other WinUI templates.
- **Fluent and Simple have no templates for these controls for now.** In an application with the Fluent or the Simple theme a templated control of this page has no template, and so shows nothing: use the WinUI, macOS or Material theme for applications that use them. Fluent and Simple documents may follow later; this section is updated when they do.
- The controls that only the WinUI theme and the themes derived from it style are listed in one place, `ferroui_controls::testing::WINUI_ONLY_CONTROLS` (feature `testing`; the name says where their templates come from), with the table below; the theme tests of Fluent and Simple check that these controls have no control theme there (and every other templated control has one), and a test of `ferroui-controls` checks that the table names the same controls.

<!-- winui-only:begin -->
| Control | Why only the WinUI, macOS and Material themes | Since |
|---|---|---|
| `InfoBar` | WinUI's InfoBar: its template is converted from InfoBar.xaml into the WinUI theme and its derived themes | W5 |
| `InfoBadge` | WinUI's InfoBadge: its template is converted from InfoBadge_themeresources.xaml into the WinUI theme and its derived themes | W5 |
| `ProgressRing` | WinUI's ProgressRing: its template (arcs for the Lottie player) is in the WinUI-derived themes only | W5 |
| `NumberBox` | WinUI's NumberBox: its template is converted from WinUI's NumberBox.xaml into the WinUI theme and its derived themes | W6 |
| `AutoSuggestBox` | WinUI's AutoSuggestBox: its template is converted from WinUI's DefaultAutoSuggestBoxStyle into the WinUI theme and its derived themes | W6 |
| `RadioButtons` | WinUI's RadioButtons: its template and items panel are converted from WinUI's RadioButtons.xaml into the WinUI theme and its derived themes | W6 |
| `RatingControl` | WinUI's RatingControl: its template is converted from WinUI's RatingControl.xaml into the WinUI theme and its derived themes | W6 |
| `PersonPicture` | WinUI's PersonPicture: its template is converted from WinUI's PersonPicture.xaml into the WinUI theme and its derived themes | G2 of #418 |
| `PagerControl` | WinUI's PagerControl: its template is converted from WinUI's PagerControl.xaml into the WinUI theme and its derived themes | G2 of #418 |
| `Frame` | WinUI's Frame: its template is converted from the Frame style of WinUI's generic.xaml into the WinUI theme and its derived themes | W8 |
| `NavigationView` | WinUI's NavigationView: its template is converted from WinUI's NavigationView.xaml into the WinUI theme and its derived themes | W8 |
| `NavigationViewItem` | WinUI's NavigationViewItem: its template is converted from NavigationView.xaml with the item presenter styles into the WinUI theme and its derived themes | W8 |
| `NavigationViewItemHeader` | WinUI's NavigationViewItemHeader: its template is converted from WinUI's NavigationView.xaml into the WinUI theme and its derived themes | W8 |
| `NavigationViewItemSeparator` | WinUI's NavigationViewItemSeparator: its template is converted from WinUI's NavigationView.xaml into the WinUI theme and its derived themes | W8 |
| `RichEditBox` | WinUI's RichEditBox: its template is ported from WinUI's RichEditBox_themeresources.xaml into the WinUI theme (docs/porting/winui-rich-text.md, decision D4) | R8 of #243 |
| `TitleBar` | WinUI's TitleBar: its template is converted from WinUI's TitleBar.xaml into the WinUI theme and its derived themes | W8c |
| `ListView` | WinUI's ListView: its template is ported from the ListView style of WinUI's generic.xaml into the WinUI theme and its derived themes | LV-1 (#443) |
| `ListViewHeaderItem` | WinUI's ListViewHeaderItem: its template is ported from generic.xaml into the WinUI theme and its derived themes | #1258 |
| `ListViewItem` | WinUI's ListViewItem: its implicit theme is DefaultListViewItemStyle of the WinUI theme and its derived themes; under the `:multiselect` pseudo-class (a list in `Multiple` with `IsMultiSelectCheckBoxEnabled`) it takes the template with the check box of WinUI's item chrome (`ListViewBaseItemChrome.cpp`) | LV-1 (#443), #1424 |
| `GridView` | WinUI's GridView: its template is ported from the GridView style of WinUI's generic.xaml into the WinUI theme and its derived themes | LV-2 (#443) |
| `GridViewHeaderItem` | WinUI's GridViewHeaderItem: its template is ported from generic.xaml into the WinUI theme and its derived themes | #1424 |
| `GridViewItem` | WinUI's GridViewItem: its template is ported from WinUI's GridViewItem_themeresources.xaml into the WinUI theme and its derived themes; under the `:multiselect` pseudo-class (a grid in `Multiple` with `IsMultiSelectCheckBoxEnabled`) it takes the template with the overlay check box of WinUI's item chrome (`ListViewBaseItemChrome.cpp`) | LV-2 (#443), #1424 |
| `Pivot` | WinUI's Pivot: its template is ported from WinUI's Pivot_themeresources.xaml into the WinUI theme and its derived themes | PV-3 (#443) |
| `PivotItem` | WinUI's PivotItem: its template is ported from WinUI's Pivot_themeresources.xaml into the WinUI theme and its derived themes | PV-3 (#443) |
| `PivotHeaderItem` | WinUI's PivotHeaderItem: its template is ported from WinUI's Pivot_themeresources.xaml into the WinUI theme and its derived themes | PV-3 (#443) |
| `SwipeControl` | WinUI's SwipeControl: its template is converted from WinUI's SwipeControl.xaml into the WinUI theme and its derived themes | SW-1 (#443) |
| `ContentDialog` | WinUI's ContentDialog: its template is ported from WinUI's ContentDialog.xaml into the WinUI theme and its derived themes | G2c of #418 |
| `TabView` | WinUI's TabView: its template is ported from WinUI's TabView.xaml into the WinUI theme and its derived themes (macOS 26, Material) | #418 |
| `TabViewItem` | WinUI's TabViewItem: its template is ported from WinUI's TabView.xaml into the WinUI theme and its derived themes (macOS 26, Material) | #418 |
| `TabViewListView` | WinUI's TabViewListView: its template is ported from WinUI's TabView.xaml into the WinUI theme and its derived themes (macOS 26, Material) | #418 |
| `ScrollView` | WinUI's ScrollView: its template is converted from WinUI's ScrollView.xaml into the WinUI theme and its derived themes | #1268 |
| `AnnotatedScrollBar` | WinUI's AnnotatedScrollBar: its template is converted from WinUI's AnnotatedScrollBar.xaml into the WinUI theme and its derived themes | #1268 |
| `SemanticZoom` | WinUI's SemanticZoom: its template is ported from the SemanticZoom style of WinUI's generic.xaml into the WinUI theme and its derived themes | #1271 |
| `BreadcrumbBar` | WinUI's BreadcrumbBar: its template is converted from WinUI's BreadcrumbBar.xaml into the WinUI theme and its derived themes | #1267 |
| `BreadcrumbBarItem` | WinUI's BreadcrumbBarItem: its template is converted from WinUI's BreadcrumbBar.xaml into the WinUI theme and its derived themes | #1267 |
<!-- winui-only:end -->
- The tables of `winui-theme.md` that say "no FerroUI control" for these controls (NavigationView and its items, RadioButtons, RatingControl; DRP-1, DRP-2, DRP-11, DRP-13, NVP-1 and G-23 of the theme's DEVIATIONS) are updated in the pull request that lands each control; W5 updated them for InfoBar, InfoBadge and ProgressRing, W6 for RadioButtons and RatingControl, W8 for NavigationView and its items.

The list view members of #1424 follow WinUI with these differences:

- `ItemsStackPanel.ItemsUpdatingScrollMode`: WinUI's panel moves its window during the measure
  of a change (`ModernCollectionBasePanel_ViewportManagement_Partial.cpp`); FerroUI's panel
  records the first visible item (or, with `KeepLastItemInView` at the end, the end of the list)
  when the items change and corrects the scroll offset after the layout pass, by the distance
  the scroll anchoring of the scroll viewer left. With `KeepScrollOffset` its items are no
  anchor candidates. A list whose items do not change pays nothing.
- The check boxes of `Multiple`: WinUI's `ListViewItemPresenter` draws them as chrome; the
  themes draw them with elements in the template of the `:multiselect` pseudo-class of
  `ListViewItem` (MultiSelectSquare and MultiSelectCheck, with the sizes of
  `ListViewBaseItemChrome.cpp`), so only lists in `Multiple` create them.
- `CollectionViewSource.ItemsPath` is a path string read with a reflection binding (WinUI's
  `PropertyPath`); the group is the header.
- The groups of a grid view: the `ItemsWrapGrid` of a grouped source starts each group on a
  new line with its `GridViewHeaderItem` and `GroupPadding` around it, as WinUI's
  `WrappingLayoutStrategyImpl`: `GroupHeaderPlacement.Top` in rows and `Left` in columns are
  the inline headers (before the items along the lines), the others the parallel ones (beside
  the items, which move by the header). The panel does not virtualize (decision D5 of LV-2), so
  every group has its header; a parallel header is as wide as the widest one, where WinUI
  takes the first; `AreStickyGroupHeadersEnabled` is not ported for this panel. The headers are
  children of the panel after the items and logical children of the grid.
- The check boxes of a grid in `Multiple`: the template of the `:multiselect` pseudo-class of
  `GridViewItem` has WinUI's overlay check box (`CheckMode` Overlay of the rounded chrome): a
  square of 20 px in the top right corner, at the inner selection border (1 px) plus
  `GridViewItemSelectedBorderThickness` plus 1 px from the edges, with the `GridViewItemCheck*`
  brushes; the content does not move.

The optional media controls (`MediaPlayerElement`, `MediaPlayerPresenter`,
`MediaTransportControls` and `CameraCaptureUI`) are listed in their respective
media control crates' `WINUI_ONLY_CONTROLS` constants. The WinUI family supplies
transport and capture templates. The element and presenter use the portable
composition surface directly. See [portable media controls](../media/ISSUE-561.md).

### 5.2 The symbol font

WinUI draws `SymbolIcon`, the default `FontIcon` and the glyphs of its templates (the back, pane toggle, settings and chevron glyphs of NavigationView, the stars of RatingControl, the severity icons of InfoBar) with the font of the theme resource `SymbolThemeFontFamily`, `Segoe Fluent Icons,Segoe MDL2 Assets` on Windows 11.

- The controls read the font from the `SymbolThemeFontFamily` resource, which the WinUI theme defines with WinUI's value. No font name is hard-coded in the controls.
- **The font is not redistributable and is not bundled.** On Windows 10 and 11 the system has it. On macOS, Linux, the browser, iOS and Android an application that uses these glyphs supplies a symbol font with the same code points and sets `SymbolThemeFontFamily` to it in its resources; without one the glyphs are drawn with the fallback font, usually as missing-glyph boxes.
- The ControlCatalog supplies a font off Windows: its application resources set `SymbolThemeFontFamily` (`samples/ControlCatalog/app.rs`) to `Segoe Fluent Icons, Segoe MDL2 Assets` and then `FerroUI Catalog Symbols` (`samples/ControlCatalog/Assets/Fonts/FerroUICatalogSymbols.ttf`, MIT, written by `scripts/winui-controls/catalog_symbol_font.py` from the outlines of `Resources/Glyphs.xaml` of the WinUI theme and outlines drawn for it). It has 54 glyphs at the code points of Segoe Fluent Icons (`catalog_symbol_font.py --list`), among them the stars of RatingControl (E734, E735), the icons of InfoBar (F136, F13C to F13F), the settings, back, menu and chevron glyphs of NavigationView (E713, E72B, E700, E70D, E70E, E76C), the search glyph of AutoSuggestBox (E721), the spin glyphs of NumberBox (E70D, E70E), the glyphs of InfoBadge (EA38, E8C9, E8FB, E711) and the symbols of the catalog pages (E8FB, E711, E710, E721, E80F, E715, E8B7, E713, E734, E735, E72C, E8C6, E8C8, E77F, E7A7, E7A6, E72D). An application can do the same with its own font. The theme crates bundle no font.
- Each control has its own page in the ControlCatalog, in the section where it belongs, in the form of the other pages (`samples/ControlCatalog/Pages/<Control>Page.xaml` with its class `<control>_page.rs`, registered in `ViewModels/main_window_view_model_page_list.rs`): IconElement (SymbolIcon, FontIcon, PathIcon) in Media & Graphics; InfoBadge, InfoBar and ProgressRing in Status & Feedback; NumberBox, RadioButtons and RatingControl in Basic Input; AutoSuggestBox in Text; NavigationView in Navigation & Pages, whose left navigation view navigates a Frame (one page per item, back through the journal).
- **The ControlCatalog shell** is a NavigationView (`samples/ControlCatalog/MainView.xaml`, `main_view.rs`), where upstream's is a drawer page: the sections are top-level items with their pages as child items (selecting a section shows its page of cards and opens it), built from the page list of the view model (`main_window_view_model_page_list.rs`, with its unavailable pages); the search box is the AutoSuggestBox of the pane; the settings page is the settings item; the logo is the pane header; the content is a Frame with a NavigationPage per entry, and the back button pops a pushed sample before it goes back in the journal. `PaneDisplayMode` is `Auto` (Minimal below 640, Compact below 1008, Expanded above). The smoke runs, the tours and the frame benchmarks navigate through the view model as before. Recorded in DEVIATIONS.md (ControlCatalog sample).
- **The title bar of the catalog shell (W8c)** is a TitleBar above the navigation view, as WinUI Gallery has it (`MainWindow.xaml` at `14061eea`): the pane toggle button, the logo and the title, the search box (500 wide at most) and the back button while the frame can go back. It is in the title bar of the window while the client area extends into it (the catalog extends it by default, as WinUI Gallery does); the navigation view then hides its own back and toggle buttons and its pane header (the logo is in the title bar). With the classic chrome (the client area not extended, from the Window Customizations page or `FERROUI_SMOKE_EXTEND_CLIENT_AREA=0`) and in full screen the title bar is collapsed and the navigation view has its buttons, the search box and the logo again; where there is no window chrome (mobile, browser) the title bar is a plain top row. Known issue, not of this change: the macOS theme draws the arrows of an overlay scroll bar at the right edge of a page while the bar itself is hidden (seen on main too). Each page shows the states of its control in the WinUI, macOS and Material themes.
- Glyphs the templates themselves need may be drawn from path outlines in the theme, as `Resources/Glyphs.xaml` of the WinUI theme does for a few glyphs; each such case is recorded in the theme's DEVIATIONS.

## 6. WinUI additions to upstream-ported controls

The upstream-ported controls keep their upstream contract, defaults and behaviour. A WinUI capability is added to one of them only when all of these hold:

1. it does not conflict with the upstream contract;
2. it is opt-in: its default reproduces upstream exactly;
3. a test checks that the default reproduces upstream, and another test checks the WinUI behaviour;
4. it has a row in `DEVIATIONS.md`, section "WinUI additions to upstream controls", with the WinUI member, the default that keeps upstream, the kind **Behaviour (opt-in)** and the pull request.

When one of these fails, the WinUI control is a separate type. The additions (W7, landed with their tests and DEVIATIONS rows):

| Control | Member | Default (upstream unchanged) | WinUI source |
|---|---|---|---|
| `NumericUpDown` | `AcceptsExpression: bool` | `false`: the upstream parsing | `NumberBox.AcceptsExpression` |
| `NumericUpDown` | `LargeChange: Option<Decimal>` with PageUp and PageDown | `None`: the keys stay unhandled and bubble, as upstream | `NumberBox.LargeChange` |
| `NumericUpDown` | `IsWrapEnabled: bool` | `false`: no wrapping | `NumberBox.IsWrapEnabled` |
| `ItemsControl` | `ItemTemplateSelector: Option<Rc<dyn IDataTemplateSelector>>` | `None`: the template of an item is the item template or a data template that matches, as upstream | `ItemsControl.ItemTemplateSelector` |
| `ContentControl`, `ContentPresenter` | `ContentTemplateSelector: Option<Rc<dyn IDataTemplateSelector>>` | `None`: the template of data content is the content template or a data template that matches, as upstream | `ContentControl.ContentTemplateSelector` |
| `AutoCompleteBox` | `QuerySubmitted` (routed, bubbling) with `AutoCompleteBoxQuerySubmittedEventArgs` | no handler: nothing changes; Enter is marked handled only when the drop-down is open, as upstream | `AutoSuggestBox.QuerySubmitted` |
| `TextBox` | `IsSpellCheckEnabled: bool` with the underlines and the proofing items of section 10.15 | `true` (WinUI's default), and no spell checker is registered unless the application asks for one: nothing is checked or drawn | `TextBox.IsSpellCheckEnabled` |

Not added: the WinUI text-changed reason of AutoSuggestBox (AutoCompleteBox's routed `TextChanged` keeps its upstream arguments), the NaN semantics and validation mode of NumberBox, and the header and description of NumberBox (they belong to the layout of the upstream templates).

The default values of the properties of the upstream-ported controls are guarded by the snapshot of W11, so a change of a default fails the build.

## 7. Two navigation models

FerroUI has two navigation models, one from each source. They are separate on purpose, and neither replaces the other.

| | Upstream pages | WinUI frame |
|---|---|---|
| Types | `Page` (a `TemplatedControl`), `ContentPage`, `NavigationPage`, `DrawerPage`, `TabbedPage`, `CarouselPage`, `PageNavigationHost` | `Frame` (a `ContentControl`), `FramePage` (a `UserControl`, WinUI's `Page`), `navigation::PageStackEntry` |
| What is navigated | Page instances: `push_async(page)` | Page types: `navigate(type, parameter)`, a page made by a registered `PageFactory` or by the type's markup constructor |
| Timing | Asynchronous: `push_async`, `pop_async` and `pop_to_root_async` return a `DispatcherTask`; `NavigatingFrom` handlers may defer | Synchronous: `navigate`, `go_back` and `go_forward` complete before they return; `Navigating` may cancel |
| History | The navigation stack of `NavigationPage` and the modal stack | A back stack and a forward stack of entries (type, parameter, transition), `CacheSize` and `NavigationCacheMode` (disabled, enabled within the cache size, required) |
| Events | `NavigatedTo`, `NavigatedFrom`, `NavigatingFrom` with `NavigationType` (push, pop, replace, ...) | `Navigating`, `Navigated`, `NavigationStopped`, `NavigationFailed` with `NavigationMode` (new, back, forward, refresh); `on_navigated_to`, `on_navigating_from`, `on_navigated_from` of `FramePage` |
| Shell | `DrawerPage`, `TabbedPage` | `NavigationView` with a `Frame` in its content |
| Source | upstream's page hierarchy | WinUI's `Frame`, `Page` and `NavigationView` |

Use the upstream pages for an application written against upstream's model, and `Frame` with `NavigationView` for one written against WinUI's (and for WinUI source brought in through the importer). A `Frame` accepts only `FramePage`; a bridge that would let it host an upstream `Page` is not planned. `Frame` and `NavigationView` have their templates in the WinUI theme only (section 5.1); `FramePage` takes the theme of `UserControl`, as WinUI's `Page` has no style of its own. The view builders name WinUI's arguments `navigation::NavigationEventArgs` `FrameNavigationEventArgs` (`SCOPED_PATHS` of `scripts/generate_view_builders.py`).

## 8. API stability

- The controls of this page are additions to `ferroui-controls`: no existing member changes. Within 0.4 the public API only grows.
- The repository-wide API gate (W11, `docs/release.md` section 3.1): cargo-semver-checks of the published crates against the sources of 0.4.0 (0.4.0 is not published, no tag and not on crates.io, and main is still at 0.4.0, so the baseline is the commit of main the gate was merged on, `80e50ba2`; it moves to the tag `v0.4.0` once the release is published; the `*VTable` structs of the class model are not counted for added or reordered fields), and the snapshot `src/FerroUI.Controls/property_defaults.snapshot` of the defaults of the styled and attached properties of `ferroui-base` and `ferroui-controls` (owner, name, value type, default, default binding mode, inheritance, and the overrides of each type). Each control pull request regenerates the snapshot with its new properties.
- The controls of this page override no metadata of other types.
- **Follow-up (not in W11): the virtual tables of the class model.** The `*VTable` structs that `ferro_class!` writes (`InputElementVTable`, `AutomationPeerVTable`, ...) are public, with public fields, so cargo-semver-checks takes every new virtual member as a breaking change of an exhaustively constructible struct (and a reordering of a `repr(C)` struct); the gate leaves those two lints out for `*VTable` items. A later change (0.5) could make the tables `#[doc(hidden)]` or seal them (private fields and a constructor only `ferro_class!` reaches), so that the class model's dispatch is no longer part of the semver surface and the filter can go.

### 5.3 TitleBar and the window (W8c)

WinUI's `TitleBar` (`controls/dev/TitleBar` at the pin) asks `AppWindow` for three things the port maps onto the window chrome of FerroUI:

| WinUI | Port |
|---|---|
| `AppWindowTitleBar.LeftInset`, `RightInset` (the caption buttons) | `Window::caption_button_insets`: `IWindowImpl::caption_button_insets` where the system draws the caption buttons over the client area (the traffic lights of macOS at the left, 78 points, in the native backend), and the width of the caption buttons the toolkit draws (`WindowDrawnDecorations::caption_buttons_width`; Windows, Linux) at the right; zero in full screen and while the client area does not extend into the title bar |
| `InputNonClientPointerSource` drag and passthrough regions | `WindowDecorationProperties` roles: the bar is the `TitleBar` (drag) role, its back and toggle buttons, headers and the enabled templated controls of its content (`IsDragRegion` decides as in WinUI) the `User` role; they take effect while the client area extends into the decorations |
| `InputActivationListener` | `WindowBase::is_active`: the Deactivated states (`:deactivated`) |
| `AppWindow.Title` | `Window::title`: a title of the bar is the title of its window, which gets its own title back when the bar no longer sets it |

The template parts and states are WinUI's (theme TTB-1..4). The Fluent and Simple themes have no template for it (5.1); the catalog styles it for them in `ClassicShell/`.

## 9. Landing plan

Each pull request carries its tests, its `DEVIATIONS.md` rows and a line in `CHANGELOG.md` under "Unreleased"; generated files are regenerated with their scripts. W4 to W10 change the WinUI theme's `compiled_xaml.rs` and the registration of the controls, and start after #269 (Repeater), #283 (Inking) and #313 (hot reload) are merged.

| PR | Content | Depends on | Windows VM |
|---|---|---|---|
| W0 | This page; the section "WinUI additions to upstream controls" of `DEVIATIONS.md` | none | no |
| W1 | UI Automation: the `SmallChange` and `LargeChange` identifiers of the range value pattern, their UIA mapping, and Win32 getters that return the provider's values | none | yes: UIA with Inspect and the Appium tests |
| W2 | `xaml_error_scope` in `ferroui-markup-xaml`: a typed error out of deferred resource construction during a scoped load | none | no |
| W3 | Tooling: view builder groups and scoped builder names, the casing of the WinUI source paths shared with #283, the theme script tests in CI | #283 | no |
| W4 | Icons: the IconSource family, SymbolIcon, FontIcon, `SymbolThemeFontFamily` | W3 | yes: the glyphs with Segoe Fluent Icons |
| W5 | Status: InfoBar with InfoBarPanel, InfoBadge, ProgressRing | W4 | yes: side by side with WinUI, the peers |
| W6 | Input: NumberBox, AutoSuggestBox, RadioButtons, RatingControl | W4, W1 | yes: RangeValue of the peers, keyboard, IME |
| W7 | The opt-in additions of section 6 to NumericUpDown and AutoCompleteBox | W6 | no |
| W8 | Navigation: Frame, FramePage, the navigation types, NavigationView and its items | W4, W5, W6 | yes: adaptive widths, focus, UIA tree |
| W8c | TitleBar (owner request) and the title bar of the catalog shell, as WinUI Gallery | W8 | yes: caption buttons, drag regions |
| W9 | `ferroui-markup-xaml-winui`: the importer, `x:Bind` compatibility, `parse_winui*` | W2, W8 | no |
| W10 | `samples/WinUIGallery` and its workflow | W4 to W9 | yes: the gallery, fonts, DPI |
| W11 | The API gate of section 8 | none | no |
| F1 | NavigationView items on ItemsRepeater and the hierarchical `SelectionModel` | W8, #269 | yes |
| F2, F3 | The acrylic pane background (#325); ThemeShadow on the AutoSuggestBox popup and the NavigationView flyouts (#326) | #325, #326 | yes |

## 10. Deviations

- Differences from WinUI of each control are listed in the section of the control below as it lands.
- Changes to upstream-ported controls and to core crates are in `DEVIATIONS.md`: "WinUI additions to upstream controls", "Automation peers" and "Windows platform backend" (W1), and the markup section (W2).
- Differences of the converted templates are in `docs/porting/winui-theme/DEVIATIONS.md`.

### 10.1 Icons (W4)

`src/FerroUI.Controls/font_icon.rs`, `symbol_icon.rs`, `icon_source.rs`; themes `Controls/FontIcon.xaml` and `Controls/SymbolIcon.xaml` of the WinUI theme, and the same two documents with `Controls/IconResources.xaml` (the key `SymbolThemeFontFamily`) in the Fluent and Simple themes (#1290). Tests: `font_icon_tests`, `symbol_icon_tests`, `icon_source_tests` (`ferroui-controls`), `the_icons_draw_in_the_symbol_font_of_the_theme` (`ferroui-themes-winui`). `Symbol` is checked against WinUI by `scripts/winui-controls/symbol_map.py --check` and the table `docs/porting/data/winui-controls/symbol-glyphs.tsv`.

| WinUI | Port | Kind | Why |
|---|---|---|---|
| `FontIcon` and `SymbolIcon` build a TextBlock in code (`CFontIcon::ApplyTemplate`, `CSymbolIcon::ApplyTemplate`). | The TextBlock is the part `PART_Text` of the control theme of the WinUI theme; the control gives it the glyph, the text properties and the foreground. | Representation | FerroUI's `IconElement` is a templated control (upstream). |
| `SymbolIcon` writes the font `Segoe Fluent Icons` in code; the default font of a `FontIcon` is the system's symbol font. | Both use the theme resource `SymbolThemeFontFamily` (section 5.2). | Behaviour | Owner decision O11: an application can supply a symbol font off Windows. |
| `FontIcon.IsTextScaleFactorEnabled`, `FontIconSource.IsTextScaleFactorEnabled` | Ported (#1829): `IsTextScaleFactorEnabled` of the control (`TemplatedControl`), copied from the source; as in WinUI the text part of the template has it off, so the glyph keeps its size and weight. | Behaviour | WinUI's rule (`CFontIcon::ApplyTemplate`, `CSymbolIcon::ApplyTemplate`); the property reaches what the icon's template holds besides the glyph. |
| `FontIconSource.FontFamily` is a nullable font family; null leaves the icon's own. | `Option<FontFamily>`, `None` by default; a change to `None` clears the value it had set on the icons. | Representation | Rust has no null font family. |
| `IconSource::CreateIconElementCore` of the abstract base returns `E_NOTIMPL`, and `CreateIconElement` no element. | `create_icon_element` returns `Option<Ref<IconElement>>`: `None` for the base. | Representation | #286 panicked there; WinUI's base creates no element. |
| `AnimatedIconSource`, `AnimatedIcon` | Ported in `ferroui-animated-visuals` (#557): the `State` attached property (inherited) and the transitions between the markers of the source as `AnimatedIcon.cpp` looks them up (`{From}To{To}_Start` and `_End`, the transition name, the state, a transition that ends in the state, a number, the start), the queue behaviours (`QueueOne` by default), `FallbackIconSource`, `MirroredWhenRightToLeft`, `Foreground` to the `Foreground` colour of the source; the visual is the composition tree of the source, its `Progress` animated on the compositor. The animated visuals WinUI ships (`AnimatedAcceptVisualSource`, `AnimatedBackVisualSource`, `AnimatedChevronDownSmallVisualSource`, `AnimatedChevronRightDownSmallVisualSource`, `AnimatedChevronUpDownSmallVisualSource`, `AnimatedFindVisualSource`, `AnimatedGlobalNavigationButtonVisualSource`, `AnimatedSettingsVisualSource`) are ported from their LottieGen code by `scripts/animated-visuals/port_lottiegen.py`. | Representation | WinUI's templates set `AnimatedIcon.State` in their visual states; FerroUI's themes style pseudo-classes, so an icon with no state follows the nearest button, toggle button, list item or navigation item (`Normal`, `PointerOver`, `Pressed`, with `On`, `Off` or `Indeterminate` for a toggle). |

### 10.2 Status (W5)

`src/FerroUI.Controls/info_bar.rs`, `info_badge.rs`, `progress_ring.rs`, `primitives/info_bar_panel.rs`, `primitives/info_bar_template_settings.rs`, `primitives/info_badge_template_settings.rs`, `primitives/progress_ring_template_settings.rs`, `automation/peers/info_bar_automation_peer.rs`, `automation/peers/progress_ring_automation_peer.rs`; themes `Controls/InfoBar.xaml`, `Controls/InfoBadge.xaml` and `Controls/ProgressRing.xaml` of the WinUI theme, with the converted resources `Resources/InfoBadge_themeresources.xaml`, `Resources/ProgressRing_themeresources.xaml` and the `Symbol` resource `InfoBarCloseButtonSymbol` (a rule of `convert.py`). Tests: `info_bar_tests`, `info_badge_tests`, `progress_ring_tests`, `primitives::info_bar_panel_tests` (`ferroui-controls`); `info_bar`, `info_badge`, `progress_ring` and `the_status_controls_show_their_states` of `control_templates`, and the document tests (`ferroui-themes-winui`). The differences of the templates are INB-1 to INB-8, IBD-1 to IBD-4 and PRG-1 to PRG-4 of the theme's DEVIATIONS.

The controls set the states of WinUI (`GoToState`) as pseudo-classes, which the control themes style: InfoBar `:informational`, `:success`, `:warning`, `:error`, `:standard-icon-visible`, `:user-icon-visible`, `:close-button-collapsed`, `:open`, `:foreground-set`, `:no-banner-content`; InfoBadge `:dot`, `:icon`, `:font-icon`, `:value`; ProgressRing `:active`, `:determinate-active`, `:inactive`. The template parts the code looks up keep WinUI's names (`CloseButton`, `StandardIcon`, `LayoutRoot`), except the two of the port: `PART_ContentPresenter` of InfoBar (WinUI's `ContentArea`) and the arc `PART_Indicator` of ProgressRing. ProgressRing registers `Value`, `Minimum` and `Maximum` on the control, as WinUI does, not through `RangeBase`, and `IsIndeterminate` is `true` by default. `InfoBarPanel` is a structural port of `InfoBarPanel.cpp` (`MeasureOverride`, `ArrangeOverride`); the WinUI theme keeps its own port of the class (`ferroui_themes_winui::primitives::InfoBarPanel`) for the template of its notifications.

| WinUI | Port | Kind | Why |
|---|---|---|---|
| `InfoBar` is a `Control` with its own `Content` and `ContentTemplate`. | `InfoBar` is a `ContentControl`; its template presents the content in `PART_ContentPresenter`. | Representation | #286's model, kept (O3): FerroUI's content controls host their content through that presenter. |
| `InfoBar::UpdateForeground` and `InfoBadge::OnSizeChanged` ask whether `Foreground` and `CornerRadius` are local (`ReadLocalValue(...) == UnsetValue`). | The controls follow it from the priority of the changes of the property (`FerroPropertyChangedEventArgs::priority`): a change at the local priority makes it local, a change of the effective value at a lower priority makes it not local, a change of an animation leaves it. A local value equal to the value it replaces raises no change and is not seen. | Behaviour | Owner decision O5: no `FerroObject::has_local_value`. |
| `InfoBadge.Value` below -1 throws `hresult_out_of_bounds` (`InfoBadge::OnPropertyChanged`). | The value is coerced to -1 and a warning is logged (area `Control`). | Behaviour | A value from markup or a binding must not end the application. |
| `InfoBarAutomationPeer::RaiseOpenedEvent` and `RaiseClosedEvent`: UI Automation notifications with the severity, the title and the message when the bar opens and closes. | Not raised. The peer reports the title and the message as its name when the application gives none, raises the change of its name, and its live setting is assertive for warnings and errors and polite otherwise when the application sets none. | Missing | FerroUI's automation has no notification events; the name and the live setting carry the message. |
| `SetLocalizedLandmarkType(..., "InfoBar")`; the style sets `AutomationProperties.LandmarkType="Custom"` and `IsDialog="True"`. | Left out. | Missing | FerroUI's automation has no custom landmark and no `IsDialog`. |
| The texts of `ResourceAccessor` (`InfoBarCloseButtonName`, `InfoBarCloseButtonTooltip`, `InfoBarIconSeverity*Name`, `ProgressRingName`, `ProgressRingIndeterminateStatus`), localized. | The English texts of `Strings/en-us/Resources.resw`: "Close", "Informational icon", "Success icon", "Warning icon", "Error icon", "ProgressRing", "Busy". | Behaviour | FerroUI has no localized resources of its framework; no resource key is looked up in code. |
| `InfoBar::OnCloseButtonClick` sets `IsOpen(false)`, a cancelled closing `IsOpen(true)`; `ProgressRing::Coerce*` set `Minimum`, `Maximum` and `Value`. | The current value is set (`set_current_value`). | Behaviour | A binding of the property stays, as with FerroUI's other coercions; #286's choice. |
| `InfoBar.Opened` is raised in prerelease builds only (`MUX_PRERELEASE`). | Always raised, after the bar opens. | Behaviour | #286's contract; the event is in WinUI's API at the pin. |
| `CloseButtonClick`, `Closing`, `Closed`, `Opened` are `TypedEventHandler` events. | Handler lists: `close_button_click`, `closing`, `closed` and `opened` return a `Subscription` guard, whose drop removes the handler (`detach()` keeps it); markup subscribes with `CloseButtonClick` and the others. `InfoBarClosingEventArgs` clones share the cancellation. | Representation | The events of FerroUI's plain Rust classes. |
| `CloseButtonStyle` is a `Style`; `ActionButton` is a `ButtonBase`. | `Option<Ref<ControlTheme>>`; `Option<Ref<Button>>`. | Representation | FerroUI's styles of controls are control themes; FerroUI's `Button` is the base of its buttons. |
| The close button gets a `ToolTip` with the text as its content. | The text is the tip (`ToolTip::set_tip`). | Representation | FerroUI's tool tips take any value. |
| `InfoBadge.Value` has the setter `Value(int)`; `ProgressRing.Value` `Value(double)`. | `set_numeric_value` and `set_range_value` (the getters are `value`). | Representation | `set_value` is the setter of properties of every FerroUI object; `set_range_value` is the name `RangeBase` uses. |
| `ProgressRing` plays the Lottie compositions `ProgressRingIndeterminate` and `ProgressRingDeterminate` in the `AnimatedVisualPlayer` of its template (`PlayAsync(0, 1, true)`, `PlayAsync(from, to, false)`, `SetProgress`), coloured with its `Foreground` and `Background`. | The template draws the ring with two `Arc` shapes (PRG-1) and the control moves the angles of `PART_Indicator` as the compositions play: the indeterminate one loops over two seconds (900 degrees of rotation, the arc growing to half the ring and shrinking, linear as its key frames), an increase of the determinate one plays from the old to the new progress at two seconds for the whole ring, a decrease shows at once. The brushes are bound by the template. | Representation | With `ferroui-animated-visuals` linked (its `register_types` installs the ring's `IProgressRingVisualHost`), the ring shows the composition trees of WinUI's `ProgressRingIndeterminate` and `ProgressRingDeterminate` (ported from their LottieGen code), coloured with its solid `Foreground` and `Background`, and the compositor plays them as `UpdateLottieProgress` does: the loop, a growing progress played from the old one, a smaller one shown at once; the arc is hidden. Without the crate the arc stays, so an application that does not use it does not grow. |
| The compositions are driven by the composition clock of Windows. | The ring's `Clock` or the global clock; the ring subscribes only while active, effectively visible, in the visual tree and with a `PART_Indicator`. | Behaviour | FerroUI's animations take their time from a clock. |
| `ProgressRing.DeterminateSource`, `IndeterminateSource` (preview members). | Not ported. | Missing | They take an `IAnimatedVisualSource`, which FerroUI does not have. |
| `ProgressRing::UpdateLottieProgress` divides by the range as it is. | `normalized_value` is 0 for a value that is not a number and for an empty or infinite range, and clamped to 0..1; the properties keep their values. | Behaviour | The arc must get finite angles. |
### 10.3 Input (W6)

`src/FerroUI.Controls/number_box.rs`, `utils/number_expression.rs`, `auto_suggest_box.rs`, `radio_buttons.rs`, `primitives/radio_buttons_panel.rs`, `rating_control.rs`, `rating_item_info.rs` and the peers `automation/peers/number_box_automation_peer.rs`, `auto_suggest_box_automation_peer.rs`, `radio_buttons_automation_peer.rs`, `rating_control_automation_peer.rs`; themes `Controls/NumberBox.xaml`, `Controls/AutoSuggestBox.xaml`, `Controls/RadioButtons.xaml` and `Controls/RatingControl.xaml` of the WinUI theme, with the converted `Resources/RadioButtons_themeresources.xaml` and `Resources/RatingControl_themeresources.xaml` (the NumberBox and AutoSuggestBox resources were already converted for NumericUpDown and AutoCompleteBox, whose themes do not change). Tests: `number_box_tests`, `number_expression_tests` (the evaluator with `f64` and `Decimal`), `auto_suggest_box_tests`, `radio_buttons_tests`, `rating_control_tests` (`ferroui-controls`, with the parts of the templates in `input_test_support`), `multiplication_adds_the_scales` (`ferroui-base`), `the_input_controls_get_their_parts_and_resources_from_the_theme` (`ferroui-themes-winui`). The differences of the templates are NBX, ASB, RBS and RTG of the theme's DEVIATIONS.

The expression evaluator of NumberBox is `ferroui_controls::utils::number_expression`: one public generic function, `evaluate_number_expression`, over the trait `ExpressionNumber`, implemented for `f64` (WinUI's arithmetic, a division by zero is the error kind NumberBox turns into NaN) and for `Decimal` (exact, with overflow reported; `Decimal` gets `checked_mul` for it), so that `NumericUpDown` can evaluate expressions without a conversion to `f64` (W7). The peers of NumberBox raise the changes of `SmallChange` and `LargeChange` with the identifiers of W1.

Where #286 differed from WinUI, the port follows WinUI: the text of NumberBox's text box is input until it is committed (#286 copied every keystroke into `Text`), a change of `ValidationMode` validates the text without coercing the value, and the caption of RatingControl is always present (#286 hid it while empty). #286's Rust templates, its resource lookups (the brushes and sizes of RatingControl) and its colour literals are gone: the templates and the resources are the control themes of the WinUI theme.

| WinUI | Port | Kind | Why |
|---|---|---|---|
| NumberBox's `NumberFormatter`, an `INumberFormatter2` that is also an `INumberParser`; by default a regional `DecimalFormatter` of the user (one integer digit, no fraction digits). | The trait `INumberBoxNumberFormatter` (`format_double`, `parse_double`); by default `InvariantNumberBoxNumberFormatter` (the shortest text that reads back as the number, Rust's parsing). | Behaviour | FerroUI has no globalization formatters; an application supplies a regional formatter. |
| NumberBox's display rounder, an `IncrementNumberRounder` with ten significant digits and `RoundHalfUp`. | A function that rounds the decimal digits of the value to ten significant digits, a tie toward positive infinity. | Representation | No WinRT rounders; the rounding is the same. |
| NumberBox updates and commits the text only through its text box (`UpdateTextToValue`, `UpdateValueToText` do nothing without one). | Without a template the control formats the value into `Text` and commits `Text` as input. | Behaviour | The Fluent and Simple themes have no template for the control (section 5.1); the value and the text stay consistent without one. |
| NumberBox listens to `PreviewKeyDown` and `KeyUp` of its text box; GamepadA and GamepadB. | A handler of the tunnel route of the key down event of the box while its text box has the focus, and `OnKeyUp` of the box; the gamepad buttons are the Enter and Escape of FerroUI's key events. | Representation | FerroUI's preview of an event is its tunnel route. |
| The value NumberBox sets in code (`Value(...)`, a local value). | A current value (`set_current_value`), which keeps a binding of `Value`. | Behaviour | The FerroUI convention for values a control sets. |
| The localized strings of NumberBox (`NumberBoxUpSpinButtonName`, `NumberBoxMinimumValueStatus`, ...) and of RatingControl's peer (`BasicRatingString`, `RatingUnset`, ...). | The English strings of WinUI's resources, written in the code. | Missing | FerroUI has no localized resources of the controls. |
| NumberBoxAutomationPeer raises the change of `Value` only. | The peer also raises the changes of `Minimum`, `Maximum`, `SmallChange` and `LargeChange` (the identifiers of W1). | Behaviour (addition) | UI Automation clients see the range change, as with the range peers of the framework. |
| `NumberBoxParser`: no bounds; `null` for every error. | `evaluate_number_expression` rejects an input longer than 64 KiB or with more than 4096 tokens and reports the kind and the offset of an error; it is generic over `f64` and `Decimal`. | Behaviour (addition) | Bounded work for input from the user; one evaluator for NumberBox and NumericUpDown. |
| NumberBox's `InputScope`, `SelectionFlyout`, `SelectionHighlightColor`, `TextReadingOrder`, `PreventKeyboardDisplayOnProgrammaticFocus`. | Not ported. | Missing | No counterparts in FerroUI's text box. |
| The events of NumberBox and AutoSuggestBox are `TypedEventHandler<sender, args>`. | Handlers of the arguments (`value_changed`, `text_changed`, `suggestion_chosen`, `query_submitted`), disposable; the markup events pass the sender. | Representation | The convention of the plain events of FerroUI's controls. |
| AutoSuggestBox derives from ItemsControl with a `Header` of its own. | It derives from `HeaderedItemsControl` (`Header` and `HeaderTemplate`). | Representation | The upstream base with a header; `HeaderTemplate` is an addition. |
| AutoSuggestBox finds `QueryButton` in the template of its text box. | `QueryButton` is a part of the AutoSuggestBox template, the inner right content of its text box (theme ASB-2). | Representation | The text box theme is shared with AutoCompleteBox, whose template has no query button. |
| AutoSuggestBox's keys (`OnKeyDown` of the text box) and the click of a suggestion (`ItemClick` of the ListView). | #286's handling on the tunnel route: Up and Down move through the suggestions and back to the typed text, Escape and Tab restore the typed text and close the list, Enter submits the selected suggestion; the release of the left button over a suggestion submits it. | Behaviour | A reimplementation, not a line-by-line port of the 3,000 lines of `AutoSuggestBox_Partial.cpp`. |
| AutoSuggestBox: `AutoMaximizeSuggestionArea`, `LightDismissOverlayMode`, `TextBoxStyle`, `HeaderPlacement`, input validation, the list above the box when there is no room below, a negative `MaxSuggestionListHeight` as the available height, the inking button. | Not ported; a negative height is infinite. | Missing | Candidates for later. |
| RadioButtons is a Control with an `ItemsRepeater` (`InnerRepeater`) and its own `SelectedIndex`, `SelectedItem` and `SelectionChanged`. | An items control (`HeaderedSelectingItemsControl`) whose selection is the selecting items control's; the header part is `PART_HeaderPresenter`. | Representation | FerroUI's RadioButtons reuses the upstream selection and containers (`RadioButton`). |
| `ColumnMajorUniformToLargestGridLayout` (a layout of the repeater, in Primitives). | `primitives::RadioButtonsPanel`, a public panel with `ColumnSpacing` and `RowSpacing`, the items panel the WinUI theme gives the group with `RadioButtonsColumnSpacing` and `RadioButtonsRowSpacing`; it reads `MaxColumns` from the group. | Representation | The theme takes the spacing from the resources (#286 wrote 7 and 8 in a private panel); a theme can only name a public type. |
| `RadioButtons::Select` checks the container of the new selection and unchecks the old one; the framework unchecks the other radio buttons of the parent. | The control checks the container of the new selection and relies on the radio button group manager to uncheck the others (the containers are logical children of the group without a group name); it unchecks the old container itself only when no container is checked instead (a cleared selection, or a container that is not realized), which the group manager never does. A container realized after its selection is checked when it is prepared. | Behaviour | One owner of the exclusive check; #286 rewrote the checked state of every container on each change, besides the group manager. |
| `MaxColumns` less than 1 throws `hresult_invalid_argument`. | Coerced to 1, with a warning in the log. | Behaviour | No panic from markup or input. |
| RadioButtons' keys and focus (`OnChildPreviewKeyDown`, `MoveFocus`, `OnGettingFocus`). | #286's handling: the arrow keys move the focus and the selection to the next enabled button without wrapping, Left and Right to the nearest button of the next column, Ctrl with an arrow key moves the focus only, Tab enters at the selected button. | Behaviour | A reimplementation, not a line-by-line port. |
| RadioButtonsAutomationPeer is a plain group. | The peer of a selecting items control: a group with the selection pattern. | Behaviour (addition) | The upstream peer of the base class. |
| RadioButtons' element factories and `DataTemplateSelector` as `ItemTemplate`. | Not ported. | Missing | FerroUI's data templates select themselves. |
| RatingControl creates its items from the DataTemplates `BackgroundGlyphDefaultTemplate`, ... that it looks up in the resources of the application, and reads `RatingControlFontSizeForRendering` and `RatingControlItemSpacing` in code. | The control creates text blocks or images itself, as large as the font size the template gives its stack panels, which also give the spacing and the unselected foreground (theme RTG-1). | Representation | No template is built and no resource is read by the controls (section 5.1). |
| RatingControl's layout of the items (scaled to half their size with -8 margins, a TranslateTransform to centre them, the caption margin computed in code). | Each item is drawn at half its size in a cell of half its width; no transform; the caption margin is in the template (theme RTG-2). | Representation | #286's layout, without its literals. |
| The default `ItemInfo` of RatingControl's style, the shared resource `MUX_RatingControlDefaultFontInfo`. | Each control creates its default `RatingItemFontInfo` with the same glyphs. | Behaviour | A change of the glyphs of one control changes no other. |
| RatingControl's composition animations of the scale of the items (`ApplyScaleExpressionAnimation`). | The control sets the scale of the items as the pointer moves. | Missing | No composition animations in FerroUI. |
| RatingControl's gamepad focus engagement (`IsFocusEngagementEnabled`, GamepadA, GamepadB, `FocusEngaged`). | Not ported (#286 had an engagement of its own, which is not taken). | Missing | FerroUI has no focus engagement. |
| RatingControl handles the pointer on `RatingBackgroundStackPanel`. | The control handles the pointer events and reads the position over the background stack panel. | Representation | #286's handling. |
| RatingControl's coercion keeps a NaN `Value` or `PlaceholderValue`. | NaN is coerced to -1 (not set), with a warning in the log. | Behaviour | #286 rejected NaN with a panic; NaN draws no state. |
| RatingControlAutomationPeer raises the change of `ValuePatternIdentifiers.ValueProperty` with the numbers of the rating. | The change of the value pattern carries the text of the rating ("Rating, 3 of 5"). | Behaviour | The value of the value pattern is that text. |

### 10.4 Navigation (W8)

`src/FerroUI.Controls/frame.rs`, `frame_page.rs`, `navigation.rs`, `navigation/page_stack_entry.rs` (the module `ferroui_controls::navigation`, markup namespace `FerroUI.Navigation`, not in the default XML namespace), `navigation_view.rs`, `navigation_view_events.rs`, `navigation_view_item.rs`, `primitives/navigation_view_template_settings.rs` and the peers `automation/peers/navigation_view_automation_peer.rs`, `navigation_view_item_automation_peer.rs`; themes `Controls/Frame.xaml` and `Controls/NavigationView.xaml` of the WinUI theme (the NavigationView resources were already converted for DrawerPage and TabbedPage, which keep their themes; `PaneToggleButtonStyle`, the text styles of `Controls/DrawerPage.xaml` and the back button styles of `Controls/NavigationPage.xaml` are shared). Tests: `frame_tests` (with the setters of markup), `navigation_view_tests`, `navigation_view_item_tests` (`ferroui-controls`, with the parts of the templates in `navigation_test_support`); `frame`, `navigation_view`, `navigation_view_item`, `navigation_view_item_header`, `navigation_view_item_separator` and `the_navigation_controls_get_their_parts_from_the_theme` of `control_templates`, and the document tests (`ferroui-themes-winui`); the view builder tests of FramePage and the navigation types (`scripts/test_generate_view_builders.py`). The differences of the templates are FRM, NVW, NVI, NVH and NVS of the theme's DEVIATIONS.

`Frame` is synchronous and type-driven (section 7): `navigate`, `go_back` and `go_forward` raise `Navigating` (which can cancel), call `on_navigating_from` of the old page, take the page from the cache or create it, set the content, commit the journal, raise `Navigated` and call `on_navigated_from` and `on_navigated_to`; a navigation requested during a navigation is ignored. The journal is `navigation::NavigationStack`, the live back and forward stacks, also an items source; an edit during a navigation, out of range or with an entry of another frame is an error. The cache keeps pages of the mode `Enabled` up to `CacheSize`, the least recently shown first out, and pages of the mode `Required` whatever the size once admitted. `FramePage` is WinUI's `Page`; its name keeps `Page` for the upstream page.

`NavigationView` keeps #286's behaviour code (O3) without its Rust templates: #286 built a SplitView template, the rows, presenters, chevron buttons and popups of the items in code and set brushes and sizes on them; the template is now WinUI's `NavigationView.xaml`, and the code does what WinUI's code does with the parts: it sets the display mode and the open pane of `RootSplitView`, swaps the pane header, custom content, footer and auto suggest box between the content controls of the left and the top pane, moves the pane title between the toggle button, `PaneTitlePresenter` and `PaneTitleOnTopPane`, sets the margins the back button needs, the values of `TemplateSettings` and WinUI's visual states as pseudo-classes. `NavigationViewItem` sets the states of WinUI's item presenter as its own pseudo-classes, indents its `ContentGrid` by 31 per level (`c_itemIndentation`; #286 used 16), shows its selection indicator for itself or for a collapsed ancestor of the selected child, and moves its children host into `ChildrenFlyout` in the top pane and in a closed compact pane, as WinUI moves its repeater. Header and separator set their states and indentation the same way.

| WinUI | Port | Kind | Why |
|---|---|---|---|
| `Frame.CacheSize` is read as an unsigned number (`OnPropertyChanged2`): a negative size is an unbounded cache. | A negative size from markup, a binding or a style is coerced to 0 and logged (area `Control`); `set_cache_size` returns `NavigationError::InvalidCacheSize` and changes nothing. | Behaviour | No panic and no unbounded cache from markup; #286 panicked in the setter. |
| `Frame.Navigate`, `SourcePageType` and the journal take a `TypeName` (`System.Type`), and the frame activates the page by reflection. | They take a `PageType`: `PageType::of::<MyPage>()` (the default constructor of the page, reached statically) or `PageType::for_factory::<MyPage>()` (pages a page factory creates); markup gives `{x:Type local:MyPage}`. A `&'static TypeInfo` still converts, creating the page by reflection (deprecated, #625). | Representation | Typed navigation (B3 of #612; DEVIATIONS.md, WinUI navigation). |
| Setting `Frame.SourcePageType` navigates; a null or invalid type fails with the error of `Navigate`. | The setter of the property (markup) logs the error and leaves the frame as it is; `set_source_page_type` returns it. | Behaviour | #286 panicked in the setter; a value from markup must not end the application. |
| `Navigate`, `GoBack`, `GoForward` return `bool` or fail with an `HRESULT`; the page is activated from its type name. | `Result<bool, NavigationError>` and `Result<(), NavigationError>`; the page comes from a `PageFactory` registered for its type (`register_page_factory`) or from the default constructor of the type; a factory of another type is `FactoryTypeMismatch`. | Representation | Rust errors; FerroUI types have no activation by name, and a factory lets an application inject its pages. |
| A navigation requested from a handler of a navigation. | Ignored: `navigate` returns `Ok(false)`, `go_back` and `go_forward` `Ok(())`. | Behaviour | #286's guard of the synchronous navigation. |
| `Navigate(Type, Object, NavigationTransitionInfo)`, `PageStackEntry.NavigationTransitionInfo`. | `Frame::navigate_with_transition`, `PageStackEntry::navigation_transition_info`, `NavigationTransitionInfo` (Entrance, DrillIn, Suppress, SlideFromRight, SlideFromLeft, SlideFromBottom). | Adapted | The new page's opacity and translation animate for 300 ms; going back plays the reverse of the entry's slide. DrillIn fades without WinUI's scale. |
| `RecommendedNavigationTransitionInfo` of the arguments of NavigationView (`CreateNavigationTransitionInfo`). | `recommended_navigation_transition_info()` of `NavigationViewSelectionChangedEventArgs` and `NavigationViewItemInvokedEventArgs`: in the top pane `SlideFromRight` or `SlideFromLeft` by the order of the previous and the next item, `SlideFromRight` from the overflow menu, otherwise `Entrance`. | Ported | Passed to `Frame::navigate_with_transition`. |
| `FrameNavigationOptions.TransitionInfoOverride`, `ContentTransitions`. | Not ported. | Missing | The transition is passed to the navigation; there is no transition collection on the frame. |
| `Frame.GetNavigationState`, `SetNavigationState`; `Page.TopAppBar`, `BottomAppBar`. | Not ported. | Missing | No serialization of the journal; no app bars of pages. |
| The events of `Frame` and `NavigationView` are `EventHandler` and `TypedEventHandler` events. | Handler lists (`navigating`, `navigated`, `selection_changed`, ...) that return a `Subscription` guard (dropping it removes the handler, `detach()` keeps it); markup subscribes with the event names and gets the sender. Clones of the arguments share `Cancel` and `Handled`. | Representation | The plain events of FerroUI's controls. |
| `Frame.BackStack` and `ForwardStack` are `IVector<PageStackEntry>`. | `navigation::NavigationStack`, a live list whose edits return a `Result` (`NavigationPending`, `IndexOutOfRange`, `EntryOwnedByAnotherFrame`); it is also an items source of bindings. | Representation | Rust errors where WinUI fails a collection call. |
| `Page.Frame` and the entries of the journal reference their frame. | Held weakly: a page or a journal kept by the application keeps no frame alive. | Representation | Reference counting without cycles. |
| NavigationView realizes its items with `ItemsRepeater`s and selects with a hierarchical `SelectionModel` (`IndexPath`); `NavigationViewItemsFactory`. | Stack panels whose children the control realizes from `MenuItems`, `MenuItemsSource`, `FooterMenuItems` and the child items; the containers of data items are reused across edits; the selection is `SelectedItem` with `IsSelected` and `IsChildSelected` of the containers. | Missing | Follow-up F1, on the repeater crate (#269). |
| `NavigationViewItemPresenter` (primitives) and `NavigationViewItemPresenterTemplateSettings` (`IconWidth`, `SmallerIconWidth`). | Not ported: the template of the item holds the presenter's template, the item sets the presenter's states, and the pointer-over state is that of the row (`LayoutRoot:pointerover`), since an item is under the pointer while an item below its row is; the icon column is bound to `SmallerPaneToggleButtonWidth` of the navigation view, the same value (NVI-1, NVI-4). | Missing | The presenter is a template part of WinUI's item with no use of its own; a public presenter type is a candidate for F1. |
| The overflow of the top pane: `TopNavOverflowButton` and its flyout, `TopNavigationViewDataProvider`, `OverflowLabelMode`, the measure that moves items to the overflow (`HandleTopNavigationMeasureOverride`, `ShrinkTopNavigationSize`, `SelectOverflowItem`). | The measure computes, from the widths of the top-level items cached while they were in the pane, which items stay in `TopNavMenuItemsHost`: in their order, the selected item always, at least one, and back only with the 5 px grace width of WinUI; the others are in `TopNavMenuItemsOverflowHost` of the popup `TopNavOverflowFlyout`, in the state `:on-top-navigation-overflow`. The button opens the popup, an item invoked there closes it, and a selected item moves into the pane. No data provider: the containers move between the two hosts. `OverflowLabelMode` (deprecated in WinUI) is not ported (NVW-4). | Adapted | The same end state as WinUI's incremental moves, from one pure function (`navigation_view_top_overflow`). |
| The selection indicator (`AnimateSelectionChanged`, `PlayIndicatorAnimations`). | Composition scalar keyframes of `Offset`, `Scale`, `CenterPoint` and outgoing `Opacity`, completed by a composition scoped batch. Shared with TabControl templates that expose an indicator. | Representation | The original keyframes include the indicator's local layout offset. See [selection-indicator-animations.md](selection-indicator-animations.md). |
| The motion of the pane: the `VisualTransition`s of `DisplayModeStates` of the split view and those of `PaneOverlayGroup` with `ShadowCasterEaseOutStoryboard` (`ShadowCasterTransform.TranslateX` from the split view's `NegativeOpenPaneLengthMinusCompactLength` to 0 and the opacity from 0 to 1 in 350 ms with the key spline 0.1,0.9 0.2,1.0, back in 120 ms). | The split view animates its pane (`Controls/SplitView.xaml` of the WinUI theme). `ShadowCaster` moves and fades with the pane by composition key frame animations of `Offset.X` and `Opacity` of its composition visual (`navigation_view_pane_shadow.rs`), with WinUI's durations and easings; the opacity of the element is set when the scoped batch completes. Changes before the control is loaded, with animations disabled by the platform settings or without a compositor are not animated. | Adapted | The motion runs on the compositor of the renderer (GPU in every backend), not in the layout. |
| The remaining animations: the header text, the `AnimatedIcon`s of the chevron, the settings item and the back button. | Not ported; the chevron glyph turns by a rotation (NVI-3, NVI-6). | Missing | Lottie work. |
| The shadow of the overlaying pane (`SetDropShadow`, `UnsetDropShadow`, `ShadowCasterEaseOutStoryboard_Completed`, `PaneOverlayShadowDepth`). | Ported: when the pane opens in the compact or the minimal display mode, `ShadowCaster` (as wide as the open pane, the compact pane in `ListSizeCompact`, 0 in `PaneCollapsed`) casts a `ThemeShadow` at the elevation of the resource `PaneOverlayShadowDepth` (16 without it); when it closes, the shadow is removed after the ease out. The theme shadow is drawn by the existing GPU path of theme shadows (NVW-5). | Ported | - |
| The shadow of the children flyout. | Not drawn. | Missing | Follow-up F3 (#326). |
| The acrylic background of the pane (`NavigationViewDefaultPaneBackground`, `NavigationViewTopPaneBackground`). | The fallback colours of the converted resources. | Missing | Follow-up F2 (#325). |
| The title bar padding (`IsTitleBarAutoPaddingEnabled`, `UpdateTitleBarPadding`, `TemplateSettings.TopPadding` from `CoreApplicationViewTitleBar`, null in a desktop application). | `IsTitleBarAutoPaddingEnabled` (default `true`); `TopPadding` is the top of the `WindowDecorationMargin` of the window while it is extended into its decorations (`IsExtendedIntoWindowDecorations`) and not in full screen, and the navigation view is at the top of the window; 0 otherwise. It follows the changes of those properties of the window and of the position after a layout; changes below 0.1 are ignored, as in WinUI. | Adapted | FerroUI's extended client area is the extended title bar. |
| `ShoulderNavigationEnabled` (`NavigationViewShoulderNavigationEnabled`), `BumperNavigation`, `SelectSelectableItemWithOffset` and the keys `GamepadLeftShoulder`, `GamepadRightShoulder` of `OnKeyDown`. | Ported: in the top pane, the shoulder keys select the previous or the next item of the selected item's list that selects on invocation (separators, headers and the items of the overflow menu are skipped), continuing from the end of the primary list in the footer (with the settings item while it is shown) and back; `WhenSelectionFollowsFocus` (the default) acts only while `SelectionFollowsFocus` is `Enabled`. `Key::GamepadLeftShoulder` and `Key::GamepadRightShoulder` are new members of `Key` (not in upstream); the Android backend maps `KEYCODE_BUTTON_L1` and `KEYCODE_BUTTON_R1` to them. | Ported | The other backends have no gamepad key input. |
| The gamepad view key and the system back key (`GamepadView`, `GoBack`, `XButton1`), `MenuItemContainerStyleSelector`. | Not ported. | Missing | No such keys or style selectors in FerroUI. `MenuItemTemplateSelector` is ported (section 10.18). |
| `TemplateSettings` visibilities are `Visibility`. | `bool`s with WinUI's names, bound to `IsVisible`. | Representation | FerroUI's visibility is `IsVisible`. |
| `RootSplitView.IsPaneOpen` is bound two way to `IsPaneOpen`; `PaneOpening`, `PaneOpened`, `PaneClosed` and `PaneClosing` are forwarded from the split view. | The control sets the current value of the split view's `IsPaneOpen` and follows its changes (a light dismissal); it raises `PaneOpening` and `PaneOpened` when `IsPaneOpen` becomes true, `PaneClosing` (unless the split view's closing raised it) and `PaneClosed` when it becomes false (NVW-12). | Behaviour | #286's model: one source of the pane state and of its events, also without a split view. |
| `NavigationViewItem` is invoked by the pointer through its presenter (`OnPresenterPointerPressed`, `OnPresenterPointerReleased`, `OnNavigationViewItemClicked`) and by the keys of `NavigationView::OnNavigationViewItemKeyDown`. | The item handles the pointer itself (pressed and released over it with the primary button; a release over `ExpandCollapseChevron` that was pressed there toggles the expansion), Enter and Space invoke it, the arrows expand, collapse and move as #286 did. | Behaviour | No presenter control; #286's keyboard handling. |
| The settings item has an `AnimatedIcon` (Settings, falling back to the Setting symbol), the localized name and, in the top pane, `MUX_NavigationViewSettingsItemStyleWhenOnTopPane`. | The `SymbolIcon` of `Symbol::Setting`, the name "Settings", and in the top pane no content (the icon-only state of the item, NVI-9). | Representation | No animated icons; one template of the items. |
| The localized texts (`SR_SettingsButtonName`, `SR_NavigationButtonOpenName`, `SR_NavigationButtonClosedName`, the back and close tool tips). | The English texts "Settings", "Close Navigation", "Open Navigation", "Back"; an item without content and name is named "Navigation item" (#286). | Missing | FerroUI has no localized resources of the controls. |
| `IsBackButtonVisible` `Auto` hides the back button on Xbox. | `Auto` shows it. | Behaviour | No Xbox form factor. |
| A NavigationViewItem that contains itself or an ancestor (a cycle of items). | The child is left out and a warning is logged. | Behaviour (addition) | #286 asserted; a cycle from markup or data must not end the application. |
| `NavigationViewItemAutomationPeer` reports `PositionInSet`, `SizeOfSet` and `Level`; `NavigationViewAutomationPeer::RaiseSelectionChangedEvent`. | Not reported; the change of the selection is raised as a change of the `Selection` property of the selection pattern. | Missing | No position-in-set members of FerroUI's peers; the selection pattern carries the change. |
| `PaneToggleButtonStyle` and `MenuItemContainerStyle` are `Style`s. | `Option<Ref<ControlTheme>>`; the container theme is applied to the containers at the style priority. | Representation | FerroUI's styles of controls are control themes. |

### 10.5 TitleBar (W8c)

`src/FerroUI.Controls/title_bar.rs`, `primitives/title_bar_template_settings.rs`, `automation/peers/title_bar_automation_peer.rs`; tests `title_bar_tests.rs` and the catalog shell tests.

| WinUI | Port | Kind | Why |
|---|---|---|---|
| The insets, drag regions, activation and title of `AppWindow` (section 5.3). | `Window::caption_button_insets`, `WindowDecorationProperties` roles, `WindowBase::is_active`, `Window::title`. | Representation | FerroUI's window chrome. |
| `AutoRefreshDragRegions` false: one pass over the content after its first `LayoutUpdated`; true: a pass after each. | The bar finds the interactive elements of its content when the template, the content, the headers or the buttons change, when it joins a window and on `RecomputeDragRegions`; `AutoRefreshDragRegions` is stored but changes nothing yet. | Missing | No `LayoutUpdated` subscription per element; the roles stay on the elements. |
| `TitleBarTrace` (debug output). | Not ported. | Missing | Diagnostics of the WinUI build. |
| `TitleBar` passes `RightToLeft` insets swapped. | The same, from `FlowDirection`. | - | - |

### VisualStateManager

WinUI's visual state manager (`docs/porting/winui-calculator-gaps.md`, section 5; module
`ferroui_controls::visual_state`). Differences from WinUI:

| ID | WinUI | FerroUI | Kind | Since |
|---|---|---|---|---|
| VSM-D1 | The groups are on the first visual child of the control (`Control.ImplementationRoot`): the root of the template, or the content of a `UserControl` or `Page`, which have no template. | The root of the template when it has groups (or a custom manager), else the content of a content control or of a content page that is a control with groups. | Representation: FerroUI's user control and page are templated; the same groups are found. | #338 |
| VSM-D2 | `x:Name` of a group or a state registers it in the name scope (deferred names, `VisualStateGroupCollection.cpp`). | The name is set; the group or state is not registered, so `find_name` does not find it. | Missing | #338 |
| VSM-D3 | A setter whose target is not found fails the change of state with an error. | The compiler reports a target whose name is not in the name scope of the setter (an error of the document); at run time a setter whose name is not found when the state applies, whose target is gone, or that has no property is skipped with a warning (area `Control`), and the other setters apply. | Behaviour | #338 |
| VSM-D4 | Setters of built-in properties are set synchronously and once more through a deferred operation on the next tick (`VisualStateSetterHelper.cpp`). | Set once, synchronously, at `BindingPriority::Animation`. | Representation: FerroUI's property store has no deferred animated values. | #338 |
| VSM-D5 | A setter of a property that has no animation layer does not exist in WinUI (every dependency property has one). | A direct property has no priorities: the setter sets its value, and the value it had is set back when the state is left. | Behaviour | #338 |
| VSM-D6 | Storyboards, `VisualTransition` and state triggers. | Not yet: they land in VSM-2 to VSM-4 (`winui-calculator-gaps.md`, section 8). | Missing (pending) | #338 |
| VSM-D7 | The target of a setter is its element name (`TargetPropertyPath` keeps `m_targetName`, or an explicit target object), resolved in the name scope of the template or the page when the state applies (`ResolveTargetObjectForVisualStateSetter`), so a setter may name an element declared after it. | The same: the compiler writes `TargetName`; an explicit `Target` object is used as it is. The name is found among the elements of the template (its root and template descendants) when the groups are on the root of a template, else in the nearest name scope of the element that has the groups and its logical ancestors (the scope of the document). | Representation: FerroUI does not attach the name scope of a template to its root, so the elements of the template are searched instead; the same element is found. | #338 |

### 10.6 WinUI XAML importer and x:Bind (W9)

The crate `ferroui-markup-xaml-winui` (`src/Markup/FerroUI.Markup.Xaml.WinUI`; the facade feature `winui-xaml`). Nothing in it changes the default loader or the ordinary bindings: an application opts in.

- **Importer** (`importer/`): `migrate_winui_xaml(xaml, &WinUIXamlOptions)` rewrites a WinUI document into FerroUI's XAML.
  - The edits are namespace-aware, keep the byte ranges of the original, and never reserialize the document (roxmltree).
  - The WinUI namespaces map to FerroUI's (`Microsoft.UI.Xaml.Controls` to `FerroUI.Controls`, `Microsoft.UI.Xaml.Navigation` to `FerroUI.Navigation`, and so on).
  - Audited type and member mappings with a diagnostic replace the rest, such as WinUI's `ColorPicker`, which becomes FerroUI's `ColorPicker` with `DisplayMode="Inline"`, the `#AARRGGBB` hex input and WinUI's default of no alpha editors, with `IsAlphaEnabled` as `IsAlphaVisible` (#1449). An explicit type mapping can still name `ColorView`.
  - A `Grid`, `StackPanel` or `RelativePanel` with `BorderThickness`, `BorderBrush`, `CornerRadius` or `Padding`, which the FerroUI panels do not have, is wrapped in a `Border` that takes them, with the background and the members that place the panel in its parent; the panel keeps its name and its other members (`WXAML2007`). A root with `x:Class` and the property element form are reported (`WXAML1013`).
  - What has no implementation is reported, not hidden, with the codes `WXAML0001` to `WXAML2007` and the source span of the original (`WinUIXamlMigration`, `WinUIXamlDiagnostic`).
- **Loading** (`load.rs`): `load_winui`, `parse_winui` and `parse_winui_as` migrate the document, then load it with the run-time loader. A fresh root is loaded inside `xaml_error_scope::with_xaml_errors` (W2), so a deferred resource error comes back as `Err` (without unwinding, so with `panic = "abort"` too). The entry points register the crate's types. A build-time compiler is fed the same migrated document.
- **x:Bind** ([x-bind.md](x-bind.md), #525, X6): the importer keeps `{x:Bind ...}` and the directives `x:Phase`, `x:DefaultBindMode`, `x:Load` and `x:DeferLoadStrategy` as written. The XAML compiler (the run-time loader and the Rust emitter) maps x:Bind onto `XBindExtension` of `ferroui-markup-xaml`, the one compiled-binding core of both dialects, and checks it with WinUI's messages. `WinUIXBindPolicy::Compile` is the default; `WinUIXBindPolicy::Reject` reports every x:Bind of the document (`WXAML1007`). The importer itself reports only an x:Bind nested in an x:Bind (`WXAML1007`, WinUI's `XamlCompiler_XBindInsideXBind`). The property-path adapter of W9 (`WinUIBindExtension`, `WinUIBinding`, `WinUIBindingScope`, `WinUIBindings`, its diagnostic `WXAML2004` and the event-target table that rejected an x:Bind of an event) is removed; a host uses the `XBindings` of the core (`XBindings::get_for_root`, `initialize`, `update`, `stop_tracking`), or relies on its automatic initialization.

| WinUI | Port | Kind | Why |
|---|---|---|---|
| The XAML compiler generates `x:Bind` code: property paths, named elements, attached and static members, casts, integer and string indexers, functions with path and literal arguments, `BindBack`, converters, `FallbackValue`, `TargetNullValue`, event bindings, `x:Phase`, `x:DefaultBindMode`, `x:Load` and `x:DeferLoadStrategy`, typed `DataTemplate` and `ControlTemplate` scopes. | The same forms, compiled by the x:Bind core into typed accessors (the Rust emitter) or invokers (the run-time loader); WinUI's diagnostics are compile or load errors with the source position (x-bind.md, sections 3.7 and 3.9 to 3.12). | Supported | One core for FerroUI XAML and WinUI XAML. |
| The generated code initializes the bindings of a page during `Loading` (a `Window` on `Activated`), and a template instance on `DataContextChanged` until a container drives it through `ProcessBindings`. | A document root is initialized when it is attached to a visual tree (a `Window` when it is activated); a typed template instance when its data context changes to an item, or phase by phase through `IDataTemplateComponent`. A root that is not a visual is initialized with `XBindings::initialize`; a root that is already in a tree when a document populates it (a designer, hot reload) is initialized, or updated, by the population (`XBindings::update_populated`, #525, X7). | Behaviour | The framework has no `Loading` event; the attach to a visual tree follows construction and code-behind (x-bind.md, sections 3.13 and 6). |
| x:Bind needs code-behind (`XamlCompiler_XBindWithoutCodeBehind`); a path cannot start with an attached property. | A document without `x:Class` binds to the type of its root element; `{x:Bind (Grid.Column)}` reads the attached property of the root. | Behaviour | A superset of WinUI (x-bind.md, section 3.2); a valid WinUI document is unaffected. |
| A cast converts a number, a static field is a source, a `bool` function binds to `Visibility`, `SuspendRendering` keeps a phased element in the layout, `UnloadObject` releases a loaded element. | A cast is a type test; static members are properties; the framework's visibility is a `bool`; a phased element is hidden through `IsVisible`; `x:Load="True"` cannot be unloaded. | Behaviour | The deviations of the core (x-bind.md, sections 3.9 to 3.12). |
| The generated `Bindings` field of a page (`this.Bindings.Update()`). | `MyPage::bindings()`, generated in the class file of a class document that uses x:Bind, returns the `XBindings` of the instance (`Option`, before the document has populated it). | Representation | A method over `XBindings::get_for_root` instead of a field (x-bind.md, section 3.13). |
| Sources and named elements are kept alive by the managed collector. | The bindings hold their root, its sources and named elements weakly; the root owns its bindings. | Representation | Rust ownership without cycles, as the native binding engine. |

Tests: `importer_tests` (the migration, its diagnostics, x:Bind and its directives kept as written, the `Reject` policy and the loading entry points), `x_bind_tests` (WinUI documents on the core: initialization on attach, `x:DefaultBindMode`, `x:Load`, `x:Phase`, the core's WinUI-worded diagnostics as load errors) and `compiled_tests`. In `compiled_tests` the same migrated documents run through the interpreter and through the Rust emitter, whose output, `fixtures/winui_bindings.generated.rs`, is checked in and compared with the current compiler. The WinUI Gallery runs WinUI's x:Bind on the core: the preview of every catalog sample with x:Bind, a WinUI document after the Binding page's "Binding between controls", and the native pages that keep the x:Bind of their source (`samples/WinUIGallery/x_bind_tests.rs`, #525, X7).

### 10.7 WinUI Gallery (W10a)

The sample `samples/WinUIGallery` (package `winui-gallery`, not published) ports WinUI Gallery at `14061eea`: the whole pinned catalog (126 pages, 350 sample definitions with their original source, path and SHA-256), and native examples for a reviewed subset of the pages, each `partial` in `port-status.json`. It is #286's sample, adapted to the controls as they landed:

| #286 | Port | Why |
|---|---|---|
| The WinUI XAML loading entry points on `FerroRuntimeXamlLoader` (`ferroui_markup_xaml_loader::winui`). | The crate `ferroui-markup-xaml-winui` (W9, O4): `parse_winui_as`, `WinUIXamlOptions`, `migrate_winui_xaml`. | Where the importer landed. |
| The tests call `RatingControl::select_rating`, `NumberBox::commit_input` and `AutoSuggestBox::submit_query`. | The tests raise key events, as a user does: Right, Home and End on the rating control, the key-up of Enter on the number box, Enter on the suggestion box. | Those members are private in WinUI (`SetRatingTo`, `ValidateInput`, `SubmitQuery`) and stayed crate-private in W5 and W6. |
| The AutoSuggestBox has a template in Rust, with the parts `PART_TextBox` and `PART_SuggestionsList`. | The template of the WinUI theme (O2), with WinUI's parts `TextBox` and `SuggestionsList`; the two tests that open its suggestions run under the WinUI theme in a window. | No template in Rust. |
| `VALIDATION.md`, the per-run evidence under `docs/porting/winui-gallery/`, the name baseline `existing_api.py`. | Not taken. | O8, O9. |

The workflow `winui-gallery.yml` runs the tests of the sample and checks its desktop and capture binaries on the paths of the sample and the WinUI controls (O12); it renders every page, the WinUI controls in the dark theme and the NavigationView compositions nightly and on demand. The scanner of the gallery is W10b (section 10.8).

#### G1: pages of the controls on main (#418)

Phase G1 of the full port (#418) gives the pending pages whose control is on main their native examples. A page is `ported` when every catalog example of it has a native adaptation with its events and bindings, or is `not-applicable` with the Windows-only API recorded in `port-status.json`; otherwise `partial`. The state is in `examples::ADAPTATIONS` (`page!(ported ...)`), shown on the page, and the test `adaptation_port_states_match_port_status` checks it against `port-status.json`.

| Page | Examples | State | Rust | Tests |
|---|---:|---|---|---|
| ThemeShadow | 1 of 1 | ported | `materials_samples.rs` | `materials_samples_tests.rs` |
| Acrylic | 3 of 3 | ported | `materials_samples.rs` | `materials_samples_tests.rs` |
| SystemBackdrops | 3 of 3 | ported | `window_samples.rs` | `window_samples_tests.rs` |
| TitleBar | 3 of 3 | ported | `window_samples.rs` | `window_samples_tests.rs` |
| AppWindow | 7 of 7; no compact overlay presenter (a topmost window), no icon file | ported | `app_window_samples.rs` | `app_window_samples_tests.rs` |
| AppWindowTitleBar | 3 of 3; no colours of a system title bar (the TitleBar control), none of the caption buttons | ported | `app_window_samples.rs` | `app_window_samples_tests.rs` |
| Windowing | 2 of 2 | ported | `app_window_samples.rs` | `app_window_samples_tests.rs` |
| RichTextBlock | 4 of 4 | ported | `text_samples.rs` | `text_samples_tests.rs` |
| RichEditBox | 2 ported, 1 partial, 2 not applicable | partial | `text_samples.rs` | `text_samples_tests.rs` |
| ItemsRepeater | 6 of 6 | ported | `repeater_samples.rs` | `repeater_samples_tests.rs` |
| LayoutPanel | 1 of 1 | ported | `repeater_samples.rs` | `repeater_samples_tests.rs` |
| InkCanvas | 3 of 3 | ported | `ink_samples.rs` | `ink_samples_tests.rs` |
| Chart | 3 ported, 4 partial | partial | `chart_samples.rs` | `chart_samples_tests.rs` |
| XamlCompInterop | 5 of 5; the expressions read `Size` and `Offset` of the element's visual for `ActualSize` and `ActualOffset` | ported | `composition_interop_samples.rs` | `composition_interop_samples_tests.rs` |
| ContentIsland | not applicable: no content islands (the page keeps its cards with a diagnostic) | ported | `Pages/ContentIsland.xaml` | `composition_interop_samples_tests.rs` |
| ItemsView | 0 of 3 | pending | | |
| SystemBackdropElement | no catalog sample | pending | | |

ItemsView and SystemBackdropElement stay `pending`: WinUI's `ItemsView` (with `ItemContainer`) and `SystemBackdropElement` are not on main (the system backdrop of an element is crate-private, for the menu flyout presenter), so they are G2 work. The other pending pages are G2 and G3 (#418); the owner's deferrals (media, WebView2, maps, TableView) are unchanged.

The XamlCompInterop examples run on the compositor of the window: the scale and the translation are transforms of composition visuals, which each backend's renderer applies on its GPU path, and nothing of the page is drawn on the CPU. A window rendered without a compositor (a test host) shows a line that says so. Their hover examples need a mouse, pen or touchpad pointer: a touch does not raise `PointerEntered`, so on iOS and Android, and on touch screens elsewhere, the scale examples need such a pointer, while the circle and the popup follow their sliders on every platform. The popup is in the overlay layer of the window on every platform, also where other popups are platform windows.

| WinUI Gallery | Port | Why |
|---|---|---|
| The sample windows of SystemBackdrops and TitleBar (`SampleSupport/SamplePages`). | Native windows built by `window_samples.rs` from `Pages/*Window.xaml`, extended into the title bar; a window lives until it closes. | The windows are the examples. |
| `AppWindow` of a window: `Title`, `Resize`, `ResizeClient`, `Move`, `Hide`, `Show`, `SetPresenter`, the overlapped presenter's `IsAlwaysOnTop`, `IsMaximizable`, `IsMinimizable`, `IsResizable`, `SetBorderAndTitleBar`, `Maximize`, `Minimize`, `Restore` and preferred sizes, the full screen presenter, `IsModal` with an owner, and `DisplayArea` (AppWindow, Windowing). | The window itself: `Title`, `Width` and `Height`, `Position`, `Hide`, `Show`, `Topmost`, `CanMaximize`, `CanMinimize`, `CanResize`, `WindowDecorations` (Full, BorderOnly, None), `WindowState`, `MinWidth` to `MaxHeight`, `ShowDialog` with the owner, and the working area of the window's screen (`Screens`). The physical pixels of `AppWindow` sizes are taken over the render scaling of the gallery's window, as the size of the client area. | `AppWindow` is the Windows App SDK's window object; FerroUI's `Window` has its members. |
| `CompactOverlayPresenter` with its `InitialSize`. | A topmost window without minimize and maximize that covers the share of the working area of the size (5, 15 and 25 percent, the page's own description). | FerroUI has no compact overlay presenter. |
| `AppWindowTitleBar` colours (`BackgroundColor` to `ButtonPressedForegroundColor`). | The colour window extends its content into the title bar; its `TitleBar` control takes the background and foreground colours of the active and the inactive window. The eight caption button colours have no counterpart. | FerroUI has no colours of a system title bar; the caption buttons are the system's (macOS) or the drawn decorations' (Windows, Linux), whose colours are the theme's. |
| `AppWindowTitleBar.ExtendsContentIntoTitleBar`, `PreferredHeightOption` and `PreferredTheme`. | `ExtendClientAreaToDecorationsHint`, the title bar height hint (Standard the platform's height, Tall 48, Collapsed 0) and the window's theme (Legacy is light), which its title bar and its content follow. | The window's chrome is FerroUI's. |
| `AppWindow.SetIcon`, `SetTaskbarIcon` and `SetTitleBarIcon` with `GalleryIcon.ico`. | Not called: the windows keep the application's icon (`Window.Icon`). | The gallery embeds no icon file. |
| `SampleSystemBackdropsWindow` adds its Activated, Closed and ActualThemeChanged handlers for every backdrop it sets. | Added once per window. | The repeated handlers of the source are a leak, not behaviour. |
| `UIHelper.AnnounceActionForAccessibility` (a UIA notification). | The text of a polite live region. | FerroUI has no notification event; live regions are its announcement. |
| `TitleBarHelper.ApplySystemThemeToCaptionButtons`. | Not called: the decorations of the window follow its theme. | The caption buttons are the window's. |
| `ImageIconSource` of the gallery icon and `PersonPicture` in the TitleBar examples. | A `PathIconSource` and a composed circle with the initials. | Neither type was on main when G1 landed (PersonPicture is G2a since). |
| `UIElement.StartAnimation` and an element given to `SetExpressionReferenceParameter` (XamlCompInterop). | The animation started with its `Target` on the element's composition visual (`ElementCompositionPreview.GetElementVisual`), and that visual as the reference; the expressions read its `Size` and `Offset`, which the renderer writes from the element's layout, for `ActualSize` and `ActualOffset`. | FerroUI's elements have no animation methods of their own and the port has no `IAnimationObject` (`winui-composition.md`, section 7); the element's `Scale` and `Translation` are those of its visual while the facades are not set. |
| `Popup.StartAnimation` of the ActualOffset example. | The `Translation` of the popup's content, started when the popup opens, in the window's overlay layer at the top left corner of the popup's grid moved by its margin of 5 (`AnchorAndGravity` with the offsets). | A FerroUI popup shows its child in a popup host, not in its own visual; the overlay layer keeps it in the window, as WinUI's popup in its XAML root. |
| The `doubleToThicknessConverter` of the ActualOffset example. | The slider's `ValueChanged` sets a uniform margin. | The gallery's converter is a class of the gallery app. |
| `ContentIsland`, `ChildSiteLink` and the `SceneNode` model (ContentIsland). | `not-applicable`, with a diagnostic on the page; the button is disabled. | They host the content of another framework or process, which FerroUI does not; a FerroUI composition tree is hosted with `ElementCompositionPreview.SetElementChildVisual`. |
| The ThemeShadow, the AcrylicBrush resources and the SolidColorBrush items with `ColorTemplate`. | A ThemeShadow resource set as `Shadow`; the brushes made in Rust with the source's values, page resources under the source's keys; composed swatch items, the handlers map the index to the colour. | As the templates of the WinUI theme share their shadow; the C# handlers change the brushes. |
| The Hyperlink of the Acrylic and TitleBar intros to other gallery pages. | Text. | A page of the gallery cannot navigate its shell. |
| Math mode and MathML of RichEditBox. | `not-applicable`, with a diagnostic on the page. | They are the math engine of the Windows RichEdit control. |
| `FileOpenPicker` and `FileSavePicker` of the RichEditBox editor. | The storage provider of the window (RTF). | The pickers are Windows APIs; the provider is FerroUI's. |
| `FileOpenPicker`, `FileSavePicker` and `FolderPicker` of `Microsoft.Windows.Storage.Pickers` (StoragePickers page). | The file, save and folder pickers of the window's storage provider, opened only where it has them (`can_open`, `can_save`, `can_pick_folder`); otherwise the example says that the platform has none. `CommitButtonText` is the picker's title, `SuggestedStartLocation` a well-known folder (`ComputerFolder`, `Objects` and `Unspecified` none), `SuggestedFolder` the start location when one is selected, and the default extension is given without its dot. `ViewMode` has no counterpart. | The pickers are Windows App SDK APIs; the provider is FerroUI's, and its pickers are the platform's dialogs. |
| `StorageFile.GetThumbnailAsync` with a `ThumbnailMode`. | The picked file decoded as an image and scaled within the requested size, the same for every mode; a file that is not an image has no thumbnail. | FerroUI has no shell thumbnails; the image is drawn by the `Image` element of the page. |
| The InkToolbar styles. | The application includes `ferres://FerroUI.Controls.Inking/Themes/WinUI.xaml` after the WinUI theme. | The inking crate has its own control themes. |

The storage providers on main have all three pickers on macOS, Windows, Linux (GTK, and the desktop portal, which picks folders from its version 3), the browser, iOS and Android (files from API 19, folders from API 21). A window without a platform storage provider (the headless and test platforms) gets one without pickers, and the StoragePickers examples say so in their output.

The AppWindow, AppWindowTitleBar and Windowing pages open their windows only where the gallery runs in a window of a windowing platform (macOS, Windows, Linux with X11 or Wayland). On the browser, iOS and Android the gallery is a single view, which has no windows: each button says so on the page instead of opening one. Where a platform has no counterpart of a window setting, the platform's window ignores it: a window manager on Linux may keep its minimize and maximize buttons, Wayland gives an application no position for its windows (Move, centring), the native decorations of macOS keep their caption buttons in a collapsed title bar, and the title bar theme follows the window's theme in the system title bars of macOS and Windows and in the drawn decorations, while the title bar a Linux window manager draws keeps the desktop's theme.

#### G2: the WinUI controls not on main (#418)

Phase G2 ports the WinUI controls the pending pages need, one control (or one small family) per pull request, each into `ferroui-controls` with its tests, its template in the WinUI theme and its derived themes (macOS 26, Material), a ControlCatalog page and the gallery page. The order: the standalone controls first (G2a PagerControl and PersonPicture, G2b BreadcrumbBar, G2c ContentDialog and TeachingTip, G2d XamlUICommand, StandardUICommand and CommandBarFlyout, G2e ParallaxView, VariableSizedWrapGrid and SemanticZoom), then the scrolling chain (ScrollView, then ItemContainer and ItemsView, then SelectorBar and AnnotatedScrollBar), then the motion types on the composition work, and GridView and SwipeControl with #443. The media controls are #561 (on #550); AnimatedIcon and AnimatedVisualPlayer (#557), TableView (#558), CustomXamlConditionals (#559), WebView2 (#555) and MapControl (#556) are 0.6.0.

| Page | Examples | State | Rust | Tests |
|---|---:|---|---|---|
| PagerControl | 3 of 3 | ported | `Pages/PagerControl.xaml` (no code-behind upstream) | `feedback_samples_tests.rs` |
| PersonPicture | 1 of 1 | ported | `feedback_samples.rs` | `feedback_samples_tests.rs` |

#### G3: notifications, badges and jump lists (#418)

The AppNotification page shows its notifications through FerroUI's `AppNotificationManager` (#1276, below), which the notification center of the system serves where the gallery's platform service can serve the app; elsewhere they are cards of the window's notification manager. The BadgeNotificationManager page sets the badge of the app's icon through FerroUI's `BadgeNotificationManager` (#1276, below) where the gallery's platform service can serve the app, and an `InfoBadge` on a preview of the app's icon shows the badge on the page in any case. The JumpList page saves the app's jump list through FerroUI's `JumpList` (#1276, below), which the platform shows where it shows the shortcuts of an app. Nothing in the tests reaches the system: the tests of the notifications, the badge and the jump list use test doubles of the services.

The notifications of the operating system are an opt-in platform service, as the spell checker is. `ferroui_base::platform::notifications` has the model with the names of the app notifications of the Windows App SDK (`AppNotificationBuilder`, `AppNotification` with its `payload()` XML, `AppNotificationButton`, `AppNotificationComboBox`, `AppNotificationProgressBar`, `AppNotificationSoundEvent`, `AppNotificationScenario`), `AppNotificationManager` (`is_supported`, `register`, `register_with` for an app without an identity of its own, `show`, the `remove_*` calls and `notification_invoked`) and the contract of the platforms, `IAppNotificationManagerImpl`, which lives in the locator. Nothing registers a service unless the application calls `use_platform_app_notifications()` of its platform (`AppBuilderDesktopExtensions`, `IosApplicationExtensions`, `AndroidApplicationExtensions`, `BrowserAppBuilder`), so an application that shows no notification links none of them; without one, `is_supported()` is `false`.

| Platform | Service | Shown | Not shown | `is_supported()` |
|---|---|---|---|---|
| Windows | `Win32AppNotificationManager`: toast notifications from the XML of `payload()` | texts, attribution, images Windows can load (`file:`, `http(s):`, `ms-appx:`) with their alternate texts, progress bar, inputs, buttons (styles, tool tips, icons, invoke URIs, activation in the background), the header, sounds of the system or the package, scenario, priority, suppressed display, expiration and expiry on reboot; clicks while the app runs, and with an activator (the package's, the app's own, or the one `register_with` registers) the values of the inputs and the click that started the app | a sound file, the people of a conversation; without an activator, the values of the inputs and the activation of an app that is not running | Windows 10 and later, with the identity of the package, the application user model id the process set and registered, or `register_with(display_name, icon_uri)` for an unpackaged app |
| macOS | `MacOSAppNotificationManager`: `UNUserNotificationCenter` | title, attribution as the subtitle, body with the status of the progress bar, `file:` images as copies (the framework moves an attached file), buttons (actions of a category: text input actions for the text boxes they send, destructive for `Critical`, invoke URIs, activation in the background), group (else the header) as the thread, tag, the default sound or a sound file (of the bundle; another one in a sandbox), the sender of a conversation with the round picture (macOS 12, with the communication entitlement), time sensitive scenarios and priority (with the time-sensitive entitlement), suppressed display; clicks with the text entered, also the one that started the app | combo boxes, sound events, the title of the header, time stamp, expiration | an app in an `.app` bundle |
| iOS | `IosAppNotificationManager`: `UNUserNotificationCenter` | title, attribution as the subtitle, body with the status of the progress bar, `file:` images as copies (the framework moves an attached file), buttons (actions of a category: text input actions for the text boxes they send, destructive for `Critical`, invoke URIs, activation in the background), group (else the header) as the thread, tag, the default sound or a sound file, the sender of a conversation with the round picture (iOS 15, with the communication entitlement), time sensitive scenarios and priority (with the time-sensitive entitlement), suppressed display; clicks with the text entered, also the one that started the app | combo boxes, sound events, the title of the header, time stamp, expiration | yes |
| Linux | `DBusAppNotificationManager` (`ferroui-freedesktop`): `org.freedesktop.Notifications`, the notification portal in a Flatpak or Snap sandbox | summary, body with attribution and status, buttons as actions (invoke URIs open with the launcher), the reply text box of a button (`inline-reply` on the server, `im.reply-with-text` on version 2 of the portal), sound name and sound file, the desktop entry, the category of messages, progress (`value`), `file:` images and the logo as the icon, urgency from the scenario, priority and suppressed display, resident reminders, alarms and calls; clicks with the reply text, and in a Flatpak the click that started the app (`register` takes the app ID on the session bus) | combo boxes, other text boxes, button styles, icons and tool tips, the header, the people of a conversation, time stamp, expiration | a session bus |
| Android | `AndroidAppNotificationManager`: `NotificationManager` and the channels of the app (`NotificationHelper.java`) | title, body, attribution as the sub text, `file:` and `content:` images, time stamp, expiration, the circle crop of the logo, buttons as actions (three; text box replies, invoke URIs, activation in the background through `NotificationReceiver`), conversations (messages with their senders, a long-lived shortcut), a summary for each group or header, the channels of the app, progress bar, silence, scenario and priority; clicks with the text of the reply, also the one that started the app | combo boxes, button styles, the sound of a notification (it is the channel's) | yes (the app declares `POST_NOTIFICATIONS`; `register` asks for it on Android 13 and later, and the receiver for buttons in the background) |
| Browser | `BrowserAppNotificationManager`: the Notifications API, through the service worker that controls the page where one does | title, body, icon and image of `http(s):`, `data:`, `blob:` and relative URIs (the hero image, else the inline image), the circle crop of the icon, tag and group, silence (also of a suppressed display), time stamp, buttons as the actions of a service worker's notification (icons, invoke URIs, activation in the background); clicks from the first show or `register`, and with the FerroUI service worker the click that opened the page | inputs, progress bar, sounds, header, conversation, priority, expiration, button styles and tool tips; buttons without a service worker | a page with the Notifications API that the user did not deny |

The badge of the app's icon is an opt-in platform service in the same way. `BadgeNotificationManager` has the names of the badge notifications of the Windows App SDK: `current()` (`Current`), `set_badge_as_count`, `set_badge_as_glyph` with a `BadgeNotificationGlyph` (its thirteen values, `VALUES`, and `badge_value()`, the value of the badge XML of Windows), `clear_badge` and `is_supported`; a count of 0 and the glyph `None` clear the badge. The platforms implement `IBadgeNotificationManagerImpl` (`is_supported`, `set_count`, `set_glyph`, `clear`), which lives in the locator; nothing registers one unless the application calls `use_platform_badge_notifications()` of its platform (`AppBuilderDesktopExtensions`, `IosApplicationExtensions`, `BrowserAppBuilder`). Android has no such call: its launchers draw a badge from the app's notifications.

| Platform | Service | Count | Glyph | `is_supported()` |
|---|---|---|---|---|
| Windows | `Win32BadgeNotificationManager`: `BadgeUpdateManager.CreateBadgeUpdaterForApplication` with the badge XML (`<badge value="5"/>`) for an app with a package identity (MSIX or a sparse package); the overlay icon of the taskbar buttons of its windows (`ITaskbarList3`) for one without | the number, 99+ above 99, on the taskbar button and, with a package identity, the Start tile | the glyph of Windows with a package identity; else a plain badge, with an exclamation mark for `Alert`, `Attention` and `Error` | yes (an app that draws an overlay icon itself has it back when the badge is cleared) |
| macOS | `MacOSBadgeNotificationManager`: the badge label of `NSApp.dockTile` (AppKit, linked already) | the number | a text symbol of the same meaning | yes (an app that is not in the Dock shows no badge) |
| iOS | `IosBadgeNotificationManager`: `setBadgeCount:` of `UNUserNotificationCenter` (iOS 16 and later; `applicationIconBadgeNumber` before), the framework opened on first use | the number, once the user allowed it (the first badge asks with the options of the notification service) | no badge: the badge of iOS is a number | an app in a bundle |
| Browser | `BrowserBadgeNotificationManager`: the Badging API (`navigator.setAppBadge`, `clearAppBadge`) | the number on the icon of an installed web app | the flag badge (`setAppBadge()` without a number) | a page whose navigator has the Badging API |
| Android | none | | | no |
| Linux | `DBusBadgeNotificationManager` (`ferroui-freedesktop`): the `com.canonical.Unity.LauncherEntry` signal, for the docks that read it (Plasma, the Ubuntu dock and Dash to Dock, Plank) | the number | no number; `Alert`, `Attention` and `Error` mark the icon as urgent | a session bus and a desktop entry of the app |

The jump list of the app is an opt-in platform service in the same way. `ferroui_base::platform::jump_list` has the names of the jump lists of WinUI: `JumpList` (`is_supported`, `load_current`, `items`, `system_group_kind`, `save`, and `item_invoked` with `JumpListItemInvokedEventArgs`), `JumpListItem` (`create_with_arguments`, `create_separator`, `kind`, `arguments`, `display_name`, `description`, `group_name`), `JumpListItemKind` and `JumpListSystemGroupKind`. `groups()` orders the list as the platforms show it: each group in the order of its first item, then the tasks. `load_current` returns the list the app saved last in the run, as the platforms keep an app's shortcuts but do not all give them back. The platforms implement `IJumpListImpl` (`is_supported`, `save`) and report the item the user chose with `JumpList::raise_item_invoked`. An item chosen before a handler is subscribed (the one that started the app) is kept for the first handler. Nothing registers a service unless the application calls `use_platform_jump_list()` of its platform (`AppBuilderDesktopExtensions`, `IosApplicationExtensions`, `AndroidApplicationExtensions`).

| Platform | Service | Groups | Description | Chosen item | `is_supported()` |
|---|---|---|---|---|---|
| Windows | `Win32JumpList`: the custom destination list of the shell (`ICustomDestinationList`); an item is a shell link to the executable with the item's arguments, its title the display name | a category for each group, the tasks as the user tasks; separators among the tasks; the items the user removed are left out of the categories; the known category of frequent or recent files for `SystemGroupKind` | the tool tip | starts the app with the arguments on its command line | Windows 7 and later, where the shell creates the destination list |
| macOS | `MacOSJumpList`: the dock menu of the application (`NativeDock.Menu`), which replaces a dock menu the app set | each group below a disabled header, the tasks after a separator; separators | the tool tip | reported while the app runs | an application |
| Android | `AndroidJumpList`: the dynamic shortcuts of the launcher (`ShortcutManager`, `ShortcutHelper.java`) | flattened in the order of `groups()`, separators left out; as many as the launcher shows | the long label | the launch intent's extra, reported while the app runs and when it starts the app | a shortcut manager |
| iOS | `IosJumpList`: the dynamic quick actions of the home screen icon (`UIApplication.shortcutItems`) | flattened, separators left out; the first four are shown | the subtitle | the scene delegate's action, or the connection options when it starts the app | yes |
| Linux | none: the actions of a desktop entry are static | | | | no |
| Browser | none: the shortcuts of a web app manifest are static | | | | no |

| Page | Examples | State | Rust | Tests |
|---|---:|---|---|---|
| AppNotification | 5 of 5; the notification center of the system where the platform's service serves the app, else cards in the window | ported | `notification_samples.rs` | `notification_samples_tests.rs` |
| BadgeNotificationManager | 2 of 2; the badge of the app's icon where the platform's badge service serves the app, and a preview of the icon on the page | ported | `notification_samples.rs` | `notification_samples_tests.rs` |
| JumpList | 2 of 2; the jump list where the platform has one (Windows, macOS, Android, iOS) | ported | `notification_samples.rs` | `notification_samples_tests.rs` |

| WinUI Gallery | Port | Why |
|---|---|---|
| `AppNotificationBuilder` and `AppNotificationManager.Default.Show`. | FerroUI's `AppNotificationBuilder` with the source's calls and `AppNotificationManager::show`; the gallery calls `use_platform_app_notifications()` and registers once before its first notification. Where the service cannot serve the app, the notification is a card that the window's `WindowNotificationManager` shows in the bottom right corner (`NotificationCard`, the InfoBar of the WinUI theme): the texts, the circular logo, the hero image and attribution, the time stamp, the ComboBox, TextBox and button inputs and the progress bar. A card with inputs stays until it is closed or submitted. | What each platform shows is in the table above. |
| `SetAudioEvent` with an `AppNotificationSoundEvent`. | The sound of the event on Windows, the sound theme's name of it on Linux, the default sound on Apple platforms; a card names its sound event and plays no sound. | The sound events are sounds of Windows. |
| The InfoBar about Do Not Disturb and the notification center. | An InfoBar about Do Not Disturb and the notification center where the system shows the notifications, and one that says that the cards are shown in the window elsewhere. | The cards are not the system's notifications. |
| `BadgeNotificationManager.Current` with `SetBadgeAsCount`, `SetBadgeAsGlyph` and `ClearBadge`. | FerroUI's `BadgeNotificationManager::current()` with the same calls; the gallery calls `use_platform_badge_notifications()`. The badge the page set is also kept by the gallery and shown by an `InfoBadge` on a preview of the app's icon beside each example's buttons; there a glyph is a Segoe Fluent Icons glyph of the same meaning, and the glyph `None` and a count of 0 show no badge. | What each platform shows is in the badge table above; the preview shows the badge where the system does not. |
| `JumpList.LoadCurrentAsync`, `SaveAsync` and `JumpListItem`. | FerroUI's `JumpList::load_current`, `save` and `JumpListItem` with the source's calls; the gallery calls `use_platform_jump_list()`, and the handlers return where `JumpList::is_supported()` is false, as the source's do for an app without a package. An item chosen while the app runs reports its arguments on the page (`JumpList::item_invoked`). | What each platform shows is in the jump list table above. |
| The `Logo` of the jump list items (`AppList.targetsize-48.png`). | Not set: `JumpListItem` has no logo, and the items show the app's icon. | The gallery's assets have no such image. |
| The InfoBars about the packaged mode (MSIX) of BadgeNotificationManager and JumpList. | InfoBars that say where the badge and the jump list are shown: on the BadgeNotificationManager page one for the badge of the system and one for the preview only, as `BadgeNotificationManager::is_supported()` says. | A FerroUI app is packaged or not by its author; without a package identity the badge of Windows is the overlay icon of the taskbar button. |

Per platform: the notifications go to the notification center of each system as the table above says; the cards of the window, where there is no service, are drawn by each backend's GPU renderer. The badge of the app's icon goes to the system as the badge table above says (the taskbar button on Windows, the docks that show a count on Linux, the Dock tile on macOS, the badge count on iOS, the Badging API of an installed web app); Android badges are drawn by the launcher from the app's notifications, so there only the preview shows it; the preview is drawn by each backend's GPU renderer. The jump list goes to the system as the jump list table above says (the jump list of the taskbar button on Windows, the dock menu on macOS, the dynamic shortcuts on Android, the quick actions on iOS); Linux (the actions of a desktop entry) and the browser (the shortcuts of a web app manifest) have only static lists, so `JumpList::is_supported()` is false there and the page's InfoBar says so. Nothing on the page is drawn by the jump list service: the page is ordinary controls on each backend's GPU renderer.

#### G4: the partial pages (#418)

Phase G4 completes the pages that had native examples for a reviewed subset only: each catalog example of the source page gets its native adaptation with the handlers of the page's code behind in Rust and the source's x:Bind, as for G1. Where the source's x:Bind path is one the x:Bind core does not compile, the page records the binding it uses instead: `IsChecked.Value.Equals(x:False)` (there is no member `Value` on a nullable boolean) is the OneWay x:Bind of `IsChecked` with the `BoolConverters.Not` converter, and a cast to a number (`(x:Int32)Slider.Value`, a type test on the core) is the path without the cast, which the binding converts. A button that opens another page of the gallery, as the source's `App.MainWindow.Navigate`, is listed in `examples::GALLERY_LINKS` and wired by the gallery. A container FerroUI does not have is composed from one it has and recorded in the page's notes: GridView and VariableSizedWrapGrid of the SplitButton flyouts are a UniformGrid of buttons, as on the RichEditBox page. An x:Bind of a static member of a .NET type (`sys:DateTime.Now.TimeOfDay`), which the core does not compile, is the value set once in Rust, as that OneTime binding. A `KeyboardAccelerator` is the `HotKey` of the button, the key gesture FerroUI's buttons invoke. WinUI's `CharacterSpacing`, in thousandths of an em, is FerroUI's `LetterSpacing` in pixels: the value times the font size over 1000 (200 at 24 is 4.8). WinUI's ListView is FerroUI's ListBox: Multiple is Multiple with Toggle (a click toggles an item), Extended is Multiple, and None, which FerroUI's SelectionMode does not have, is a class of the page whose items are not selected, hit or focused. WinUI's TreeViewNodes are TreeViewItems with the node's content as the Header, and an item template that is a TreeViewItem with the x:Bind of its children is a hierarchical data template (`FuncTreeDataTemplate`). A `DataTemplateSelector` is a `DataTemplateSelector` subclass set as the selector property of the control where the control has one (section 10.18), and otherwise a pair of data templates that match the items, which an items control picks from its `DataTemplates`. As for the ItemsRepeater page, a template of a code-behind model binds with `{Binding}` over the markup types of the sample module. A page's `VisualStateManager` states whose setters change one element are classes of that element with the setters as styles, set by the handlers that call `GoToState`. WinUI's `ScrollMode` of an axis, which FerroUI's ScrollViewer does not have, is the bar's visibility: Disabled turns the axis's scrolling off. The `X1`, `Y1`, `X2` and `Y2` of a WinUI Line are FerroUI's `StartPoint` and `EndPoint`, set by the sample from the coordinates. An image of a page's `ThemeDictionaries` is set by the sample for the page's theme and again when the theme changes. A brush's `MappingMode` is the unit of its points and radii. A custom control of a page (CustomUserControls) is a Rust class with styled properties whose default style is a control theme of the page; the sample creates it in its host, since a native page has no XAML namespace of its own types. `SetThemeResourceBinding` is a resource observable of the element bound to the property, and a Color resource set as a brush is the Color of a SolidColorBrush. A keyed `Style` based on a control's default style is the style of a class that the control applies with `Classes`, and an implicit `Style` of a type is the style of that type's selector in the panel's `Styles`. A ToolTip's own `Placement`, `VerticalOffset` and `HorizontalOffset` are the attached `ToolTip` properties of its element, and a `PlacementRect` that is the element's bounds is the element as the target of the placement. A native page has no `x:Class`: an x:Bind of the page's own members (a property, a function, a view model) is the code behind in Rust, and a view model is the page's `DataContext`, read with `{Binding}` over a markup type.

| Page | Examples | State | Rust | Tests |
|---|---:|---|---|---|
| AccessibilityColorContrast | the page (no catalog example): ported, the flyouts hold the inline ColorPicker (#1266) | ported | `accessibility_samples.rs`, `contrast.rs` | `tests.rs` |
| AccessibilityKeyboard | 5 ported, 1 partial: no accelerator tooltips | partial | `accessibility_samples.rs` | `accessibility_samples_tests.rs` |
| AccessibilityScreenReader | 9 ported, 2 partial: no FullDescription (HelpText), no Custom landmark or LocalizedLandmarkType, no TextBox Header (LabeledBy) | partial | `accessibility_samples.rs` | `accessibility_samples_tests.rs` |
| WebView2 | 1 partial: the native control, engines not yet validated on each platform (#555) | partial | `examples.rs` | `tests.rs` |
| Clipboard | 4 ported, 2 partial: no clipboard history, roaming or ContentChanged | partial | `platform_samples.rs` | `tests.rs` |
| StoragePickers | 5 of 5; no ViewMode or commit button text (the title), no shell thumbnails (the decoded image) | ported | `storage_picker_samples.rs` | `storage_picker_samples_tests.rs` |
| Button | 4 of 4 | ported | `button_samples.rs` | `tests.rs`, `button_samples_tests.rs` |
| RepeatButton | 1 of 1 | ported | `button_samples.rs` | `button_samples_tests.rs` |
| HyperlinkButton | 2 of 2 | ported | `gallery.rs` (`examples::GALLERY_LINKS`) | `button_samples_tests.rs` |
| ToggleButton | 1 of 1 | ported | `button_samples.rs` | `button_samples_tests.rs` |
| DropDownButton | 2 of 2 | ported | `Pages/DropDownButton.xaml` (no code-behind upstream) | `button_samples_tests.rs` |
| SplitButton | 2 of 2 | ported | `button_samples.rs` | `button_samples_tests.rs` |
| ToggleSplitButton | 1 ported: the bullet buttons and the checked state set and remove the list type of the RichEditBox paragraphs (#1257) | ported | `button_samples.rs` | `button_samples_tests.rs` |
| CheckBox | 3 of 3 | ported | `input_samples.rs` | `tests.rs` |
| RadioButton | 2 of 2 | ported | `examples.rs` | `tests.rs` |
| ScratchPad | the page and its code behind; unindent keeps non-whitespace text | ported | `scratch_pad_samples.rs` | `scratch_pad_samples_tests.rs` |
| SelectorBar | 3 of 3; the third example's ItemsView is an ItemsControl | ported | `selector_bar_samples.rs` | `selector_bar_samples_tests.rs` |
| Slider | 2 ported, 2 partial: no StepFrequency, SnapsTo or Header | partial | `button_samples.rs` | `button_samples_tests.rs` |
| ToggleSwitch | 2 of 2 | ported | `Pages/ToggleSwitch.xaml` (no code-behind upstream) | `button_samples_tests.rs` |
| ComboBox | 3 of 3; a custom size is the output's current value | ported | `button_samples.rs` | `button_samples_tests.rs` |
| ContentDialog | 2 of 2 | ported | `content_dialog_samples.rs` | `content_dialog_samples_tests.rs` |
| Border | 1 of 1 | ported | `layout_samples.rs` | `layout_samples_tests.rs` |
| Canvas | 1 of 1 | ported | `layout_samples.rs` | `layout_samples_tests.rs` |
| Grid | 1 of 1 | ported | `Pages/Grid.xaml` (no code-behind upstream) | `layout_samples_tests.rs` |
| StackPanel | 1 of 1 | ported | `layout_samples.rs` | `layout_samples_tests.rs` |
| RelativePanel | 1 of 1 | ported | `Pages/RelativePanel.xaml` (no code-behind upstream) | `layout_samples_tests.rs` |
| TextBlock | 5 of 5; the selectable text is a `SelectableTextBlock` with `IsTextSelectionEnabled` | ported | `Pages/TextBlock.xaml` (no code-behind upstream) | `text_input_samples_tests.rs` |
| TextBox | 4 ported: the multi-line box checks its spelling (section 10.15) | ported | `Pages/TextBox.xaml` (no code-behind upstream) | `text_input_samples_tests.rs` |
| PasswordBox | 3 partial: no PasswordBox (a TextBox with a PasswordChar) | partial | `input_samples.rs` | `tests.rs`, `text_input_samples_tests.rs` |
| NumberBox | 3 of 3 | ported | `text_input_samples.rs` | `text_input_samples_tests.rs` |
| ProgressBar | 1 ported, 1 partial: no ShowPaused or ShowError | partial | `status_samples.rs` | `status_samples_tests.rs` |
| InfoBar | 3 of 3 | ported | `control_samples.rs` | `tests.rs`, `x_bind_tests.rs` |
| Expander | 2 of 2 | ported | `status_samples.rs` | `status_samples_tests.rs` |
| PipsPager | 2 partial: no FlipView (a Carousel), no VisibleOnPointerOver or WrapMode | partial | `status_samples.rs` | `status_samples_tests.rs` |
| AppBarButton | 5 ported, 1 partial: no BitmapIcon (an Image) | partial | `command_samples.rs` | `command_samples_tests.rs` |
| AppBarToggleButton | 3 ported, 1 partial: no BitmapIcon (an Image) | partial | `command_samples.rs` | `command_samples_tests.rs` |
| AppBarSeparator | 1 of 1 | ported | `Pages/AppBarSeparator.xaml` (no code-behind upstream) | `command_samples_tests.rs` |
| CommandBar | 1 of 1 | ported | `command_samples.rs` | `command_samples_tests.rs` |
| XamlUICommand | 1 of 1 | ported | `command_samples.rs` | `command_samples_tests.rs` |
| StandardUICommand | 1 of 1 | ported | `command_samples.rs` | `command_samples_tests.rs` |
| CommandBarFlyout | 1 of 1 | ported | `command_samples.rs` | `command_samples_tests.rs` |
| Flyout | 1 of 1 | ported | `menu_samples.rs` | `menu_samples_tests.rs` |
| MenuFlyout | 6 ported, 1 partial: no SplitMenuFlyoutItem | partial | `menu_samples.rs` | `menu_samples_tests.rs` |
| MenuBar | 3 of 3 | ported | `menu_samples.rs` | `menu_samples_tests.rs` |
| Popup | 1 of 1 | ported | `platform_samples.rs` | `menu_samples_tests.rs`, `x_bind_tests.rs` |
| DatePicker | 2 of 2 | ported | `date_samples.rs` | `date_samples_tests.rs` |
| TimePicker | 3 of 3 | ported | `date_samples.rs` (no code-behind upstream) | `date_samples_tests.rs` |
| CalendarDatePicker | 1 of 1 | ported | `Pages/CalendarDatePicker.xaml` (no code-behind upstream) | `date_samples_tests.rs` |
| CalendarView | 1 ported (CalendarIdentifier, Language, IsOutOfScopeEnabled and IsGroupLabelVisible: section 10.14) | ported | `date_samples.rs` | `date_samples_tests.rs` |
| AutoSuggestBox | 2 of 2 | ported | `control_samples.rs` | `tests.rs` |
| ListView | 10 of 10 on ListView: grouping and sticky headers (#1258), `TextBlock.IsTextTrimmed`, `ItemsUpdatingScrollMode` and the check boxes of `Multiple` (#1424) | ported | `list_samples.rs` | `list_samples_tests.rs` |
| SemanticZoom | 1 of 1: the groups of the gallery in a GridView and a ListView; no pinch (section 10.20) | ported | `semantic_zoom_samples.rs` | `semantic_zoom_samples_tests.rs` |
| TreeView | 4 of 4; the first tree's drag and drop is in the sample | ported | `tree_samples.rs` | `tree_samples_tests.rs` |
| SplitView | 1 of 1 | ported | `split_view_samples.rs` | `split_view_samples_tests.rs`, `x_bind_tests.rs` |
| ScrollViewer | 1 of 1 | ported | `scroll_samples.rs` | `scroll_samples_tests.rs` |
| Shape | 3 of 3 | ported | `Pages/Shape.xaml` (no code-behind upstream) | `shape_samples_tests.rs` |
| Line | 4 of 4 | ported | `shape_samples.rs` (no code-behind upstream) | `shape_samples_tests.rs` |
| Geometry | 1 partial: no TeachingTip (a Flyout) | partial | `shape_samples.rs` | `shape_samples_tests.rs` |
| RadialGradientBrush | 1 of 1 | ported | `brush_samples.rs` | `brush_samples_tests.rs` |
| IconElement | 3 ported, 3 partial: no BitmapIcon or ImageIcon (Images), no SVG | partial | `brush_samples.rs` | `tests.rs`, `brush_samples_tests.rs` |
| Spacing | 1 of 1 | ported | `brush_samples.rs` (no code-behind upstream) | `brush_samples_tests.rs` |
| Iconography | the page (no catalog example): the 1574 icons of `IconsData.json` in an `ItemsView`, the search over code, name and tags, the side panel with the `FontIcon` and `SymbolIcon` code, the tags in a `FlowLayout` (the source's `WrapLayout`) | ported | `iconography_samples.rs`, `icons_data.rs` (generated, gallery only) | `iconography_samples_tests.rs` |
| Typography | 1 partial: no TeachingTip (a Flyout) | partial | `brush_samples.rs` | `brush_samples_tests.rs` |
| Binding | 7 of 7 | ported | `binding_samples.rs` | `x_bind_tests.rs`, `binding_samples_tests.rs` |
| Templates | 4 of 4 | ported | `binding_samples.rs` | `binding_samples_tests.rs` |
| CustomUserControls | 3 of 3 | ported | `custom_controls.rs` | `custom_controls_tests.rs` |
| CustomXamlConditionals | 3 of 3 | ported | `Pages/CustomXamlConditionals.xaml`, `binding_samples.rs` | `binding_samples_tests.rs` |
| XamlResources | 4 of 4 | ported | `binding_samples.rs` | `binding_samples_tests.rs` |
| XamlStyles | 2 of 2 | ported | `Pages/XamlStyles.xaml` (no code-behind upstream) | `binding_samples_tests.rs` |
| PageTransition | 1 ported: `Frame::navigate_with_transition` plays the selected `NavigationTransitionInfo`, reversed going back | ported | `frame_sample.rs` | `tests.rs` |
| Pivot | 1 of 1 | ported | `Pages/Pivot.xaml` (no code-behind upstream) | `layout_samples_tests.rs` |
| InfoBadge | 4 of 4 | ported | `feedback_samples.rs` | `feedback_samples_tests.rs` |
| ProgressRing | 2 of 2 | ported | `feedback_samples.rs` | `feedback_samples_tests.rs`, `x_bind_tests.rs` |
| RatingControl | 2 of 2 | ported | `feedback_samples.rs` | `feedback_samples_tests.rs`, `x_bind_tests.rs` |
| ToolTip | 3 of 3 | ported | `status_samples.rs` (no code-behind upstream) | `status_samples_tests.rs` |
| VariableSizedWrapGrid | 1 of 1 | ported | `layout_samples.rs` | `layout_samples_tests.rs` |
| Viewbox | 1 of 1 | ported | `layout_samples.rs` | `layout_samples_tests.rs`, `x_bind_tests.rs` |
| WrapPanel | 1 ported, 1 partial: no ItemsStretch (and no Padding: the host Border's) | partial | `layout_samples.rs` | `layout_samples_tests.rs` |
| TabView | 7 ported, 3 pending: no TabItemsSource example, no BitmapIconSource, no windowing (tear-out) | partial | `tab_view_samples.rs` | `tab_view_samples_tests.rs`, `src/Markup/FerroUI.Markup.Xaml.WinUI/compiled_tests.rs` |

### 10.8 WinUI API and Gallery scanner (W10b)

`scripts/winui-gallery/scan.py` (from #286) compares the public API of WinUI and the pages of WinUI Gallery with FerroUI's sources at the pins of `docs/porting/winui-gallery/data/sources.lock.json` (WinUI `7e4b0c2`, O13; Gallery `14061eea`). Its result is a report of candidates: 1,545 public WinUI types and 7,462 public members are scanned, a same-name Rust type or member in the mapped namespace is a *candidate*, and no candidate counts as behaviour, which the tests of the controls and of the sample establish. The pages have the states of `samples/WinUIGallery/port-status.json`.

| #286 | Port | Why |
|---|---|---|
| Committed snapshots of the pinned sources (`upstream-api.json`, `gallery-pages.json`, `gallery-usage.json`, `source-files.json`, about 9 MB) with their hashes in the lock, and committed maps (`api-map.json` and others, about 7 MB). | The scan reads the pinned checkouts (`--winui-root`, `--gallery-root`, verified against the pins); the inventories and maps go to `target/winui-gallery-scan` and are an artifact of the workflow. Committed: the pins, the reviewed `api-mappings.json`, and the generated `summary.json` and `REPORT.md`. | O8. |
| `api-evidence.json` and execution records (`data/executions/`) promote contracts and pages to `verified`; `--require-complete` gates on it. | Not taken: no contract or page is `verified`, and the scanner refuses the state for a page. | The records are per-run evidence (O8); behaviour is what the tests prove. |
| `existing_api.py` and `ferroui-api-baseline.json`. | Not taken. | O9: the API gate guards the API. |
| The implementation and test anchors of `api-mappings.json` name the importer in `ferroui-markup-xaml-loader` and the x:Bind adapter in `ferroui-markup-xaml`. | The anchors name `ferroui-markup-xaml-winui` (W9). | Where they landed. |
| The event-target generator reads the committed snapshot. | Removed with the x:Bind adapter (#525, X6): the importer no longer rejects an x:Bind of an event, which the x:Bind core binds. | The table had no other user. |

The workflow `winui-gallery-scan.yml` checks out the pins (microsoft-ui-xaml sparsely: `controls/dev`, `controls/idl`, `dxaml/xcp/tools/XCPTypesAutoGen`), runs the tests of the scripts and `scan.py --check`, and puts the report in the run summary. It blocks a pull request only on its own paths (the scripts, `docs/porting/winui-gallery/`); at night it reports the drift that changes of the controls make to the report, without failing.

### 10.9 PagerControl (G2a)

`src/FerroUI.Controls/pager_control.rs`, `primitives/pager_control_template_settings.rs` and `automation/peers/pager_control_automation_peer.rs`, from `controls/dev/PagerControl`. The tests are WinUI's API tests (`APITests/PagerControlTests.cs`) and the behaviour its interaction tests drive (`pager_control_tests.rs`), with the template of the WinUI theme in `the_pager_control_gets_its_parts_and_states_from_the_theme`.

| WinUI | FerroUI | Why |
|---|---|---|
| The number panel is an `ItemsRepeater` with a horizontal `StackLayout`, and the control asks it for the element of an index with `TryGetElement`. | An `ItemsControl` with a horizontal `StackPanel` of the same spacing; the element is `ContainerFromIndex`. | `ferroui-controls` cannot depend on the repeater crate, which depends on it (as RadioButtons, section 10.3). |
| The visual states of `VisualStateManager`. | The pseudo-classes of the control (`:numberbox`, `:combobox`, `:numberpanel`, `:infinite`, `:firstcollapsed`, `:nexthidden`, ...), in the groups of WinUI. | The convention of the WinUI theme (section 5.1). |
| `FirstButtonStyle`, `PreviousButtonStyle`, `NextButtonStyle`, `LastButtonStyle` are `Style`s. | Control themes, set as the `Theme` of the buttons. | FerroUI's styles of a control are control themes. |
| The indicator of the current page moves with a `RepositionThemeTransition`; the navigation buttons have tooltips of their automation names. | No transition; no tooltips. | Not yet (the theme transitions are G2 motion work). |
| The localized strings of `Resources.resw`. | The English strings. | As the other WinUI controls. |
| The left and right keys move the focus from the root grid, also with the gamepad's D-pad. | From the control (the key down of the root grid bubbles to it); no gamepad keys. | FerroUI has no gamepad keys. |
| A selected page out of range is coerced by setting it again inside its change, which raises `SelectedIndexChanged` for the value set and for the coerced value; setting the maximum of the number box when the template is applied coerces its value, which selects a page. | The same. | Kept: the order of the events is WinUI's. |

### 10.10 PersonPicture (G2a)

`src/FerroUI.Controls/person_picture.rs`, `primitives/person_picture_template_settings.rs`, `automation/peers/person_picture_automation_peer.rs` and `utils/initials_generator.rs`, from `controls/dev/PersonPicture`, and `contact.rs`. The tests are WinUI's API tests (`APITests/PersonPictureTests.cs`), the behaviour of the badges, the contact and the circle (`person_picture_tests.rs`), the rules of the initials (`utils/initials_generator.rs`), and the template of the WinUI theme in `the_person_picture_gets_its_parts_and_states_from_the_theme`. The class does not clip to its bounds, where a templated control does by default: the badge of the template is 4 units above and to the right of the picture (`PersonPictureBadgeGridMargin`), as in WinUI, whose controls do not clip.

| WinUI | FerroUI | Why |
|---|---|---|
| `Contact` is the Windows Runtime's `Windows.ApplicationModel.Contacts.Contact`, whose display name the system composes and whose pictures are stream references the control opens and decodes asynchronously, at the size of the control. | `ferroui_controls::Contact` with `Id`, `FirstName`, `LastName`, `DisplayNameOverride` and the four pictures as images; the display name is the override, or the first and last names. The picture of a contact is shown at once. | The Windows contact store has no counterpart off Windows. |
| `ProfilePicture` and `BadgeImageSource` are `ImageSource`s. | Image brush sources (a bitmap), the type of the image brush that paints them. | The picture is the source of an `ImageBrush`. |
| The visual states of `VisualStateManager`; the `ImageBrush` BadgeImageBrush is declared in the setter of the state BadgeWithImageSource. | Pseudo-classes (`:photo`, `:nophotoorinitials`, `:group`, `:badge`, `:badgeimage`); the control owns the badge brush and sets it as the fill of BadgingEllipse. | The convention of the WinUI theme (section 5.1). |
| The initials generator reads UTF-16 code units, so the CJK ranges outside the basic multilingual plane never match. | It reads characters, so those ideographs are symbolic, as the ranges intend. | The intent of the ranges. |
| The plural forms of the localized badge strings (`BadgeItemPlural1` to `BadgeItemPlural7`). | The English strings ("item", "items"). | As the other WinUI controls. |
| The number of the badge is 0.6 of the badge high for every text, so the three characters of "99+" are wider than the circle they are on. | "99+" is 0.42 of the badge high; a number up to 99 is 0.6, as in WinUI. The size is set when the badge changes as well as when the control is resized. | The text of a badge is inside its circle. |
| `UpdateBadge` shows the first of the image, the number and the glyph that is set, and leaves the glyph of the icon as it was: a control whose `BadgeGlyph` was shown and that then gets a `BadgeNumber` or a `BadgeImageSource` draws the glyph under the number or over the image. | The glyph of the icon is empty while the badge shows a number or an image, and the text of the number is empty while it shows an image; the properties keep their values, so the glyph is shown again when the number is 0 and the image is gone. | One badge at a time, which is what the order of `UpdateBadge` says. |

### 10.11 BreadcrumbBar (#1267)

`src/FerroUI.Controls/breadcrumb_bar/` (`BreadcrumbBar`, `BreadcrumbBarItem`, `BreadcrumbBarItemClickedEventArgs`), `primitives/breadcrumb_bar_panel.rs` and `automation/peers/breadcrumb_bar_item_automation_peer.rs`, from `controls/dev/Breadcrumb`. The tests are WinUI's API tests (`APITests/BreadcrumbTests.cs`) and the behaviour its interaction tests drive (`InteractionTests/BreadcrumbBarTests.cs`: the ellipsis and its flyout, the clicks, the keyboard) in `breadcrumb_bar/breadcrumb_bar_tests.rs`, with the template of the WinUI theme in `the_breadcrumb_bar_gets_its_parts_and_states_from_the_theme`.

| WinUI | FerroUI | Why |
|---|---|---|
| The items are an `ItemsRepeater` `PART_ItemsRepeater` with a `BreadcrumbLayout`, an items source with a leading null for the ellipsis (`BreadcrumbIterable`) and the element factory `BreadcrumbElementFactory`; the repeater raises `ElementPrepared`, `ElementIndexChanged` and `ElementClearing`. | `PART_ItemsRepeater` is a `BreadcrumbBarPanel` (`FerroUI.Controls.Primitives`, a structural port of the layout) whose children the bar realizes itself: the ellipsis item, then an element for each item, made as the factory makes them, prepared and cleared as in the handlers of those events. The leading elements whose items did not change are kept across a change of the collection, so the focus stays on them; the elements after the first change are made again. Without an items source the panel is empty. | `ferroui-controls` cannot depend on the repeater crate, which depends on it (as RadioButtons and PagerControl). |
| `ItemTemplate` is an object: a `DataTemplate`, a `DataTemplateSelector` or an `IElementFactory`. | A data template (`IDataTemplate`). | As `ItemsControl`; no element factories in `ferroui-controls`. |
| The ellipsis flyout is a `Flyout` of the resources of the template, whose content the item sets to an `ItemsRepeater` with a `StackLayout` it creates, shown with `ShowAt` below the item. | `PART_EllipsisFlyout` is a `Popup` of the template (light dismiss, below the item) with the border of the flyout presenter, and its items are the children of the panel `PART_EllipsisItemsRepeater` of the template; the item fills it when it opens it and gives the focus to the first drop-down item. | The convention of the WinUI theme for the flyouts of templates (as NavigationView's `ChildrenFlyout`); no template is built in Rust (section 5.1). |
| The visual states of `VisualStateManager`, the common states of the button `PART_ItemButton` set on the button, with the prefix `Current` for the last item. | Pseudo-classes of the item: `:ellipsisdropdown`; `:defaultrtl`, `:lastitem`, `:ellipsis`, `:ellipsisrtl`; `:dropdownpointerover`, `:dropdownpressed`, `:dropdowndisabled`. The common states of the button are its own `:pointerover`, `:pressed` and `:disabled`; the `Current` states are left out, as the last item collapses its button. | The convention of the WinUI theme (section 5.1). |
| The preview key down of an item clicks it on Enter and Space; the flyout of the ellipsis item is outside the tree of the item. | The same, for the key events of the item itself: the events of the drop-down items tunnel through the ellipsis item, which leaves them to them. | The popup of the flyout is in the tree of the template. |
| Access keys (`OnAccessKeyInvoked`) and the gamepad's D-pad move the focus out of the bar. | Left out. | FerroUI has no access keys and no gamepad keys. |
| The localized strings of `Resources.resw` (`More`, `breadcrumb bar item`). | The English strings. | As the other WinUI controls. |
| `UpdateBreadcrumbBarItemsFlowDirection` sets the flow direction of every element. | The elements inherit it; each item updates its state when it changes. | FerroUI's flow direction is inherited. |

### 10.12 ScrollView and ScrollPresenter (#1268)

`src/FerroUI.Controls/scroll_view/` (`ScrollView`, WinUI's `ScrollBarController`, the
`Scrolling*` enumerations, options and event arguments), `primitives/scroll_presenter.rs`
(`ScrollPresenter`) and `primitives/i_scroll_controller.rs` (`IScrollController` and the
`ScrollController*RequestedEventArgs`) port `controls/dev/ScrollView/` and
`controls/dev/ScrollPresenter/` at the pin. The names are WinUI's; the template of the view is
`Controls/ScrollView.xaml` of the WinUI theme, from WinUI's `ScrollView.xaml`, with its parts
`PART_ScrollPresenter`, `PART_HorizontalScrollBar`, `PART_VerticalScrollBar` and
`PART_ScrollBarsSeparator`. Each bar is driven by a scroll controller, as in WinUI, and an
`AnnotatedScrollBar` (or any other `IScrollController`) can take the place of a bar through
`ScrollPresenter.VerticalScrollController`.

| WinUI | FerroUI | Why |
|---|---|---|
| `ScrollPresenter` drives an `InteractionTracker` and a `VisualInteractionSource`. | It hosts a `ScrollViewer` without scroll bars (scroll bar visibility `Hidden`, or `Disabled` on the axes `ContentOrientation` constrains), whose scroll content presenter, gestures, wheel, keyboard, zoom and anchoring do the scrolling; the offsets are composited as for any scroll viewer. | One scrolling engine: the GPU-composited path of the scroll viewer stays the only one. |
| An animated `ScrollTo`, `ScrollBy`, `ZoomTo` or `ZoomBy` runs the composition animation on the interaction tracker. | The animation (WinUI's default, or the one a handler of `ScrollAnimationStarting` or `ZoomAnimationStarting` sets) is a `Vector3KeyFrameAnimation` or `ScalarKeyFrameAnimation` of the compositor; its key frames are evaluated on each animation frame, each segment with the easing of its end frame, and set as the offsets or the zoom. Out of a window, or before the view has a composition visual, the change is applied at once. | The offsets drive the layout of the content (anchoring, the scroll bars, the effective viewport), so they are set on the UI thread; the scrolling itself stays composited. |
| `AddScrollVelocity` and `AddZoomVelocity` add inertia to the tracker. | The velocity moves the view on each frame and decays by the rate per second (0.95 when not given, 0 keeps it), until it is under 1 pixel per second or the view reaches the end of the content. | WinUI's decay rate, without the tracker. |
| The `Animation` of the animation-starting arguments is a `CompositionAnimation`. | The concrete `Vector3KeyFrameAnimation` (scroll) or `ScalarKeyFrameAnimation` (zoom); `None` applies the change at once. | Typed; the gallery casts it to `Vector3KeyFrameAnimation` anyway. |
| `IScrollController` events (`ScrollToRequested`, `ScrollByRequested`, `AddScrollVelocityRequested`). | Trait methods that add a handler and return a `Subscription`; `ScrollControllerRequests` keeps the handlers for an implementation. `PanningInfo`, `CanScrollChanged` and `IsScrollingWithMouseChanged` are left out: the view updates its bars after each change of the view or the extent. | Idiomatic Rust; the presenter's own gestures pan the content. |
| `ComputedHorizontalScrollBarVisibility` and `ComputedVerticalScrollBarVisibility` are `Visibility`. | `bool` (`true` is `Visible`), bound to `IsVisible` of the bar's grid. | FerroUI has no `Visibility` type. |
| `HorizontalScrollMode` and `VerticalScrollMode` `Disabled` stop every user input of the axis; `IgnoredInputKinds` every listed kind. | They stop the mouse wheel (the presenter handles the wheel in the tunnel phase); touch and the keyboard still scroll. | The scroll viewer has no per-axis switch of its input without a change of its layout. |
| The chain modes chain per axis and for the zoom; the rail modes keep a pan on its axis; the anchor ratios place the anchor. | Chaining is off only when both axes are `Never`; the rail modes and the anchor ratios are kept without effect (the scroll viewer anchors at the top left). | The scroll viewer has one `IsScrollChainingEnabled`. |
| `ExpressionAnimationSources`, the snap points collections, `BringingIntoView`, `AnchorRequested`, `CanContentRenderOutsideBounds`. | Left out. | No user in the gallery; follow-ups. |
| The ScrollingIndicatorStates of the template (mouse and touch indicators) and the delays of ScrollBarsSeparatorStates. | The bars show while they are visible; the separator shows when both bars do. | As the scroll viewer of the WinUI theme (its translation notes). |

### 10.13 AnnotatedScrollBar (#1268)

`src/FerroUI.Controls/annotated_scroll_bar/` (`AnnotatedScrollBar`, `AnnotatedScrollBarLabel`,
`AnnotatedScrollBarScrollingEventArgs`, `AnnotatedScrollBarDetailLabelRequestedEventArgs` and
`AnnotatedScrollBarScrollingEventKind`) ports `controls/dev/AnnotatedScrollBar/` at the pin. The
names are WinUI's; the template is `Controls/AnnotatedScrollBar.xaml` of the WinUI theme, from
WinUI's `AnnotatedScrollBar.xaml`, with its parts `PART_VerticalIncrementRepeatButton`,
`PART_VerticalGrid`, `PART_LabelsGrid`, `PART_ToolTipRail`, `PART_TooltipContentPresenter`,
`PART_VerticalThumbGhost`, `PART_VerticalThumb` and `PART_VerticalDecrementRepeatButton`; its
resources are converted from `AnnotatedScrollBar_themeresources.xaml`. The bar scrolls a view
through `ScrollController`, which a `ScrollPresenter` takes as its `VerticalScrollController`
(section 10.12): a press or a drag on the rail requests a scroll to the offset under the pointer,
the buttons add a velocity of `SmallChange` (a scroll by it when animations are off), and the
handlers of `Scrolling` can cancel each request.

| WinUI | FerroUI | Why |
|---|---|---|
| The bar is its own `IScrollController`. | `ScrollController()` returns a controller that refers to the bar weakly (the same one each time). | A presenter keeps its controllers; the bar is a framework object. |
| `PanningInfo` moves the thumb with the interaction tracker (`PanningElementOffsetMultiplier`). | `SetValues` moves the thumb with a `TranslateTransform` by the offset times the factor of the rail; `PanningInfo` is left out (section 10.12). | The thumb follows the view without a layout pass; the rail handles the pointer itself, as in WinUI for the mouse. |
| `CanScrollChanged` and `IsScrollingWithMouseChanged`. | Left out, as for every scroll controller here (section 10.12). | The presenter reads `CanScroll` and `IsScrollingWithMouse`. |
| `Labels` is an `IVector` set in the constructor; `LabelTemplate` and `DetailLabelTemplate` are `IElementFactory`. | `Labels` is a `FerroList<AnnotatedScrollBarLabel>` created when first read; the templates are data templates (`IDataTemplate`, a selector included). | The collection and template types of FerroUI. |
| The detail label is the `ToolTip` of `PART_ToolTipRail`, opened at a `PlacementRect`. | The tip of `PART_ToolTipRail` (`ToolTip.Tip`, the service off), opened with `ToolTip.IsOpen` above the rail with the offsets of WinUI's placement rectangle. | FerroUI's tooltips are attached; the position is WinUI's. |
| `QueueLayoutLabels` waits on a thread-pool timer. | A one-shot dispatcher timer of the same wait. | The UI thread lays the labels out in both. |

### 10.14 CalendarView: calendar systems and group labels

WinUI's `CalendarView.CalendarIdentifier` selects the calendar system of the views, and
`FrameworkElement.Language` the language of their names. FerroUI's `Calendar` has
`CalendarIdentifier` (a string, one of `CalendarIdentifiers`: the ten identifiers of
`Windows.Globalization.CalendarIdentifiers` the gallery lists), `Language` (the inherited
`TextElement.Language`; set on the calendar, it is the language of the names) and
`IsOutOfScopeEnabled` and `IsGroupLabelVisible`. The month and year arithmetic of the views (the first day of a month,
moving by months and years, the months of a year, the decades) goes through the calendar system
of the calendar (`calendar/calendar_system.rs`); the dates stay `DateTime` values.

| WinUI | FerroUI | Why |
|---|---|---|
| The calendars are those of `Windows.Globalization`. | With the feature `calendar-systems` of ferroui-controls, ICU's compiled calendar and date formatting data: Hebrew, tabular (civil) Hijri, Japanese, Julian, Persian, Republic of China (Taiwan), Buddhist (Thai) and Umm al-Qura. Without the feature every identifier is the Gregorian calendar. | ICU is the portable source of the calendar rules and names; the feature keeps its data out of applications that show no other calendar (hello world, every application without the feature). |
| `KoreanCalendar` is the Gregorian calendar with the years of the Tangun era. | The Gregorian arithmetic and names, with the year plus 2333 written in Latin digits. | ICU's Korean calendar (`dangi`) is the lunisolar one, a different calendar. |
| The Julian calendar has its own names. | The Gregorian names, written for a Gregorian date with the fields of the Julian one. | ICU formats no Julian dates; the month names are the same. |
| The Gregorian calendar with the names of the current culture. | The same: the arithmetic and names of the calendar as before, with nothing allocated, unless `Language` is set on the calendar, which writes the names with ICU's data for that language. | No change for the default calendar. |
| The year view of a lunisolar calendar shows the thirteenth month of a leap year. | The year view has one more button, in a fourth row of the year grid, shown only for the thirteenth month of a Hebrew leap year; the Fluent and Simple themes have that row (Auto, empty otherwise), the WinUI, macOS and Material themes already had four. Moving by years keeps the month by its code: a year after Adar I is Adar. | The month layout of WinUI's year view; the row does not change the twelve-month years. |
| The week numbers (none in WinUI). | `IsWeekNumberVisible` counts the Gregorian weeks of the days. | A FerroUI addition, left as it is. |
| `IsGroupLabelVisible` (false by default) shows the abbreviated month name on the first day of each month (`CalendarViewGeneratorMonthViewHost::UpdateLabel`); the chrome creates the label text block the first time it is needed (`CalendarViewBaseItemChrome::UpdateLabelText`). | `Calendar.IsGroupLabelVisible`: the calendar gives the first day of each month of the month view the name of its calendar system (`month_abbreviation`, the name of the year view) and the `:grouplabel` pseudo-class. The theme style of that pseudo-class sets a template with the text block `PART_GroupLabel` (in the WinUI, macOS and Material themes 8 px with the margin 0,2,0,0 from `CalendarViewFirstOfMonthLabelFontSize` and `CalendarViewFirstOfMonthLabelMargin`, centred at the top, in the foreground of the day; the same in Fluent; above the day in Simple, whose cells are too small to draw over the day). | A style cannot add an element on demand; only the labelled days swap their template, so a calendar without labels formats no name and creates no element. |
| `IsGroupLabelVisible` also labels the first month of each year in the scrolling year view with the year (`CalendarViewGeneratorYearViewHost::UpdateLabel`, `FirstOfYearDecadeLabel*`); the decade view has no label. | Not shown. | FerroUI's year view shows the months of one year under a header with that year, so the label would repeat the header (CLB-5 of the theme deviations). |

### 10.15 TextBox spell checking (#1261)

`src/FerroUI.Base/platform/i_spell_checker.rs` (the contract), `src/FerroUI.Controls/text_box_spell_check.rs`
(the checks, the edits that keep the underlines, the proofing items) and the underlines of
`presenters/text_presenter.rs`; the checkers of the platforms are `MacOSSpellChecker`
(`ferroui-native`, `NSSpellChecker`), `Win32SpellChecker` (`ferroui-win32`, the spell checking API
of Windows: `ISpellCheckerFactory`, `win32_com/spellcheck.idl`), `IosSpellChecker`
(`ferroui-ios`, `UITextChecker`) and `AndroidSpellChecker` (`ferroui-android`, a
`SpellCheckerSession` of the text services through the Java class `SpellCheckerHelper`). Linux has
no checker of the platform: with the feature `spell-checker` of `ferroui-desktop` it is
`DictionaryChecker` of `ferroui-spelling`, which reads the Hunspell dictionaries that are installed
there (`/usr/share/hunspell` and the other usual folders). An application can register it on every
platform with dictionaries of its own. Tests:
`text_box_spell_check_tests` (`ferroui-controls`, with a checker of the tests),
`tests/spell_checker.rs` of `ferroui-native` (AppKit on the main thread), `spell_checker_tests`
of `ferroui-android` (the reading of the session's results, on the host),
`text_box_examples_keep_the_source_properties` (gallery).

An application asks for the checker of its platform with `use_platform_spell_checker()` of
`AppBuilderDesktopExtensions` (macOS, Windows, and Linux with `spell-checker`), of `IosApplicationExtensions` or of
`AndroidApplicationExtensions`, or registers any `ISpellChecker` with
`ferroui_base::platform::register_spell_checker`; nothing registers one by default, so an
application that does not check spelling links no checker and starts as before (on Android the
Java class of the session is not even looked up). `ferroui_base::platform::spell_checker()` is
`None` where spell checking is not available.

Android's session answers asynchronously: `getSentenceSuggestions` sends the text with a sequence
number, and the result arrives on the looper of the UI thread, which completes the check it
answers (a check the session never answers has no result, as the contract allows). The
suggestions of a misspelled word come with the result (five per word, as the text views of the
system ask for) and are kept for the menu, which asks for them without waiting. One session per
language; the language of the settings of the spell checker when it has no dictionary for the
box's language. Where the user turned the spell checker off, the session is not opened and
nothing is checked (asked again by the next check).

| WinUI | FerroUI | Why |
|---|---|---|
| RichEdit checks the spelling through the text services of Windows while the text changes. | The text box checks its committed text through the registered checker at the background priority of the dispatcher after a change (the changes before it runs make one check); an edit keeps the underlines of the words it does not touch, moved, until the result arrives; the word the caret ends while the box has the focus is not underlined (it is still being typed). The language is `TextElement.Language` (a checker without that language uses the language of the user's settings). | The checkers of the platforms are services of their own; the result of a check is for the text it was asked for. |
| Spell checking is on by default (`m_isSpellCheckEnabled = true`), off for the input scope `PersonalFullName`. | `true`; never for a password box (a `PasswordChar`) or a read-only box. | FerroUI's TextBox has no input scope of its own; a password is never sent to a checker. |
| RichEdit draws the red wavy underline. | The presenter strokes one wavy line (period 4, amplitude 1, the red `#E81123`) under the rectangles of the misspelled words through the drawing context: the GPU path of every backend. A word the pre-edit text of an input method splits is not underlined while it is there. | The underline is part of the presenter's drawing. |
| `ProofingMenuFlyout`: up to three suggestions, a separator, "Add to dictionary" and "Ignore", opened from the proofing button of `TextCommandBarFlyout`. | The same items at the top of the text box's context menu flyout (a `MenuFlyout`), followed by a separator, while it is open for a misspelled word at the pointer (or at the caret, for the keyboard); they are removed when it closes. No `ProofingMenuFlyout` property. The strings are the theme strings `StringTextFlyoutAddToDictionaryText` and `StringTextFlyoutIgnoreText`, or their English text. | FerroUI's themes have no command bar flyout (section 5.1); the menu flyout of the theme is shared by the text boxes, so the items are added for one opening. |
| "Ignore" ignores the word in the text services of Windows; "Add to dictionary" adds it to the user's dictionary. | `ISpellChecker::ignore_word` (for the session: the spell document of `NSSpellChecker`, the `ISpellChecker` of Windows, the `UITextChecker`; on Android the checker leaves the word out of the results itself) and `add_to_dictionary` (`learnWord`, `ISpellChecker::Add`, `UITextChecker.learnWord`; on Android the word is ignored and the dialog of the settings that adds a word to the user's dictionary opens, `USER_DICTIONARY_INSERT`, as for the text views of the system). | The services of the platforms; an Android application cannot write the user's dictionary itself, and its session has no ignored words. |
| Repeated words ("Delete repeated word") and autocorrection ("Stop correcting"). | Not ported: the checkers report misspelled words only (Windows' repeated words are left out). | The other platforms do not report them. |
| Every platform of WinUI is Windows. | X11 and Wayland have no spell checking service, so on Linux `use_platform_spell_checker` registers the checker of `ferroui-spelling`, which reads the dictionaries of the system itself, if the application has the feature `spell-checker` of `ferroui-desktop`. A language without an installed dictionary has no misspelled words. | The dictionaries are there, only the service is missing. |
| | No checker in the browser (the DOM checks only the elements it shows, and FerroUI draws its text itself). `spell_checker()` is `None` there and a text box checks nothing, unless the application registers a `DictionaryChecker`. | Where the platform has no checker, spell checking is not available. |

### 10.16 XamlUICommand and StandardUICommand (#1270)

`src/FerroUI.Controls/ui_command/`: `XamlUICommand`, `ExecuteRequestedEventArgs` and
`CanExecuteRequestedEventArgs` from `dxaml/xcp/dxaml/lib/XamlUICommand_Partial.cpp`,
`StandardUICommand` and `StandardUICommandKind` from `StandardUICommand_Partial.cpp` with the
English texts of `Microsoft.UI.Xaml.Common.rc`, `KeyboardAccelerator`, and the binding of a
command's properties to its sources from `CommandingHelpers.cpp` and the `OnCommandChanged` of
`ButtonBase_Partial.cpp`, `AppBarButtonHelpers.h`, `MenuFlyoutItem_Partial.cpp` and
`SwipeItem.cpp`. A source takes the label (the content of a `Button`, the `Label` of a
`CommandBarButton` or `CommandBarToggleButton`, the header of a `MenuItem`, the text of a
`SwipeItem`), the icon (a new icon element of the `IconSource`; the icon source of a swipe item),
the gesture of the first enabled accelerator as its `HotKey` (and a menu item's `InputGesture`),
the access key and the description (`AutomationProperties.HelpText` and the tool tip) that it has
not set; setting another command gives them back. The tests are in `ui_command_tests.rs`, the
gallery pages XamlUICommand and StandardUICommand in `command_samples_tests.rs` and the importer
mapping in `importer_tests.rs`.

The sources reach the commanding code through a hook that the first `XamlUICommand` sets
(`commanding_helpers::install`), so an application that creates none links none of it; the only
cost to every command source is a read of a thread-local cell when its command changes. A command
property holds the command as an `Rc<dyn ICommand>` (`XamlUICommand::as_command`, one value while
a property holds it), and `ICommand::as_any` (a default method that returns `None`) lets a source
find the `XamlUICommand` behind it.

| WinUI | FerroUI | Why |
|---|---|---|
| A source binds a property when its local value is unset (`ReadLocalValue`). | When its current value is unset or empty, whatever its priority. | The value store has no public test of the local value alone; a style that sets the label of a command source is not a case of the gallery or the tests. |
| `UIElement.KeyboardAccelerators` of the source gets a copy of the command's accelerators, each bound to its original. | The gesture of the first enabled accelerator is set as the source's `HotKey`, read when the command is set. | FerroUI's controls are invoked by their `HotKey` (section 10.7); a later change of an accelerator is not seen by sources that already have the command. |
| `UIElement.AccessKey`. | `AutomationProperties.AccessKey`. | FerroUI's access keys are the underscores of the text; the automation property is what it exposes. |
| `CanExecuteRequestedEventArgs.CommandTarget` and `ListCommandTarget` (`Feature_CommandingImprovements`). | Not ported. | An experimental feature of the source. |
| `StandardUICommand` reports an error when it enters the tree with the kind `None`. | A command of the kind `None` describes nothing. | A command is not an element of the tree. |

### 10.17 CommandBarFlyout (#1270)

`src/FerroUI.Controls/command_bar_flyout/`: `CommandBarFlyout` from
`controls/dev/CommandBarFlyout/CommandBarFlyout.cpp` and `CommandBarFlyoutCommandBar`
(`primitives::CommandBarFlyoutCommandBar`, a `CommandBar`) from `CommandBarFlyoutCommandBar.cpp`.
The flyout creates a flyout presenter without chrome around a new command bar with its primary and
secondary commands, and changes of its lists reach the bar. In the standard show mode the bar
opens once the popup is shown (the secondary commands are shown); in the transient mode it shows
the primary commands until the "more" button opens it, which makes the flyout a standard one.
`AlwaysExpanded` hides the "more" button and opens the bar. A click of a secondary command closes
the flyout, unless the command has a flyout of its own. The bar closes with the flyout. The theme
of the bar is in the WinUI theme and its derived themes (the setters of
`DefaultCommandBarFlyoutCommandBarStyle` over the command bar's template) and in the Fluent and
Simple themes (the setters that are not colors). The tests are in `command_bar_flyout_tests.rs` and
the gallery page in `command_samples_tests.rs`.

| WinUI | FerroUI | Why |
|---|---|---|
| The template of `CommandBarFlyoutCommandBar` (`CommandBarFlyout_themeresources.xaml`): the secondary commands attached below the row, the expand, collapse, open and close animations and their template settings, the drop shadow. | The template of the theme's command bar with the style's setters; the secondary commands are the bar's overflow. | The command bar of FerroUI owns its overflow (section 6); the animations of the flyout are a follow-up. |
| A secondary toggle button closes the flyout on `Checked` and `Unchecked`. | On its click (which toggles it). | A toggle button changed by code leaves the flyout open. |
| The keyboard navigation of `CommandBarFlyoutCommandBar` between the row and the menu. | The command bar's own. | As above. |

### 10.18 DataTemplateSelector (#1393)

`src/FerroUI.Controls/templates/data_template_selector.rs` holds WinUI's `DataTemplateSelector`
contract: the trait `IDataTemplateSelector` with `SelectTemplate(item)` and
`SelectTemplate(item, container)` (and fallible forms for the hosts that report errors), and
the class `DataTemplateSelector`, the base of the selectors that markup creates and
applications derive from. Its `SelectTemplate` calls the matching `SelectTemplateCore`, which a
derived class overrides through `DataTemplateSelectorImpl`; the base selects no template. A
`DataTemplateSelector` is usable from XAML in the default namespace and converts to the
contract where a property takes one, so a selector declared as a resource is set with
`{StaticResource}`. The repeater's `IDataTemplateSelector` is this trait (one model): the
repeater's item template wrapper asks it for the item, then for the item without a
container, and maps its errors to `ElementFactoryError`.

The selector properties:

| WinUI | FerroUI | Asked with |
|---|---|---|
| `ItemsControl.ItemTemplateSelector` | `ItemsControl::item_template_selector_property` | the item and its container |
| `ContentControl.ContentTemplateSelector` | `ContentControl::content_template_selector_property`, read by the presenter of its template | the content and the content control |
| `ContentPresenter.ContentTemplateSelector` | `ContentPresenter::content_template_selector_property` (an owner of the content control's property) | the content and the presenter |
| `NavigationView.MenuItemTemplateSelector` | `NavigationView::menu_item_template_selector_property` | the data item, then the data item without a container, as WinUI's items factory |

A control asks its selector only when the selector is set and the control has no template of
its own (`ItemTemplate`, `ContentTemplate`, `MenuItemTemplate`): a control without a selector
does no work on its template path, and the template of a control with one wins over the
selector. A control or presenter whose content is a control does not ask the selector. The
template the controls use is the selector's choice for the item in the container, else its
choice for the item alone (`select_data_template`), so a selector may override either form of
`SelectTemplateCore`. Changing the selector rebuilds the containers of an items control and the
child of a content presenter; a NavigationView rebuilds its menu items.

| WinUI | FerroUI | Why |
|---|---|---|
| The selector properties of `ListViewBase` headers, `ItemsRepeater`'s `ItemTemplate` taking a selector, `HeaderTemplateSelector`, `GroupStyleSelector`, `ItemContainerStyleSelector`, `MenuItemContainerStyleSelector`. | The repeater takes a selector as its item template, as before; the other selector properties are not ported. | The issue covers the template selectors of items, content and menu items. |
| The selector is a `DependencyObject` with no data templates of its own in the base. | `DataTemplateSelector` derives from `FerroObject`; a derived selector keeps its templates in plain properties, as WinUI applications do. | The object model of FerroUI. |

The WinUI Gallery's NavigationView page sets `MenuItemTemplateSelector` to a
`DataTemplateSelector` subclass with the item, header and separator templates of the source's
`MenuItemTemplateSelector` (`samples/WinUIGallery/navigation_view_samples.rs`). Tests:
`content_control_tests` (`content_template_selector_*`), `items_control_tests`
(`item_template_selector_*`, the subclass test), `navigation_view_tests`
(`menu_item_template_selector_*`), and the differential test
`a_template_selector_selects_by_item_and_by_container_in_both_back_ends` of
`ferroui-markup-xaml-tests`, which loads a selector subclass of markup by the run-time loader
and by the compiled (Rust) form of the document.

### 10.19 VariableSizedWrapGrid (#1271)

`src/FerroUI.Controls/variable_sized_wrap_grid/` (`VariableSizedWrapGrid` and its occupancy map),
from `dxaml/xcp/dxaml/lib/VariableSizedWrapGrid_Partial.cpp` and
`VariableSizedWrapGrid_OccupancyMap.cpp`, with `WrapGrid::ComputeAlignmentOffsets` of
`WrapGrid_Partial.cpp`. The tests are WinUI's integration tests
(`dxaml/test/native/external/controls/variablesizedwrapgrid`: the horizontal and vertical
wrapping and the row and column spans of eight items in a 300 by 300 panel), the layout of the
gallery example, the children alignments, a tile longer than a line and the arrow-key
navigation over the map. The panel has no template, so it is the same in every theme; the
gallery page and a ControlCatalog page (`VariableSizedWrapGridPage`) use it.

| WinUI | FerroUI | Why |
|---|---|---|
| The occupancy map allocates its columns in blocks of 50 (`OccupancyBlock`) as the fill reaches them. | Each column of cells is allocated when an element is first written to it; a column never written reads as free. | The same cells with one allocation per used column. |
| The cells of a line are `available / cell` (or the tiles' cells along the line when it is infinite), so a zero cell size gives an unbounded cast. | The cells of a line are also capped by the tiles' cells along the line. | Every child fits in that many cells, so no placement changes, and the map stays bounded. |
| `ComputeHorizontalAndVerticalAlignment` reads `Orientation` after it decides which counts go with which axis, so it uses the counts of a vertical grid in both orientations; the arrange step counts the justification lines by child index. | The same. | The same layout as WinUI. |
| The children the map could not place (the panel is full) are not arranged. | The same: a child that never fitted is not shown. | |
| `ISupportsKeyNavigationAction` / `GetTargetIndexFromNavigationAction` give the selector the arrow-key targets over the map; Next and Previous are left to the selector. | `INavigableContainer`: the arrow keys and First and Last over the map of the last measure, Next and Previous by the order of the children; the panel registers itself as a navigable container when its class is first used. | FerroUI's directional navigation of panels. |
| `LogicalOrientation` and `PhysicalOrientation` of the items host. | Left out. | FerroUI's items hosts have no such properties. |

### 10.20 SemanticZoom (#1271)

`src/FerroUI.Controls/semantic_zoom/` (`SemanticZoom`, the trait `ISemanticZoomInformation`,
`SemanticZoomLocation`, `SemanticZoomViewChangedEventArgs` and the zoom of a change on the
compositor), `list_view/list_view_base_semantic_zoom.rs` (`ListViewBase` as a view) and
`SemanticZoomAutomationPeer`, from `dxaml/xcp/dxaml/lib/SemanticZoom_Partial.cpp`,
`ListViewBase_Partial_SemanticZoomInformation.cpp`, the semantic zoom parts of
`ListViewBase_Partial_Interaction.cpp` and `SemanticZoomAutomationPeer_Partial.cpp`. The template
is the implicit style of `generic.xaml` in the WinUI theme (`Controls/SemanticZoom.xaml`) and its
macOS and Material copies; its resources (`SemanticZoomButton*`) are in the WinUI theme's
`Resources/Generic.xaml`. A change keeps WinUI's order of calls: `InitializeViewChange` of both
views, `StartViewChangeFrom` of the source and `StartViewChangeTo` of the destination,
`ViewChangeStarted`, the active views, `MakeVisible` of the destination, `CompleteViewChangeFrom`
and `CompleteViewChangeTo`, and when the zoom has ended `ViewChangeCompleted` and
`CompleteViewChange`. A `ListView` or `GridView` of a grouped source is the jump list of WinUI:
zooming out from the grid goes to the group of its first item (or of the tapped header, at the
bottom of the list), zooming in from a group of the list (`View.CollectionGroups`) goes to the
object of the group's header, whose header comes to the start of the grid. The tests are
`semantic_zoom/semantic_zoom_tests.rs` (after `SemanticZoomIntegrationTests.cpp` where it needs no
DirectManipulation), a theme test of the WinUI theme, the gallery page and a ControlCatalog page
(`SemanticZoomPage`).

| WinUI | FerroUI | Why |
|---|---|---|
| The pinch of DirectManipulation changes the views at zoom thresholds (`NotifyStateChange`, `UpdateThresholds`, the correction transforms of the remainder). | Not ported: the views change through `IsZoomedInViewActive`, `ToggleActiveView`, the keyboard, Ctrl+wheel, the zoom-out button and the taps on items and headers. | FerroUI has no DirectManipulation; a pinch can follow with the gesture recognizers. |
| A programmatic change animates the ScrollViewer of the template from 1 to 0.5 or back (`BringIntoViewport`) while the states `ZoomInView` and `ZoomOutView` cross-fade the presenters; `ViewChangeCompleted` follows the storyboards. | The template has no ScrollViewer; the control animates `Scale.X`, `Scale.Y` (about the centre) and `Opacity` of the composition visuals of the two presenters, 300 ms with the spline 0.1,0.9 0.2,1.0 for the scale and linear for the opacity, and raises `ViewChangeCompleted` at the end of the scoped batch. Without a composition visual or with animations off the change completes at once. | The motion runs on the compositor (GPU) and the views are not drawn again; the duration is the port's, as WinUI takes it from DirectManipulation and the platform's animation library. |
| Ctrl+wheel changes the views when the ScrollViewer of the template allows zooming (the default style disables it). | The same with an optional `ScrollViewer` part of a custom template; the default template has none, so Ctrl+wheel does nothing, as in WinUI's default. | The same behaviour of the default style. |
| Both presenters start collapsed and an alternate-view timer (150 ms) shows them; the inactive view is faded out, without hits, and skipped by focus (`SetSkipFocusSubtree`). | Both presenters are visible; the inactive one has the opacity 0, no hit testing and the tab navigation `None`. | FerroUI has no `SetSkipFocusSubtree`; the timer only delays the realization of the inactive view. |
| The fades of the zoom-out button and the hidden state after 3 s (`ZoomOutButtonStates`). | `:zoom-out-button-visible` while shown, cleared 3 s after the last pointer move; the opacity changes without a fade. | |
| `ISemanticZoomInformation` is a COM interface of any element; `ListViewBase` implements it with dependency properties (`IsActiveView`, `IsZoomedInView`, `SemanticZoomOwner`). | A Rust trait; a class registers its implementation (`register_semantic_zoom_information`, as `ListViewBase` from the class initialization of `SemanticZoom`); the list keeps the three values in a state it allocates when a semantic zoom takes it, and the owner as a weak reference. | No cycle between the semantic zoom and its views, and no memory for a list without a semantic zoom. |
| `ListViewBase` blocks its scroll indicators and turns off its scrolling placeholders during a change, and searches the nested `GroupItem`s of the old grouping panels. | Left out. | FerroUI's lists have neither, and their panels hold the headers themselves. |
| `GetLastFocusedIndex`: the index of the last focused item. | The focused item, else the item a tap on the zoomed-out view jumped from, else the selected item, else the first. | FerroUI's lists keep no last focused index. |
| The automation control type `SemanticZoom`. | `Group`, with the toggle pattern and the children of the active view as in WinUI. | A control type of UI Automation alone; every platform's accessibility knows a group. |
| The back button of a phone cancels the jump list (`OnBackButtonPressedImpl`). | Left out. | No back button integration. |

### 10.21 TableView (#558)

WinUI's `TableView` (`Microsoft.UI.Xaml.Controls.Tabular`, a preview control of the tabular library) is not ported as a new control. The WinUI Gallery page is built on the upstream-ported `TableView` of `ferroui-controls` (`table_view.rs`, a `ListBox` whose rows are `TableViewRow`s and whose columns are `TableViewColumn`s), and only what is majorly missing is added to it under the rules of section 6: every WinUI member is an addition whose default reproduces upstream, with a test of that default, and the themes add the WinUI look (the converted `TabularControlsResources`, DEVIATIONS.md of the WinUI theme, TV-1 to TVH-3).

`ferroui-controls-treedatagrid` (0.2) already sorts, edits and shows hierarchies, but over its own model (`ITreeDataGridSource`, column models, a row model per item) and above `ferroui-controls` in the crate graph, so `TableView` cannot call it. "Reuse from TreeDataGrid" therefore means: the feature stays where it is, and an application that needs it uses `TreeDataGrid` instead of `TableView`; nothing is moved or shared between the two controls, so no TreeDataGrid path changes.

#### The examples and their gaps

The five examples of the page at the pinned gallery (`samples/WinUIGallery/catalog_data.rs`, entry `TableView`), with what each needs, what `TableView` has, and the decision.

| Example | Needs | `TableView` on main | Decision |
|---|---|---|---|
| BasicTable | `CanUserSortColumns`, the columns' `CanSort` and `SortCycle`, the `Sorted` event (`TableViewSortedEventArgs`: `Column`, `Direction`), a sort indicator and the sortable states of the header | No sorting | **Integrate** (part 2): sorting by a header click, through a sorted view the table presents; the items source is not changed |
| BasicTable | `CanUserResizeColumns`, the columns' `CanResize`, `Width` | `CanUserResizeColumns` and `TableViewColumn::can_user_resize` (`Option<bool>`) with the resizer of the header | **Exists**: `CanResize` is the upstream `CanUserResize`; no second property |
| BasicTable | `FrozenEdge` of the first column | No frozen columns | **Integrate** (part 3): a frozen column keeps its place while the table scrolls horizontally |
| BasicTable | `SelectionMode` (Single, Multiple, None), `SelectionChanged`, `SelectedItem` | `ListBox` selection | **Exists**; WinUI's `None` is not a FerroUI `SelectionMode` (as on the ListView page): the page makes the rows not selectable |
| CustomColumnsTable | `TableViewTextColumn`, `TableViewTemplateColumn` with `CellTemplate`, `SortMemberPath`, `CellToolTipBinding`, `HeaderToolTip` | One column type with `Binding` or `CellTemplate`, which takes priority | **Integrate** (part 2): `TableViewTextColumn` and `TableViewTemplateColumn` as WinUI-named subclasses of `TableViewColumn` (upstream columns unchanged), `SortMemberPath`, the tool tips of the headers and the cells |
| CustomColumnsTable | `GridLinesVisibility="None"` | The grid lines of the theme (WinUI theme: `All`) | **Integrate** (part 1) |
| EditingCellsTable | `IsReadOnly` of the table and of a column, in-place editing of text cells, the validation of `INotifyDataErrorInfo` on commit | Read-only (`TableViewCell` presents the value) | **Integrate** (part 5): editing of `TableViewTextColumn` cells, opt-in (`IsReadOnly` is `true` by default, where WinUI's is `false`, so that upstream stays read-only) |
| FilteringGroupingTable | `TableViewSource.From`, `Filter`, `ClearFilter`, `GroupBy`, `ClearGroupBy`, `ExpandAllGroups`, `CollapseAllGroups`, `EmptyTemplate` | None | **Integrate** (part 4, and `EmptyTemplate` in part 1): `TableViewSource` is an items list over another items source, with a filter, an order and groups; a group is a header row the table presents with its own container |
| PresentationTable | `GridLinesVisibility`, `Density`, `RowBackground`, `AlternatingRowBackground`, `EmptyTemplate`, 1,000 rows | Virtualized rows of the `ListBox` | **Integrate** (part 1): the presentation options as properties of the table, set in the themes through pseudo-classes, the row backgrounds by the table on its rows |
| (all) | The hierarchy of WinUI's TableView (row expanders, child rows) | None | **Reuse from TreeDataGrid**: `HierarchicalTreeDataGridSource`; not on the page |
| (all) | Column virtualization | No column virtualization (`TableViewCellsPresenter`) | **Reuse from TreeDataGrid** for wide tables; not on the page |

#### Parts

One stacked pull request per part (`gh stack link`), each with its tests and the templates of all five themes (Fluent, Simple, WinUI, macOS 26, Material); the WinUI look is the WinUI theme's (and its derived themes').

1. This analysis, and the presentation options: `GridLinesVisibility` (`TableViewGridLinesVisibility`: `All`, `Horizontal`, `Vertical`, `None`), `Density` (`TableViewDensity`: `Standard`, `Compact`, `Comfortable`, the three sizes of the WinUI resources), `RowBackground`, `AlternatingRowBackground` and `EmptyTemplate`.
2. Sorting and the WinUI column types.
3. Frozen columns: `TableViewColumn.FrozenEdge` (`TableViewFrozenEdge`: `None`, `Leading`, `Trailing`). A leading column stays at the left of the visible part of the rows once they scroll past it, after the leading columns before it; a trailing column stays at the right, before the trailing columns after it; a frozen column that is where it would be anyway does not move. Frozen cells and headers draw above the others (`ZIndex` 1) with the `:frozen` pseudo-class, which the WinUI and Fluent themes give an opaque background. The presenter of the cells of a row follows the horizontal offset of the scroll viewer only while the table has a frozen column.
4. `TableViewSource`: filtering and grouping. `Filter(predicate)` / `ClearFilter()` (a second filter replaces the first), `GroupBy(keySelector)`, `GroupBy` with an identity selector (`group_by_with_identity`), `ClearGroupBy()`, each returning the view so that the calls chain. The filter runs first, so a group whose items are all filtered out is not presented. Each group is one entry of the view, a `TableViewGroupInfo` (`Key`, `ItemCount`, `Level` 0, `IsExpanded`, `IsExpandable`, `KeyText`, `ItemCountText`), presented before its items by a `TableViewGroupHeader` (a templated `ContentControl` with `IsExpanded`, `IsExpandable`, the `ToggleRequested` event, `PART_ExpanderGutter`, the pseudo-classes `:expanded` and `:expandable`); `TableView.GroupHeaderTemplate` fills its content (the text of the key without one), `ExpandAllGroups` / `CollapseAllGroups` change the default of every group. The expansion is kept by group identity, so it survives a filter, a sort and a regrouping; a click on the band, `Enter` or `Space` toggle a group unless a `ToggleRequested` handler handles the request. The built-in identity is the text of a string, number, Boolean or enumeration key; a null or empty key, or an object key without an identity selector, panics when the view is built (WinUI throws). Deviation: `TableViewSource` has no `Sort` verb (the WinUI spec orders the groups with a sort declared before `GroupBy`); the groups keep the order of their first item in the source and the sort of a column orders the items within each group. The group info objects are kept by identity across rebuilds, so a header keeps its bindings.
5. In-place editing. `TableView.IsReadOnly` (`true` by default, see below), `IsEditing`, `CommitEdit()`, `CancelEdit()`, the events `BeginningEdit` (`TableViewBeginningEditEventArgs`: `Item`, `Column`, `Cancel`) and `CellEditEnding` (`TableViewCellEditEndingEventArgs`: `Item`, `Column`, `EditAction`, `Cancel`; `TableViewEditAction`: `Commit`, `Cancel`), raised before the edit opens and before it closes; `TableViewColumn.IsReadOnly` and `CellEditingTemplate`. A cell is edited when the table is not read-only and its column is not read-only and has an editor: its `CellEditingTemplate` (any column; the data context is the item of the row) or the built-in text box of a `TableViewTextColumn` with a `Binding`. A double click on a cell or `F2` (the cell the last press landed on in the selected row, or the first editable cell of the selected row) begin the edit; `Enter` commits, `Escape` cancels, moving the focus off the text box commits, and the rows are not navigated while the editor is open. The text box shows the text of the value, all of it selected. The commit writes the text through the binding of the column, which converts it to the type of the property; a value the binding cannot convert, or a validation error the item reports for the edited property (`INotifyDataErrorInfo`, the property named by `SortMemberPath` or the last step of the binding path), keeps the editor open and `CommitEdit` returns `false`. A `CellEditingTemplate` commit updates the sources of the bindings of the editable properties of its controls (`TextBox.Text`, `ToggleButton.IsChecked`, `SelectedItem`, `SelectedIndex`, `RangeBase.Value`), so its bindings should use `UpdateSourceTrigger=Explicit`. Setting `IsReadOnly` to `true` cancels the open edit; a cell recycled while it is edited, or a new `ItemsSource`, abandons the edit (`CellEditEnding` reports `Cancel`, nothing is written). The edited cell has the pseudo-class `:editing`. Deviations: the events are routed events of the table (bubbling); moving the focus off a `CellEditingTemplate` does not commit (its controls may open popups).
6. The WinUI Gallery page with native examples, the ControlCatalog page, and `port-status.json`. The gallery page (`samples/WinUIGallery/Pages/TableView.xaml`, code behind `table_samples.rs`) has all five examples, `ported`; the options of the source (`$(...)`) are controls of the page, and SelectionMode `None`, which FerroUI does not have, clears the selection. The ControlCatalog keeps its one TableView page and adds the WinUI additions to it: sorting by a header, a frozen name column, editable name and region cells, grouping by region and a filter box, over a `TableViewSource` of the countries.

The enumerations' value names are chosen where the gallery's markup does not show them (`$(Density)`, `$(FrozenEdge)`), from the WinUI resources and the WinUI conventions; each is recorded with its part.

#### Defaults that keep upstream

| Member | FerroUI default | WinUI default | Why |
|---|---|---|---|
| `TableView.CanUserSortColumns` | `false` | `true` | An upstream table does not sort on a header click |
| `TableView.IsReadOnly` | `true` | `false` | An upstream table does not edit |
| `TableView.GridLinesVisibility` | `All` | `All` | The lines each theme draws today |
| `TableView.Density` | `Standard` | `Standard` | The sizes each theme has today |
| `TableView.RowBackground`, `AlternatingRowBackground`, `EmptyTemplate` | `None` | `None` | Nothing set on the rows; no empty state |
| `TableViewColumn.FrozenEdge` | `None` | `None` | No frozen columns |

#### Performance

A table that sets none of the additions takes the paths it takes on main: no view over its items, no handler of the scroll offset for frozen columns, no work per cell. Sorting and grouping present a view the table builds once per change of the order, the filter or the groups (a stable sort of indexes), not per frame; a frozen column subscribes the rows to the horizontal offset only while it exists.
