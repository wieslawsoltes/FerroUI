# Presentations

`ferroui-controls-presentation` opens, shows, edits and plays PowerPoint presentations (`.pptx`,
`.pptm`, `.potx`, `.ppsx` and their like). `ferroui-presentation` reads, draws and changes them
without a control, for a server or a converter. Both are written from the published standard
(ECMA-376, ISO/IEC 29500); no code of another implementation is in them.

```rust
let editor = PresentationEditor::new();
editor.set_session(Some(&PresentationSession::open("talk.pptx")?));
editor.execute(EditorCommand::NewSlide);
```

```rust
// Without a control: a picture of every slide, and a changed file.
let mut editor = Editor::new(Presentation::open(&bytes)?, renderer);
editor.insert_shape("Insert Shape", Shape::drawn(geometry, bounds), "Rectangle");
let file = editor.document().save()?;
```

[`samples/PresentationStudio`](../samples/PresentationStudio) is a complete application made of
these crates and FerroRibbon.

## 1. Crates

| Crate | What it is |
|-------|------------|
| `ferroui-openxml` (`src/OpenXml/FerroUI.OpenXml`) | Packages, relationships, and XML that is written again as it was read. Shared with documents and spreadsheets. |
| `ferroui-drawingml` (`src/OpenXml/FerroUI.DrawingML`) | Shapes, fills, lines, effects, pictures, text, tables, themes and depth: what the drawings of all Office documents have in common. |
| `ferroui-openxml-charts`, `ferroui-openxml-math`, `ferroui-metafile` | Charts, equations, and WMF and EMF pictures. |
| `ferroui-document-text` | The lines of texts: shaping, line breaks, and both directions. |
| `ferroui-presentation` (`src/OpenXml/FerroUI.Presentation`) | `model` (the presentation), `render` (slides through the rendering contracts), `edit` (every change, with undo), `timing`, `transition` and `show` (the slide show). |
| `ferroui-controls-office` (`src/FerroUI.Controls.Office`) | What editors of Office documents share: icons, galleries, color palettes, and the choices for charts and equations. |
| `ferroui-controls-presentation` (`src/FerroUI.Controls.Presentation`) | The controls of section 3. |

None of them is part of the facade, so an application without presentations does not change.

## 2. Files

A presentation keeps what it does not know. Every part is read into a tree of its XML; a change
replaces the elements it is about, and everything else is written as it was. A file that nobody
changed has the same parts afterwards, byte by byte.

| Part | Read and written |
|------|------------------|
| Slides, layouts, masters, notes, handouts | All of them, with sections, comments (both kinds), custom shows, guides, headers and footers. |
| Shapes | The 187 preset shapes and free forms, connectors that hold on to shapes, groups, pictures with crop and effects, tables with styles, charts, equations, ink, video and audio. |
| SmartArt | Shown from the drawing that is saved with it. |
| Transitions | Every transition of PowerPoint, with Morph. |
| Animations | Entrance, emphasis, exit, motion paths, triggers, builds of text and charts, media. |
| What is kept only | Macros, ActiveX controls, embedded OLE objects (their picture is shown), 3-D models. |

## 3. Controls

| Control | What it does |
|---------|--------------|
| `PresentationEditor` | The whole editor without a ribbon: the slide, the list of slides, the outline, the sorter, notes, panes, menus and keys. |
| `SlideEditor`, `SlideCanvas` | One slide to edit, with zoom, rulers and guides. |
| `SlideList` | Slides as small pictures, in a column or as a sorter. Only the slides in view are drawn. |
| `SlideView` | A slide that is only shown. |
| `SlideShowView`, `PresenterView` | The slide show, and the view of who presents, with the next slide, the notes and a clock. |

`PresentationSession` is a presentation with everybody that shows it. Several controls can show one
session, and each follows the changes of the others.

### 3.1 Commands

Everything that an editor can do without a question is an `EditorCommand`; what has more than one
answer is an `EditorFlyout`: a gallery, a menu or a palette. A ribbon or a toolbar is built from both,
and needs nothing else:

```rust
let status = editor.status();
button.set_is_enabled(status.is_enabled(EditorCommand::Group));
button.click(move |_, _| { editor.execute(EditorCommand::Group); });
split_button.set_flyout(Some(editor.flyout(EditorFlyout::ShapeStyles)));
editor.status_changed(|editor| update_the_ribbon(editor));
```

An application takes over a command, such as the one to save, with `command_requested`.

While the pointer is over a tile of a gallery, the slide shows what the choice does. It is not in the
history until it is taken.

### 3.2 Themes

Each theme of FerroUI has the styles of the controls: `PresentationFluentTheme`,
`PresentationWinUITheme`, `PresentationSimpleTheme`, `PresentationMaterialTheme` and
`PresentationMacOSTheme`. Add the one that belongs to the theme of the application.

### 3.3 Features

| Feature | What it adds |
|---------|--------------|
| `media` | `MediaElementPlayers`: the sounds and videos of a show through the media controls. Without it, an application gives its own `ShowPlayer`. |

## 4. Drawing

`SlideRenderer` lays a slide out once and draws it through the rendering contracts, so every render
backend draws slides as it draws the interface. In the editor each shape is a visual of the
compositor of its own:

- **Edits:** a change draws the shapes again that it is about, not the slide. Shapes, texts and
  geometries that did not change keep their layout.
- **Zoom and scroll** are transforms of the compositor.
- **Shows:** an animation changes the properties of visuals: no shape is drawn again while it moves.
- **Lists** hold only the slides in view.

The cost of a change does not depend on the size of the presentation: an edit shares everything that
it does not touch with the state before it, which is also what undo goes back to.

## 5. Export and print

`PresentationSession::pdf` writes PDF, `SlideRenderer` pictures of any size, and
`PresentationEditor::print` prints slides, notes, handouts with one to nine slides, and the outline
through `ferroui-printing`.

## 6. Limits

- SmartArt is shown and kept.
- Files with a password are not opened.
- Cameos, 3-D models and zooms of sections are shown by their pictures.
