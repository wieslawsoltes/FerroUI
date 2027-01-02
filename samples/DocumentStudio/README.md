# Document Studio

A complete editor of Word documents (`.docx`, `.docm`, `.dotx`) in one window.

```bash
cargo run --release -p document-studio -- letter.docx
```

Everything that edits, lays out, draws and prints is in the library
[`ferroui-controls-word`](../../src/FerroUI.Controls.Word) and the crates below it. The ribbon, the
File page, the status bar and the window are made by [`studio-support`](../StudioSupport), which the
studios for the other kinds of files can use too. This application adds what belongs to documents:

| File | What it has |
| --- | --- |
| `tabs.rs` | The tabs, groups and items of the ribbon, as one table of the editor's commands. |
| `host.rs` | What the ribbon has to know: what can run, what is on, and the numbers in the fields. |
| `templates.rs` | The documents to begin with, made by the same edits that a person makes. |
| `backstage/` | The pages of the File page that only documents have: new ones, printing and export. |
| `studio.rs` | The window, and the texts of its status bar. |

To give your own application another menu, take the same way: ask `WordCanvas::state` what can run
and what is on, run a `WordCommand` with `WordEditor::run`, and open a `WordFlyout` from a button.

The ribbon needs the development files of ICU on Linux (`libicu-dev`).

Pictures of every tab and of the File page, without a screen:

```bash
cargo run -p document-studio --no-default-features --features preview \
    --bin document-studio-preview -- pictures letter.docx
```
