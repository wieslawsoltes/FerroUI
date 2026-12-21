#!/usr/bin/env python3
"""Converts the markup files of the upstream ControlCatalog sample to FerroUI markup.

The conversion is mechanical and changes names only, in this order:

1. the default XML namespace `https://github.com/avaloniaui` -> `https://github.com/ferroui`
2. the asset scheme `avares://` -> `ferres://`
3. links to the upstream web site (`https://avaloniaui.net/...`, `https://docs.avaloniaui.net/...`)
   -> the repository of this project (`https://github.com/wieslawsoltes/FerroUI`)
4. the root namespace `Avalonia.` -> `FerroUI.` (type, namespace and assembly names)
5. what is left of the upstream name, which may not appear in a markup file of this
   repository: `AVALONIA` -> `FERRO`, `AvaloniaUI` -> `FerroUI`, the name as the prefix of
   an identifier (`AvaloniaFlixHomeView`, `AvaloniaIcon_OnTapped`) -> `Ferro`, the name as a
   word of a text (`Text="Avalonia"`) -> `FerroUI`, and `an avares URI` -> `a ferres URI`

Everything else (elements, attributes, order, whitespace, byte order mark, line ends) is
kept byte for byte. A file that still contains the upstream name after the conversion is
reported and fails the run.

Changes of the port: `ADDITIONS` below lists the lines this project adds to converted documents
(the WinUI theme of the port, the theme of the catalog), each inserted after an anchor line of
the converted text, and `REMOVALS` the lines it takes out of them (the Fluent and Simple themes,
which the catalog has with its feature `classic-themes` only, in `ClassicThemes.xaml`), each with
the reason; the conversion applies the additions and then the removals, so `--check` compares a
document with its conversion and its changes, and fails when an anchor or a removed line is
gone; `REPLACEMENTS` are lines replaced, each an addition and a removal, and `REPLACED_GEOMETRIES`
the path data of geometry resources (the mark of this project in place of the upstream logo). `LEFT_OUT_DOCUMENTS` lists
the upstream markup files the catalog does not have (the sample applications of the NavigationPage,
CarouselPage and DrawerPage galleries), which are not converted and which `--check` does not report
as missing. `PORT_DOCUMENTS` lists the markup files of the catalog that are the port's own, which
`--check` does not report as files without an upstream file. They are recorded in
docs/porting/DEVIATIONS.md (ControlCatalog sample) and samples/ControlCatalog/GAPS.md.

File names: `.axaml` becomes `.xaml`, and the upstream name in a file name is replaced as in
rule 5. Directories are kept.

usage: convert_catalog_xaml.py <upstream sample dir> <target dir> [--check]

`--check` writes nothing and fails when a target file differs from the conversion of its
upstream file, when a converted file is missing, or when the target holds a markup file
that has no upstream file.
"""
import re
import sys
from pathlib import Path

REPOSITORY = b"https://github.com/wieslawsoltes/FerroUI"

FORBIDDEN = re.compile(rb"avalonia|\bavn|axaml|avares", re.IGNORECASE)

# The macOS appearance controls are an addition to the upstream settings page.
MACOS_SETTINGS = b'''
    <Border Classes="card" IsVisible="{Binding MacOSThemeSettingsVisible}">
      <StackPanel Spacing="10">
        <TextBlock Text="macOS 26 Appearance" FontWeight="SemiBold" />
        <TextBlock Text="Preview the control sizes, accent and accessibility settings across the catalog."
                   TextWrapping="Wrap" Foreground="{DynamicResource SubtleForeground}" />
        <Grid ColumnSpacing="10" ColumnDefinitions="*,Auto">
          <Label>Control Size</Label>
          <ComboBox x:Name="MacOSControlSize" Grid.Column="1" SelectedIndex="{Binding MacOSControlSizeIndex}">
            <ComboBoxItem>Mini</ComboBoxItem>
            <ComboBoxItem>Small</ComboBoxItem>
            <ComboBoxItem>Regular</ComboBoxItem>
            <ComboBoxItem>Large</ComboBoxItem>
            <ComboBoxItem>Extra Large</ComboBoxItem>
          </ComboBox>
        </Grid>
        <Grid ColumnSpacing="10" ColumnDefinitions="*,Auto">
          <Label>Accent</Label>
          <ComboBox x:Name="MacOSAccent" Grid.Column="1" SelectedIndex="{Binding MacOSAccentIndex}">
            <ComboBoxItem>System</ComboBoxItem>
            <ComboBoxItem>Blue</ComboBoxItem>
            <ComboBoxItem>Purple</ComboBoxItem>
            <ComboBoxItem>Pink</ComboBoxItem>
            <ComboBoxItem>Red</ComboBoxItem>
            <ComboBoxItem>Orange</ComboBoxItem>
            <ComboBoxItem>Yellow</ComboBoxItem>
            <ComboBoxItem>Green</ComboBoxItem>
            <ComboBoxItem>Graphite</ComboBoxItem>
          </ComboBox>
        </Grid>
        <CheckBox x:Name="MacOSReduceMotion" Content="Reduce Motion" IsChecked="{Binding MacOSReduceMotion}" />
        <CheckBox x:Name="MacOSReduceTransparency" Content="Reduce Transparency" IsChecked="{Binding MacOSReduceTransparency}" />
        <CheckBox x:Name="MacOSIncreaseContrast" Content="Increase Contrast" IsChecked="{Binding MacOSIncreaseContrast}" />
        <CheckBox x:Name="MacOSWindowActive" Content="Active Window" IsChecked="{Binding MacOSWindowActive}" />
      </StackPanel>
    </Border>
'''[1:]

# The lines this project adds to converted documents: (path relative to the sample, anchor line of
# the converted text, the lines inserted after it, why).
ADDITIONS = [
    (
        "Pages/SettingsPage.xaml",
        b'                  ToolTip.Tip="Window State"/>\n      </Grid>\n    </Border>\n',
        MACOS_SETTINGS,
        "live macOS 26 theme preview settings, visible when the optional macos-theme is selected",
    ),
    (
        "App.xaml",
        b"      <!-- Styles attached dynamically depending on current theme (simple or fluent) -->\n",
        b"      <!-- Not in the original: the WinUI theme of the port, the theme of the catalog. The Fluent\n"
        b"           and Simple themes and their styles are in ClassicThemes.xaml, with the feature\n"
        b"           `classic-themes` of the catalog only. -->\n"
        b'      <WinUITheme x:Key="WinUITheme" />\n',
        "the WinUI theme of the port (ferroui-themes-winui), the theme of the catalog",
    ),
    (
        "App.xaml",
        b'      <StyleInclude x:Key="ColorPickerFluent" Source="ferres://FerroUI.Controls.ColorPicker/Themes/Fluent/Fluent.xaml" />\n',
        b'      <StyleInclude x:Key="TreeDataGridFluent" Source="ferres://FerroUI.Controls.TreeDataGrid/Themes/Fluent.xaml" />\n',
        "the styles of the TreeDataGrid of the port, for the page of its demo",
    ),
    (
        "Pages/SettingsPage.xaml",
        b"        <Label>Theme</Label>\n",
        b"        <!-- Not in the original: the themes the catalog is built with (App.AvailableThemes), in\n"
        b"             place of the Fluent and Simple items, which need the feature `classic-themes`. -->\n",
        "the theme selector of the settings page lists the themes the catalog is built with",
    ),
    (
        "Pages/SettingsPage.xaml",
        b'                  SelectedItem="{x:Static local:App.CurrentTheme}"\n',
        b'                  ItemsSource="{x:Static local:App.AvailableThemes}"\n',
        "the theme selector of the settings page lists the themes the catalog is built with",
    ),
]

ADDITIONS += [
    (
        "TransparentStyles.xaml",
        b'    <SolidColorBrush x:Key="ExpanderHeaderBackgroundPressed" Color="#66808080" />\n',
        b"    <!-- Not in upstream: the pane of the NavigationView shell, where upstream's drawer page had its\n"
        b"         DrawerBackground. -->\n"
        b'    <SolidColorBrush x:Key="NavigationViewDefaultPaneBackground" Color="Transparent" />\n'
        b'    <SolidColorBrush x:Key="NavigationViewExpandedPaneBackground" Color="Transparent" />\n',
        "the shell of the catalog is a NavigationView (MainView.xaml): its pane is transparent",
    ),
]

# The lines this project replaces in converted documents: (path relative to the sample, the line of
# the conversion, the line of the port, why). Each is an addition after the line of the conversion
# and the removal of that line.
REPLACEMENTS = [
    (
        "Pages/TextBox/TextBoxFontsPage.xaml",
        b'                   FontFamily="ferres://ControlCatalog/Assets/Fonts#WenQuanYi Micro Hei"\n',
        b'                   FontFamily="ferres://ControlCatalog/Assets/FallbackFonts/WenQuanYiMicroHei-Catalog.ttf#WenQuanYi Micro Hei"\n',
        "the CJK sample uses the CJK subset of the catalog, which covers its text; the catalog does not ship the whole font",
    ),
    (
        "Pages/NavigationPage/NavigationPageCurvedHeaderPage.xaml",
        b'        <TextBlock Text="Curved Header Shop App" FontSize="16" FontWeight="SemiBold"\n',
        b'        <TextBlock Text="Curved Header" FontSize="16" FontWeight="SemiBold"\n',
        "the catalog shows the control, not the shop application of the original",
    ),
    (
        "Pages/NavigationPage/NavigationPageCurvedHeaderPage.xaml",
        "          <TextBlock FontSize=\"12\" TextWrapping=\"Wrap\" Text=\"\u2022 Tap a featured card or recommended item to open the profile page\" />\n".encode(),
        "          <TextBlock FontSize=\"12\" TextWrapping=\"Wrap\" Text=\"\u2022 Tap the button of the featured card or the avatar to open the profile page\" />\n".encode(),
        "the content of the page is plain cards; a button of the featured card opens the profile page",
    ),
]

ADDITIONS += [(path, line, replacement, why) for path, line, replacement, why in REPLACEMENTS]

# The lines this project removes from converted documents (after the additions): (path relative to
# the sample, the lines, why). Each is in the converted text once.
REMOVALS = [
    (
        "TransparentStyles.xaml",
        b'    <Setter Property="DrawerBackground" Value="Transparent" />\n',
        "the shell of the catalog is a NavigationView (MainView.xaml), not a drawer page",
    ),
    (
        "App.xaml",
        b'      <FluentTheme x:Key="FluentTheme" />\n      <SimpleTheme x:Key="SimpleTheme" />\n',
        "the Fluent and Simple themes are in ClassicThemes.xaml, with the feature classic-themes only",
    ),
    (
        "App.xaml",
        b'      <StyleInclude x:Key="ColorPickerSimple" Source="ferres://FerroUI.Controls.ColorPicker/Themes/Simple/Simple.xaml" />\n',
        "the Simple styles of the colour picker are in ClassicThemes.xaml, with the feature classic-themes only",
    ),
    (
        "Pages/SettingsPage.xaml",
        b"          <ComboBox.Items>\n"
        b"            <models:CatalogTheme>Fluent</models:CatalogTheme>\n"
        b"            <models:CatalogTheme>Simple</models:CatalogTheme>\n"
        b"          </ComboBox.Items>\n",
        "the theme selector of the settings page lists the themes the catalog is built with (ItemsSource)",
    ),
]

REMOVALS += [(path, line, why) for path, line, _replacement, why in REPLACEMENTS]

# The path data of `StreamGeometry` resources this project replaces in converted documents: (path
# relative to the sample, the key of the resource, the path data, why).
REPLACED_GEOMETRIES = [
    (
        "App.xaml",
        "AppIcon",
        b"M11.25 0H36.75A11.25 11.25 0 0 1 48 11.25V36.75A11.25 11.25 0 0 1 36.75 48H11.25A11.25 11.25 0 0 1 0 36.75V11.25A11.25 11.25 0 0 1 11.25 0ZM13.5 12A1.5 1.5 0 0 1 15 10.5H35.625L31.875 17.25H20.25V21.75H30.375L27 27.75H20.25V36A1.5 1.5 0 0 1 18.75 37.5H15A1.5 1.5 0 0 1 13.5 36ZM35.25 24.75Q35.925 29.325 40.5 30Q35.925 30.675 35.25 35.25Q34.575 30.675 30 30Q34.575 29.325 35.25 24.75Z",
        "the logo of the navigation pane is the mark of this project, not the logo of the upstream project",
    ),
]

# The control themes this project removes from converted documents: (path relative to the sample,
# the key of the control theme, why). The theme is removed from the line before its `<ControlTheme`
# (a blank line) to its `</ControlTheme>`.
REMOVED_CONTROL_THEMES = [
    ("CustomThemes.xaml", "SelectableItemButton", "the entries of upstream's drawer; the shell is a NavigationView"),
    ("CustomThemes.xaml", "HomeSectionExpander", "the sections of upstream's drawer; the shell is a NavigationView"),
]

# The converted documents this project replaces with documents of its own: (path relative to the
# sample, why). `--check` does not compare them with their conversion.
REPLACED_DOCUMENTS = [
    (
        "MainView.xaml",
        "the shell of the catalog is a NavigationView (docs/porting/winui-controls.md), where upstream's is a drawer page",
    ),
]

# The upstream markup files the catalog leaves out, by the start of their converted path relative to
# the sample, with why: they are not converted, and `--check` does not report them as missing. The
# catalog shows the controls, not sample applications built with them (their assets are left out by
# scripts/sync-control-catalog.sh).
LEFT_OUT_DOCUMENTS = [
    (prefix, "a sample application of the NavigationPage gallery")
    for prefix in ("Pages/NavigationPage/FerroFlix", "Pages/NavigationPage/LAvenir", "Pages/NavigationPage/Pulse",
                   "Pages/NavigationPage/RetroGaming", "Pages/NavigationPage/CurvedHeaderHomeScrollView",
                   "Pages/NavigationPage/CurvedHeaderProfileScrollView")
] + [
    (prefix, "a sample application of the CarouselPage gallery")
    for prefix in ("Pages/CarouselPage/CareCompanion", "Pages/CarouselPage/CarouselGalleryApp",
                   "Pages/CarouselPage/Sanctuary")
] + [
    (prefix, "a sample application of the DrawerPage gallery")
    for prefix in ("Pages/DrawerPage/ControlsGalleryApp", "Pages/DrawerPage/EcoTracker", "Pages/DrawerPage/Modern")
]


def is_left_out(relative: str) -> bool:
    return any(relative.startswith(prefix) for prefix, _why in LEFT_OUT_DOCUMENTS)


# The markup files of the catalog that are the port's own: (path relative to the sample, why).
PORT_DOCUMENTS = [
    ("ClassicThemes.xaml", "the Fluent and Simple themes of the original, with the feature classic-themes only"),
    ("ClassicShell/Fluent.xaml", "the control themes of the NavigationView shell and its Frame for the Fluent theme, which has none (docs/porting/winui-controls.md, \"The ControlCatalog shell\")"),
    ("ClassicShell/Simple.xaml", "the control themes of the NavigationView shell and its Frame for the Simple theme, which has none (docs/porting/winui-controls.md, \"The ControlCatalog shell\")"),
    ("Pages/TreeDataGridPage.xaml", "the page of the TreeDataGrid demo of the port"),
    ("Pages/InkCanvasPage.xaml", "the page of the InkCanvas of the port"),
    ("Pages/InkToolbarPage.xaml", "the page of the InkToolbar of the port"),
    ("Pages/InfoBadgePage.xaml", "the page of WinUI's InfoBadge (docs/porting/winui-controls.md)"),
    ("Pages/InfoBarPage.xaml", "the page of WinUI's InfoBar (docs/porting/winui-controls.md)"),
    ("Pages/ProgressRingPage.xaml", "the page of WinUI's ProgressRing (docs/porting/winui-controls.md)"),
    ("Pages/NumberBoxPage.xaml", "the page of WinUI's NumberBox (docs/porting/winui-controls.md)"),
    ("Pages/RadioButtonsPage.xaml", "the page of WinUI's RadioButtons (docs/porting/winui-controls.md)"),
    ("Pages/RatingControlPage.xaml", "the page of WinUI's RatingControl (docs/porting/winui-controls.md)"),
    ("Pages/AutoSuggestBoxPage.xaml", "the page of WinUI's AutoSuggestBox (docs/porting/winui-controls.md)"),
    ("Pages/RichTextBlockPage.xaml", "the page of WinUI's RichTextBlock (docs/porting/winui-rich-text.md)"),
    ("Pages/RichEditBoxPage.xaml", "the page of WinUI's RichEditBox (docs/porting/winui-rich-text.md)"),
    ("Pages/NavigationViewPage.xaml", "the page of WinUI's NavigationView with a Frame (docs/porting/winui-controls.md)"),
    ("Pages/IconElementPage.xaml", "the page of the icons of WinUI (SymbolIcon, FontIcon; docs/porting/winui-controls.md)"),
    ("Pages/ItemsRepeaterPage.xaml", "the page of the ItemsRepeater of the port"),
    ("Pages/VisualStatesPage.xaml", "the page of WinUI's visual state manager (docs/porting/winui-calculator-gaps.md)"),
    ("Pages/CartesianChartPage.xaml", "the page of the Cartesian chart of the LiveCharts2 port (docs/porting/livecharts2.md)"),
    ("Pages/PieChartPage.xaml", "the page of the pie chart of the LiveCharts2 port (docs/porting/livecharts2.md)"),
    ("Pages/PolarChartPage.xaml", "the page of the polar chart of the LiveCharts2 port (docs/porting/livecharts2.md)"),
    ("Pages/SankeyChartPage.xaml", "the page of the Sankey chart of the LiveCharts2 port (docs/porting/livecharts2.md)"),
    ("Pages/TreemapChartPage.xaml", "the page of the treemap chart of the LiveCharts2 port (docs/porting/livecharts2.md)"),
    ("Pages/GeoMapPage.xaml", "the page of the geographic map of the LiveCharts2 port (docs/porting/livecharts2.md)"),
    ("Pages/MapControlPage.xaml", "the page of the MapControl of ferroui-controls-map (#556)"),
    ("Pages/AnimatedIconPage.xaml", "the page of WinUI's AnimatedIcon of ferroui-animated-visuals (#557)"),
    ("Pages/AnimatedVisualPlayerPage.xaml", "the page of WinUI's AnimatedVisualPlayer of ferroui-animated-visuals (#557)"),
]


def add(relative: str, data: bytes) -> bytes:
    """The converted text with the additions and the removals of the port to the document."""
    # Line ends of the document: the anchors and the lines are written with `\n`.
    crlf = b"\r\n" in data

    def with_line_ends(text: bytes) -> bytes:
        return text.replace(b"\n", b"\r\n") if crlf else text

    for path, anchor, lines, _why in ADDITIONS:
        if path != relative:
            continue
        anchor_text, lines_text = with_line_ends(anchor), with_line_ends(lines)
        if data.count(anchor_text) != 1:
            raise SystemExit(f"the anchor of an addition to {relative} is not in its conversion once: {anchor!r}")
        data = data.replace(anchor_text, anchor_text + lines_text)
    for path, lines, _why in REMOVALS:
        if path != relative:
            continue
        lines_text = with_line_ends(lines)
        if data.count(lines_text) != 1:
            raise SystemExit(f"the lines of a removal from {relative} are not in its conversion once: {lines!r}")
        data = data.replace(lines_text, b"")
    for path, key, geometry, _why in REPLACED_GEOMETRIES:
        if path != relative:
            continue
        start_tag = f'<StreamGeometry x:Key="{key}">'.encode()
        start = data.find(start_tag)
        end = data.find(b"</StreamGeometry>", start) if start >= 0 else -1
        if data.count(start_tag) != 1 or end < 0:
            raise SystemExit(f"the geometry {key} is not in the conversion of {relative} once")
        data = data[: start + len(start_tag)] + geometry + data[end:]
    for path, key, _why in REMOVED_CONTROL_THEMES:
        if path != relative:
            continue
        start = data.find(with_line_ends(f'\n\n  <ControlTheme x:Key="{key}"'.encode()))
        end_tag = with_line_ends(b"\n  </ControlTheme>")
        end = data.find(end_tag, start + 1) if start >= 0 else -1
        if start < 0 or end < 0:
            raise SystemExit(f"the control theme {key} is not in the conversion of {relative}")
        data = data[:start] + data[end + len(end_tag) :]
    return data


def convert(data: bytes) -> bytes:
    data = data.replace(b"https://github.com/avaloniaui", b"https://github.com/ferroui")
    data = data.replace(b"avares://", b"ferres://")
    data = re.sub(rb"https://(?:docs\.)?avaloniaui\.net[^\"&<\s]*", REPOSITORY, data)
    data = data.replace(b"Avalonia.", b"FerroUI.")
    data = data.replace(b"AVALONIA", b"FERRO")
    data = data.replace(b"AvaloniaUI", b"FerroUI")
    data = re.sub(rb"Avalonia(?=[A-Z_])", b"Ferro", data)
    data = data.replace(b"Avalonia", b"FerroUI")
    data = data.replace(b"an avares URI", b"a ferres URI")
    return data


def convert_name(name: str) -> str:
    name = re.sub(r"\.axaml$", ".xaml", name)
    name = re.sub(r"Avalonia(?=[A-Z_])", "Ferro", name)
    return name.replace("Avalonia", "FerroUI")


def is_markup(path: Path) -> bool:
    return path.suffix in (".xaml", ".axaml")


def main() -> int:
    args = [a for a in sys.argv[1:] if a != "--check"]
    check = "--check" in sys.argv[1:]
    if len(args) != 2:
        print(__doc__)
        return 2
    upstream, target = Path(args[0]), Path(args[1])

    files = []
    for path in sorted(upstream.rglob("*")):
        relative = path.relative_to(upstream)
        if path.is_file() and is_markup(path) and not {"bin", "obj"} & set(relative.parts):
            destination = target / relative.parent / convert_name(relative.name)
            if not is_left_out(destination.relative_to(target).as_posix()):
                files.append((path, destination))

    failed = False
    destinations = set()
    for source, destination in files:
        if destination in destinations:
            print(f"two upstream files convert to {destination}")
            failed = True
        destinations.add(destination)
        converted = add(destination.relative_to(target).as_posix(), convert(source.read_bytes()))
        if FORBIDDEN.search(converted) or FORBIDDEN.search(str(destination.relative_to(target)).encode()):
            print(f"upstream name left in {destination}: {FORBIDDEN.findall(converted)[:5]}")
            failed = True
        if destination.relative_to(target).as_posix() in {path for path, _why in REPLACED_DOCUMENTS}:
            continue
        if check:
            if not destination.exists():
                print(f"missing: {destination}")
                failed = True
            elif destination.read_bytes() != converted:
                print(f"differs from upstream: {destination}")
                failed = True
        else:
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes(converted)

    port_documents = {target / path for path, _why in PORT_DOCUMENTS}
    if check and target.exists():
        for path in sorted(target.rglob("*.xaml")):
            if "target" not in path.relative_to(target).parts and path not in destinations and path not in port_documents:
                print(f"no upstream file for: {path}")
                failed = True

    print(f"{len(files)} files {'checked' if check else 'converted'}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
