# Studio support

What the studios for documents, workbooks and presentations have in common: the ribbon, the File
page, the status bar and the window around an editor.

An application gives two things:

- A type that implements `Host` and `File`. It says what each command is called, whether it can run
  now, and what is in the galleries and the fields.
- A `Table` of the ribbon: its tabs, their groups, and the commands and flyouts in them. It is a
  constant, so the whole ribbon can be read at one place.

```rust
const HOME: &[Group<Word>] = &[group("Clipboard", "Paste", 10, &[
    Split(C::Paste, F::PasteOptions, Large),
    Command(C::Cut, Medium),
    Command(C::Copy, Medium),
])];
```

`StudioRibbon` makes the controls and keeps their state, `Backstage` has the pages for recent files,
properties and printing and takes more from the application, and `Shell` puts all of it into a window
that knows its title, its keys and the question before it closes.

[Document Studio](../DocumentStudio) shows all of it.
