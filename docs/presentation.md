# Presentations

`ferroui-controls-presentation` opens, shows, edits and plays PowerPoint presentations: `.pptx`,
`.potx` and `.ppsx`, those with macros, and the older `.ppt`, `.pot` and `.pps`. `ferroui-presentation` reads, draws and changes them
without a control, for a server or a converter. Both are written from the published standard
(ECMA-376, ISO/IEC 29500) and the specifications of the older formats (MS-PPT, MS-ODRAW); no code of another implementation is in them.

```rust
let session = PresentationSession::new(Presentation::open(std::fs::read("talk.pptx")?)?);
let editor = PresentationEditor::new();
editor.set_session(Some(&session));
editor.execute(EditorCommand::NewSlide);
```

```rust
// Without a control: a changed file.
let renderer = Rc::new(SlideRenderer::new(render_interface(), TextContext::new()));
let mut editor = Editor::new(renderer, Presentation::open(bytes)?);
editor.insert_shape("Insert Shape", Shape::drawn(geometry, bounds), "Rectangle");
let file = editor.document().save()?;
```

[`samples/PresentationStudio`](../samples/PresentationStudio) is a complete application made of
these crates and FerroRibbon.

## 1. Crates

| Crate | What it is |
|-------|------------|
| `ferroui-openxml` (`src/OpenXml/FerroUI.OpenXml`) | Packages, relationships, and XML that is written again as it was read. Shared with documents and spreadsheets. |
| `ferroui-openxml-encryption` (`src/OpenXml/FerroUI.OpenXml.Encryption`) | Files that are encrypted with a password. Shared too. |
| `ferroui-drawingml` (`src/OpenXml/FerroUI.DrawingML`) | Shapes, fills, lines, effects, pictures, text, tables, themes and depth: what the drawings of all Office documents have in common. |
| `ferroui-openxml-charts`, `ferroui-openxml-math`, `ferroui-openxml-diagram`, `ferroui-metafile` | Charts, equations, SmartArt, and WMF and EMF pictures. |
| `ferroui-document-text` | The lines of texts: shaping, line breaks, and both directions. |
| `ferroui-presentation` (`src/OpenXml/FerroUI.Presentation`) | `model` (the presentation), `render` (slides through the rendering contracts), `edit` (every change, with undo), `timing`, `transition` and `show` (the slide show). |
| `ferroui-presentation-automation` (`src/OpenXml/FerroUI.Presentation.Automation`) | The objects of PowerPoint for the macros of presentations (section 6). |
| `ferroui-controls-office` (`src/FerroUI.Controls.Office`) | What editors of Office documents share: icons, galleries, color palettes, the rows of format panes, and the choices for charts, equations and SmartArt. |
| `ferroui-controls-presentation` (`src/FerroUI.Controls.Presentation`) | The controls of section 3. |

None of them is part of the facade, so an application without presentations does not change.

## 2. Files

A presentation keeps what it does not know. Only the parts that were changed are written again; all
others are copied from the file as they are, without being unpacked. In a part that is written again,
extensions and elements that are not known stay with the shape or the property they belong to. A test
writes all sheets of the presentations in a folder again and compares them with what was read:

```bash
FERROUI_PRESENTATIONS=FOLDER cargo test -p ferroui-presentation --lib -- --ignored folder
```

`Presentation::save_as` writes a presentation as a template or a show, and leaves out its macros when
the kind of file has none. `Presentation::open_with_password` opens an encrypted file, and
`set_password` encrypts a presentation from the next time it is saved.

Both forms of ISO/IEC 29500 are read: the usual one, Transitional, and Strict, which has other names and
writes some values in another way. A file is saved in the form that it had, and `set_strict` chooses the
other one. In memory there is only the usual form, so a Strict file is converted as a whole when it is
opened and when it is saved.

| Part | Read and written |
|------|------------------|
| Slides, layouts, masters, notes, handouts | All of them, with sections, comments (both kinds), custom shows, guides, headers and footers. |
| Shapes | The 187 preset shapes and free forms, connectors that hold on to shapes, groups, pictures (also SVG, TIFF, WMF and EMF) with crop and effects, tables with styles, charts with their workbooks, equations, ink, video and audio. |
| SmartArt | Shown from the drawing that is saved with it until it is changed; then it is laid out anew, and its data and drawing are written. |
| Transitions | Every transition of PowerPoint, with Morph. |
| Animations | Entrance, emphasis, exit, motion paths, triggers by clicks and bookmarks, bounces, builds of text, charts and SmartArt, media. |
| Video and audio | What starts them, volume, trim, fades, loop, rewind, full screen, over how many slides they play, and whether they hide while they do not, and their bookmarks. |
| Zooms | Zooms of slides, of sections and of summaries, with their time, their background and the way back. Programs that do not know them get pictures with a link. |
| Objects of other programs | Their pictures are shown, and the files that are embedded in them are saved, replaced and added. Those of workbooks and presentations are edited (section 3.2). |
| Macros | Read, run and written (section 6). Forms are kept. |
| What is kept only | ActiveX controls and 3-D models, whose picture is shown. |

### 2.1 Presentations of PowerPoint 97 to 2003

`Presentation::open` also reads `.ppt`, `.pot` and `.pps`, and `open_with_password` those with a
password. Such a file becomes a presentation of today when it is opened: its masters get the layouts
that its slides use, and text, shapes, pictures, tables, WordArt, sounds, videos, embedded files,
comments, notes, transitions, animations and macros become what PowerPoint makes of them. It is saved in the
new format, so the editor asks for a place and never writes the old file. Pictures in the PICT format of the old Macintosh are not drawn. Files of PowerPoint
95 and before are refused with an error that says so.

This test opens and saves every old file in a folder:

```bash
OLD_PRESENTATIONS=FOLDER cargo test -p ferroui-presentation --lib -- --ignored old_files
```

### 2.2 Outlines

`Outline::read` reads the titles and points of slides from a file, and `Editor::insert_outline` makes
slides of them, as one step:

- **Plain text** (UTF-8, UTF-16 or Windows-1252): a line is a title, and lines that start with tabs are
  points, a level deeper for each tab.
- **Rich text** and **Word documents**: *Heading 1* is a title, and the headings below it are points. A
  document without headings gives a slide for each paragraph.

`Outline::of` takes the outline of a presentation, which `to_text` and `to_rtf` write for other programs:
*File > Export > Export Outline…*.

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
split_button.set_flyout(Some(editor.flyout(EditorFlyout::ShapeStyles)));
let changes = editor.status_changed(move || {
    if let Some(status) = own_editor.status() {
        button.set_is_enabled(status.is_enabled(EditorCommand::Group));
    }
});
```

An application takes over a command, such as the one to save, with `command_requested`.

While the pointer is over a tile of a gallery, the slide shows what the choice does. It is not in the
history until it is taken.

### 3.2 What can be edited

- **Slides:** layouts, masters, sections, sizes, backgrounds, themes with their colors and fonts,
  slides from other presentations, slides from an outline (section 2.2), and themes from other files
  (`.thmx` too), which the theme of a presentation can be saved to. New masters and layouts are made in the view of the masters, with
  placeholders for text, pictures, charts and all else. Notes and handouts have a master each, with
  their own headers and footers.
- **Shapes:** every property of their look; their points; union, combination, fragments, intersection
  and subtraction of several; alignment with smart guides, the grid and guides of one's own. An
  eyedropper takes a color from the slide. A shape, a line or a text box can be what new ones look like.
  Shapes that were a group are put together again, and connectors find the shortest way.
- **Pictures:** crop, corrections, colors, a transparent color, styles, and fewer pixels for smaller
  files. Shapes, text and slides can be pasted as a picture. A photo album makes slides from picture
  files, with one, two or four on each.
- **Objects:** a file of any kind is embedded in a slide with *Insert > Object…*. A workbook shows its
  cells and a presentation its first slide. Other files show an icon with their name, because drawing
  them needs their own program. *Save Object As…* takes the file out again, and *Replace Object…* puts a
  newer version in its place.
- **Workbooks and presentations in a slide:** a double click or *Edit Object* opens the cells or the
  slides under the slide, with the editor of workbooks or of this page, and
  *Insert > Table > Spreadsheet* adds an empty workbook. The slide follows each change, and what is changed until
  the part is closed is one step for undo. *Show Selected Cells* chooses what the slide shows of a
  workbook. An `.xlsx`, `.xlsm`, `.pptx`, `.pptm` or `.sldx` file stays one, and a `.ppt` file becomes a
  `.pptx` file. Macros of a file in a slide never run, and neither do other programs.
- **Text:** characters, paragraphs, bullets and numbers, tab stops, columns, WordArt and the forms
  that it is bent into, equations, and what is corrected while one types. *Font…*, *Bullets and
  Numbering…* and *Paragraph…* open all of their properties in the format pane.
- **Charts:** their kind, layout, style and colors, and their data in a grid below the slide. Each of
  their parts is selected by a click and has its own choices in the format pane: the scale, marks,
  units and labels of axes, markers and smoothed lines, trendlines, error bars and data labels. The
  kinds of Office 2016 are among them: treemap, sunburst, histogram, Pareto, box plot, waterfall and
  funnel. As in PowerPoint, a file has them for the programs that know them. Others show a note in
  the place of a chart that was changed here, and PowerPoint's picture of any other. A kind that shows
  one series keeps the rest hidden in the file, so they come back with another kind.
- **SmartArt:** layouts, styles and colors from galleries with pictures of the graphic itself; its
  shapes on the slide or as lines of text in a pane; text to SmartArt and back to text or shapes.
- **Spelling:** wrong words have a wavy line, and a pane goes from one to the next. The words come from
  the [spell checker](../src/FerroUI.Spelling) that the application registers with
  `ferroui_base::platform::register_spell_checker`, or `use_platform_spell_checker()` of the desktop.
- **Transitions and animations:** all of PowerPoint, with a pane for their order and times, a
  preview on the slide, and a painter that gives the effects of a shape to others. Both can have a
  sound: one of 19 that come with the crate, where they are computed and not recorded, or a WAV file.
  After an effect a shape gets another color or is hidden, and text comes by word or by letter.
  What moves starts and ends smoothly, or bounces at its end.
- **Sounds and videos:** what is cut off, fades, and bookmarks: *Add Bookmark…* takes the place where
  the sound or the video is while it plays, or a time that one types. With *Trigger > On Bookmark* an
  effect starts when it comes to a bookmark.
- **Review:** comments with answers, and finding and replacing of text and of fonts.
- **Compare:** a pane lists what another version of the presentation has changed, slide by slide and
  shape by shape, with a picture of each slide as it is there. Every change is accepted or ignored,
  and accepting is a step that can be undone. An application that has the
  other version already calls `PresentationEditor::compare_with`.
- **Accessibility:** a pane lists what makes the presentation hard to use for someone, such as pictures
  without a description, slides without a title and text with too little contrast, and helps to fix it.
- **Actions:** links of text and shapes to pages, files, slides, custom shows and macros, on a click or
  when the pointer comes over a shape.
- **Shows:** on the whole screen, with a view for who presents, or in a window to read the slides
  (*Reading View*). Timings are rehearsed, and custom shows have some of the slides.
- **Zooms:** pictures of slides or of sections that the show goes into, and a summary slide with a
  picture of every section. The pictures follow their slides until one of your own takes their place.
- **Protection:** a password to open the file, which encrypts it; a password to modify it; and the mark
  that it is final. What is not to be changed is open for reading, and a bar above the slide says how
  to change it. *Inspect Document* removes
  comments, notes, hidden objects and the author before others get the file.

Screen readers find the slide with its shapes and tables, and read, select and change its text by letters,
words and lines.

An application can add an editor for the embedded files of another program, such as its own document
control for Word files. It implements `ObjectEditor`, which gives the control that is shown under the
slide, the file and a picture of it, and calls `ObjectHost::changed` after each change:

```rust
editor.add_object_editor(&["docx"], |host, file| {
    let document = WordObject::open(host.clone(), file)?;
    Some(Rc::new(document) as Rc<dyn ObjectEditor>)
});
```

### 3.3 Copies for when the program stops

`PresentationEditor::set_recovery` gives the editor a folder and a time, such as ten minutes. While the
presentation has changes that are not saved, a copy of it is written into the folder that often, beside
the user interface and with the password of the presentation. The copy is deleted when the presentation is
saved or closed. Every program keeps a lock on its copies, which the system releases when the program ends
in any way: `show_recovered` offers the copies without one, to open them or to delete them, and so does the
command `RecoverPresentations`. The files are those of `RecoveryCopy` in `ferroui-controls-office`, which
knows nothing of presentations.

### 3.4 Themes

Each theme of FerroUI has the styles of the controls: `PresentationFluentTheme`,
`PresentationWinUITheme`, `PresentationSimpleTheme`, `PresentationMaterialTheme` and
`PresentationMacOSTheme`. Add the one that belongs to the theme of the application.

### 3.5 Features

| Feature | What it adds |
|---------|--------------|
| `macros` | `PresentationMacros`: the macros of presentations run (section 6). |
| `visual-basic-editor` | The editor and the debugger for these macros, with `macros`. |
| `mp3` | Sounds in MP3 files are heard in an exported video. Those in WAV files always are, and an application can read others with `PresentationEditor::set_sound_decoder`. |
| `media` | `MediaElementPlayers`: the sounds and videos of a show through the media controls. Without it, an application gives its own `ShowPlayer`, and `ShowMediaFile` says how each one plays. |

## 4. Drawing

`SlideRenderer` lays a slide out once and draws it through the rendering contracts, so every render
backend draws slides as it draws the interface. In the editor each shape is a visual of the
compositor of its own:

- **Edits:** a change draws the shapes again that it is about, not the slide. Shapes, texts and
  geometries that did not change keep their layout.
- **Zoom and scroll** are transforms of the compositor.
- **Shows:** an animation changes the properties of visuals: no shape is drawn again while it moves.
- **Transitions** draw each of the two slides once, and then only mix and move the two pictures.
- **Lists** hold only the slides in view.

How PowerPoint draws what the specification leaves open was measured in the pictures of their first
slides that it saved in 502 public files, and is drawn the same way here:

- **Lines of text** are 1.2 times as high as their letters in every font, and a text that is made
  smaller to fit has sizes in whole points.
- **Gradients** with two colors are mixed as light, and those with more colors as numbers.
- **Shapes with a depth** have a camera, lights, materials and bevelled edges. Their sides are flat
  surfaces with the color that the light gives them.
- **SmartArt** is laid out with the rules that were found in the drawings that PowerPoint saves with it.
- **WordArt** fills its form with the letters themselves, and each line of a text has its own effects.
- **Empty placeholders** are seen in a show only where the slide itself gives them a fill or a line.

The cost of a change does not depend on the size of the presentation: an edit shares everything that
it does not touch with the state before it, which is also what undo goes back to.

The scenes `slides-*` of `tests/FerroUI.FrameBenchmarks` measure it. These are their times for one
frame of 2560 × 1640 pixels, in release without link-time optimization, drawn in software on a machine
with 4 cores. The slides have 60 shapes each:

| Scene | What happens | UI thread, ms | Render thread, ms |
|-------|--------------|--------------:|------------------:|
| `slides-type` | Letters are typed into a shape | 0.2 | 8.2 |
| `slides-drag` | A shape is dragged | 0.1 | 8.1 |
| `slides-zoom` | The slide gets larger | 0.1 | 11.7 |
| `slides-pages` | Every frame shows another slide | 1.9 | 10.7 |
| `slides-list` | The list of slides is scrolled | 1.7 | 7.8 |
| `slides-transition` | One slide fades into the next | 0.6 | 10.9 |
| `slides-animation` | Shapes fly in | 0.05 | 2.8 |

```bash
cargo test -p ferroui-frame-benchmarks --release --features presentation --test frames -- --ignored --nocapture --test-threads=1 slides
```

The test `open_slides` opens a file with 400 such slides. It takes 7 ms to read it and to make its
editor, and 24 ms more until the first slide is on the screen, with 38 MB of memory.

The application `presentation-studio` is one file of 51 MB (21 MB compressed) when it is built with
`cargo build --profile dist` for Linux, with Skia, the theme, the ribbon and its media. The crates of
this page, and the ones for charts, equations, SmartArt and the cells of a spreadsheet, are about a
quarter of its code.

## 5. Export and print

`PresentationSession::pdf` writes PDF, `slide_png` pictures of any size, and `slide_svg` SVG pictures
with the outlines of the letters, which need no fonts. `PresentationEditor::print` prints slides,
notes, handouts with one to nine slides, and the outline through `ferroui-printing`.

Slides are printed in color, in grays, or in black and white, as the ticket says, and `SheetColors` shows
them like that in the editor. Without colors the background is white, and text and lines are black. Fills
have light grays, so that the text on them can be read; in black and white they are white, and a shape
that had no line gets a thin one. Each shape can say how it looks then, which is saved with it
(`bwMode`). Tables, charts and SmartArt have no place for that in a file.

`FilmWriter` makes an animated GIF or a video of a show, with its transitions and animations, frame by
frame: the editor shows how far it is, and it can be stopped. Slides are seen as long as their own
times say, or as long as one asks for; what waits for a click comes by itself. The video is an AVI file
whose frames are JPEG pictures, which needs no codec of the platform.

Its sound is not compressed, with 44,100 samples a second on two channels. It has the sounds of
transitions and effects, and those on the slides as loud as they are set, with what is cut off, their
fades and their bookmarks. A slide without a time of its own stays until its sounds are over. What a
video on a slide shows and says is not in it: the slide shows its first picture. `Film` of
`ferroui-presentation` has the pictures and the samples of a show for files of another kind.

## 6. Macros

With the feature `macros`, the editor runs the Visual Basic macros of `.pptm`, `.potm`, `.ppsm` and
`.ppt` files. An application makes one `PresentationMacros` for all its editors, because macros see every
presentation that is open:

```rust
struct Application;

impl PresentationApplication for Application {
    /// A macro makes or opens a presentation.
    fn create(&self) -> Option<Ref<PresentationEditor>> {
        Some(open_window())
    }
}

let environment = NativeEnvironment::new(|line| println!("{line}"));
let macros = PresentationMacros::new(Rc::new(Application), Rc::new(environment));
macros.add(&editor);
```

- **Security:** the macros of a file are off until the user presses *Enable Content* in the bar above
  the slide. *Macro Security…* turns them off or on for all files, and an application can trust files by
  their paths (`is_trusted`). PowerPoint runs no macro when a file is opened, and neither does this.
- **The rest of the computer:** macros only reach what the `Environment` of the application gives them.
  `NoEnvironment` has no files and no programs; `NativeEnvironment` has those of the computer.
- **Writing them:** with the feature `visual-basic-editor`, *Visual Basic* (`Alt+F11`) opens the editor of
  `ferroui-controls-visualbasic`: the projects of all presentations, their code with help while writing,
  and a debugger with breakpoints, steps, watches and the window for immediate results. *Edit* in the
  list of macros and *Debug* after an error lead there, also from a show. A presentation without macros
  gets a project to write in, which its file has only when there is code in it. Without the feature, an
  application can change macros through `Macros::change_project`.
- **What starts one:** *Macros…* (`Alt+F8`), `PresentationMacros::run`, a click on a shape or the pointer
  over it in a show, the events of `Application`, and the macros `OnSlideShowPageChange` and
  `OnSlideShowTerminate`, which PowerPoint calls during a show.
- **What they see:** presentations, slides, layouts and masters, shapes with their text, fills, lines and
  effects, tables, charts with their data, SmartArt, animations and transitions, the selection and the
  window, the slide show, file dialogs, and saving and exporting to all formats of section 5. What the
  editor does not have raises an error that the macro can handle.
- **Undo:** all that a macro does is one step. The slide shows its changes when it ends or asks something.
- **Questions:** message boxes, input boxes and the message of an error are in the window of the editor,
  or of the show that is running. The application goes on meanwhile.
- **Saving:** macros that nobody changed are written byte for byte as they were.

Two events let macros have a say: `PresentationBeforeSave` and `PresentationBeforeClose` can cancel what
the user wants to do.

The language is in `ferroui-visualbasic-compiler` and the crates beside it, which workbooks use too. This
test reads, compiles and writes the macros of all presentations in a folder:

```bash
PRESENTATIONS=FOLDER cargo test -p ferroui-presentation-automation --lib -- --ignored --nocapture macros_of_a_folder
```

## 7. Limits

- The forms of macros (`UserForm`) are kept, but not shown.
- The older format `.ppt` is read, but not written (section 2.1).
- Embedded Word files and workbooks in the older formats `.xls` and `.xlsb` are saved and replaced, but
  not edited, and so are files that are linked. An application can add an editor for them (section 3.2).
- The commands of the ribbon of `samples/PresentationStudio` are about the presentation around an object.
  The editor of the object has its own menus and keys.
- Cameos and 3-D models are shown by their pictures.
- The letters of WordArt have no depth of their own. The lights `threePt`, `twoPt` and `harsh` were
  measured in pictures of PowerPoint; the others are near to how they look there.
