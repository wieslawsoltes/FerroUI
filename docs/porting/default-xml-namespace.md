# The default XML namespace: guard and collisions

Ground rule 7 of `PORTING-GUIDE.md`: every public type, attached property and markup
extension of a crate in this repository is usable from `https://github.com/ferroui`, with no
`xmlns:` prefix. This page records how that is checked and which names stand in the way
(#1279, tracking issue #1286).

## The guard

```sh
cargo run -p ferroui-build-scan --example xml_namespaces -- --check
```

The conventions job of CI runs it. It reads the crates in `src` and `components` that state
markup, with the source scanner, so a type has the namespace the build gives it: a crate with a
`register_types.rs` beside its root file, or one that declares its `MarkupAssembly` in another
file there (`lib.rs`, `markup_types.rs`), such as the web fonts, the media controls and
Media3D. The applications of a component (`components/<name>/samples`) are not built-in and are
skipped. It compares them with two lists in `scripts/conventions`:

- `xml-namespaces.txt`, written by hand: the namespaces that stay out with the reason, the
  namespaces still to map, the other XML namespaces and the names known to collide;
- `xml-namespace-prefixes.txt`, generated with `--write-prefixes`: the prefixes for mapped
  built-in namespaces that product markup and docs still have, per file.

The check fails on anything new: a public namespace that is not mapped or listed, a new XML
namespace, a new name in two namespaces, or more prefixes in a file than the list allows.
Something that went away is printed as a note and does not fail, so a change that shrinks
the work does not have to edit the lists.

`--report` prints the current collisions.

## Why a collision matters

When two namespaces mapped to one XML namespace hold the same name, the compiler takes the
type of the first assembly in the order of the type system and says nothing. Which type a
document gets can then depend on what the application links.

## Old names

An XML namespace can keep the name a type had before a rename. The assembly states it in its
metadata, under the key `FerroXmlnsTypeAlias <xml namespace> <old name>` with the new name as
the value. The compiler and the run-time loader read it from the same place, and only an
assembly that has an alias pays for it. `https://ferroui.dev/livecharts` keeps the six old
names of its classes this way.

## Collisions

Measured with the scanner on `main` at `ea825fdfc`. "Live" means both namespaces are already
in the default XML namespace. The owner approved all four decisions on 2026-11-23.

| # | Names | Where | Live | Decision |
|---|---|---|---|---|
| 1 | `OverlayLayer`, `DragPreviewWindow` | Dock against `FerroUI.Controls.Primitives` and the drag and drop behaviors | `OverlayLayer` | Done: the framework keeps the plain name; Dock's are `DockOverlayLayer` and `DockDragPreviewWindow` |
| 2 | `DensityStyle` | One identical enum in each of the four themes | yes | Done: one shared enum in `ferroui-controls`, re-exported by each theme; each theme keeps its direct property, registered with `register_direct_shared` (the enum is a `SharedDirectValue`), so the code generic over the enum is in one crate |
| 3 | `Chart`, `Axis`, `AreaSeries`, `LineSeries`, `DateTimeAxis`, `ChartSeriesCollection` | Charts against LiveCharts | no | Done: Charts keeps the names; LiveCharts has `LiveChart`, `LiveAxis`, `LiveAreaSeries`, `LiveLineSeries`, `LiveDateTimeAxis` and `LiveChartSeriesCollection`, and its old XML namespace keeps the old names |
| 4 | `InfoBarPanel`, `TabViewEqualWidthPanel`, `CornerRadiusToThicknessConverter`, `CornerRadiusToThicknessConverterKind`, `SystemAccentColors`, `Application`, `ColumnDefinition` | Details of the themes and of the developer tools | no | Done: their markup namespaces are `FerroUI.Themes.<theme>.Internal.*` and `FerroUI.Diagnostics.Internal.*`, which the rule leaves out |

These need no decision:

- `ChartAutomationPeer`: automation peers are created by their controls and are not markup.
  The automation namespaces stay out, so the Charts peer does not meet the LiveCharts one.
- The six icon types of `FerroRibbon.Compatibility` (`FontIcon`, `IconSource`,
  `FontIconSource`, `PathIconSource`, `SymbolIcon`, `SymbolIconSource`) are being removed
  with the ribbon's own icons, before that component lands.
- `ICommand`: neither of its two namespaces joins the default XML namespace.
- A generic type listed once per instantiation is one type.

## The last framework and Dock namespaces (#1280, part 3)

- **Mapped:** `FerroUI.Dialogs`, `FerroUI.View`, `FerroUI.OpenGL.Controls`, and Dock's
  `FerroDock.Ferro.CommandBars`, `.Commands`, `.Contract`, `.Mdi`, `.Selectors`,
  `FerroDock.Ferro.Diagnostics.Behaviors`, `FerroDock.Model`, `.CommandBars`, `.Controls`,
  `.Services`, `FerroDock.Model.ReactiveUI`, `.Controls`, `.Core` and
  `FerroDock.Model.ReactiveUI.Services.Ferro.Controls`. None of their names is in another
  namespace of the default XML namespace.
- **Left out, with the reason in `scripts/conventions/xml-namespaces.txt`:** the developer
  tools (`FerroUI.Diagnostics` and its converters, models, view models and views), which an
  application attaches from code and whose types are the parts of their own documents, and
  `FerroUI.Xaml.Interactions.DragAndDrop.Controls`, the preview window the drag behaviors
  create from code. `FerroUI.Markup.Xaml.WinUI` declares no markup type.
- **Decision 5 (owner, 2026-12-02): Dock's model uses the framework's types.**
  `FerroDock.Model.Core` had its own `Orientation`, `GridResizeDirection`,
  `SplitViewDisplayMode`, `SplitViewPanePlacement` and `WindowClosingEventArgs`, framework
  names too. Where a type means the same thing, the model now uses the framework's:
  `ferrodock_model::core::Orientation` is `ferroui_base::layout::Orientation`, and the two split
  view enumerations are `ferroui_controls`'s, with the same members and numbers. The two that
  differ take a `Dock` prefix, as in decision 1: `DockGridResizeDirection` (no `Auto`, and
  `Columns` and `Rows` are 0 and 1, where the framework's are 1 and 2) and
  `DockWindowClosingEventArgs` (a dock window and `Cancel`, where the framework's has the
  close reason). `FerroDock.Model.Core` and `FerroDock.Model.Core.Events` are then mapped. The
  JSON layouts keep their numbers, so stored layouts read as before. The model depends on
  `ferroui-base` and `ferroui-controls` for this. Dock's enumeration converters
  (`OrientationConverter` and the split view ones) now pass the value through.
- **`DataTemplateSelector` (#1393).** WinUI's `DataTemplateSelector` (`FerroUI.Controls.Templates`,
  from #1466) is the only type of that name: the Ribbon's selection adapter, which shared the name,
  was removed and the Ribbon uses the framework's selector (PR 1761). No collision is recorded.
- **`Vector3D` (#1279).** The 3D scene model and the composition API share one vector,
  `ferroui_base::Vector3D` (PR 1762), so `<Vector3D>` resolves without a prefix in 3D documents
  as well. No collision is recorded.
