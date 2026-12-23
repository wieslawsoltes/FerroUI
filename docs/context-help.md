# Contextual help

`ferroui-controls-context-help` (`src/FerroUI.Controls.ContextHelp`) explains the controls of an
application without owning their actions. It has a UI-independent core and two controls:

| Part | What it does |
| --- | --- |
| `HelpCatalog`, `HelpTopic`, `HelpSection`, `HelpShortcut` | A validated catalog of topics, with the controls each explains (its anchors), keywords, sections, keyboard shortcuts and related topics. Plain `serde` data. |
| `HelpSession`, `HelpMode`, `HelpSessionSnapshot` | What is shown, the back and forward history (the help library included) and inspect mode, with persistable snapshots. |
| `HelpCalloutLayout`, `HelpCalloutOptions`, `HelpPlacementMode`, `HelpAnchorVisibility` | Where a card goes beside its control inside a viewport, the spotlight on the visible part of the control and the dimmed rest. |
| `HelpCard` | The help of one topic in a card: navigation, sections, shortcuts, related topics, Show target and Start guide. |
| `HelpOverlay` | Places a card (usually a `HelpCard`) beside its target, with the spotlight and the dimmed area. |

The crate came from Pdf Studio, where it was written as an application library, and joined the
framework with #1638 (see "Origin" at the end).

## Catalog and session

Keep feature metadata in the host and build both help topics and guided workflows from it. A topic
can name several controls; an anchor belongs to exactly one topic. Construction validates the
identities, the anchor ownership, the related links and a bounded total text budget (4,096 topics,
8 MiB of text) before it builds the indexes.

```rust
use ferroui_controls_context_help::{HelpCatalog, HelpSession, HelpTopic};

let catalog = HelpCatalog::new(vec![
    HelpTopic::new("export", "Export", "Save a copy in the format you need.")
        .category("Files")
        .anchor("ExportButton")
        .keywords(["save", "download", "format"])
        .section("Choose a format", "Review the format and destination before saving.")
        .shortcut("Ctrl+Shift+S", "Save a copy"),
])?;

let mut session = HelpSession::default();
session.open(&catalog, "export");
assert_eq!(session.current_id(), Some("export"));
assert_eq!(catalog.search("download", 10)[0].topic.id, "export");
# Ok::<(), ferroui_controls_context_help::HelpCatalogError>(())
```

Search uses a cached lower-cased index, requires every term of the query, ranks an exact title
above a title that starts with a term, keywords, the summary and the body, and keeps the order of
the catalog for equal scores. Queries, results, the catalog and the history are bounded.
`HelpSession::snapshot` keeps identities and presentation state only; `HelpSession::restore`
refuses an unknown schema version, drops topics that are gone and keeps at most 64 entries per
history.

Anchors are the names of controls. `HelpCatalog::topic_for_control(control)` finds the topic of the
nearest of a control and its visual ancestors whose name is an anchor, and
`HelpSession::inspect_control` opens it in inspect mode: the host routes a pointer press (in the
tunnel phase, before the control's own handling) or the focused control to it.

## HelpCard

```xml
<HelpCard Topic="{Binding CurrentTopic}"
          CanGoBack="{Binding CanGoBack}"
          IsShowTargetButtonVisible="True"
          CloseRequested="OnCloseHelp" />
```

| Member | Kind | Meaning |
| --- | --- | --- |
| `Topic`, `Catalog` | properties | The topic shown; the catalog gives the titles of related topics. |
| `CanGoBack`, `CanGoForward` | properties | Whether Back and Forward (and Alt+Left, Alt+Right) are enabled. |
| `AnchorVisibility`, `OverlapsTarget` | properties | How much of the explained control is visible; anything but `Visible`, or an overlap, shows a notice. A `HelpOverlay` sets them. |
| `IsShowTargetButtonVisible`, `IsStartGuideButtonVisible`, `IsRelatedTopicsVisible` | properties | Which actions the card offers. |
| `ShowTargetButtonContent`, `StartGuideButtonContent`, `ShortcutsHeader`, `RelatedTopicsHeader` | properties | The labels, for localization (the themes give English defaults). |
| `Title`, `Category`, `Summary`, `Notice`, `HasCategory`, `HasNotice` | read-only | What the template shows. |
| `CloseRequested`, `BackRequested`, `ForwardRequested`, `ShowTargetRequested`, `StartGuideRequested`, `RelatedTopicRequested` | routed events (bubble) | Requests to the host. Escape raises `CloseRequested`. |

The card never changes the session or runs a command. Show target reveals or focuses the existing
control, and Start guide opens a workflow (for example a `Wizard`, docs/wizard.md); neither should
run the feature's apply or destructive action. The template parts are `PART_BackButton`,
`PART_ForwardButton`, `PART_CloseButton`, `PART_ShowTargetButton`, `PART_StartGuideButton` and
`PART_Body`, the panel the card fills with the sections, shortcuts and related topics (text blocks
of the classes `help-heading`, `help-paragraph` and `help-shortcut-keys`, buttons of the class
`help-related`, which the styles of the crate style).

## HelpOverlay

```xml
<Grid>
  <local:Document />
  <HelpOverlay Target="{Binding #ExportButton}" IsVisible="{Binding IsHelpVisible}">
    <HelpCard Topic="{Binding CurrentTopic}" IsShowTargetButtonVisible="True" />
  </HelpOverlay>
</Grid>
```

The overlay fills the space it is given; that space is the viewport of the placement. Its target
is `Target`, a control in the same visual tree, whose bounds it follows through layout passes and
scrolling, or else `TargetBounds`, a rectangle in the overlay's coordinates that the host keeps
current (clipped against its scroll containers). Without either the card is centered and nothing is
lit. `PreferredPlacement`, `CardWidth`, `CardHeight`, `MinCardWidth`, `MinCardHeight`,
`ViewportMargin`, `TargetGap` and `SpotlightPadding` tune the placement; `DimBrush`,
`SpotlightBrush`, `SpotlightThickness` and `SpotlightCornerRadius` are set by the themes.
`AnchorVisibility`, `OverlapsTarget`, `ActualPlacement` and `IsCompact` report the last layout.

Help is modeless by default: the dimmed area and the spotlight let pointer input through, so the
explained control keeps working. `IsBlockingOutside="True"` makes the dimmed area take input,
without dismissing anything or triggering the control below.

## Placement

`HelpCalloutLayout::compute` first takes a side that fits the full card (below, right, left, above,
or from `preferred`). When none does, it takes the largest side that fits the readable minimum.
When no side fits that, a bounded fallback places the card where it covers the least of the
target and says so (`overlaps_target`). A missing or offscreen target gets a centered card and no
spotlight. Every result stays inside the viewport; a partly visible target is clipped before the
spotlight padding is added; up to four disjoint rectangles dim the rest, so no strip is dimmed
twice. Non-finite and negative input is sanitized.

## Host responsibilities

- Restore focus to the invoking control when help closes, and choose the initial focus when it
  opens (the card or its close button).
- Route help shortcuts at the root of the host when they should keep working after Show target
  moved the focus out of the card; the card's own keys only see events of its descendants.
- Topic text is the host's and can be localized; the labels of the card are properties.

## Themes

The crate has control themes for the Fluent, Simple and WinUI themes. An application includes the
styles for its theme:

```xml
<StyleInclude Source="ferres://FerroUI.Controls.ContextHelp/Themes/WinUI/WinUI.xaml" />
```

or constructs them in code, which links that theme's styles alone:
`styles.add(ContextHelpWinUITheme::new().as_style())` (`ContextHelpFluentTheme`,
`ContextHelpSimpleTheme`). The crate is not part of the facade or of the base themes: an
application that does not use it links none of it. The macOS and Material themes take the Fluent
styles, as they take those of the colour picker.

The types are in the default XML namespace, with no prefix. With the feature `view` the crate has
the elements of the declarative API (`help_card()`, `help_overlay()` and their properties and
events in `ferroui_controls_context_help::view`).

## Origin

The crate was written in Pdf Studio as `ferroui-context-help` (commit `de7a11c` of that
repository, its only commit there) and moved here with #1638. Its catalog, session and placement
code and their tests are carried over with renames to framework names (`CatalogError` to
`HelpCatalogError`, `SearchHit` to `HelpSearchResult`, `SessionError` to `HelpSessionError`,
`Placement` to `HelpPlacementMode` with `Top`, `Bottom` and `Center`, `AnchorVisibility` to
`HelpAnchorVisibility`, `PlacementOptions` to `HelpCalloutOptions`, `place_callout` and
`spotlight_regions` to `HelpCalloutLayout::compute` and `HelpCalloutLayout::dimming_regions`), on
the framework's `Rect` and `Size`. Its declarative presentation functions became the `HelpCard`
and `HelpOverlay` controls with control themes and markup.
