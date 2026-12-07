# NOTICE

## WPF

`grid.rs` and `definition_base.rs` (with the definition collections and
definitions they use: `definition_list.rs`, `column_definition.rs`,
`column_definitions.rs`, `row_definition.rs`, `row_definitions.rs`) and
`converters/border_gap_mask_converter.rs` are ported
from sources that the upstream project adapted from the Windows Presentation
Foundation project (<https://github.com/dotnet/wpf>).

The upstream files `Grid.cs`, `DefinitionBase.cs`, `DockPanel.cs`,
`StackPanel.cs`, `WrapPanel.cs`, `GridSplitter.cs` and `Primitives/Track.cs`
carry this licence line in their header, verbatim (the Rust files derived
from them keep the adaptation note of the header, not this line):

```
// Licensed to The Avalonia Project under MIT License, courtesy of The .NET Foundation.
```

```
The MIT License (MIT)

Copyright (c) .NET Foundation and Contributors

All rights reserved.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## wayland-protocols (xdg_shell)

The documentation and flag names in `primitives/popup_positioning/i_popup_positioner.rs` are initially taken
from the xdg_shell wayland protocol this API is designed after, as in the
upstream project (Avalonia), so the license of the wayland-protocols
repository is included here.

```
Copyright © 2008-2013 Kristian Høgsberg
Copyright © 2010-2013 Intel Corporation
Copyright © 2013      Rafael Antognolli
Copyright © 2013      Jasper St. Pierre
Copyright © 2014      Jonas Ådahl
Copyright © 2014      Jason Ekstrand
Copyright © 2014-2015 Collabora, Ltd.
Copyright © 2015      Red Hat Inc.

Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files (the "Software"),
to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice (including the next
paragraph) shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.  IN NO EVENT SHALL
THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.

---

The above is the version of the MIT "Expat" License used by X.org:

    https://cgit.freedesktop.org/xorg/xserver/tree/COPYING


Adjustments for Avalonia needs:
Copyright © 2019 Nikita Tsukanov
```

## WinUI

`items_source_view.rs` and `selection/index_range.rs` (and the selection model
built on them under `selection/`) are ported from sources that the upstream
project adapted from the WinUI project
(<https://github.com/microsoft/microsoft-ui-xaml>), MIT License,
Copyright (c) Microsoft Corporation.

`i_key_index_mapping.rs` and the unique-key members of `items_source_view.rs`
(`has_key_index_mapping`, `key_from_index`, `index_from_key`) are ported from
the WinUI project directly (`controls/dev/Repeater` at commit
`7e4b0c2096be402f51cc8f7d203ebf67cff183d0`, the revision the WinUI theme is
ported from), under the same license.

`templates/i_data_template_component.rs` (the phasing contract `IDataTemplateComponent`, moved
here from `ferroui-controls-repeater`, and WinUI's `XamlBindingHelper.DataTemplateComponent`) is
ported from the WinUI project directly (`controls/dev/Repeater` and the `ProcessBindings` and
`Recycle` members the XAML compiler generates, `src/XamlCompiler/BuildTasks/Microsoft/Xaml/XamlCompiler/CodeGenerators/CSharpPagePass2.tt`,
at the same commit), under the same license.

`font_icon.rs`, `symbol_icon.rs` and `icon_source.rs` (WinUI's `FontIcon`, `Symbol`,
`SymbolIcon` and the icon sources) are ported from the WinUI project directly
(`dxaml/xcp/core/core/elements/icon.cpp`, `dxaml/xcp/dxaml/lib/*IconSource_Partial.cpp` and the
type model `dxaml/xcp/tools/XCPTypesAutoGen/XamlOM/Model/Microsoft.UI.Xaml.Controls.cs` at the
same commit), under the same license.

`info_bar.rs`, `info_badge.rs`, `progress_ring.rs`, `primitives/info_bar_panel.rs`,
`primitives/info_bar_template_settings.rs`, `primitives/info_badge_template_settings.rs`,
`primitives/progress_ring_template_settings.rs`,
`automation/peers/info_bar_automation_peer.rs` and
`automation/peers/progress_ring_automation_peer.rs` (WinUI's `InfoBar` with its panel, template
settings, arguments and peer, `InfoBadge` and `ProgressRing`) are ported from the WinUI project
directly (`controls/dev/InfoBar`, `controls/dev/InfoBadge` and `controls/dev/ProgressRing`, with
the animated visuals of `controls/dev/ProgressRing/AnimatedVisuals` and the English texts of their
`Strings/en-us/Resources.resw`, at the same commit), under the same license.
`number_box.rs`, `utils/number_expression.rs` and
`automation/peers/number_box_automation_peer.rs` (WinUI's `NumberBox`, its expression parser and
its automation peer) are ported from the WinUI project directly (`controls/dev/NumberBox` at the
same commit), under the same license.

`auto_suggest_box.rs` and `automation/peers/auto_suggest_box_automation_peer.rs` (WinUI's
`AutoSuggestBox`, its arguments and its automation peer) are ported from the WinUI project
directly (`dxaml/xcp/dxaml/lib/AutoSuggestBox_Partial.cpp`,
`AutoSuggestBoxAutomationPeer_Partial.cpp` and the type model
`dxaml/xcp/tools/XCPTypesAutoGen/Modules/AutoSuggestBox/AutoSuggestBox.cs` at the same commit),
under the same license.

The rich text of `documents/` (the sources are listed in `documents/NOTICE.md`), and
`rich_text_block.rs`, `rich_text_block_overflow.rs`, `rich_text_layout.rs`,
`rich_text_overflow_links.rs`, `rich_text_context_menu.rs` and `context_menu_event_args.rs`
(WinUI's `RichTextBlock`, `RichTextBlockOverflow`, their paragraph layout, linked containers and
context-menu events) are ported from the WinUI project directly (`dxaml/xcp/core/text/RichTextBlock/`,
`dxaml/xcp/core/text/BlockLayout/`, `dxaml/xcp/dxaml/lib/RichTextBlock_Partial.cpp`,
`RichTextBlockOverflow_Partial.cpp` and `TextControlFlyoutHelper.cpp` at the same commit), under the
same license (`docs/porting/winui-rich-text.md`). The selection drawn over the lines in
`rich_text_block.rs` and `rich_text_layout.rs` follows `dxaml/xcp/components/text/TextHighlightRenderer.cpp`
(the highlight behind the text) and `D2DTextDrawingContext::DrawGlyphRun` of
`dxaml/xcp/core/native/text/Common/D2DTextDrawingContext.cpp` (the selected part of a glyph run in the
selection foreground) at the same commit.

`rich_text/` (the editor, the text object model, RTF and the rich clipboard), `rich_edit_box*.rs`,
`rich_edit_*.rs`, `automation/provider/i_text_*.rs`, `automation/provider/rich_text_automation.rs`
and the rich automation peers (WinUI's `RichEditBox` with `TextBoxBase`, the documented contracts of
`Microsoft.UI.Text` and of the UI Automation text pattern) are ported from the WinUI project directly
(`dxaml/xcp/core/native/text/`, `dxaml/xcp/dxaml/lib/RichEditBox_Partial.cpp`,
`TextBoxBase_Partial.cpp`, `packaging/Intellisense/generated/Microsoft.UI.Text.xml` at the same commit),
under the same license. The RTF charset-to-code-page table was checked against
`RtfToXamlReader.cs` of [dotnet/wpf](https://github.com/dotnet/wpf) (MIT, Copyright (c) .NET Foundation and Contributors).

`radio_buttons.rs`, `primitives/radio_buttons_panel.rs`, `rating_control.rs`,
`rating_item_info.rs`, `automation/peers/radio_buttons_automation_peer.rs` and
`automation/peers/rating_control_automation_peer.rs` (WinUI's `RadioButtons` with the layout
`ColumnMajorUniformToLargestGridLayout`, `RatingControl`, `RatingItemInfo`, `RatingItemFontInfo`,
`RatingItemImageInfo` and their automation peers) are ported from the WinUI project directly
(`controls/dev/RadioButtons` and `controls/dev/RatingControl` at the same commit), under the
same license.

`person_picture.rs`, `primitives/person_picture_template_settings.rs`,
`automation/peers/person_picture_automation_peer.rs` and `utils/initials_generator.rs` (WinUI's
`PersonPicture`, its template settings, automation peer and initials generator) are ported from the
WinUI project directly (`controls/dev/PersonPicture` at the same commit), under the same license.
`pager_control.rs`, `primitives/pager_control_template_settings.rs` and
`automation/peers/pager_control_automation_peer.rs` (WinUI's `PagerControl`, its template
settings, enumerations, event arguments and automation peer) are ported from the WinUI project
directly (`controls/dev/PagerControl` at the same commit), under the same license.

`frame.rs`, `frame_page.rs`, `navigation.rs` and `navigation/page_stack_entry.rs` (WinUI's
`Frame`, `Page` as `FramePage`, and the navigation model of `Microsoft.UI.Xaml.Navigation`: the
navigation and cache modes, the arguments of the navigation events, `PageStackEntry` and the
journal) are ported from the WinUI project directly (`dxaml/xcp/dxaml/lib/Frame_Partial.cpp`,
`Page_Partial.cpp`, `NavigationHistory.cpp`, `NavigationCache.cpp`, `PageStackEntry_Partial.cpp`
and the type model `dxaml/xcp/tools/XCPTypesAutoGen/XamlOM/Model/Microsoft.UI.Xaml.Navigation.cs`
at the same commit), under the same license.

`navigation_view.rs`, `navigation_view_events.rs`, `navigation_view_item.rs`,
`primitives/navigation_view_template_settings.rs`,
`automation/peers/navigation_view_automation_peer.rs` and
`automation/peers/navigation_view_item_automation_peer.rs` (WinUI's `NavigationView`, its
enumerations, arguments and template settings, `NavigationViewItemBase`, `NavigationViewItem`
with the behaviour of `NavigationViewItemPresenter`, `NavigationViewItemHeader`,
`NavigationViewItemSeparator` and their automation peers) are ported from the WinUI project
directly (`controls/dev/NavigationView` with the English texts of its
`Strings/en-us/Resources.resw`, at the same commit), under the same license.

The files under `scroll_view/`, `primitives/scroll_presenter.rs` and
`primitives/i_scroll_controller.rs` (WinUI's `ScrollView`, `ScrollBarController`,
`ScrollPresenter`, `IScrollController`, the scrolling enumerations, options and event arguments,
and the scroll controller requests) are ported from the WinUI project directly
(`controls/dev/ScrollView` and `controls/dev/ScrollPresenter`, at the same commit), under the
same license.

The files under `annotated_scroll_bar/` (WinUI's `AnnotatedScrollBar`, its label, its event
arguments and its scrolling kind) are ported from the WinUI project directly
(`controls/dev/AnnotatedScrollBar`, at the same commit), under the same license.

The files under `semantic_zoom/` (WinUI's `SemanticZoom`, `ISemanticZoomInformation`,
`SemanticZoomLocation` and `SemanticZoomViewChangedEventArgs`),
`list_view/list_view_base_semantic_zoom.rs` (`ListViewBase` as a view of a semantic zoom) and
`automation/peers/semantic_zoom_automation_peer.rs` are ported from the WinUI project directly (`dxaml/xcp/dxaml/lib/SemanticZoom_Partial.cpp`,
`SemanticZoom_Partial.h`, `SemanticZoomLocation_Partial.h`,
`ListViewBase_Partial_SemanticZoomInformation.cpp`, the semantic zoom parts of
`ListViewBase_Partial_Interaction.cpp` and `SemanticZoomAutomationPeer_Partial.cpp`, at the same
commit), under the same license.

The files under `breadcrumb_bar/`, `primitives/breadcrumb_bar_panel.rs` and
`automation/peers/breadcrumb_bar_item_automation_peer.rs` (WinUI's `BreadcrumbBar`,
`BreadcrumbBarItem`, the arguments of `ItemClicked`, `BreadcrumbLayout` as `BreadcrumbBarPanel`
and the automation peer of the items) are ported from the WinUI project directly
(`controls/dev/Breadcrumb` with the English texts of its `Strings/en-us/Resources.resw`, at the
same commit), under the same license.

The files under `variable_sized_wrap_grid/` (WinUI's `VariableSizedWrapGrid` and its occupancy
map) are ported from the WinUI project directly
(`dxaml/xcp/dxaml/lib/VariableSizedWrapGrid_Partial.cpp`, `VariableSizedWrapGrid_Partial.h`,
`VariableSizedWrapGrid_OccupancyMap.cpp` and `WrapGrid::ComputeAlignmentOffsets` of
`WrapGrid_Partial.cpp`, at the same commit), under the same license.

The files under `ui_command/` (WinUI's `XamlUICommand`, `StandardUICommand`, its kinds,
`KeyboardAccelerator` as the description of a gesture, the arguments of `ExecuteRequested` and
`CanExecuteRequested`, and `CommandingHelpers`) are ported from the WinUI project directly
(`dxaml/xcp/dxaml/lib/XamlUICommand_Partial.cpp`, `StandardUICommand_Partial.cpp`,
`CommandingHelpers.cpp` and the English texts of `dxaml/xcp/dxaml/dllsrv/winrt/Microsoft.UI.Xaml.Common.rc`,
at the same commit), under the same license.

The files under `command_bar_flyout/` (WinUI's `CommandBarFlyout` and `CommandBarFlyoutCommandBar`)
are ported from the WinUI project directly (`controls/dev/CommandBarFlyout`, at the same commit),
under the same license.

## Silverlight Toolkit

The files under `auto_complete_box/` (`auto_complete_box.rs`,
`auto_complete_filter_mode.rs`, `populated_event_args.rs`,
`populating_event_args.rs`), the files under `calendar/` (`calendar.rs`,
`calendar_blackout_dates_collection.rs`, `calendar_button.rs`,
`calendar_date_range.rs`, `calendar_day_button.rs`, `calendar_extensions.rs`,
`calendar_item.rs`, `date_time_helper.rs`, `selected_dates_collection.rs`),
the files under `calendar_date_picker/` (`calendar_date_picker.rs`,
`calendar_date_picker_date_validation_error_event_args.rs`,
`calendar_date_picker_format.rs`), `utils/i_selection_adapter.rs` and
`utils/selecting_items_control_selection_adapter.rs` are ported from sources
that the upstream project adapted from the Silverlight Toolkit
(<https://github.com/microsoftarchive/SilverlightToolkit>),
(c) Copyright Microsoft Corporation. Those files carry the notice of their
origin and are subject to the license below.

```
Microsoft Public License (MS-PL)

This license governs use of the accompanying software. If you use the software, you
accept this license. If you do not accept the license, do not use the software.

1. Definitions
The terms "reproduce," "reproduction," "derivative works," and "distribution" have the
same meaning here as under U.S. copyright law.
A "contribution" is the original software, or any additions or changes to the software.
A "contributor" is any person that distributes its contribution under this license.
"Licensed patents" are a contributor's patent claims that read directly on its contribution.

2. Grant of Rights
(A) Copyright Grant- Subject to the terms of this license, including the license conditions and limitations in section 3, each contributor grants you a non-exclusive, worldwide, royalty-free copyright license to reproduce its contribution, prepare derivative works of its contribution, and distribute its contribution or any derivative works that you create.
(B) Patent Grant- Subject to the terms of this license, including the license conditions and limitations in section 3, each contributor grants you a non-exclusive, worldwide, royalty-free license under its licensed patents to make, have made, use, sell, offer for sale, import, and/or otherwise dispose of its contribution in the software or derivative works of the contribution in the software.

3. Conditions and Limitations
(A) No Trademark License- This license does not grant you rights to use any contributors' name, logo, or trademarks.
(B) If you bring a patent claim against any contributor over patents that you claim are infringed by the software, your patent license from such contributor to the software ends automatically.
(C) If you distribute any portion of the software, you must retain all copyright, patent, trademark, and attribution notices that are present in the software.
(D) If you distribute any portion of the software in source code form, you may do so only under this license by including a complete copy of this license with your distribution. If you distribute any portion of the software in compiled or object code form, you may only do so under a license that complies with this license.
(E) The software is licensed "as-is." You bear the risk of using it. The contributors give no express warranties, guarantees or conditions. You may have additional consumer rights under your local laws which this license cannot change. To the extent permitted under your local laws, the contributors exclude the implied warranties of merchantability, fitness for a particular purpose and non-infringement.
```

## WinUI Reveal focus

`media/reveal_focus.rs` is ported from microsoft-ui-xaml (<https://github.com/microsoft/microsoft-ui-xaml>, branch `winui3/main`, commit `7e4b0c2096be402f51cc8f7d203ebf67cff183d0`, `dxaml/xcp/components/FocusRect`; MIT License, Copyright (c) Microsoft Corporation). The glow image `media/assets/nine_grid_focus_glow.png` is copied unmodified from `dxaml/xcp/dxaml/images/NineGridFocusGlow.png` of the same commit, under the same license. The other files of `media/` (the Reveal brushes and lights and the system backdrops) are ported from the same project (`docs/porting/winui-materials.md`).
