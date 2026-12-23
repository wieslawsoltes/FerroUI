# FerroRibbon

A ribbon control library for FerroUI, ported from
[RibbonSpace](https://github.com/wieslawsoltes/RibbonSpace). It provides adaptive
layout, command controls, linked Quick Access items, menus, backstage, search,
customization and persistence, usable from Rust and from XAML.

Its crates are members of the FerroUI workspace and are released with the framework
(docs/release-components.md, section 3). An application depends on `ferroribbon`, or on
the facade crate `ferroui` with its feature `ribbon`; nothing else in the framework
depends on it, so an application that names neither links none of it.

| Path | Contents |
| --- | --- |
| `src/FerroRibbon.Core` | Models, commands, adaptive layout, KeyTips, search, state; no controls |
| `src/FerroRibbon` | The controls, their themes and markup metadata |
| `src/FerroRibbon.Platform` | Collation and number formatting from the platform (ICU, Windows, the browser's `Intl`) |
| `samples/FerroRibbon.Sample` | The gallery: Word, Excel, PowerPoint, Tools, CAD and Settings pages |
| `samples/FerroRibbon.NativeProbe` | A small sample of the layout algorithm on native controls |
| `samples/FerroRibbon.Browser` | The gallery in the browser |
| `tests` | Independent consumers of the libraries and the saved reference data |

## Features

`ferroribbon` has these optional features:

- `http-images` loads icons named by `http(s)` URIs on native targets and links an HTTP
  client, an async runtime and native TLS. Without it such an icon reports a load failure.
  The gallery enables it. The browser target uses the browser's own `fetch` and does not
  need the feature.
- `svg-icons` loads icons that are SVG documents (`.svg` URIs) with usvg and draws them as
  geometry. Without it an SVG icon reports a load failure and shows nothing; icons of the icon
  font, `PathGeometry` and bitmaps need nothing. The feature links usvg with its text shaping
  and font tables (0.77 MB of code in a browser module); on the desktop it also reads the fonts
  of the system for the text of an icon, in the browser it does not. The gallery's desktop
  build enables it.
- `browser-icu` uses the Emscripten ICU port with a subset of its data in the browser instead
  of the browser's `Intl` (`ferroribbon-platform`).

## Build and test

From the repository (the crates are named: a plain `cargo test` would select the whole
FerroUI workspace):

```sh
cargo test -p ferroribbon-core -p ferroribbon -p ferroribbon-platform \
  -p ferroribbon-core-consumer -p ferroribbon-markup-consumer -p ferroribbon-search-consumer
                                             # the libraries and their consumers
cargo test -p ferroribbon-sample             # the gallery's tests (builds a rendering backend)
cargo run -p ferroribbon-sample              # the gallery
cargo run -p ferroribbon-sample -- --word    # one page: --excel, --powerpoint, --tools, --cad, --settings
```

On Linux `ferroribbon-platform` needs the ICU development package and `pkg-config`.

Capture tests are ignored by default. To run them, set `FERRORIBBON_CAPTURE_DIRECTORY`
to an empty absolute directory and pass `--ignored`.

The browser build is described in `samples/FerroRibbon.Browser/README.md`.

## License

MIT, with Apache-2.0 portions in `ferroribbon` (`license = "MIT AND Apache-2.0"`). See
`LICENSE`, `NOTICE.md` and the notices next to the code they cover; each package carries
`LICENSE` and this `NOTICE.md` (as `NOTICE-COMPONENT.md`).
