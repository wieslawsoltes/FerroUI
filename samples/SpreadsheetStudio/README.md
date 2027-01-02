# Spreadsheet Studio

A complete editor of Excel workbooks (`.xlsx`, `.xlsm`, `.xltx`, `.csv`) in one window.

```bash
cargo run --release -p spreadsheet-studio -- budget.xlsx
```

Everything that edits, calculates, draws and prints is in the library
[`ferroui-controls-spreadsheet`](../../src/FerroUI.Controls.Spreadsheet) and the crates below it.
The ribbon, the File page, the status bar and the window are made by
[`studio-support`](../StudioSupport), which the studios for the other kinds of files use too. This
application adds what belongs to workbooks:

| File | What it has |
| --- | --- |
| `tabs.rs` | The tabs, groups and items of the ribbon, as one table of the editor's commands. |
| `host.rs` | What the ribbon has to know: what can run, what is on, and the numbers in the fields. |
| `templates.rs` | The workbooks to begin with, made by the same edits that a person makes. |
| `backstage/` | The pages of the File page that only workbooks have: new ones, printing and export. |
| `studio.rs` | The window, and the texts of its status bar. |

To give your own application another menu, take the same way: ask `SpreadsheetEditor::status` what
can run and what is on, run an `EditorCommand` with `SpreadsheetEditor::execute`, and open an
`EditorFlyout` from a button.

The ribbon needs the development files of ICU on Linux (`libicu-dev`).

Pictures of every tab, of every template and of the File page, without a screen:

```bash
cargo run -p spreadsheet-studio --no-default-features --features preview \
    --bin spreadsheet-studio-preview -- pictures budget.xlsx
```
