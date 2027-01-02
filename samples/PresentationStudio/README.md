# Presentation Studio

A complete editor of PowerPoint presentations (`.pptx`, `.ppsx`, `.potx`) in one window.

```bash
cargo run --release -p presentation-studio -- deck.pptx
```

Everything that edits, draws, plays and prints is in the library
[`ferroui-controls-presentation`](../../src/FerroUI.Controls.Presentation) and the crates below it.
This application adds what belongs to an application:

| File | What it has |
| --- | --- |
| `ribbon/tabs.rs` | The tabs, groups and items of the ribbon, as one table of the editor's commands. |
| `ribbon/build.rs` | Makes the controls of [FerroRibbon](../../components/FerroRibbon) from that table. |
| `ribbon/gallery.rs` | The galleries in the ribbon: themes, transitions, animations and styles. |
| `backstage/` | The File page: new presentations, files, properties, printing and export. |
| `status_bar.rs` | The bar at the bottom: the slide, the view and the zoom. |
| `macros.rs` | What the application does for macros: other windows, the security setting, and its end. |
| `studio.rs` | The window: its title, its keys, and the question before it closes. |
| `media.rs` | The players of the system for the sounds and the videos of a show. |

To give your own application another menu, take the same way: ask `PresentationEditor::status` what
can be used and what is on, run an `EditorCommand` with `execute`, and open an `EditorFlyout` from a
button.

On Linux, sounds and videos are played when the development files of GStreamer are there when the
application is built (`libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev libgles-dev`). The
ribbon needs `libicu-dev`.

Pictures of every tab and of the File page, without a screen:

```bash
cargo run -p presentation-studio --no-default-features --features preview \
    --bin presentation-studio-preview -- pictures deck.pptx
```
