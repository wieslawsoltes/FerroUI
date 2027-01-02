# Word documents (`ferroui-controls-word`)

FerroUI opens, shows, edits, prints and saves Word documents (`.docx`, `.docm`, `.dotx`, `.dotm`)
without Word and without a browser. It reads and writes the Rich Text Format, web pages and plain
text too. It is a clean-room implementation from the published standard
(ECMA-376) and from files; there is no code of another word processor in it.

```bash
cargo run --release -p document-studio -- letter.docx
```

## The crates

| Crate | What it has | Needs a window |
| --- | --- | --- |
| [`ferroui-openxml`](../src/OpenXml/FerroUI.OpenXml) | The package, its parts and relations, XML that keeps what it does not know, units, properties. Used for workbooks and presentations too. | no |
| [`ferroui-word-model`](../src/Word/FerroUI.Word.Model) | The document: reading, writing, styles, lists, fields, and every edit with undo. | no |
| [`ferroui-word-layout`](../src/Word/FerroUI.Word.Layout) | Lines, pages, tables, floating objects and notes, and their drawing as scenes. | no |
| [`ferroui-controls-word`](../src/FerroUI.Controls.Word) | The editor as a control, with rulers, dialogs, panes, menus and galleries, and its themes. | yes |
| [`document-studio`](../samples/DocumentStudio) | The application with a ribbon, a File page and a status bar. | yes |

Shapes, pictures and effects are drawn by `ferroui-drawingml`, charts by `ferroui-openxml-charts`,
diagrams (SmartArt) by `ferroui-openxml-diagram`, equations by `ferroui-openxml-math`, and old
pictures (WMF, EMF) by `ferroui-metafile`. The editors for presentations and workbooks use the same
crates, so a chart looks the same in all of them. They share the Format pane, the color palettes and
the tiles of the galleries (`ferroui-controls-office`), and the cells under the pages with the data
of a chart are the grid of the workbook editor (`ferroui-controls-spreadsheet`).

## The editor in an application

```rust
use ferroui_controls_word::{WordCommand, WordEditor, WordSession, WordWinUITheme};
use ferroui_word_model::{docx::read_bytes, Document};

application.styles().add(WordWinUITheme::new().as_style());

let session = WordSession::new(read_bytes(std::fs::read("letter.docx")?)?);
let editor = WordEditor::new();
editor.set_session(Some(&session));
window.set_content(Some(Rc::new(editor.clone())));

editor.run(WordCommand::Bold);
```

There is a theme for each design: `WordFluentTheme`, `WordSimpleTheme`, `WordWinUITheme`,
`WordMacOSTheme` and `WordMaterialTheme`.

- A `WordSession` is an open document: its text, selection and undo steps, the pages, and the options
  of the view. Several editors can show the same session.
- A `WordCanvas` shows the pages and takes the keys and the pointer. Alone it is a viewer, or an
  editor without anything around it.
- A `WordEditor` adds the rulers, the panes and the dialogs around a canvas.

Commands are values. `WordCommand::ALL` has all of them, each with a name, an icon and its keys;
`WordCanvas::state` says whether one can run now and whether it is on, and `WordEditor::run` runs
it. `WordFlyout` is the same for menus, galleries and palettes. A menu or a ribbon needs nothing
else, and the one of Document Studio is a table of them
([`tabs.rs`](../samples/DocumentStudio/tabs.rs)).

`WordEditor::status_changed` tells when a bar around the editor should look again.

The document is shown in one of five views (`WordView`):

- **Print** has the pages as they are printed.
- **Web** has one page as wide as the window, which is laid out again when the window or the zoom
  changes. The notes are at its end.
- **Draft** has the text of the printed pages in one column, with a line where a page or a section
  ends. What floats beside the text is not shown.
- **Read** has screens with one or two columns, which are turned with the arrow keys, and nothing
  can be changed. Escape leads back.
- **Outline** has the headings, indented by their levels, with the text under them. It can show the
  headings down to a level, the first line of each paragraph, and all text with the same look. The
  mark in front of a heading selects everything under it, moves it where it is dragged, and hides or
  shows it with a double click.

A file keeps its view and its zoom, and is opened with them.

In the other views a triangle beside a heading hides what is under it, until something in it is
found, or the caret comes there. That is not a change of the document: a heading is only collapsed
when the file is opened again if its paragraph says so.

Split (`WordEditor::set_is_split`, Ctrl+Alt+S) shows two places of the document, one above the other.
They have the same selection and zoom, and the one that was clicked last follows the caret. The edge
between them is dragged, and a double click on it, or taking it to the top or the bottom, leaves one.
F6 goes from one to the other, and to the panes.

Fields, tables of contents and the printer have the numbers of the printed pages in every view.

Text that is selected with the pointer gets a small bar beside it for its font, size, colors, style
and list, which is also above the menu for the text. It goes when the pointer leaves it or something
else is done. `ShowsMiniBar` turns it off.

A finger scrolls the pages and taps as a mouse clicks. Holding it selects the word and opens the
menu, the grips at the ends of a selection move them, and two fingers zoom. A pen selects text.

With Draw Table (`WordTool::Table`) the pointer draws a table as with a pencil: first its frame, then
lines that divide its cells, also only some of them, and from corner to corner of one. The eraser
wipes lines away, which makes one cell of those beside them. Both stay until Escape.

A table under the pointer has a handle at its top left corner, which moves it on the page, and a
square at its bottom right one, which scales it with its rows and columns. A plus between two rows or
columns adds as many as are selected there.

With Shift or Ctrl more pictures and shapes are selected with the first one. They are moved, sized,
turned, formatted, lined up (`WordCommand::AlignObjectsLeft` and the others) and spaced together, and
`GroupObjects` makes one group of them. Dragging with Ctrl leaves them where they are and moves
copies. A click on a selected group selects the shape under the pointer in it, and Shift adds more of
them. Those are moved, sized, formatted, written in, copied and deleted without taking the group
apart, and the group is as large as what is in it. Escape goes back to the group. The Selection pane
lists the objects of the page and what is in groups, with the one in front first, and hides them.

The Reveal Formatting pane (Shift+F1) says how the selected text looks and, where that is asked for,
which style or what else gives it that look. Its headings open the dialogs, and it compares the text
with another selection.

## Editing without a window

`Editor` does to a document what a person does, and keeps the steps for undo:

```rust
use ferroui_word_model::docx::{write_bytes, SaveOptions};
use ferroui_word_model::edit::Editor;
use ferroui_word_model::Document;

let mut editor = Editor::new(Document::blank());
editor.insert_text("Annual Report");
editor.set_style_by_name("Title");
editor.new_paragraph();
editor.insert_table(3, 4);
let bytes = write_bytes(editor.document(), SaveOptions::default())?;
```

A `Document` is cheap to copy: blocks that did not change are shared between the copies. Undo, the
preview of a style while the pointer is over it, and writing a file on another thread are all such
copies.

What the model does not know is kept and written again at its place, so that a document that was made
by another program loses nothing when it is saved here.

## Sources and citations

The sources of a document are data in the file, and citations and the bibliography are fields that
are made from them. `Document::sources` has them with the style of all citations: APA, Chicago,
Harvard, IEEE, ISO 690 with names or numbers, MLA or Turabian. Another style or another year of a
source changes every citation and the bibliography at once:

```rust
use ferroui_word_model::cite::CitationStyle;
use ferroui_word_model::{CitedSource, Contributors, SourceKind};

let mut sources = editor.document().sources();
let mut book = CitedSource::new(SourceKind::Book, "Doe06");
book.set_contributors("Author", &Contributors::parse("Doe, Ann"));
book.set("Title", "Small Ponds");
book.set("Year", "2006");
sources.put(book);
sources.style = Some(CitationStyle::Apa);
editor.set_sources(&sources);
editor.insert_citation("Doe06"); // (Doe, 2006)
```

`insert_bibliography` lists the sources, and `mark_authority` with `insert_authorities` make a table
of authorities of what the text cites.

## Mail merge

A merge makes a letter, an envelope, a label or a line of a directory for everyone in a list. The
list is a `MergeData`: text with separators, the first table of a document, or the sheet of a
workbook. The document has fields that name its columns, and blocks for an address and a greeting
that leave out what someone has no data for:

```rust
use ferroui_word_model::edit::NoSource;
use ferroui_word_model::merge::{GreetingFormat, Merge, MergeData, MergeKind};

editor.insert_named_field(&GreetingFormat::default().to_code());
editor.new_paragraph();
editor.insert_text("You owe us ");
editor.insert_merge_field("Amount");

let list = MergeData::from_text("Title,Last Name,Amount\nMs.,Doe,20\nDr.,Roe,5\n");
let merge = Merge::new(list);
let all = 0..merge.len();
let letters = editor.document().merged(MergeKind::Letters, &merge, all, &NoSource);
```

`Merge::chosen` has the rows that take part, in their order, and `Merge::parts` says which column is
which part of an address. In the editor, `WordSession::set_recipients` takes the list,
`show_letter` shows one letter in the document, and the commands of the Mailings tab do the rest:
the dialogs for the list and the rules, a check for errors, and a new document, the printer or a PDF
document for the letters. `LabelSheet` and `Envelope` make the pages to print on.

A document remembers the path of its list, and the list is read only when the user asks for it.
Queries in a document are never run, and letters are not sent as e-mails: a merge for e-mails makes
the same documents as one for letters.

## Data in content controls

A content control can show a place of the data that is in the document: a property such as the title
or the company, or an element of a custom XML part. What is typed into the control goes into the
data, and every other control for the same place shows it too. When a program has written other data
into the file, the text has it as soon as the document is opened:

```rust
use ferroui_openxml::Element;
use ferroui_word_model::{ControlKind, DataBinding, DocumentProperty};

editor.insert_property(DocumentProperty::Title);

let order = Element::parse("<order><customer>Fish &amp; Sons</customer></order>")?;
editor.add_data(order);
let customer = DataBinding {
    path: "/order/customer".into(),
    ..DataBinding::default()
};
editor.insert_bound(ControlKind::Text { multi_line: false }, "Customer", &customer);
```

A repeating section has one item for every element of its data: paragraphs, or rows of a table. An
item that is added or deleted in the text is added or deleted in the data. In the editor, the Quick
Parts menu has the properties, and the XML Mapping pane shows all data with what it has to put it
into the text or to map a control to it.

Cover pages, headers and footers of the galleries have such controls for the title, the author, the
company and the year, so the title is typed once. `Editor::insert_property_prompt` puts them into
building blocks of an application.

Date controls and date fields show the names of months and days in the language of their text or of
the control, and some languages have another form of a month beside a day. `Editor::names` and the
`FieldSource` of an update give the names, which the editor takes from
`ferroui-protranslate-core`; without them they are English. The dialogs for dates offer the forms
that are usual in a language.

## Forms

Besides content controls a document can have the older form fields: text, check boxes and drop-down
lists (Insert tab, Content Controls). Where editing is restricted to forms, a click or the keys fill them,
Tab goes to the next one, and everything else stays as it is. Otherwise a double click opens their
options. In code they are `Document::forms`, `Editor::insert_form` and `set_form`, and `can_fill`,
`fill_form_text`, `toggle_form_check` and `choose_form_item` fill them as a person does, with the
limits and the number formats of the fields.

Formula (Layout tab of a table) writes a field that calculates with the cells around it, such as
`=SUM(ABOVE)`.

## Other kinds of files, and the clipboard

`files::read` opens a file of any kind that the model knows, by what is in it. `FileFormat` has the
names and the ends of the names of all kinds, and writes them:

```rust
use ferroui_word_model::files::{self, FileFormat};
use std::path::Path;

let path = Path::new("letter.rtf");
let document = files::read(&std::fs::read(path)?, Some(path))?;
std::fs::write("letter.html", FileFormat::Html.write(&document)?)?;
```

| Kind | What stays behind |
| --- | --- |
| Word documents and templates, with and without macros; Word XML | Nothing. Macros go only where the file is saved as a kind without them. |
| Rich Text Format | The data of charts, content controls, and what Word added later, such as the exact colors of gradients. |
| Web page | Headers, footers and comments, and the data of charts. |
| Web page in one file (`.mht`) | The same. Its pictures are in the file. |
| Plain text | Everything but the text and the numbers of lists. |

Word documents have two forms: the usual one (Transitional) and the one of ISO/IEC 29500 that has no
old names in it (Strict). Both are read, and a document is saved in the form it had. Strict Open XML
Document in Save As, `FileFormat::Strict` or `Editor::set_strict` give it the other one.

A page gets the pictures that lie in its folder. Nothing is ever read from the network. A mail that
was saved as a file (`.eml`) is opened as a page too.

What a kind of files has no words for becomes a picture: charts, and in web pages also SmartArt,
groups and shapes without text. Making pictures takes fonts and a renderer, which the model alone
does not have. `WordSession::file_data` does it for the document of an editor, and
`PagePainter::depict` for any other. A file that `FileFormat::write` makes alone has no such
pictures.

Copied content is on the clipboard as rich text, as a page and as text, and one object also as a
picture. What other programs offer is pasted with its looks: from word processors as rich text, from
browsers as a page. `WordCommand::SaveAsPicture` writes the selected object into a PNG or an SVG
file, and a picture also as it is in the document.

SVG pictures are drawn as the vectors they are. The file has them with their pixels for programs that
do not know them.

### Rich text controls

`RichTextBlock` and `RichEditBox` show a `RichTextDocument`, which has paragraphs with looks, lists,
links and controls. `rich_text` turns a Word document into one, and back:

```rust
use ferroui_controls_word::rich_text;

// Shows a document in a box that is not the Word editor.
edit_box.rich_document().restore(&rich_text::from_document(&document))?;
// Saves what was written there.
let document = rich_text::to_document(&edit_box.rich_document().snapshot());
std::fs::write("notes.docx", FileFormat::default().write(&document)?)?;
```

Rich text has no tables, pages or notes. A row of a table becomes a paragraph with a tab stop for
each column, and headers, notes, comments and shapes stay behind. Numbers that rich text cannot make,
such as `1.2.3`, become text. Text with the automatic color has the color of the control, so that it
can be read in a dark theme. Copying from a `RichEditBox` to the Word editor, and the other way round,
goes the same way.

### Nothing is lost

What the model does not know, it keeps as it was read, and it writes it again in its place. The test
`documents` checks this with any folder of documents: each is opened, written, opened and written
again. The text has to be the same, no part may get a mistake that it did not have, and the two
written files have to be the same byte by byte.

```sh
FERROUI_WORD_DOCUMENTS=/path/to/documents cargo test --release -p ferroui-word-model \
    --test documents -- --ignored --nocapture
```

### Files in documents

A file of any kind can be embedded: Object and Text from File are commands of the Insert tab, and
files can be dropped on the pages. Word documents and workbooks are seen with the start of what is in
them, and other files as an icon with their name. The menu of an embedded file saves it as a file
again, or puts another one in its place.

```rust
use ferroui_openxml_encryption::embedded::EmbeddedFile;

session.insert_object(&EmbeddedFile::new("Sums.xlsx", std::fs::read("Sums.xlsx")?));
// The file of the selected object.
let file = session.read(|editor| editor.selected_file());
```

Programs that put documents together refer to files whose text belongs to the document
(`w:altChunk`): Word documents, rich text, pages and plain text. Their text takes their place when the
document is opened, and is a part of it when it is saved.

A digital signature is kept while the document stays as it is. When a changed document is saved, its
signatures go, as in Word. `Document::is_signed` says whether there are some. They are not checked.

### Files with a password

Word can encrypt a document with a password. Such a file is no ZIP archive; the crate
`ferroui-openxml-encryption` opens and writes it, for workbooks and presentations too:

```rust
use ferroui_openxml_encryption::{decrypt, encrypt, is_encrypted};

let mut data = std::fs::read("secret.docx")?;
if is_encrypted(&data) {
    data = decrypt(&data, "the password")?;
}
let document = files::read(&data, None)?;
std::fs::write("secret.docx", encrypt(&FileFormat::default().write(&document)?, "another one")?)?;
```

The editor asks for the password when it opens such a file, and saves the document with the same
one. `WordSession::set_password` and the command Encrypt with Password give it another one, or take
it away. Files of other kinds cannot have a password, so the editor asks before it saves to one.

## Two versions of a document

`Document::compare` has the revised document with what changed since the original one as tracked
changes: words, looks, rows and cells of tables, moved paragraphs, headers, footnotes and text boxes.
Accepting all of them gives the revised document, and rejecting them the text of the original one.
`Document::combine` takes two copies that two people have changed and gives one with the changes and
the comments of both.

```rust
use ferroui_word_model::edit::CompareSettings;
use ferroui_word_model::Document;

let options = CompareSettings { moves: false, ..CompareSettings::default() };
let changes = Document::compare(&original, &revised, &options);
```

In the editor both are under Compare in the Review tab, and `WordEditor::show_changes` shows a result
with the list of its changes.

## What the layout knows

Beside the lines, tables, columns, floating objects, footnotes and endnotes of every document, the
layout has what only some documents use:

- Hyphenation by the patterns of each language, with the zone and the limit of the settings.
- Right-to-left and complex text, East Asian rules for the ends of lines, emphasis marks, fitted
  text, two lines in one, and text above text (ruby).
- What `EQ` fields draw: fractions, roots, limits, arrays, brackets and text over other text, as old
  equations and the commands for Asian typography write them.
- Text from top to bottom in sections, cells and text boxes: East Asian characters stand upright,
  and the keys with arrows follow the lines.
- Borders of pages with pictures, line numbers, watermarks, and headers for first and even pages.

## Styles, pages and lists of contents

A new style is for paragraphs, for characters, for both (a linked style) or for tables. The dialog
of a table style sets the lines, the fill, the text and the spaces of each part: the whole table, the
first and last row and column, the bands and the corners. `Styles::table_part` gives a part with what
it takes from the styles below it.

The pages are filled with a color, a gradient, a pattern or a picture (`Editor::set_page_fill`), and
a text or a picture can stand behind the text of each page (`Editor::set_watermark` and
`set_picture_watermark`).

An index lists the marked entries in columns in a section of its own, and a caption counts with the
other ones of its label:

```rust
use ferroui_word_model::edit::{Caption, IndexOptions};

session.edit(|editor| {
    editor.insert_caption(&Caption {
        label: "Table".into(),
        text: ": Lakes by depth".into(),
        is_above: true,
        ..Caption::default()
    })
});
let options = IndexOptions { columns: 3, ..IndexOptions::default() };
```

`Editor::insert_index` and `insert_contents` ask a `FieldSource` for the numbers of the pages. The
commands of the editor give them the one of the session.

### Asian typography

The Asian Layout menu puts small text over words (the phonetic guide), a circle, square, triangle or
diamond around characters, up to six characters in the place of one, two lines in one, level text in
an upright line, and text in a given width. Each has a dialog with a preview, and the same commands
are in the model:

```rust
session.edit(|editor| {
    let Some(mut guide) = editor.phonetic_guide() else { return false };
    guide.words[0].guide = "kan".into();
    editor.set_phonetic_guide(&guide)
});
```

`Editor::enclose` and `combine` write `EQ` fields, as Word does, so other programs show them too.

### Ink

The Draw tab has pens, text markers and an eraser. They draw with the mouse, a finger or a pen, whose
force makes a stroke thicker, and the eraser end of a pen erases. Strokes near each other are one
drawing, which can be moved, sized and grouped like a picture, and is anchored to the paragraph beside
it. The eraser takes whole strokes or what is below it. `WordCanvas::take_pen` and
`take_ink_eraser` start to draw, `EndDrawing` (or Esc) ends it.

Ink is kept in files as Word keeps it (InkML), with a picture of the strokes for programs that do not
know ink. Without a window, `Editor::insert_ink`, `set_ink`, `erase_ink` and `delete_ink` change it, and
`Document::ink_in` gives the strokes of a drawing.

## Charts, SmartArt and equations

A chart is inserted with cells that hold its data. They are shown under the pages while it is
selected, and each change is seen in the chart at once. A click selects a part of it, which the
Format pane, the keys and the menu then work on.

The gallery has the kinds that came with Office 2016 too: treemap, sunburst, histogram, Pareto, box and
whisker, waterfall and funnel. Word keeps them in another part (`chartEx`), and the document changes the
part with the kind. Programs older than Word 2016 do not show them. A chart that is a map is shown by
the picture that Word saved with it, because the borders of countries are not in the file.

The commands for fonts, sizes, colors and the other looks of characters are for what is selected:
the text, a part of a chart or all of it, a shape of a SmartArt graphic, a part of an equation, or
the text in the selected shapes. Commands for paragraphs are for the text in floating shapes too.

A SmartArt graphic is laid out from its data. A click selects one of its shapes, and what is typed
is its text. Enter adds a shape after it, Tab goes to the next one, and Delete takes it away. The
text pane has the same texts as an outline, and the SmartArt Design tab changes the layout, the
style and the colors of the graphic. Files get the finished shapes too, for programs that do not lay
out graphics themselves. An application that writes files itself uses
`WordSession::document_for_file`, which adds them.

An equation is edited at its place in the text, with the structures and signs of the Equation tab or
by typing it as a line: `x=(-b±√(b^2-4ac))/2a`.

Programs change a graphic through the session:

```rust
use ferroui_openxml_diagram::LayoutKind;

session.change_diagram(|diagram| {
    diagram.set_layout(LayoutKind::Hierarchy);
    true
});
```

## Spelling

The editor checks the text with the checker of the platform, or with any other `ISpellChecker` that
an application registers. Linux has none: there `ferroui-spelling` reads the dictionaries that are
installed, or those an application brings. Wrong words get a wave, suggestions are in the context
menu, and the Spelling pane (F7) goes through the document. Each run is checked in its own language.

## Screen readers

The pages have an automation peer with the text pattern: a screen reader goes through the text by
letters, words, lines, paragraphs and pages, follows the caret and the selection, and asks for the
looks of text. Numbers of lists and notes are read, and the codes of fields and hidden text are not.
Tables with their cells, pictures, shapes and equations are parts of their own. They have the
alternative text as their name, and the text of cells and shapes can be replaced.

A control that draws its text itself gets the same with `PartsAutomationPeer` and `AutomationText` of
`ferroui-controls-office`.

## Accessibility, and what others may see

Check Accessibility (Review tab) lists what makes a document hard to use for someone, with the
reason and with buttons that mend it: objects without a description, tables without a header row,
text in a color that is too close to the one behind it, objects that float, links whose text says
nothing, headings that skip a level, long texts without headings, rows of empty paragraphs and a
missing title. In code the same is `Editor::accessibility_issues` and `Editor::mend`:

```rust
use ferroui_word_model::edit::{IssueKind, Mend};

for issue in editor.accessibility_issues() {
    if issue.kind == IssueKind::NoHeaderRow {
        editor.mend(&issue, Mend::HeaderRow, "");
    }
}
```

Inspect Document (File, Info) counts what others may not be meant to see and removes what is chosen
of it: comments, tracked changes, the author and other properties, headers and footers, hidden text,
hidden objects and custom XML data. In code: `Editor::count_personal` and `Editor::remove_personal`
with each of `Personal::ALL`.

## Printing and PDF

`WordSession::print_pages` gives the pages to `ferroui-printing`, with the page sizes of each
section. `WordSession::pdf` writes a PDF document with text that can be searched and copied. Its
links, its references and the numbers of its notes can be clicked, its headings are the outline that
readers show beside the pages, and it has the title, the author and the language of the document.
It is a tagged document: programs that read it aloud or show it on a small screen know its headings,
paragraphs, lists, tables, notes and links in the order in which they are read, the alternative text
of its pictures, and the language of text that is in another one. Headers, footers and what only
decorates a page are left out of that. Emoji in color and letters that no font has are drawn, with
their text. `WordPrintOptions` says which pages, whether changes and comments are shown, and whether
the document is one for archives (PDF/A-2), which needs nothing from outside of its file.

## How it stays fast

- Layout is by paragraph. An edit lays out its paragraph, and then only as many pages as it takes
  until a page begins at the same place as before. Pages that nobody has seen are laid out while the
  application has nothing to do.
- A page is a scene that is made once and drawn by the compositor. Scrolling and zooming do not lay
  out or record anything again. The caret, the selection and the handles of objects are in a layer
  of their own.
- The page of the web view is made in parts of about a screen. They end at the same paragraphs after
  an edit, so that only one of them is made again.
- Text is shaped once for each run and kept for as long as the run is the same.

`examples/measure_editor.rs` measures all of it with a document that it writes itself (the number of
pages is given) or with a file, and writes a report with the frame times over time:

```bash
cargo run --release -p ferroui-controls-word --example measure_editor -- 300 report.md
```

These are the times of a document of 258 pages with headings, formatted text and tables, on a virtual
machine with four cores at 2.1 GHz. The time of the editor for a frame is all that happens on the
thread of the user interface: the input, the change, the layout and what is recorded.

| Step | ms |
| --- | ---: |
| Read the file | 12 |
| Lay out the first page | 11 |
| Show the document in a window | 18 |
| Lay out all pages | 114 |
| Write the file | 20 |
| Make all text italic, with its layout | 186 |

| The editor for a frame, in ms | p50 | p95 | p99 | max | over time |
| --- | ---: | ---: | ---: | ---: | --- |
| Scroll with the wheel | 0.24 | 0.70 | 1.09 | 2.37 | `▅▅▅▅▅▅▅█▅▅▅▅▅▅▅▅▅▄▄▅▅▅▅▅` |
| Scroll by pages | 0.73 | 0.95 | 1.14 | 1.89 | `▇▆█▅▅▅██▇▇▇▇██▇██▇█▇▆▇▇▆` |
| Type on the first page | 0.58 | 0.67 | 0.85 | 9.99 | `▅▅▅▄▅▅▅▅▅█▅▅▅▅▅▅▅▅▅▅▅▅▅█` |
| Type in the middle | 0.63 | 0.71 | 0.83 | 4.30 | `▅▅▆▆▆▆▇▇▇█▆▆▆▆▆▆▆▆▆▆▆▆▆█` |
| Select with the keys | 0.33 | 0.50 | 0.98 | 1.05 | `▄▄▆▇▇█▆▆█▇▆▆▇▇▅▆▇▇▆▆▇█▆▆` |

The highest frame of typing is the one in which a line moves to the next page and the pages after it
are laid out until one of them begins where it did before.

The scenes `words-*` of `tests/FerroUI.FrameBenchmarks` watch the same with a document of 200 pages,
next to the scenes of the other controls:

```bash
cargo test -p ferroui-frame-benchmarks --release --features document --test frames -- --ignored --nocapture --test-threads=1 document
```

## What is not there yet

Macros are kept and not run. The add-ins of Word, sending a merge as e-mails and documents in the
binary format (`.doc`) are not supported. The open points are in
[#2630](https://github.com/wieslawsoltes/FerroUI/issues/2630).
