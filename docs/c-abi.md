# The C ABI

FerroUI has one stable C ABI that every language can call: the crate `ferroui-capi`
(`src/FerroUI.CApi`) exports `extern "C"` functions over opaque integer handles, and the C
header `src/FerroUI.CApi/include/ferroui.h` is the contract every binding is written
against, the way Skia, SQLite and wgpu-native are consumed. This document describes phase 1
of #636, with the changes #950 proposed for languages that have neither pointers nor
closures in their FFI (Osprey, WebAssembly hosts, Dart, Go, Python).

For application and binding authors, docs/c-abi-languages.md is the guide: how to call the ABI
from each language and which path is the fastest for each kind of work. For the generated per-area
reference catalog covering every function, struct, enum, callback table, and constant from API
model format 2, see docs/c-abi-reference.md.

Phase 1 is the "full" build of #636: the tables of types are on, so any registered type,
property and routed event can be found by name, and there is no markup. The by-use mode links
only the classes a program registers with their entries, and the units of the theme they need
(section 16), and a library built for one application exports only what its manifest selects
(section 17).

## 1. Building the library

```sh
cargo build -p ferroui-capi            # with the desktop platform (Skia, the Fluent theme)
cargo build -p ferroui-capi --no-default-features --features type-tables
                                       # without: no renderer, no ferro_app_run
cargo build -p ferroui-capi --no-default-features --features desktop
                                       # by use: no tables of types (section 16)
```

The crate is built as a dynamic library (`libferroui_capi.dylib`, `.so`, `ferroui_capi.dll`),
a static library (`libferroui_capi.a`, `ferroui_capi.lib`) and a Rust library. A C program
includes `ferroui.h` and links one of the first two; `samples/CApi/Makefile` does it with the
dynamic library:

```sh
make -C samples/CApi run     # the hello world (section 6)
make -C samples/CApi test    # the C tests of the ABI (section 9)
```

The feature `desktop` (on by default) is what `ferro_app_run` needs: `ferroui-desktop`, the
platform of the operating system with Skia and HarfBuzz, and the Fluent theme. Without it
everything else works on a thread the host drives (`ferro_init`, `ferro_run_jobs`), which is
how the tests and the benchmark run. The feature `text-menu` (off by default) adds the text menus
of the platform on macOS and Windows for the text controls (docs/porting/native-text-services.md,
section 3); with `android` the text menu of Android is always linked.

### 1.1 Getting the library

The crate is on crates.io from 0.7: a Rust build (`cargo build -p ferroui-capi`, or a dependency on
it) makes the libraries for any target. Each release also has the prebuilt C ABI of every desktop
target, iOS (`apple-ios`), and the browser (`wasm32-unknown-emscripten`, #2371) as files of its
GitHub release, `ferroui-capi-<version>-<target>.tar.gz` (`.zip` on Windows and iOS), with its
SHA-256 (docs/release-components.md, section 1.2):

| In the archive | What |
| --- | --- |
| `include/ferroui.h`, `include/ferroui.hpp` | the header and the C++ bindings |
| `lib/libferroui.1.dylib`, `lib/libferroui.so.1` (Windows: `ferroui_capi.dll` with `ferroui_capi.dll.lib`) | the dynamic library, every class |
| `lib/libferroui.a` (Windows: `ferroui_capi.lib`) | the static library, every class |
| `lib/libferroui-by-use.a` (Windows: `ferroui_capi-by-use.lib`) | the static library by use (section 16) |
| `lib/pkgconfig/`, `lib/cmake/FerroUI/` | the build integration below |
| `share/ferroui/` | the Osprey bindings, the API model and the C samples with a `CMakeLists.txt` |
| `LICENSE`, `NOTICE.md`, `THIRD-PARTY.md` | the licence and the notices, with those of Skia and HarfBuzz |

With CMake:

```cmake
find_package(FerroUI 0.7 CONFIG REQUIRED)   # CMAKE_PREFIX_PATH=<the archive's folder>
target_link_libraries(app PRIVATE FerroUI::ferroui)          # dynamic
target_link_libraries(app PRIVATE FerroUI::ferroui_static)   # static, every class
target_link_libraries(app PRIVATE FerroUI::ferroui_by_use)   # static, by use
```

With pkg-config (`PKG_CONFIG_PATH=<the archive's folder>/lib/pkgconfig`):

```sh
cc app.c $(pkg-config --cflags --libs ferroui)          # dynamic
cc app.c $(pkg-config --cflags --libs ferroui-static)   # static, with the native libraries it needs
```

The dynamic library's name carries the ABI version (`FERRO_ABI_VERSION`, section 7): its install
name is `@rpath/libferroui.1.dylib`, its SONAME `libferroui.so.1`.

**macOS, both architectures.** `ferroui-capi-<version>-universal-apple-darwin.tar.gz` has the
dynamic library and the static library with every class, each for arm64 and x86_64 (a `lipo` of the
two macOS archives), with the same header, bindings, samples, pkg-config and CMake files. It has no
library by use: `FerroUI::ferroui_by_use` is not defined, and a program by use links the archive of
its architecture.

**iOS.** `ferroui-capi-<version>-apple-ios.zip` has `FerroUI.xcframework`: the static library with
every class (`libferroui.a`) for the device (arm64) and for the simulators (arm64 and x86_64), with
`ferroui.h` and `ferroui.hpp` as its headers. An iOS application links statically.

- It is built without the desktop platform. An iOS application starts through its host, and the ABI
  has no entry for that host yet (section 10), so `ferro_app_run` returns `FERRO_NOT_SUPPORTED`.
  Everything that runs on a thread the host drives works (`ferro_init`, `ferro_run_jobs`), as the C
  tests of the ABI do.
- An Xcode target adds the xcframework to the libraries it links; Xcode puts the headers on the
  search path, and Swift code reaches `ferroui.h` through a bridging header.
- The program also links the system libraries in `share/ferroui/native-libs.txt` (what `rustc`
  names for a static link of the library).
- The archive also has the C tests of the ABI (`share/ferroui/samples/abi_test.c`), the API model,
  `LICENSE`, `NOTICE.md` and `THIRD-PARTY.md`.

## 2. Handles and lifetime

- A `FerroHandle` is a `uint64_t`: the index of a slot of the handle table of the UI thread
  plus one in its low 32 bits, and the generation of the slot in its high 32 bits. `0` is no
  object.
- A handle that was released, or never issued, is a checked error (`FERRO_BAD_HANDLE`), never
  a dangling pointer: a freed slot comes back with the next generation. A language can keep
  a handle as a plain integer (Osprey cannot keep a pointer in its state; #950).
- A handle counts references. `ferro_create` returns a handle with one reference,
  `ferro_retain` adds one and `ferro_release` gives one back; the last release frees the
  handle. A getter that returns an object (`ferro_get_handle`) counts one reference that the
  caller releases.
- One object has one handle at a time: asking for the handle of an object that has one gives
  that handle again (with one more reference).
- The handle table holds a strong reference to its objects. Beyond that the framework owns
  its tree: a panel holds its children, a content holds its control, and an open window shown
  with `ferro_show` is held until it closes. So a binding releases its handles once the tree
  is built, and nothing depends on a finalizer (Osprey has none; #950).

## 3. IDs and strings

| Function | Finds | Notes |
| --- | --- | --- |
| `ferro_type_id(name, len)` | a class in the tables of types | `Button`, or `FerroUI.Controls.Button` when two namespaces have the name |
| `ferro_property_id(name, len)` | an interned property name | `Text`; `Grid.Row` names the property a class owns (attached properties included) |
| `ferro_event_id(name, len)` | an interned event name | `Click`; `Button.Click` names the routed event a class owns |

- A string is UTF-8 with a length in bytes, borrowed for the duration of the call. **A
  negative length means a NUL-terminated string** (the SQLite convention): what a language
  whose strings are C strings passes. `NULL` with a length of `0` is the empty string.
- IDs are positive. A lookup that fails returns the negative status (`FERRO_NOT_FOUND`,
  `FERRO_INVALID_UTF8`, `FERRO_INVALID_ARGUMENT`).
- A property or event ID is the name, not a property of one class: one ID serves every class
  that has a property of the name (`Text` of a `TextBlock` and of a `TextBox`). It is checked
  against a class the first time it is used with an object of that class
  (`FERRO_NOT_FOUND`), and what it stands for is then kept per thread and class: later writes
  are an index into a table and a short scan, with no string and no allocation.
- The lookups work on any thread.
- **Stable IDs.** The library starts its tables with the names of the API model of the
  bindings (`bindings/model/ferroui-api.json`, compiled in as `api_ids.rs`), in the order of
  the model: the ID of a name of the model is the constant the model gives it, and generated
  bindings pass constants instead of looking names up. `ferro_api_fingerprint()` returns the
  fingerprint of those tables; a binding compares it with its own at start (section 12).

## 4. Values

One setter and one getter per kind of scalar cover every property, with no function per
control:

| Setter | Getter | Writes |
| --- | --- | --- |
| `ferro_set_str` | `ferro_get_str`, `ferro_get_cstr` | text; the member of that name of an enumeration (any case); a value parsed from text (`"4,2"` for a thickness); text as the content of a content property |
| `ferro_set_f64` | `ferro_get_f64` | a number, converted to the numeric type of the property |
| `ferro_set_i64` | `ferro_get_i64` | an integer; the member with that value of an enumeration (the bits of a set of flags) |
| `ferro_set_bool` | `ferro_get_bool` | a boolean |
| `ferro_set_handle` | `ferro_get_handle` | an object (`Content`, `Child`); `0` is null |
| `ferro_clear` | | clears the local value |

- A scalar written to a property of its own type (a `double` `FontSize`, a text `Text`, a
  `bool` `IsEnabled`, an `int32_t` `Grid.Row`) goes to the typed setter of the property: no
  value is boxed, and nothing is allocated beyond what the property stores (the string of a
  text). Any other type takes the conversions of markup.
- Every write is checked before it is made: the thread, the handle, the property on the class,
  read-only (`FERRO_READ_ONLY`), the type (`FERRO_TYPE_MISMATCH`) and the validation of the
  property (`FERRO_INVALID_VALUE`, a negative `Grid.Row`). That is what keeps the profiles
  that abort on a panic from aborting on a bad value.
- `ferro_get_str(object, property, buffer, capacity, &length)` writes the text and a NUL when
  they fit, and the length in bytes (without the NUL) in any case; when they do not fit it
  writes nothing and returns `FERRO_BUFFER_TOO_SMALL`. A `NULL` buffer with a capacity of `0`
  asks for the length.
- `ferro_get_cstr(object, property)` returns a NUL-terminated string the library owns, valid
  until the next `ferro_get_cstr` on the thread: for a language that cannot pass a buffer.
- For a language that cannot pass a pointer to a result, `ferro_get_f64_or`,
  `ferro_get_i64_or` and `ferro_get_bool_or` return the value, or the fallback given when the
  read fails (recorded as every failure), and `ferro_get_cstr_or` returns the caller's fallback
  string in place of `NULL`.
- `ferro_set_str16(object, property, text, units)` writes UTF-16 text (C#, Java, JavaScript),
  as `ferro_set_str` writes UTF-8.

Children go where the parent holds them, as the builders of `ferroui-view` place them:
`ferro_add_child(parent, child)` adds to the `Children` of a panel or the `Items` of an items
control, or sets the one `Content` of a content control (a window, a button), the content of
a content presenter, or the `Child` of a decorator or a popup (`FERRO_INVALID_STATE` when it
already holds one). `ferro_remove_child` takes it out again. A `NativeMenu` holds menu items: a
`NativeMenuItem` or `NativeMenuItemSeparator` child goes at the end of its `Items`
(`FERRO_TYPE_MISMATCH` for anything else, `FERRO_INVALID_STATE` for an item already in a menu,
`FERRO_INVALID_VALUE` for the item whose submenu it is), so a host builds a menu bar from
handles and sets it on a window with `ferro_set_handle(window, NativeMenu.Menu, bar)`. In the
by-use mode (section 16) the entries of the menu classes (`ferro_type_native_menu()`,
`ferro_type_native_menu_item()`, `ferro_type_native_menu_item_separator()`) link the items of a
menu into the two calls, so a program or a library that names no menu class does not carry them;
a program that builds menus calls those entries anyway, to create the menus and their items. The
items of a menu are the area `native-menus` (section 17.1), which a manifest has when it names a menu
class: the library of a manifest without one, and a library built by use without the feature
`native-menus`, refuse a menu as any parent that holds no controls.

## 5. Errors, threads and callbacks

**Errors.** Every function returns a `FerroStatus` (`FERRO_OK` is `0`, errors are negative), a
positive ID or token, or a handle (`0` on a failure). `ferro_last_error()` is the message of
the last call that failed on the calling thread and `ferro_last_error_code()` its code; a
successful call leaves both as they are (as `errno`). The message stays valid until the next
failure on the thread. `ferro_clear_error()` forgets it, for a binding that reports errors as
values (a getter with a fallback is checked by clearing before and reading the code after).

**Nothing unwinds across the boundary.** Every exported function catches a panic and returns
`FERRO_PANIC` with the panic message; the shipped profiles (`release`, `dist`) abort on a panic
instead, which is why the checks of section 4 come first.

**Threads.** UI objects belong to the UI thread: the thread that called `ferro_init`, or
`ferro_app_run`, which calls it (on macOS the main thread of the process).

- A UI call from another thread returns `FERRO_WRONG_THREAD`; a UI call before any thread is
  the UI thread returns `FERRO_NOT_INITIALIZED`.
- `ferro_post(function, token)` and `ferro_post_data(function, user_data)` run work on the UI
  thread from any thread, after the work already queued there.
- `ferro_run_jobs()` runs what is queued, for a host that drives the UI thread itself.
- `ferro_is_ui_thread()` tells a binding where it is.
- The ID lookups, `ferro_abi_version`, `ferro_last_error` and the posts work on any thread.

**Callbacks.** Two forms, for every event and for posted work:

```c
typedef int64_t (*FerroEventFn)(int64_t token, FerroHandle sender, int64_t arg);
typedef int64_t (*FerroEventDataFn)(void *user_data, FerroHandle sender, int64_t arg);
typedef void (*FerroReleaseFn)(void *user_data);

int64_t ferro_subscribe(FerroHandle object, int64_t event, FerroEventFn function, int64_t token);
int64_t ferro_subscribe_data(FerroHandle object, int64_t event, FerroEventDataFn function,
                             void *user_data, FerroReleaseFn release);
FerroStatus ferro_unsubscribe(int64_t subscription);
```

- The token form is what every language can make: a named function and an integer the
  binding dispatches on (Osprey has no closures to pass and no meaningful `void *`; #950).
  Callbacks return `int64_t`, never `void`.
- The `void *` form carries a release function, called once the handler is gone: removed by
  `ferro_unsubscribe`, dropped with its object, or at once when the subscription fails.
- Handlers are called on the UI thread. The sender is the object the handler is attached to,
  its handle borrowed for the call (`ferro_retain` it to keep it). `arg` is `0` for routed
  events in ABI version 1. For a routed event a result other than `0` marks the event as
  handled, so the handlers further along the route do not see it.
- A handler may call the ABI (set a property, add a child, subscribe): the library holds no
  borrow of its own state while it calls out.
- `ferro_raise(object, event)` raises a routed event with plain arguments, as the control
  does (`Click`), for tests and for driving an interface from code.
- Nothing is allocated per event: the subscription remembers the handle of its sender, and a
  dispatch is a check of that handle and one indirect call.

**Timers.** `ferro_timer_start(interval, function, token)` calls `function(token, elapsed)` on
the UI thread every `interval` milliseconds, with the microseconds since the previous tick (or
the start) as `elapsed`, through the `DispatcherTimer` of the framework; the function returns `0`
to go on and any other value to stop. It returns a positive timer ID, and `ferro_timer_stop(id)`
stops the timer (also from inside its own tick). A timer that stopped itself is gone after its
last tick (`FERRO_NOT_FOUND`).

```c
typedef int64_t (*FerroTimerFn)(int64_t token, int64_t elapsed);
int64_t ferro_timer_start(int64_t interval, FerroTimerFn function, int64_t token);
FerroStatus ferro_timer_stop(int64_t timer);
```

**The data of the event being handled.** A handler receives scalars only. What a routed event
carries beyond the routing state is read from inside its handler, while it runs:

| Function | Returns | For |
| --- | --- | --- |
| `ferro_event_x(relative_to)`, `ferro_event_y(relative_to)` | the position of the pointer relative to a visual (`0`: the top level), NaN on a failure | pointer events, `Tapped`, `DoubleTapped` |
| `ferro_event_button()` | the button a press or a release is about: `1` left, `2` right, `3` middle, `4`, `5` the extra buttons, `0` for a move | pointer events |
| `ferro_event_key()` | the name of the member of `Key` (`Return`, which is also named `Enter`; `Escape`), owned by the library until the next call | `KeyDown`, `KeyUp` |

Outside a handler they fail with `FERRO_INVALID_STATE`, and for an event without the data with
`FERRO_NOT_SUPPORTED`. An event raised inside a handler is the current one while its own
handlers run. `ferro_focus(object)` moves the keyboard focus to an input element
(`FERRO_INVALID_STATE` when it cannot take it now, for instance before it is in a shown window:
posting the call with `ferro_post` focuses it once it is).

These are the calls the Osprey samples (section 6) needed beyond the core: each is general,
none is specific to a language.

**Application.** `ferro_app_run(options, on_start, token)` makes the thread the UI thread, sets up
the platform of the operating system with the Fluent theme, calls `on_start(token)`, and runs the
main loop until the last window shown with `ferro_show` closes or `ferro_quit` is called. `on_start`
returns `0` to run the loop; any other value ends the call with `FERRO_START_FAILED`. `options` is
reserved and must be `NULL` in ABI version 1 (a later version adds a structure whose first field is
its size). With `FERROUI_SMOKE_EXIT_MS=<n>` the windows close after `n` milliseconds, as for every
sample. `ferro_app_set_name(name, length)`, called before it (or before `ferro_app_init_hosted`),
names the application the system shows (on macOS the application menu, its About, Hide and Quit
items and the process name) in place of "FerroUI Application"; called on the UI thread once the
application is set up, it renames it at once, and what the system made with the earlier name stays;
a call on another thread while the application is set up can come too late for that setup, and the
name is then given by the next call on the UI thread. It is the area `app-name` (section 17.1): the
library of a manifest exports it when the manifest names the area (`"abi": ["app-name"]`). A host
that already owns the loop of its thread (Flutter, a native application) sets the application up
with `ferro_app_init_hosted` instead and drives the loop itself (section 19).

**Versioning.** `ferro_abi_version()` returns `FERRO_ABI_VERSION`, which a binding checks
before its first call. Additions keep the version; a change that breaks a binding raises it.

## 6. Hello, World! in C

`samples/CApi/hello_world.c` is the hello world of the declarative samples
(`samples/HelloWorld.Builders`) in C: a window with a text and a button whose clicks change
its text.

```c
static int64_t content;
static int64_t clicks;

static int64_t on_click(int64_t token, FerroHandle sender, int64_t arg) {
    char text[64];
    clicks += 1;
    snprintf(text, sizeof text, "Clicked %lld times", (long long)clicks);
    ferro_set_str(sender, content, text, -1);
    return 0;
}

static int64_t on_start(int64_t token) {
    content = ferro_property_id("Content", -1);
    FerroHandle window = ferro_create(ferro_type_id("Window", -1));
    ferro_set_str(window, ferro_property_id("Title", -1), "Hello, World!", -1);
    FerroHandle panel = ferro_create(ferro_type_id("StackPanel", -1));
    FerroHandle button = ferro_create(ferro_type_id("Button", -1));
    ferro_set_str(button, content, "Click me", -1);
    ferro_subscribe(button, ferro_event_id("Click", -1), on_click, 0);
    ferro_add_child(panel, button);
    ferro_add_child(window, panel);
    ferro_show(window);
    ferro_release(button);
    ferro_release(panel);
    ferro_release(window);
    return 0;
}

int main(void) {
    return ferro_app_run(NULL, on_start, 0) == FERRO_OK ? 0 : 1;
}
```

The sample checks every status; the workflow `capi.yml` builds it and runs it for three
seconds on macOS and under Xvfb on Linux.

`samples/CApi/osprey` has the same hello world in Osprey, and the seven tasks of 7GUIs (Counter,
Temperature Converter, Flight Booker, Timer, CRUD, Circle Drawer, Cells) as Osprey programs over
the raw ABI: `extern fn` declarations, integer handles, named functions with tokens as
callbacks, state in file-scope cells that effect handlers assign. Its README says how to build
and run them and what each one does through the ABI.

The functions the hello world needs are the subset #950 proposed for milestone 1 (with
`ferro_init` and `ferro_last_error_code` beside them), and they are the core every other
binding needs: typed per-control calls can be generated on top of `ferro_create` and the
setters.

## 7. The header

`include/ferroui.h` is generated by cbindgen from the sources of the crate (the configuration
is `src/FerroUI.CApi/cbindgen.toml`), never written by hand. cbindgen is a dev-dependency of
the crate, so an application that links the library does not build it. The unit test
`tests/header_tests.rs` writes the header from the sources and fails when the file differs;
after a change of the ABI it is written again with

```sh
FERROUI_CAPI_WRITE_HEADER=1 cargo test -p ferroui-capi --lib header
```

The workflow `capi.yml` runs the test on every pull request that changes the crate. cbindgen
rather than the MicroCom IDL toolchain of the native backend: that toolchain describes COM
interfaces (vtables), while this ABI is a flat list of functions, which the Rust sources state
directly.

## 8. Call overhead

The cost of a call through the ABI against the same operation in Rust is measured by the
benchmark of the crate (`cargo bench -p ferroui-capi --no-default-features --bench
call_overhead`): a property write (`ferro_set_f64` of `FontSize` and `ferro_set_str` of
`Text` against the typed setters) and an event dispatch (`ferro_raise` of `Click` to a handler
subscribed with `ferro_subscribe` against a Rust handler of the same event). The workflow
`capi.yml` runs it and prints the numbers. The first run (2026-11-19, a GitHub `ubuntu-latest`
runner, the `bench` profile, 100 000 operations per sample, the median of 9 samples):

| Operation | Rust | ABI | Overhead |
| --- | ---: | ---: | ---: |
| write `FontSize` (`ferro_set_f64`) | 37.8 ns | 49.5 ns | 11.7 ns |
| write `Text`, NUL-terminated (`ferro_set_str`, length `-1`) | 54.2 ns | 74.6 ns | 20.4 ns |
| write `Text` with a length (`ferro_set_str`) | 54.2 ns | 71.8 ns | 17.6 ns |
| read `FontSize` (`ferro_get_f64`) | 3.3 ns | 21.8 ns | 18.5 ns |
| dispatch `Click` to one handler (C function and token) | 43.4 ns | 52.3 ns | 8.9 ns |
| raise `Click` (`ferro_raise`, the whole call) | 43.4 ns | 66.6 ns | 23.3 ns |

The overhead of a write is the check of the thread, the lookup of the handle, the cached
resolution of the property ID for the class, the validation of the value and the boundary
that catches a panic; the string forms add the length (`strlen`) and the check of UTF-8. A
dispatch adds the check of the remembered sender handle and one indirect call. A read in Rust
is an inlined field access, so its overhead is the whole call. A shared runner is not a quiet
machine: the numbers say how large the overhead is, not its exact value.

## 9. Tests

- The unit tests of the crate (`src/FerroUI.CApi/tests`) call the ABI as a binding does, every
  UI call on one test UI thread: the version, ID lookups (by length, NUL-terminated, `NULL`,
  invalid UTF-8, qualified names, any thread), handle counting and stale handles, the wrong
  thread for every kind of UI call, posted work, every setter and getter, the buffer of
  `ferro_get_str`, read-only and invalid values, children, events with tokens and with user
  data, bubbling and handled events, calls into the ABI from a handler, and the header.
- The tests of the getters with a fallback, the timers, the data of the event being handled
  (a pointer press and a key press raised with their arguments, a click without them) and the
  focus are in `tests/osprey_tests.rs`.
- `samples/CApi/abi_test.c` tests the same rules from C, with a POSIX thread for the thread
  rule, without a window or a display.

## 10. What the ABI is not (yet)

- Markup is loaded at run time in a library built with the feature `markup` (section 18), or
  compiled into a library for one application (section 31).
- No typed per-control functions in C: bindings generate them from the API model (section 12;
  Osprey first), and a selection trims them in phase 2.
- A batch of writes (`ferro_set_values`, section 27) is there for languages whose calls are
  expensive (ctypes, a managed runtime); a scalar write stays one direct call, which also serves
  languages without arrays across their FFI (#950), and a frame is the batch of a view (section 13).
- Mobile and the browser start through their hosts, not `ferro_app_run`; a host that owns its
  loop uses the host-driven mode (section 19), on iOS and in the browser too (section 30); the
  prebuilt iOS library (section 1.1) is built without the desktop platform.

## 11. Phase 2 and later

- **Selection and generation (#636, step 2):** the manifest of the classes and groups of calls
  of an application, the generator of a library for it, and a manifest collected from the
  sources of the application are section 17.
- **Bindings:** C++ is there (`bindings/cpp/`, `scripts/generate_cpp_bindings.py`): a header-only
  library with RAII handles and typed accessors, generated from the model or a selection; a
  failed call throws, and nothing unwinds across the ABI. Go is there too (`bindings/go/`,
  `scripts/generate_go_bindings.py`: cgo, `runtime.LockOSThread` for the UI thread, handlers
  through `cgo.Handle`), and so is Dart (`bindings/dart/`, `scripts/generate_dart_bindings.py`:
  extension types over `dart:ffi`; a standalone Dart program is not on the main thread of the
  process, so its windows run on Linux and Windows and not on macOS), and C# (`bindings/csharp/`,
  `scripts/generate_csharp_bindings.py`: `LibraryImport`, value-type wrappers, constrained
  extension methods that do not box). Python (`bindings/python/`,
  `scripts/generate_python_bindings.py`: `ctypes`, classes with properties, `IntEnum`), Swift
  (`bindings/swift/`, `scripts/generate_swift_bindings.py`: the library opened with `dlopen`, a
  struct and a protocol per class), Zig (`bindings/zig/`, `scripts/generate_zig_bindings.py`:
  `extern` functions, properties and events checked against the chain of a class at compile time),
  Lean 4 (`bindings/lean4/`, `scripts/generate_lean4_bindings.py`, `docs/lean4.md`), and Blood
  (`bindings/blood/`, `scripts/generate_blood_bindings.py`, `docs/blood.md`: `@repr(transparent)`
  handles, pure marker traits, effect-tracked `FerroAbi`, binary frames, C11 atomic signals, custom
  controls, and contract-verified 7GUIs) are there too (#1490), and so is the Flutter embedding over the host-driven mode (section 19,
  `samples/CApi/flutter/`). Still to come: the shipping of the library in a Flutter bundle
  (#1578).
- **Osprey (#950):** the generated bindings of section 12 (shape 1: an Osprey executable over
  the dynamic library with named-function callbacks); FerroUI owning the process with Osprey as
  a library is shape 2.
- **Values:** a `FerroValue` tagged union and `ferro_set_values` beside the scalar family, and
  the arguments of events as values: section 27.
- **The generator (#2107):** the public API of every crate in API model format 2, read by the
  extractor `ferroui-capi-gen` (#2095), and typed functions generated from it beside the generic
  calls: docs/c-abi-generator.md.

## 12. Frames and generated bindings

Bindings are generated in two stages (bindings/README.md): a language-neutral API model
(`scripts/generate_api_model.py`) and a backend per language that reads it (Osprey:
`scripts/generate_osprey_bindings.py`, docs/osprey.md). The design they follow, for the
fastest FFI path and the idiom of each language, is docs/bindings-design.md.

For Elm-like and React-like bindings the ABI has **frames**: an interface described again on
every update and reconciled by the library into the retained tree of a root.

| Function | What it does |
| --- | --- |
| `ferro_frame_begin()` | empties the frame of the calling thread |
| `ferro_frame_open(type, key)`, `ferro_frame_close()` | an element of a class; `key` keeps it across frames (`0`: by position) |
| `ferro_frame_key_str(text, length)` | a text key for the open element |
| `ferro_frame_str`, `_str16`, `_f64`, `_i64`, `_bool` | a property value of the open element, as the setters of section 4 write it |
| `ferro_frame_on(event, tag, value_property)` | binds an event to a message tag; `value_property` is read as the value of the event |
| `ferro_frame_memo(version, tag_base)` | makes the open element a memo element: not looked into while its key and version stay |
| `ferro_frame_reuse(root, key, version, tag_base)` | writes one reuse record for the memo element of the last frame under `root`; the number of its tags, or a negative status (write it in full) |
| `ferro_frame_commit(root)` | reconciles the frame into the children of `root` (`0`: windows, shown and closed) |
| `ferro_frame_commit_bytes(root, data, length)` | the same for a buffer the caller wrote in the layout of the model |
| `ferro_frame_dispatcher(function)` | the one dispatcher of the process (any thread): `function(tag, sender, value)` |
| `ferro_frame_dispatch(tag, sender, arg)` | calls the dispatcher (the start of a loop, a test) |
| `ferro_subscribe_dispatch(object, event, tag)` | subscribes the dispatcher itself to an event of an object, with a tag |
| `ferro_frame_event_text()`, `ferro_frame_event_f64()` | the value of the event being dispatched |
| `ferro_frame_find(root, key)` | the handle of a keyed element of the retained tree |
| `ferro_frame_clear(root)` | takes the frames of `root` out and frees them |

The writer functions append records to a buffer of the calling thread (any thread); the
records are the byte layout of the model (`frame`), so a language that writes memory commits
a buffer of its own with one call. A commit writes only what changed, never writes back a
text the object already shows, binds events once and changes their tags in place, and does
not dispatch what it caused itself. What a frame costs, and memo elements, are in section 13.
The tests are `src/FerroUI.CApi/tests/frame_tests.rs` and
the frame part of `samples/CApi/abi_test.c`.


## 13. Performance

What a call through the ABI costs, what was made cheaper and what was left out (#968
follow-up). Measured on one Apple silicon Mac (2026-11-19) with the benchmark of the crate
(`cargo bench -p ferroui-capi --no-default-features --bench call_overhead`, the `bench`
profile) and its C twin (`samples/CApi/call_overhead.c`, `make -C samples/CApi bench`): the
median over five runs of the median of 9 samples. The machine was not idle (other builds ran
on other cores); single numbers moved by up to 10 % from run to run, the differences below are
far larger than that except where the text says otherwise.

| Operation | Rust | ABI before | ABI after |
| --- | ---: | ---: | ---: |
| write `FontSize` (`ferro_set_f64`) | 28.5 ns | 36.6 ns | 34.8 ns |
| write `Text` with a length (`ferro_set_str`) | 73.6 ns | 92.9 ns | 101.4 ns |
| read `FontSize` (`ferro_get_f64`) | 3.4 ns | 8.3 ns | 7.3 ns |
| the check of the thread (`ferro_is_ui_thread`) | | 1.4 ns | 0.6 ns |
| the handle table (`ferro_retain` and `ferro_release`) | | 6.7 ns | 4.6 ns |
| reset the error (`ferro_clear_error`) | | 15.9 ns | 0.4 ns |
| raise `Click` (`ferro_raise`, the whole call) | 44.3 ns | 55.2 ns | 53.4 ns |
| call the frame dispatcher (`ferro_frame_dispatch`) | | 27.0 ns | 5.0 ns |
| frame: one text block, its text changes | 73.6 ns | 510 ns | 204 ns |
| frame: 100 text blocks, one changes | 73.6 ns | 21.6 us | 3.18 us |
| frame: 100 text blocks, none changes | | 21.2 us | 2.97 us |
| frame: 100 text blocks, the scalar writer alone | | 2.79 us | 1.26 us |
| frame: 100 text blocks, the commit of a buffer alone | | 18.6 us | 1.89 us |
| frame: 1000 text blocks, one changes | | 211 us | 30.2 us |
| frame: 100 memo text blocks, one changes | | | 1.81 us |
| frame: 1000 memo text blocks, one changes | | | 17.8 us |

The Rust column of the frames is the one `set_text` a frame comes down to. From C (the
dynamic library): a frame of 100 text blocks of which one changes 19.9 us before, 3.2 us
after, 1.72 us as memo elements; the frame dispatcher 28.0 ns before, 4.6 ns after.

### 13.1 Where a call goes

Each line of the benchmark was broken down with a sampling profiler before it was changed:

- **A scalar call** (a write, a read) is the boundary that catches a panic (free unless one
  is raised), the check of the thread, the lookup of the handle, the resolution of the
  property ID for the class, and the typed setter or getter of the framework, which is most
  of a write. A read in Rust is an inlined field access; through the ABI about 4 ns are the
  call itself and its checks.
- **A frame** cost what the whole tree costs, not what changed: the decoder built a tree of
  elements (vectors and a string per element), the reconcile built a hash map per list of
  siblings, and the writer appended each field with a separate copy. about 87 % of the
  100-element frame was the commit, 13 % the writer.
- **A read with a `Result`** (the getters of a binding that reports errors as values) cleared
  the error of the thread first, which allocated a new empty C string every time.
- **An event to a binding with one dispatcher** went through a trampoline of the binding and
  `ferro_frame_dispatch`, which took a mutex and allocated an empty C string for the event text.

### 13.2 What was made cheaper

1. **Frames cost what changed** (`frame.rs`). The frame is indexed in one pass over its
   record headers into a flat list of elements that is kept from one commit to the next (no
   allocation per element); each element of the retained tree keeps the bytes of its
   attribute records, and an element whose bytes did not change costs one short comparison
   of bytes, with no decoding, no lookup and no write. Siblings whose keys and classes are the
   ones of the last frame, in the same order, are matched by position in place, with no table
   (the fast path of the keyed reconcilers of Inferno and ivi); only a reordered list builds the
   keyed map. The text of a value is checked for UTF-8 when it is written: an unchanged value
   was checked when it was first written (a text that is not UTF-8 fails its write like any
   other value; a key that is not UTF-8 still refuses the frame). The commit of a buffer of 100
   elements went from 18.6 us to 1.9 us, about 19 ns per element.
2. **Memo elements and reuse records** (`ferro_frame_memo`, `ferro_frame_reuse`; records 10
   and 11 of the layout). The idea of `Html.Lazy` and `React.memo` with an explicit version in
   place of a comparison of arguments: an element with a memo record is not looked into while
   its key and version stay, and a binding that asks `ferro_frame_reuse` first writes one
   record in place of the whole subtree, and need not build it. The library keeps the bytes of
   every memo element with an integer key, so a reuse record also works for an element that
   moved to another parent, and a new tag base only moves the tags of its events (positional
   tags of an Elm-like binding shift when an earlier element gains an event). From C, a reused
   text block costs about 17 ns, about half of writing and comparing it; the gain grows with
   the size of the subtree. In Osprey, building the view is most of a frame now (section 6 of
   docs/osprey.md), which a memo element does not skip yet.
3. **The writer appends words** (`Vec<u64>`), one store per field, in place of byte copies of
   variable length: 2.79 us to 1.26 us for the 302 writer calls of 100 elements (with step 5).
4. **No allocation on the paths of every call.** The error of the thread is a buffer that is
   cleared, not a new C string (`ferro_clear_error` 15.9 ns to 0.4 ns); `ferro_get_cstr` reads
   a text property in place into a kept buffer; the event text of a frame dispatch is a kept
   buffer; the dispatcher is an atomic pointer, not a mutex (27.0 ns to 5.0 ns).
5. **The UI thread is checked with one comparison** (`thread.rs`). The UI thread is remembered
   as a token that the calling thread reads without a call where the platform allows: the
   thread register on Apple arm64 (`TPIDRRO_EL0`), `pthread_self` on other Unix systems,
   `GetCurrentThreadId` on Windows. The handle table, the resolved property and event IDs and
   the state of the frames are statics behind `UiCell`, which checks that token and a busy flag
   on every access (the same guarantees as a thread-local `RefCell`: no access from another
   thread, no second access inside one), so a call reads no thread-local variable (a call into
   the dynamic loader on macOS, a table of keys on Android). The check went from 1.4 ns to
   0.6 ns, a retain and a release from 6.7 ns to 4.6 ns, a read from 8.3 ns to 7.3 ns. Every
   guarantee of section 5 stays: a status for every failure, `FERRO_WRONG_THREAD` from another
   thread, `FERRO_BAD_HANDLE` for a stale handle (handles keep their generation), nothing
   unwinds.
6. **One indirect call per event** for a binding with one dispatcher
   (`ferro_subscribe_dispatch(object, event, tag)`): the library calls the dispatcher of
   `ferro_frame_dispatcher` with the tag, with no function of the binding in between.

The write of `Text` measured 5 to 9 ns slower after step 5 in these runs (the write of a
number, the read and every other line got faster); the profile puts the difference at the end
of the lookup of the handle and the property, where the code is the same for both writes, and
no cause was found. It is left to a follow-up measurement on a quiet machine.

### 13.3 What was left out, and why

- **Subtree hashes** (Merkle hashing of each subtree, to skip an unchanged subtree with one
  comparison): a frame is checked record by record anyway (every commit validates the layout
  of what it is given), so an unchanged subtree still costs the walk over its headers, and
  the exact comparison of attribute bytes costs about as much as hashing them. A hash would
  also make a collision a missed update. Memo elements skip subtrees exactly, by the version
  the binding gives.
- **A batch scope** (check the thread and the handle once for several writes): after step 5
  the check of the thread is a comparison and the handle lookup an index, about 2 ns of a
  write of 35 ns; a frame is already the batch for many writes (one check of the thread and
  one lookup of the root per commit).
- **Fine-grained bound values for layer 1** (bind a value once, update it alone): layer 1 is
  already fine-grained, one setter call per changed value.
- **Borrowing the object for the length of a call** in place of counting a reference: a
  setter can run code of the caller (a handler of a property change) that releases the very
  handle, so the counted reference stays.
- **Lazy elements in Osprey** (a function that builds a subtree only when its version changed):
  Osprey 0.29 does not call a function held in a value whose effects it cannot track; the
  `memo(version)` attribute skips writing and reconciling, not building.

### 13.4 Link-time optimisation across C and Rust

A C or C++ application that links the static library can let the linker optimise across the
two languages: build the library with `RUSTFLAGS="-Clinker-plugin-lto"` (and `lto = false` in
the profile, the linker does it) for the target alone (`--target`, so that build scripts are
linked normally), and link with `clang -flto=thin` and `lld`, with a clang and an lld of the
same LLVM version as rustc (`rustc -vV`; for example Rust 1.93 with LLVM 21.1.8 and clang
21.1.8). The small functions of the ABI can then be inlined into the C program. Measured with
`call_overhead.c` (three runs each): a read 8.0 ns dynamic, 8.0 ns static, 7.4 ns with LTO;
a write and a frame within the noise of the three. The call itself is not where the cost of a
call is (section 13.1), and the link of the 100-element benchmark took 52 s on 6 cores, so
it is an option for an application that wants the last half nanosecond, not the default.
It does not apply to Osprey, which calls the dynamic library.

### 13.5 The performance gate

The C ABI does not get slower: every pull request that changes the ABI (the hand-written calls
of #2081, the generator of #2107, the quality guards) runs the C ABI group of the local
performance gate before it lands, and the published numbers of this section are refreshed when
the baseline moves. The gate is local, never part of CI: the CI run of the benchmark stays
informative (a shared runner is not a quiet machine).

```sh
# The full C ABI gate: the merge-base with main against the working tree, 3 rounds.
python3 scripts/perf/gate.py --only capi
# A narrow change: 2 rounds, only the groups it can move.
python3 scripts/perf/gate.py --only capi --quick --capi-filter frames/,signals/
# With the description of the pull request.
python3 scripts/perf/gate.py --only capi --markdown target/capi-gate.md
```

The group `capi` builds both sides without Skia: the benchmark of the crate
(`cargo bench -p ferroui-capi --no-default-features --bench call_overhead`, the `bench` profile)
and its C twin (`make -C samples/CApi bench-build`, the library in release with the tables of
types, in a target folder of its own beside the side's). It then runs them alternately, base and
candidate, with `CALL_OVERHEAD_GATE=1`, which makes every case print a line for the gate
(`CAPI {...}`). The statistics and the thresholds are those of the framework micro-benchmarks of
the gate:

- a metric is the median over the rounds of the median of 9 samples of one operation;
- the tolerance is 5 % times 2 (times 3 under 100 ns), with a floor of 2 ns;
- a metric whose change is within the spread of its own rounds is measured again, up to
  `--max-rounds`;
- a case that is gone fails the gate, and a new case is reported as new.

The keys are `capi/<group>/<case>` for the Rust benchmark and `capi-c/<group>/<case>` for C; the
time is the one through the ABI (the Rust column is the framework, which its own benchmarks
gate). The C twin needs `make` and a C compiler; on Windows the Rust benchmark alone is measured.
A base whose benchmark does not print the lines of the gate (main before it) is measured with
the candidate's benchmark code, which the output says. Each side's benchmark and C twin are built
with the features of the areas it has (the `features` of the areas of its model that
`ferroui-capi` declares), so the cases of an area behind a feature (`#[cfg(feature = ...)]` in
`registered.rs`) are measured.

**Groups and cases.** Every case of `benches/call_overhead.rs` belongs to a group
(`benches/call_overhead/harness.rs`):

| Group | What it measures |
| --- | --- |
| `calls` | a write and a read of a number, the check of the thread, the reset of the error |
| `strings` | writes of text (NUL-terminated and with a length) and reads (into a buffer, as a C string) |
| `handles` | the handle table (`ferro_retain` and `ferro_release`) |
| `events` | a dispatch, a raise, the one dispatcher of the frames |
| `frames` | frames of 1, 100 and 1000 elements, their two halves, memo elements |
| `signals` | the signal table shared through memory (section 14) |
| `controls` | controls written through the ABI (section 15) |
| `pairs` | a generated function against the hand-written function of the same shape |

`CALL_OVERHEAD_FILTER` (the gate's `--capi-filter`) selects cases by parts of `<group>/<case>`,
separated by commas, in the Rust benchmark and in the C twin alike.

**A new data path registers its cases.** The tickets of the data paths (shared buffers, batched
writes, columnar data, asynchronous completions) add a group to `Group`, a module of their cases
beside `benches/call_overhead/registered.rs`, and the cases to its list `DATA_PATHS`: each case
sets up what it needs, measures the new path against the calls it replaces (a store and an apply
of a signal is measured against the setter), and returns what it measured. A C caller of the
path adds a `run(...)` line to `samples/CApi/call_overhead.c`. The first gate of the pull request
reports the cases as new; the gates after it hold them to the numbers of main.

**Generated against hand-written.** A function the generator emits (#2107) must cost what the
hand-written function of the same shape costs. A pair (`registered.rs`, `PAIRS`) measures both in
one run, and the gate reports the generated time over the hand-written one as `pair/<case>`: over
1 + the tolerance times the factor of the hand-written time, and slower by more than the floor,
the pair regresses, unless the base is over its limit as well and the candidate is not further
over it (`over its limit (as the base)`, a finding that is there already). Until the generator
emits functions of the shapes of the hand-written ABI, the one pair is the type ID of a class
from its generated entry (`ferro_type_text_block`, section 16) against the hand-written lookup
by name (`ferro_type_id`); each ticket of the generator adds the pairs of the shapes it emits.

**The first baseline** (2026-12-10, main at `c1839d1226`, the second Mac of the project: Apple
M1, `vcheck --bench`, 3 rounds; other builds ran on other cores, so the numbers say the size of
each cost, and the gate compares the two sides measured together, not these numbers). Through
the ABI, the median of the rounds:

| Case | Rust | C |
| --- | ---: | ---: |
| `calls/write FontSize (double)` | 55.9 ns | 54.2 ns |
| `calls/read FontSize (double)` | 14.0 ns | |
| `calls/read FontSize with a fallback` | 13.9 ns | 14.3 ns |
| `calls/check of the thread` | 1.16 ns | |
| `calls/clear the error` | 0.60 ns | |
| `strings/write Text (string with a length)` | 104.2 ns | |
| `strings/read Text into a buffer (ferro_get_str)` | 49.6 ns | |
| `strings/read Text as a C string (ferro_get_cstr)` | 37.6 ns | |
| `handles/handle table` | 8.10 ns | |
| `events/raise Click (ferro_raise, whole call)` | 73.3 ns | |
| `events/call the frame dispatcher` | 7.72 ns | 8.51 ns |
| `frames/frame: one text block, its text changes` | 290 ns | |
| `frames/frame: 100 text blocks, one changes` | 4.47 us | 4.81 us |
| `frames/frame: 1000 text blocks, one changes` | 42.1 us | |
| `frames/frame: 100 memo text blocks, one changes` | 2.62 us | 2.66 us |
| `frames/frame: 1000 memo text blocks, one changes` | 25.3 us | |
| `signals/signal: a store and an apply (FontSize)` | 91.6 ns | 91.6 ns |
| `signals/signal: 100 stores and one apply` | 6.97 us | 6.76 us |
| `signals/signal: a load of a watched value (FontSize)` | 1.17 ns | 1.12 ns |
| `controls/controls: measure and arrange 1000` | 93.1 us | |
| `controls/controls: render 1000` | 50.3 us | |
| `pairs/type ID of TextBlock`: generated entry, hand-written lookup | 50.3 ns, 58.2 ns (0.86 x) | |

**Rules for a pull request of the C ABI.** Run the gate on the top of a stack before it lands
(the reduced gate on a part that changes one group). A regression is fixed, not accepted; a
case is not removed to pass. When main's numbers move (a change that makes the ABI faster),
the tables of this section are measured again on a quiet machine and updated.

### 13.6 Generated functions and memory shapes

The generated functions (docs/c-abi-generator.md, #2096) against the hand-written calls of the
same shape (`cargo bench -p ferroui-capi-controls --bench generated_pairs`, M1, ns per call):
an enumeration written 72.6 against 187.9 (`ferro_set_i64`) and read 12.6 against 93.7
(`ferro_get_i64`); a C struct written 93.5 against 697.7 (`ferro_set_str` of "1,2,3,4") and
read 20.7; text read 79.8 against 99.0 (`ferro_get_str`). A typed function resolves no ID and
parses nothing.

The memory shapes against the copying form of the same data (#2097, `cargo bench -p
ferroui-capi-base --bench memory_shapes`, M1, ns per call):

| Case | No copy | Copying | Rust |
| --- | ---: | ---: | ---: |
| a sequence in, 65,536 UTF-16 units | 2,092 | 6,806 | 2,291 |
| a sequence changed in place, 1 MiB of pixels | 853,859 | 852,118 | 797,780 |
| a sequence out, 9 numbers: the caller's buffer, a view and its release | 3.2 | 46.0 | 0.8 |

The borrowed view in saves the copy whatever the language: a third of the time for text of
64 K units. In place, the work on a megabyte hides the copy. For a few items out, the caller's
buffer is the cheaper form; the view, which moves an owned result instead of copying it, is the
form for large results.

## 14. Signals shared through memory

A signal is a value both sides of the bridge read and write directly: a slot of a table the
library allocates once. A write of a signal from the language is a store, a read of a value
the user changed is a load, and the library learns what changed from a bitset, with no call
per value (#969 follow-up).

### 14.1 What others do

- **Seqlocks and versioned slots** (the Linux kernel, the shared-memory transports of trading
  and robotics systems): a writer bumps a version around a write so that a reader of a
  multi-word value can tell a torn read and retry. A value that fits one aligned word needs no
  seqlock: the store is atomic. A version per slot still tells a reader what changed.
- **Dirty bitsets and change rings**: game engines keep a changed bit per component (or per
  chunk of an ECS component buffer) that a system scans and clears; replication layers and
  audio engines pass parameter changes through a single-producer ring. A bitset holds one bit
  per slot whatever the number of writes; a ring holds one record per write.
- **React Native JSI / Hermes**: JavaScript holds host objects and calls C++ through them
  synchronously; shared state is a C++ object both sides reach, not a copy, but every access is
  still a call through the host object. Reanimated's shared values keep a value on the UI
  thread that worklets read without going through the bridge.
- **Flutter `dart:ffi`**: `Pointer<T>` and `asTypedList` give Dart direct loads and stores into
  native memory; leaf calls are cheap, but memory is cheaper still.
- **Godot GDExtension**: the engine hands the extension a table of function pointers and
  variants are copied per call; it has no shared value table.
- **WebAssembly and `SharedArrayBuffer`**: a UI on the main thread and a worker share a
  buffer and use `Atomics.store`/`Atomics.load`/`Atomics.or` and a change counter, which is the
  protocol below.
- **FerroUI's declarative signals** (`ferroui-view`, `reactive.rs`): a `Signal<T>` handle into
  a runtime of the thread, effects that run when a signal they read changes, and `batch` for
  a group of writes. A slot can feed such a signal at the apply point (the apply sets it and
  its effects run); the C ABI binds slots to properties directly instead, so the library does
  not depend on `ferroui-view`.

### 14.2 The table

`ferro_signal_table(capacity)` returns a `FerroSignalTable` that stays at its address until the
process ends (`ferro_signals_init` for a language that only calls):

| Field | Words | Written by |
| --- | --- | --- |
| `values` | one 8-byte word per slot: `int64_t`, the bits of a `double`, `0`/`1`, a handle; for text the length | the language (slots it binds), the library (slots it watches) |
| `versions` | one per slot, raised every time the value changes | the library |
| `dirty` | one bit per slot | the language sets, the library takes |
| `changed` | one bit per slot | the library sets, the language clears |
| `kinds` | one `uint32_t` per slot (`FERRO_SIGNAL_I64` .. `FERRO_SIGNAL_TEXT`, `0` free) | the library |

`ferro_signal_new(kind)` takes a slot; `ferro_signal_free` gives it back.

- **Language to UI.** The language stores the value (a relaxed atomic store, or a plain store
  on the UI thread), then sets bit `slot % 64` of `dirty[slot / 64]` (an atomic OR with release
  order; a plain read-modify-write when only the UI thread writes). Any thread may write a
  numeric slot this way. `ferro_signal_bind(slot, object, property)` binds a property to the
  slot; a frame does the same with the `bind` record (12: property, slot,
  `ferro_frame_bind`), and keeps the binding while its frames keep the record.
- **The apply** runs on the UI thread at defined points: `ferro_signals_apply()`, the start of
  every frame commit and the end of every dispatch. It takes each non-zero dirty word (an
  atomic swap with acquire order), raises the version of each slot and writes the value to
  every bound property through the typed setter of the property, resolved when the binding was
  made (no handle or ID lookup per write), converted and validated as `ferro_set_f64` does.
- **UI to language.** `ferro_signal_watch(slot, object, property)` subscribes to the changes of
  a registered property: on every change the library writes the value (release order), raises
  the version and sets the `changed` bit. The language reads with a load when it wants; the
  version or the bit says whether anything changed. A text slot keeps the text in the library
  (`ferro_signal_set_str`, `ferro_signal_get_cstr` when the version moved); its value word is
  the length. What an apply writes into a property is not watched back into the same slot, so
  a slot that is bound and watched (a text box) does not echo.
- **Safety.** Every call checks the slot against the capacity and its kind; the apply ignores
  bits of free slots, and `dirty` has exactly `capacity / 64` words, so no index is out of
  bounds by construction. A binding holds a counted reference to its object and is checked
  when it is made; a stale handle is `FERRO_BAD_HANDLE` there as everywhere. Direct stores and
  loads are the language's own memory accesses inside arrays of the length the table states.

### 14.3 What it costs

Measured as section 13 (the same Mac, the median of five runs; the machine was not idle:
other builds ran, load between 8 and 25, single numbers moved up to 30 % on the store line).

| Operation | Through a call | Through the table |
| --- | ---: | ---: |
| Rust: write `FontSize` (setter) / a store and an apply | 34.4 ns | 52.7 ns |
| Rust: 100 writes (100 setters / 100 stores and one apply) | 3.89 us | 4.48 us |
| Rust: read `FontSize` (getter with a fallback / a load of a watched slot) | 7.3 ns | 0.6 ns |
| Rust: one value of a frame of 100 elements (the frame written again / a bound value: a store and an apply) | 3.05 us | 52.5 ns |
| C: write `FontSize` / a store and an apply | 35.8 ns | 47.5 ns |
| C: 100 writes | 4.08 us | 4.28 us |
| C: read `FontSize` / a load | 7.4 ns | 0.3 ns |
| Osprey: 100 writes (100 setters / 100 `signalSetNumber` calls and one apply) | 3.60 us | 3.91 us |
| Osprey: read `FontSize` (getter / `signalReadNumber`) | 11.9 ns | 6.7 ns |

- **Reads pay**: a load of a watched value costs a tenth to a twentieth of a getter call, and
  the language learns what changed from the versions and bits, with no event per value.
- **Bound values in frames pay**: changing one value of a view through a bound slot costs
  the write of that one property, not the description of the view again (58 times less for
  100 elements). This is the fine-grained update that layer 2 lacked.
- **Writes do not pay by themselves**: the property write of the framework is most of a
  setter, and the apply adds the pass over the dirty words and its own bookkeeping, 5 to 15 %
  more for 100 writes. A write through the table is still the way to batch writes from another
  thread (any thread may store a numeric slot; a setter needs the UI thread and `ferro_post`)
  and to update bound frame values; it is not a faster setter.

### 14.4 What was left out

- **An event ring** (events appended to a single-producer ring in shared memory that the
  language drains with loads, next to the callback): implemented and measured, then removed.
  From C a raise into the ring and its drain cost 51.3 ns against 49.7 ns to a C callback, from
  Rust 42.8 against 40.7 ns; a language that cannot read memory (Osprey) drains it with a call
  per event, which is what the callback costs. It may pay where a callback into the language
  is expensive (a managed runtime's upcall); that is to be measured with such a binding.
- **A shared string arena**: a text crosses as a copy into the language's own string either
  way; the version tells when to read it, so a text slot costs one call per change, not per
  read. An arena would add allocation and reuse rules on both sides for no fewer copies.
- **The frame buffer in library memory**: `ferro_frame_commit_bytes` reads the caller's buffer
  in place already; there is no copy at commit to remove.
- **Seqlocks per slot**: every value is one aligned word, so a store is never torn; the text
  of a text slot is read through a call on the UI thread.
- **Feeding `ferroui-view` signals from slots**: possible at the apply point, but it would make
  the C ABI depend on the declarative crate; bindings bind slots to properties directly.

### 14.5 Which path to use

Frames for structure, the signal table for values that change, direct calls for the rest: a
view is built and restructured with frames, a value that changes after that is a bound slot
written with a store, a value the user changes is a watched slot read with a load, and setters
and getters serve setup, one-off writes and reads, and properties frames do not model. The
table of cases, what not to do and what generated bindings do by default are in
docs/bindings-design.md, section 2.1.

The tests are `src/FerroUI.CApi/tests/signals_tests.rs` and `test_signals` of
`samples/CApi/abi_test.c`; the Osprey sample is `samples/CApi/osprey-bindings/temperature_signals`.

## 15. Controls written in another language

A control and its code-behind can be written in C, and through the generated bindings in any
language (#974). The language registers a class on one of four bases, sets the callbacks of the
members it overrides, and registers the properties of the class; the framework then creates,
styles, lays out, renders and routes input to instances of the class as to any control.

### 15.1 How it works without a cost for Rust applications

Nothing outside `ferroui-capi` changed: the class model, the property system and the hot paths
of layout, styling and rendering are untouched.

- **One Rust class per base**, in this crate, written as any Rust control: `ForeignControl:
  Control`, `ForeignPanel: Panel`, `ForeignDecorator: Decorator`, `ForeignContentControl:
  ContentControl`. Their overrides (measure, arrange, render, property changed, attached,
  detached, apply template, pointer and key) read the class of the instance and call its
  callback, or call the base when the class has none.
- **A registered class is a type of its own.** `ferro_class_register(name, length, base)` makes a
  `TypeInfo` at run time with the public constructors of the type system (`TypeInfo::new`, the
  Rust class of the base as its base, a constructor of a fixed pool of 64), registers it with the
  tables of types and copies the virtual table of the Rust class of the base, changing only its
  type slot. Each instance is attached to the copy, so `get_type()` answers the registered
  class: styles select it by name, `ferro_type_id` and `ferro_create` find it, frames create it,
  and `is::<Control>()` holds.
- **The callbacks of a class** are a table of function pointers (`ferro_class_on_measure`, ...)
  set once; each instance holds a pointer to its class and the language's data pointer, so a
  virtual call reads two fields and calls one function: no lookup, no allocation, no boxed value.
- **Registered properties** (`ferro_property_register`) are styled (or attached) properties of the
  property system, owned by an internal class outside every hierarchy and registered on the
  registered class, so they are found by name only there (and on its subclasses; `Owner.Name`
  for attached ones). Setters and getters of the ABI, frames, signals, styles, bindings and
  animations use them as built-in ones; the flags make a change invalidate the measure, the
  arrange or the render, and the property-changed callback runs for the class's own properties
  only.

### 15.2 The calls

| Call | What it does |
| --- | --- |
| `ferro_class_register(name, length, base)` | a class on `FERRO_BASE_CONTROL`, `_PANEL`, `_DECORATOR` or `_CONTENT_CONTROL`: its type ID |
| `ferro_class_set_data(class_id, data)` | the data of the class, given to its create callback |
| `ferro_class_on_create` | each new instance: the callback gives it its data with `ferro_object_set_data(object, data, release)` |
| `ferro_class_on_measure`, `_on_arrange` | `(data, object, width_in, height_in, double *width, double *height)` |
| `ferro_class_on_render` | `(data, object, context)`: draw with `ferro_draw_*` on `context` |
| `ferro_class_on_property_changed` | `(data, object, property_id)` for the class's own properties |
| `ferro_class_on_attached`, `_on_detached`, `_on_apply_template` | `(data, object, 0)` |
| `ferro_class_on_pointer` | `(data, object, kind, x, y, modifiers)`, position relative to the instance; `1` handles it |
| `ferro_class_on_key` | `(data, object, kind, key, modifiers)`; `1` handles it |
| `ferro_property_register(owner, name, length, kind, default_number, default_text, flags)` | a property of a kind of signal (`FERRO_SIGNAL_I64`, `_F64`, `_BOOL`, `_TEXT`) with `FERRO_PROPERTY_AFFECTS_MEASURE`, `_ARRANGE`, `_RENDER`, `_INHERITS`, `_ATTACHED`: its property ID |
| `ferro_object_data(object)` | the data of an instance |
| `ferro_layout_measure`, `_arrange`, `_desired_width`, `_desired_height`, `_bounds_width`, `_bounds_height` | lay out children from the callbacks, read sizes |
| `ferro_layout_result(width, height)` | the result of the running measure or arrange callback, for a language that cannot write a `double *` |
| `ferro_panel_child_count`, `ferro_panel_child` | the children of a class on `FERRO_BASE_PANEL` |
| `ferro_template_part(object, name, length)` | a named part of the applied template, from the apply-template callback on |
| `ferro_draw_brush(argb)`, `ferro_draw_pen(argb, thickness)` | brush and pen IDs (the same colour is the same ID); make them once |
| `ferro_draw_rect`, `_ellipse`, `_line`, `_path`, `_text` | draw (a rounded rectangle, an ellipse, a line, path markup, text in the default typeface) |
| `ferro_draw_push_clip`, `_push_transform`, `_push_opacity`, `ferro_draw_pop` | state; what a callback leaves pushed is popped after it |

### 15.3 The rules for a callback

1. **A plain C function pointer and a data pointer per instance**: no closures and no thunks of
   the library. The data pointer is the language's own object (a `GCHandle` in .NET, a global
   reference in Java, `Unmanaged` in Swift, a `cgo.Handle` in Go), released by the function given
   to `ferro_object_set_data` when the instance goes away.
2. **Scalars only**: no structure passed or returned by value, no varargs; sizes come back through
   `double *` (or `ferro_layout_result`).
3. **Synchronous on the UI thread, and reentrant**: a callback may call the ABI again (measure and
   arrange its children, read and write properties, draw). The library holds none of its own state
   (no `UiCell` access) while it calls out.
4. **Errors as statuses**: a callback returns `0` (or `1` for a handled event), a negative status on
   a failure, which the library records (`ferro_last_error`) and answers with the base behaviour.
   Nothing may unwind out of a callback; the library catches what fails inside its own calls.
5. **What it costs**: an unimplemented member never calls the language; layout callbacks run only
   for invalidated elements; render is retained, called when the element is invalidated, and the
   GPU scene replays what it recorded.

Drawing records into the same retained GPU scene as the built-in controls (the render of a
foreign class runs through the recorder of the compositing renderer): there is no CPU drawing
path. Handles are checked as everywhere, every call is UI-thread only, and an ID or a context
that is not valid is a status.

### 15.4 What it costs

`cargo bench -p ferroui-capi --no-default-features --bench call_overhead`, the same Mac as section
13, the median of five runs (load 9 to 19 while it ran):

| Operation | The control in Rust | Through the ABI |
| --- | ---: | ---: |
| measure and arrange 1000 elements in a stack panel (each invalidated) | 60.2 us | 70.1 us |
| render 1000 elements (a filled rounded rectangle each) into the recorder | 25.0 us | 38.9 us |
| write a number property that affects the measure (`MinWidth` / a registered one) | 30.9 ns | 26.9 ns |
| read it | 7.2 ns | 7.4 ns |

A measure and an arrange through callbacks cost about 10 ns more per element than the same Rust
overrides (two indirect calls, the remembered handle checked, the result out-parameters kept for
`ferro_layout_result`); a render about 14 ns more (the context made reachable to the drawing calls
and the brush looked up by ID). A registered property is a styled property like the built-in ones:
it costs the same.

### 15.5 What is not there yet

- Text input (`on_text_input`), focus members, automation peers and custom hit testing are not
  forwarded; the base runs them.
- More bases (an items control, a templated control without a content) can follow the same pattern.
- Classes are found by name in the tables of types; the XAML loader creates them by name once it
  reads markup through the C ABI (step 7 of #636).
- At most 64 registered classes per process (the pool of constructors).

The tests are `src/FerroUI.CApi/tests/foreign_tests.rs` and `test_controls` of
`samples/CApi/abi_test.c`; the samples are `samples/CApi/gauge.h` (with `gauge.c`, `make -C
samples/CApi run-gauge`) and `samples/CApi/osprey-bindings/gauge_control`.

## 16. Classes by use

The full library (section 1) has the tables of types: every class of the framework is linked and
found by name, and the theme is the whole Fluent theme, so a statically linked C hello world is
as large as an application that uses every control. The by-use mode (#976) links what a program
registers instead.

### 16.1 The entries of the classes

Every class of the API model in the base crate and the controls (455 of them) has an **entry**,
an exported function without arguments that returns its type ID:

```c
int64_t window = ferro_type_window();
int64_t button = ferro_type_button();
int64_t combo  = ferro_type_combo_box();
```

An entry registers the class (it is then found by name too), its default constructor and the
type ID of the model (the constant of the generated bindings), and records the units of the
Fluent theme the class adds to the ambient ones. The model lists the entry of each class
(`entry` in `bindings/model/ferroui-api.json`); the entries are `src/FerroUI.CApi/api_types.rs`,
which `tests/types_tests.rs` writes from the model and compares with the file
(`FERROUI_CAPI_WRITE_TYPES=1 cargo test -p ferroui-capi --lib types` writes it again). The units
of a class are the closure the build tool computes for a Rust application that names the class
(`ferroui_build::theme_roots::kept_units`, docs/porting/theme-trimming.md), over the type models of
the dependencies that the build script of the crate hands to the test: the template of a
`ComboBox` brings the units of its popup, its items and its scroll bars.

### 16.2 The two modes

| | Full (default features) | By use (`--no-default-features --features desktop`) |
| --- | --- | --- |
| Tables of types | on: every class found by name | off: the classes registered by their entries, or created by the framework |
| An entry | returns the ID (the class is known already) | registers the class and its units, returns the ID |
| `ferro_type_id("Button")` | finds it | finds it once its entry was called |
| Theme of `ferro_app_run` | the whole Fluent theme | the ambient units and the units of the registered classes |
| A static program keeps | every class | the classes it registers and what they use |

In the by-use mode a program calls the entries of the classes it uses **before `ferro_app_run`**,
which constructs the theme from the units registered so far. An entry called later registers its
class, but the theme does not grow: its control theme is missing. A class that is not registered
is not found (`FERRO_NOT_FOUND`, with a message that names the entries). Generated bindings do it
for the program: the Osprey bindings of a selection declare the entries of the classes it names
and call them in `registerTypes()`, which `run` calls before the main loop (docs/osprey.md); the
full bindings register nothing. `samples/CApi/hello_world.c` and `gauge.c` call them in `main`.

A library that sets its platform up itself, without the feature `desktop`, has the units with the feature `theme-units`: the program
calls the entries of its classes, then `ferroui_capi::register_theme_units()` once, and a Fluent theme made after that, by its type or its
URI, applies those units. The library of FerroUI.DotNet is one (docs/dotnet-build-configuration.md).

A class written in another language (section 15) needs no entry: its registration registers it,
and its default constructor is registered beside its type, so it is created in both modes.

### 16.3 What it saves

macOS (arm64), release, the C samples linked statically against `libferroui_capi.a` with
`-Wl,-dead_strip` and stripped; the start-up is the wall time of 15 interleaved runs that close the
window 200 ms after the start callback, less those 200 ms (a loaded machine: compare the columns,
not the absolute numbers):

| Program | Full | By use | Rust hello world |
| --- | ---: | ---: | ---: |
| `hello_world.c` (Window, StackPanel, TextBlock, Button) | 36.97 MB | 20.12 MB | 16.7 to 20.4 MB |
| `gauge.c` (Window, StackPanel, a class written in C) | 36.99 MB | 20.17 MB | |
| a window alone (`ferro_type_window()`) | | 19.99 MB | |
| start-up of `hello_world.c`, median | 238 ms | 235 ms | |
| start-up of `gauge.c`, median | 234 ms | 233 ms | |

What one entry keeps beyond a window (the same link): `Button` and `TextBlock` nothing (a text block
has no control theme, and the closure of the ambient units already keeps the one of a button), `ListBox` 2.03 MB,
`TreeView` 2.12 MB, `TextBox` 2.70 MB, `ComboBox` 2.89 MB, `CalendarDatePicker` 3.23 MB.

By crate (`scripts/capi/size_by_crate.py` over the link map, MB of symbols):

| Crate | Full | By use |
| --- | ---: | ---: |
| ferroui_base | 14.77 | 8.01 |
| ferroui_controls | 6.13 | 1.64 |
| native (Skia, HarfBuzz, codecs) | 4.60 | 4.60 |
| core | 3.78 | 1.77 |
| ferroui_themes_fluent | 2.06 | 0.38 |
| total | 34.89 | 18.97 |

A dynamic library exports every entry, so it keeps every class whatever the program calls: the
by-use mode pays off where the program is linked statically, or with a library built for one
application with the exports of its selection only (#977). The workflow `Performance` measures
the C samples in both modes, statically and dynamically, against a baseline (`capi`,
docs/binary-size.md, section 3.7); the flags of each toolchain for a static link are in
docs/c-abi-languages.md, section 7.

## 17. A library for one application

A dynamic library exports every entry and every call, so it keeps every class (section 16.3). An
application that ships a dynamic library (every language that loads one: Python, C#, Java, Dart,
Osprey) ships one built for it instead: `scripts/capi/app_library.py` reads the manifest of the
application, the `ferroui.json` its bindings are generated from, and writes the inputs of that
library and, on macOS, builds it.

```sh
python3 scripts/capi/app_library.py app/ferroui.json --out app/ferroui-library --build
```

The manifest names the classes (`classes`) and, optionally, the groups of calls the application uses
(`abi`: any of `frames`, `signals`, `controls`, which it has when it leaves `abi` out, and the
groups a manifest has only when it names them, so that a call added to the ABI does not grow the
library of an application that does not use it: `operations` (section 21), `services` (section 22),
`collections` (section 23), `theming` (section 24), `system` (section 25), `diagnostics` (section
26), `images` (section 32), `drawing` (section 33), `input` (section 34), `accessibility` (section
35), `animations`, `transitions` and `composition-animations` (section 36), `headless` (section 37),
`app-name` (`ferro_app_set_name`, section 5), `native-menus` (the items of a native menu in
`ferro_add_child`, section 4, which a manifest that names a menu class has without naming it); the
core calls are always there). Each of the later groups is also an area: a feature of `ferroui-capi`
of the same name, all of them but `headless` in the feature `areas`, which is on by default
(`headless`, which brings the headless platform and its renderer, is a default feature of its own);
a library built by use names the areas it needs, so that a program that does not use one links
nothing of it. It can also list the generated functions it calls (`functions`: then the library is
`ferroui-capi-app` with the generated areas of those functions and no other, and exactly those
functions are exported; docs/c-abi-generator.md, section 7). The generator writes:

| File | For | What |
| --- | --- | --- |
| `exports.txt` | macOS (ld64) | the exported symbols list: `-Wl,-exported_symbols_list,exports.txt` |
| `exports.map` | Linux and other ELF systems | the version script: `-Wl,--version-script=exports.map` |
| `ferroui_capi.def` | Windows | the module definition: `/DEF:ferroui_capi.def` |
| `ferroui_app.h` | C and C++ | `ferro_app_register_types()` (the entries of the classes), `FERRO_APP_SELECTION_FINGERPRINT`, `ferro_app_check()` |
| `selection.json` | the build | the classes, their entries, the theme units they keep, the exports, the fingerprint, the Cargo features and the commands for each platform |

The library is the crate built by use (`--no-default-features --features desktop`, section 16) as
a static library, with `FERROUI_CAPI_SELECTION` set to the fingerprint of the selection; the
shared library is linked from it with the exports of the selection and dead stripping, each
export also named as an undefined symbol so that the linker loads what defines it. The linker
then keeps the classes of the selection, the theme units they root, and the calls; the other
classes, their markup metadata and their theme units go.

**Checked against the bindings.** `ferro_selection_fingerprint()` returns the fingerprint the
library was built for, `0` for the full and the by-use builds of the crate. The fingerprint is a
hash of the fingerprint of the API model, the classes of the manifest and its groups of calls
(`scripts/ferroui_selection.py`, which the generators of the library and of the bindings share).
A binding accepts a library whose value is `0` or its own: the Osprey runtime checks it in
`checkApi()` (`selectionFingerprint()` of the generated `abi.osp`), and a C program calls
`ferro_app_check()` of `ferroui_app.h`. A library built for another manifest is an error at start
with both values, not a class missing later.

What it saves (macOS arm64, release, stripped; the full library 36.41 MB):

| Program (its manifest) | Classes | Library for it | Program |
| --- | --- | ---: | ---: |
| `hello_world.c` (`samples/CApi/hello_world.ferroui.json`) | Window, StackPanel, TextBlock, Button | 19.83 MB | 0.04 MB |
| `gauge.c` (`gauge.ferroui.json`, calls: `controls`) | Window, StackPanel, a class written in C | 19.77 MB | 0.04 MB |
| Osprey `hello_world`, `hello_world_view` | Window, StackPanel, TextBlock, Button | 19.83 MB | 0.10 MB |
| Osprey `counter`, `counter_view` | with a TextBox | 22.46 MB | 0.12 MB |
| Osprey `temperature_signals`, `temperature_view` | with a TextBox | 22.46 MB | 0.12 MB |
| Osprey `gauge_control` | Window, StackPanel, a class written in Osprey | 19.83 MB | 0.12 MB |
| Osprey `benchmark` | Border, StackPanel, TextBlock, Button | 19.78 MB | 0.12 MB |

Every sample runs against the library of its manifest and against the full library (which
returns `0`); the Osprey `hello_world` against the library of a manifest with one class more stops
in `checkApi()` with both fingerprints. Start-up, the same program with the full and with its own
library (the wall time of 11 interleaved runs that close the window 200 ms after the start
callback, less those 200 ms; the machine was heavily loaded, load 45 to 65, so only a large
difference would show): Osprey `hello_world` 236.7 against 236.6 ms, Osprey `counter` 239.6
against 221.2 ms, `hello_world.c` 231.9 against 217.1 ms, `gauge.c` 229.0 against 234.9 ms (the
medians; the minimums 200 to 216 ms for all). The groups of calls matter little (`gauge.c` with
the controls group alone is 0.06 MB smaller than with all three): the classes and the theme are
what a library keeps.

**Optional groups.** The opt-in areas (section 17.1; the hand-written parts of #2081 among them,
`values`, section 27) are groups a manifest has only when it names them under `abi`: a manifest
without `abi` keeps the groups it had before (`frames`, `signals`, `controls`) and its fingerprint, and the library for it is the same size as
before those parts. Each optional group is compiled by a Cargo feature of `ferroui-capi` (the
`features` of its area, section 17.1), which the generator turns on only for a manifest that names
the group; the full library has them all (its default features). A binding resolves the calls of
an optional group on their first use, so it loads a library without them, and a call there fails
with `FERRO_NOT_SUPPORTED` naming the group (the Python bindings: `set_values`, `get_values`).

**A manifest from the sources.** `scripts/capi/collect_manifest.py` reads the C, C++ and Osprey
sources of an application and writes its manifest: the classes, properties and events they name
and the groups of calls they use. With `--check` it fails when a manifest leaves out something
the sources use, which is how a manifest written by hand stays right.

```sh
python3 scripts/capi/collect_manifest.py app/src --out app/ferroui.json
python3 scripts/capi/collect_manifest.py app/src --check app/ferroui.json
```

It is conservative: a token that can be a name counts, so a word that happens to match keeps a
class the program does not use (size, nothing else). A name the program builds at run time is
not found and goes in the manifest by hand.

**Properties and events.** A manifest can list `properties` and `events`. They narrow the
generated bindings, to what the application calls. They do not change the library: its IDs are
the positions of the names of the model, and all of those names together are about 37 kB (the
text and the pointers of 1,042 properties and 96 events, 0.19 % of the 19.83 MB of the hello
world library), so they stay, and the lists are not part of the fingerprint. One library serves
the bindings of a manifest with or without them. The code of a class's properties is kept by the
class, which is what the `classes` of the manifest select.

How to ship the library in each language is docs/c-abi-languages.md, section 8.

### 17.1 Areas

The calls beyond the core form areas an application selects, the groups of
`scripts/ferroui_selection.py`, which the API model carries as `areas`, each with its name, the
prefixes of its calls, its crate, the Cargo features of `ferroui-capi` it needs (`features`), its
pay-for-use budget and whether it is a default area (`default`). The default areas (`frames`,
`signals`, `controls`; `DEFAULT_GROUPS`) are the groups of a manifest without `abi` and are
compiled in the core crate without features. Every later area is opt-in (`default: false`) and
behind its features: `operations`, `services`, `collections`, `theming`, `system`, `diagnostics`
(#2073-#2079), and the hand-written parts of #2081: `values` (feature `values`), `api`
(`api-table`), `lifetimes` (`lifetimes`), `assets` (`assets`), `host` (`host-frames`) and
`compiled` (`compiled-markup`), and the areas of #2069 and the parts after it (`images` and the
later ones, each behind the feature of its name). An area behind features (also an area the
generator adds in a crate of its own, `ferroui-capi-<area>`, an optional dependency of `ferroui-capi`, #2107, #2118)
is compiled only when they are on: the library of a manifest is built with the features of the
areas it names (`app_library.py`, `selection.json`), and with no others, so an application that
does not select an area does not compile it. The full library has every area (the feature
`areas`, one of its default features, and the features `headless` and `capture`, default features of
their own because they need a renderer).

An area may have no calls of its own (`"calls": false`) and change what existing calls do instead:
`native-menus` (section 4), which a manifest also gets by naming one of its classes, and `capture`
(section 37.11), which names the calls of another area it extends (`extends`:
`ferro_window_capture_png` of `headless`). A manifest that names such an area exports the calls it
extends, and their entries of the function table (section 28) are compiled with the feature of either
area.

### 17.2 The size and dependency gate

A C application pays only for what it uses: what the ABI gains must not grow a library or a
program that does not use it (#2119). The gate has two parts.

**Sizes, on macOS** (`scripts/capi/size_report.py`, the workflow `Performance` with `capi` and a
`baseline`; `capi_growth` names the manifests and samples that use the change). Each case is
measured for the ref and the baseline, with the release and the dist profile.

A binary is measured by the bytes of its sections (`section_bytes`: on Mach-O the sections of
every segment, `__TEXT`, `__DATA_CONST`, `__DATA`; on ELF the allocated sections), not by its file
size. The segments of a Mach-O file on arm64 are padded to pages of 16 KiB, so the file size moves
in whole pages: a few bytes that cross a page boundary showed as 16 KiB of growth (the `frames`
row of main measured +83,840 or +67,344 bytes of file for the same 58,520 bytes of sections,
depending on where the core ended in its last page), and growth inside the slack of a page showed
as none. The file size of every binary stays in the report, beside the change of the sections
(`file +16,384`), as information.

| Case | What | Rule |
| --- | --- | --- |
| the per-application libraries | the libraries of the manifests `hello_world`, `gauge`, Osprey `counter` and `temperature_signals`, stripped | +0 bytes of sections, unless the manifest uses the change |
| the static C programs | `hello_world.c` and `gauge.c` linked statically against the by-use library with dead stripping | +0 bytes of sections, unless the sample uses the change |
| the full library | `libferroui_capi.dylib` with the default features, stripped, and the static `hello_world.c` of the full mode by crate (`size_by_crate.py`) | growth reported |
| the by-use library | `libferroui_capi.dylib` with `--no-default-features --features desktop`, stripped | growth reported |
| pay for use | the hello world classes with the core calls alone, and with one area added: the growth each area adds; an area behind features is linked from a by-use archive built with exactly its features, the core row from the plain one | the growth of the bytes of the sections within the budget of the area in the model (`areas[].budget_bytes`, the growth measured when the area was first gated + 10 %, rounded up to 4 KiB; reported while it has none) |
| the root check | the exported `ferro_` symbols of each per-application library (`nm`) against the export list of its selection, and its link map against the selection | equal, and no call of an unselected area linked |

`size_report.py --compare <ref> <baseline> --gate --allow-growth <names>` holds the ref to these
rules and exits with 1 when one fails; the comparison job of the workflow fails with it.

**Without a build** (`scripts/capi/size_gate.py`, the required job `C ABI size and dependency
gate` of `capi.yml`):

- `roots`: a generated Rust file of the C ABI crates (`@generated` in its first line) has no
  `#[used]`, no `#[link_section]`, no registration (`inventory`, `linkme`, constructors) and no
  static table of functions: anything that names every generated function keeps all of them;
- `optional`: every area crate (`ferroui-capi-<area>`, or `areas[].crate` of the model) is an
  optional dependency of `ferroui-capi`, and every feature an area names is a feature of
  `ferroui-capi`;
- `deps`: `cargo tree -p ferroui-capi --target all -e normal` for each feature set of
  `scripts/capi/allowed-dependencies.json` (`by-use`: `--no-default-features --features desktop`,
  the feature set of every sample manifest; `headless`: `--no-default-features`) lists exactly the
  allowed crates. A change of the list states its reason in the pull request.

The rules for a change of the C ABI are in CONTRIBUTING.md ("C ABI: pay only for what you use").

## 18. Markup through the ABI

A library built with the feature `markup` loads XAML at run time with the run-time loader of the
framework (`ferroui-markup-xaml-loader`), so a binding can describe a screen as markup and keep
the calls of the ABI for what changes:

| Function | What it does |
| --- | --- |
| `ferro_markup_load(text, length)` | loads the text as XAML and returns the handle of its root object, with one reference counted; `0` and `FERRO_INVALID_VALUE` for markup that does not load, with the message of the loader (its line and position) as the last error |
| `ferro_markup_find(root, name, length)` | the handle of the element named `name` (`x:Name` or `Name`) in the name scope of `root`, with one reference counted; `FERRO_NOT_FOUND` when no element has the name, `FERRO_TYPE_MISMATCH` when `root` was not loaded from markup |

Both are UI thread only, and both are in every library: without the feature they return
`FERRO_NOT_SUPPORTED` (as `ferro_app_run` does without the desktop platform), so a binding is the
same for every build. The feature is off by default: the loader brings the XAML compiler of the
framework, which a library of controls built with calls does not need. A type named in markup is
found as `ferro_type_id` finds it: every type with `type-tables`, and in the by-use mode (section
16) the classes the library has.

```c
const char *xaml =
    "<StackPanel xmlns=\"https://github.com/ferroui\" "
    "xmlns:x=\"http://schemas.microsoft.com/winfx/2006/xaml\">"
    "<TextBlock x:Name=\"Title\" Text=\"Hello\" /></StackPanel>";
FerroHandle root = ferro_markup_load(xaml, -1);
FerroHandle title = ferro_markup_find(root, "Title", -1);
ferro_set_str(title, ferro_property_id("Text", -1), "Hello from C", -1);
```

The generated bindings have it as `load_markup` and `find` (Python), `loadMarkup` and `find`
(Swift, Zig). The Rust tests are `src/FerroUI.CApi/tests/markup_tests.rs`; the binding tests of
Python, Swift and Zig run it when `FERROUI_MARKUP=1` and the library has the feature.

**To measure (validation of #1490).** The size of the library with and without `markup` (the
loader and the XAML compiler), the time of a load of a screen of the samples against the same
screen built with calls, and the call overhead of the new bindings against C (section 8):
`ctypes` costs microseconds a call, so a Python program builds a screen from markup or from frames
(section 12) rather than with a call per property.

## 19. The host-driven mode and views in windows of a host

`ferro_app_run` owns the loop of its thread until the application ends. A host that already owns
that loop (a Flutter application, a native application that embeds views of FerroUI, a game loop)
cannot call it. The host-driven mode sets the framework up without a loop, lets the host drive the
loop of the UI thread from its own, and shows content in views placed in the host's windows
(#1490).

### 19.1 The loop

| Function | What it does |
| --- | --- |
| `ferro_app_init_hosted(flags)` | makes the calling thread the UI thread and sets the platform of the operating system up as `ferro_app_run` does (with the Fluent theme), but runs no loop and returns; once per process, and not with `ferro_app_run` (`FERRO_INVALID_STATE`) |
| `ferro_app_pump(timeout_ms)` | runs what is ready on the UI thread: posted work, due timers, layout and rendering, events of the platform; waits at most `timeout_ms` for events when the platform's loop is one of the framework's own; not reentrant |
| `ferro_app_next_wake()` | the milliseconds until the thread needs a pump: `0` when work is ready, the time to the next timer, `FERRO_WAKE_NONE` when nothing is scheduled |
| `ferro_app_set_wake(wake, token)` | `wake(token)` (a `FerroWakeFn`, which returns nothing) is called on any thread when the UI thread has new work or a new timer while nothing was ready (`ferro_app_next_wake` was not `0`); a host sets it before it pumps (work that arrived earlier called no callback) and pumps until `ferro_app_next_wake` is not `0` before it waits, as below. It must not call the library, only schedule a pump on the host's loop; `NULL` removes it |
| `ferro_app_wait_handle()` | a file descriptor that becomes readable when the platform has events (Linux without `FERRO_HOSTED_GLIB`), or `FERRO_NOT_SUPPORTED` |
| `ferro_app_loop_kind()` | `FERRO_LOOP_SYSTEM` when the host's loop of the system delivers the events of the platform, `FERRO_LOOP_PUMPED` when they come only through `ferro_app_pump` |

All of them are UI thread only. The dispatcher of the UI thread becomes a hosted dispatcher
(`HostedDispatcherImpl` of `ferroui-base`) that wraps the loop the platform installed and passes
every call on, so the platform works as under its own loop; it adds the wake callback, the next
wake time and the pump. A platform whose loop a host can run one step at a time implements
`IHostPumpedDispatcherImpl` (`pump(timeout_ms)`, `wait_handle()`).

What each platform needs from the host:

| Platform | Loop | What the host does |
| --- | --- | --- |
| macOS, iOS | the run loop of the main thread (`FERRO_LOOP_SYSTEM`) | runs `NSApplication` or `UIApplication` as usual, on the main thread, which is the UI thread; the signal and the timers of the platform are sources of that run loop and the display link drives rendering. The platform does not install its application delegate, its menu or its process name. A pump is optional. On iOS the library is built with the feature `ios` (section 30) |
| the browser | the event loop of the page (`FERRO_LOOP_SYSTEM`) | nothing: the page runs its event loop and the animation frames; the library is the WebAssembly module of the page built with the feature `browser` (section 30) |
| Windows | the message queue of the thread (`FERRO_LOOP_SYSTEM`) | runs its message loop (`GetMessage`, `DispatchMessage`) on the UI thread; the signal and the timer of the platform are messages of its message window. A host without a message loop pumps: `ferro_app_pump` takes the messages of the thread, and gives `WM_QUIT` back to the host |
| Linux, `FERRO_HOSTED_GLIB` | the main context of GLib (`FERRO_LOOP_SYSTEM`) | runs the GLib main loop (GTK, the runner of a Flutter application); the connection to the X server is a source of it |
| Linux | the loop of the X11 platform (`FERRO_LOOP_PUMPED`) | pumps when woken, when its timer for `ferro_app_next_wake` is due, and when `ferro_app_wait_handle` (the event poll of the connection and of the wake-up pipe) is readable |
| Android | the main looper (`FERRO_LOOP_SYSTEM`) | nothing: the activity runs the looper. The library is the native library of the application with the feature `android`; the application class of `ferroui-android` (`FerroApplication`, named in the manifest with the meta-data `org.ferroui.android.library`) loads it and sets the platform up, and the host then calls `ferro_app_init_hosted` on the main thread |
| no platform (a build without `desktop`) | the managed loop of the framework (`FERRO_LOOP_PUMPED`) | pumps; posted work, timers and frames work, views do not |

A host that pumps does it the same way on every platform:

```c
static void pump_now(void);

static void wake(int64_t token) { post_to_my_loop(pump_now); }   /* any thread */

static void pump_now(void) {                                      /* the UI thread */
    ferro_app_pump(0);
    int64_t next = ferro_app_next_wake();
    if (next == 0) post_to_my_loop(pump_now);
    else if (next != FERRO_WAKE_NONE) start_my_timer(next, pump_now);
}

/* At start, on the UI thread: */
ferro_app_init_hosted(0);
ferro_app_set_wake(wake, 0);
pump_now();
```

The Wayland platform's loop (the managed loop, or GLib) can be pumped the same way, but it has no
views in windows of a host (Wayland has no embedding of another client's surface), and
`ferro_app_init_hosted` sets up X11 on Linux: under a Wayland session the views use XWayland.

### 19.2 Views in windows of a host

| Function | What it does |
| --- | --- |
| `ferro_view_create(parent, kind)` | a view for content of the framework, placed in `parent`; returns the handle of its root (a root with one control, its property `Content`), with one reference counted |
| `ferro_view_native_handle(view, &handle)` | the native view: an `NSView *`, an `HWND`, an X11 window, or the handle of the Android view |
| `ferro_view_set_bounds(view, x, y, width, height)` | places the view in its parent, in the units of the parent (points of AppKit, from the bottom-left corner unless the parent is flipped; pixels of the client area on Windows and X11); the content is laid out for the size. On Android the parent lays the view out |
| `ferro_view_close(view)` | takes the view out of its parent, stops its rendering and releases what the library held; the handle stays valid until it is released |

| `kind` | `parent` | The view |
| --- | --- | --- |
| `FERRO_VIEW_DETACHED` | `NULL` | not placed: the host places the native view (a platform view of Flutter on macOS) |
| `FERRO_VIEW_NSVIEW` | `NSView *` (macOS) | the embeddable top level of the platform, added as a subview |
| `FERRO_VIEW_HWND` | `HWND` (Windows) | the embedded window of the Windows platform, made a child window of the parent |
| `FERRO_VIEW_X11` | X11 `Window` (Linux) | an XEmbed plug, embedded in the parent and mapped |
| `FERRO_VIEW_ANDROID` | the handle of a `FerroView` (`getNativeHandle()`) | the root of that view, which the host created |
| `FERRO_VIEW_UIVIEW` | `UIView *` (iOS) | the view of the platform (`FerroView` of `ferroui-ios`), added as a subview; `ferro_view_set_bounds` sets its frame in points |
| `FERRO_VIEW_BROWSER` | the NUL-terminated ID of an element of the page | a view over the element (`FerroView` of `ferroui-browser`); the page lays the element out |

The views reuse the embedding the platforms have: the embeddable top level of macOS and Windows
(`create_embeddable_top_level`), the XEmbed plug of X11 (`XEmbedPlug`), the `FerroView` of
Android. A view is a native view of the system, so input reaches it from the system as it does any
native view, and it renders on the GPU as a window does. A kind of another platform, or a build
without a platform, gives `FERRO_NOT_SUPPORTED`.

### 19.3 Flutter

`samples/CApi/flutter/` is a Flutter application with a view of FerroUI; its README has the steps
of each platform. The generated Dart bindings (section 12) have the mode as `FerroHost` (`init`,
which also pumps from the event loop of the isolate through a `NativeCallable.listener` wake
callback and a `Timer` for the next wake, `pump`, `loopKind`, `shutdown`) and `HostView`
(`create`, `nativeHandle`, `setBounds`, `setContent`, `closeView`).

- Dart calls the library on the platform thread, which is the UI thread: Flutter runs Dart there
  when its platform and UI threads are merged.
- macOS and Android show the view as a platform view (on Android in hybrid composition, since the
  `FerroView` draws into a `SurfaceView`). Flutter has no platform views on Windows and Linux: the
  view is a child window of the window of the Flutter view (an `HWND`, an X11 window the runner
  gives over a channel), placed over a placeholder widget after every layout, and drawn above the
  Flutter content in its rectangle.
- On Linux the sample passes `FERRO_HOSTED_GLIB`: the GTK runner runs the main context of GLib.

### 19.4 Tests

`src/FerroUI.CApi/tests/hosted_tests.rs` (without the desktop platform, on the managed loop): the
mode is set up once and on the UI thread; work posted from another thread calls the wake callback
on that thread, is the next wake, and runs in a pump; a removed callback is not called; a timer is
the next wake and a pump waits for it; an idle pump returns by its timeout; a pump inside a pump is
refused; the view functions check their arguments. `ferroui-base` tests the managed loop's pump
(`platform/managed_dispatcher_impl.rs`) and the hosted dispatcher over it
(`threading/hosted_dispatcher_impl.rs`): a signal from another thread wakes the host, a timer is
the next wake, background processing runs in the next pump.

**To validate.** The views on each platform (macOS, Windows, Linux X11 and XWayland, Android), with
their sizing and input; the Flutter sample on each; the pump of the X11 loop and of the Windows
message queue from a host without a loop of its own; the cost of a pump against the loop of the
platform.

## 20. The quality guard

The C ABI does not lose quality: every pull request that changes the ABI, the header, the API
model, the bindings or their generators runs the job `C ABI quality guard` of `capi.yml`, which
needs no build and is required. Its checks are scripts of the standard library of Python, run the
same way locally:

```sh
python3 scripts/release/capi_abi_check.py --git origin/main   # compatibility
python3 scripts/release/capi_conventions.py                   # conventions and the hand-written core
python3 scripts/release/capi_conventions.py --list            # every finding, the baseline included
python3 -m unittest discover -s scripts/release -p 'test_capi_*.py'
```

### 20.1 Compatibility

`capi_abi_check.py` compares every header of the C ABI with main's: `ferroui.h` and the headers
of the generated areas (`src/FerroUI.CApi*/include/*.h`) on either side, their declarations taken
as one namespace. Every declaration of main's headers (a function, a constant, a callback type,
a structure with its fields in order) must be in the new ones unchanged, apart from the names of
parameters. A header that is new is all additions; a declaration that moves from one header to
another is no change; the version is the one of `ferroui.h`. One structure grows: the function
table `FerroApi` (section 28) starts with its size, and a program reads only the fields of its own
header, so fields appended after all the others are additions (a new call of the ABI adds one).
A field of it that is removed, changed, reordered or inserted before the end is a break, and any
other structure that gains a field is one too.

- A removal or a change needs `FERRO_ABI_VERSION` raised by exactly one
  (docs/release-components.md, section 1.4).
- Additions keep the version: a raise without a break fails, as a break without a raise does.
- A statement of either header that the checker cannot read as a declaration fails, so a new
  kind of declaration is compared, not skipped.

### 20.2 Conventions

`capi_conventions.py` lints every declaration of `ferroui.h`, of the headers of the generated
areas (`src/FerroUI.CApi.<Area>/include/*.h`), and every function of the API model
(`abi.functions`, and the entries a generator marks `"generated": true`). Hand-written and
generated functions are held to the same rules:

| Rule | What it asks |
| --- | --- |
| `doc` | a documentation comment on every function and callback type |
| `threading` | the comment says `UI thread only.` or `Any thread.` |
| `ownership` | a returned handle is `reference counted` (the caller releases it) or `borrowed`; a returned pointer says who owns it and until when |
| `status` | the function returns `FerroStatus`, or its comment says what a failure returns (a negative status, `0` or `NULL` on a failure, recorded, an error code) or that it never fails |
| `string-length` | a string or a block of bytes is followed by its length, an `int64_t` |
| `out-last` | out-parameters (a pointer written through; a buffer of the caller of any element type, with its capacity or length right after its pointer: `float *buffer, int64_t capacity`) come after every other parameter |
| `callback-user-data` | the first parameter of a callback type is a `void *` or an `int64_t` token or tag |
| `naming` | `ferro_<area>_<verb>` in lower case, `Ferro<Name>` types, `Ferro<Name>Fn` callback types, `FERRO_<NAME>` constants |

The baseline, `bindings/model/conventions-baseline.json`, lists the findings that are on purpose,
each with its reason: the single-word verbs of layer 1 (`ferro_create`, `ferro_retain`,
`ferro_subscribe`, ...), named before the scheme and called by every binding, and the
NUL-terminated fallback of `ferro_get_cstr_or`. The list only shrinks: an entry that finds nothing
any more fails the check, and so does an entry without a reason. A new function meets every rule.

### 20.3 The hand-written core

`bindings/model/hand-written.json` lists the functions, types and constants written by hand. A
generator (#2107) never emits, shadows or changes them, and generated code may call them. The
check fails when:

- a Rust file of the C ABI crates (`src/FerroUI.CApi*`) whose first line says `@generated` (as
  `api_types.rs` and `api_ids.rs` do) declares a name of the core, or the model marks an entry of
  it generated;
- a name of the core is not in the header, or is defined in no hand-written file;
- a declaration of a header is neither in the core nor generated. A pull request that adds a
  hand-written function, type or constant adds its name to the core, also one of an area crate
  that a generated area header declares (what a generated header alone declares, the constants
  of its enumerations, is generated);
- the ABI version of the model is not the header's.

**For the other C ABI stacks.** The parts of #2081 add each new hand-written name to
`hand-written.json`, write comments that meet the rules (every new function says its thread and,
when it does not return `FerroStatus`, its failure), and keep `FERRO_ABI_VERSION` unless main's
declarations change. The generator of #2107 writes its Rust files with `@generated` in their
first line and marks its model entries `"generated": true`, and its output passes the same lint.

### 20.4 The coverage gate

The job `C ABI coverage gate` of `capi.yml` runs alongside `C ABI quality guard` and `C ABI size
and dependency gate` on the same pull requests (#2103). Coverage is measured on the full library
while the size and dependency gate (section 17.2) verifies that unused areas cost +0 bytes for
applications that do not select them.

```sh
python3 scripts/capi/coverage_gate.py --check-stale \
    --markdown-out target/capi-coverage.md \
    --json-out target/capi-coverage.json
python3 -m unittest discover -s scripts/capi -p 'test_*.py'
```

The gate checks three things and publishes the per-crate Markdown and JSON report as the CI
artifact `capi-coverage-report`:

1. **Staleness:** the generated area crates, headers and ID tables (`ferroui-capi-gen extract
   --check`), the API model (`scripts/generate_api_model.py --check`), the function table
   (`scripts/capi/generate_api_table.py --check`) and all eight language bindings
   (`scripts/generate_*_bindings.py --check`) are up to date.
2. **100 % accounting of the public API:** every public item across all 159 public crates has
   either a C path (`generated` or `covered`), an intrinsic C-boundary exclusion with a non-empty
   reason (`excluded`), or a documented exclusion with a concrete reason in
   `bindings/model/exclusions.json` (`crates`, `rules`, or `items`).
3. **Only-shrinking exclusions:** every entry in `bindings/model/exclusions.json` carries a
   non-empty reason; stale entries matching zero items fail, and category rules are ratcheted at
   `max_items` so new uncovered public API cannot enter without either a C path or an explicit
   exclusion with a reason.

Summary across the four coverage waves (#2099 to #2102):

| Milestone | Public items | Generated | Covered | Intrinsic excluded | Documented exclusions | Raw C-path reach | Exportable surface |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Before Wave 1 (`#2095`) | 69,367 | 0 | 5,472 | 3,430 | — | 8.3 % | — |
| Wave 1: `base` + `controls` (`#2099`) | 72,628 | 17,441 | 5,769 | 5,361 | — | 34.5 % | — |
| Wave 2: 33 control crates (`#2100`) | 72,628 | 25,808 | 5,769 | 5,361 | — | 47.0 % | — |
| Wave 3: 49 framework crates (`#2101`) | 72,628 | 32,671 | 5,769 | 5,361 | — | 57.2 % | — |
| Wave 4: 64 platform and backend crates (`#2102`, `#2103`) | 72,628 | 42,434 | 5,769 | 5,361 | 19,064 | 71.7 % | 100.0 % |

## 21. Asynchronous operations

Every call of the ABI whose result comes later (a picker, a read of the clipboard, a launch, a
permission request) follows one pattern (#2073): it returns a positive **operation ID** at once, or
a negative status when the work cannot start, and the result is read from the operation once it
has ended. The calls are the area `operations` of the ABI: a group of calls a manifest names
(section 17) and a feature of `ferroui-capi`, on by default, which a library built by use names
(`--features desktop,operations`).

```c
typedef int64_t (*FerroCompletionFn)(int64_t token, int64_t operation, FerroStatus status);
typedef int64_t (*FerroCompletionDataFn)(void *user_data, int64_t operation, FerroStatus status);
typedef int64_t (*FerroProgressFn)(int64_t token, int64_t operation, double progress);
```

| Function | What it does |
| --- | --- |
| `ferro_operation_status(op)` | `FERRO_PENDING` (`1`) while it runs, then `FERRO_OK`, `FERRO_CANCELED` or the status it failed with |
| `ferro_operation_on_complete(op, fn, token)` | `fn(token, op, status)` once, on the UI thread, when it ends |
| `ferro_operation_on_complete_data(op, fn, user_data, release)` | the same with a `void *`, released after the call (or when dropped) |
| `ferro_operation_on_progress(op, fn, token)`, `ferro_operation_progress(op)` | the progress in `0..=1` where the work reports one (NaN when it does not) |
| `ferro_operation_cancel(op)` | stops the work; it ends with `FERRO_CANCELED` (`FERRO_INVALID_STATE` once it has ended) |
| `ferro_operation_error(op)` | the message of the failure, owned by the operation; never `NULL` |
| `ferro_operation_value(op)` | the integer result: a flag, a count, a state (the starting call says which) |
| `ferro_operation_count(op)` | the number of items of the result |
| `ferro_operation_str`, `ferro_operation_cstr(op, index)` | a text item, into a buffer as `ferro_get_str` writes it, or NUL-terminated and owned by the operation |
| `ferro_operation_bytes(op, index, &data, &length)` | an item lent as bytes, valid until the release, with no copy |
| `ferro_operation_release(op)` | frees the operation and its result; before the end it cancels the work, and the callback is not called |

**The rules.**

- **One completion, from the dispatcher.** The completion callback is called once, on the UI
  thread, from the dispatcher: never inside a call of the ABI that the caller made. A callback
  attached to an operation that has ended is called from the next round of the dispatcher, so
  attaching it right after the start is never too late. A second callback replaces the first
  (whose user data is then released). The callback may release the operation.
- **Polling** works as well: a loop the host drives, or a timer, reads `ferro_operation_status`
  until it is not `FERRO_PENDING`. The failure of an operation is its status, not the error of the
  thread: `ferro_last_error_code` is set only when the call itself fails (an ID that is not an
  operation, the wrong thread).
- **The caller owns the ID.** An operation is never freed behind the caller's back: its status
  and result stay readable until `ferro_operation_release`, and text and bytes read from it stay
  valid until then (no later call overwrites them). A release before the end cancels the work.
- **Cancellation** drops the work of the framework (a dialog of the platform closes where the
  platform can close it) and ends the operation with `FERRO_CANCELED`, which the completion
  callback receives. A picker the user closes without a choice also ends with `FERRO_CANCELED`.
- **Threads.** Operations belong to the UI thread, as the work they stand for: it runs as a task
  of the dispatcher of the UI thread. Another thread posts to the UI thread first (`ferro_post`).
- **Operations of the caller.** `ferro_operation_new()` makes an operation that the caller
  completes itself: `ferro_operation_set_value`, `ferro_operation_add_str`,
  `ferro_operation_add_bytes` and `ferro_operation_set_progress` while it runs, then
  `ferro_operation_complete(op, status, message, length)`. Work of the host (a custom control, a
  task of the language) is handed to other code in the same pattern, and a binding can test its
  wrapper of the pattern without a platform.

```c
static int64_t on_picked(int64_t token, int64_t operation, FerroStatus status) {
    if (status == FERRO_OK) {
        for (int64_t i = 0; i < ferro_operation_count(operation); i++) {
            printf("%s\n", ferro_operation_cstr(operation, i));
        }
    } else if (status != FERRO_CANCELED) {
        fprintf(stderr, "failed: %s\n", ferro_operation_error(operation));
    }
    ferro_operation_release(operation);
    return 0;
}

int64_t operation = /* an asynchronous call */;
if (operation > 0) {
    ferro_operation_on_complete(operation, on_picked, 0);
}
```

A language with futures or promises wraps the pattern once: the start call makes the future, the
completion callback resolves it, and the drop of the future releases the operation. A language
without closures (Osprey) dispatches on the token, or polls.

**Tests.** `src/FerroUI.CApi/tests/operation_tests.rs`: an operation of the caller with a result
of text, bytes and an integer; the callback once and from the dispatcher; a callback attached after
the end; cancellation; a release before the end (no callback, its user data released); a callback
that releases its operation; progress; work of the framework that succeeds, fails and is canceled
(its future dropped); the UI thread rule. `samples/CApi/abi_test.c` tests the same from C.

## 22. Platform services

The services of the platform (#2072) are the framework's: the clipboard, the storage provider and
the launcher of the window (the top level) of an element, drag and drop, and
`AppNotificationManager`. What the platform answers later is an asynchronous operation (section 21).
They are the area `services` (a group of calls and a feature, on by default; it needs `operations`).
The arguments and the thread are checked at once: an element that is not in a window gives
`FERRO_INVALID_STATE` before anything starts. A service the platform does not have ends its
operation with `FERRO_NOT_SUPPORTED`; a refusal of the platform or the user with
`FERRO_ACCESS_DENIED` (`-18`).

### 22.1 Data in several formats

A **data object** is what the clipboard and a drag carry: text, files and bytes in several formats
at once, as the framework's `DataTransfer` holds them.

| Function | What it does |
| --- | --- |
| `ferro_data_new()` | an empty data object to build; a positive ID |
| `ferro_data_add_text(data, text, length)` | its text (format `Text`) |
| `ferro_data_add_bytes(data, kind, name, name_length, bytes, length)` | bytes in a format of the application or of the platform |
| `ferro_data_add_file(data, path, length)` | a file or a folder (format `File`), an item of its own |
| `ferro_data_format_count`, `ferro_data_format(data, i)`, `ferro_data_format_kind(data, i)` | its formats: the identifier and the kind |
| `ferro_data_contains(data, kind, name, length)` | whether it holds a format |
| `ferro_data_text(data)` | its text, owned by the data object |
| `ferro_data_bytes(data, kind, name, length, &bytes, &length)` | bytes in a format, lent until the release with no copy |
| `ferro_data_file_count`, `ferro_data_file(data, i)` | the paths of its files |
| `ferro_data_release(data)` | frees it, and what its readers returned |

A format is a kind and a name: `FERRO_FORMAT_UNIVERSAL` with `Text`, `File` or `Bitmap`;
`FERRO_FORMAT_APPLICATION` with an identifier of letters, digits, dots and hyphens, which other
applications that use the same identifier read; `FERRO_FORMAT_PLATFORM` with a name the platform
knows (a MIME type, a uniform type identifier on macOS). A name the kind does not take is
`FERRO_INVALID_ARGUMENT`, never a panic of the framework. The readers' text and bytes are owned by
the data object until its release (no later call overwrites them); the text readers never return
`NULL` (an empty string, with the failure recorded).

### 22.2 The clipboard

| Function | The result of its operation |
| --- | --- |
| `ferro_clipboard_get_text(element)` | one text item, or none when the clipboard holds no text |
| `ferro_clipboard_get_bytes(element, kind, name, length)` | one item of bytes, or none |
| `ferro_clipboard_get_files(element)` | one text item per file: its local path (its URI when it has none) |
| `ferro_clipboard_get_formats(element)` | one text item per format: its identifier; the value has the bit `1 << i` for a format `i` of an application |
| `ferro_clipboard_set(element, data)` | the integer `1` once the platform has the data |
| `ferro_clipboard_set_text(element, text, length)` | the same for a text |
| `ferro_clipboard_clear(element)` | the same, with the clipboard empty |

The clipboard **takes a data object over**: after `ferro_clipboard_set` its ID is no longer valid,
whether the call succeeded or not (the platform reads the data lazily, when it is pasted).

### 22.3 Drag and drop

- **As a target**, an element is made a drop target with `ferro_drag_allow(element, true)`, which
  sets its `DragDrop.AllowDrop` and registers the routed events of drag and drop, and then
  subscribes to `DragDrop.DragEnter`, `DragDrop.DragOver`, `DragDrop.DragLeave` and
  `DragDrop.Drop` (`ferro_subscribe`). Inside the handler, `ferro_event_drag_data()` gives the data
  of the drag as a data object (read only; the handler releases it), `ferro_event_drag_effects()`
  the effects the dragging side allows, and `ferro_event_set_drag_effects(effects)` what the drop would do
  or did (`0` refuses it).
- **Starting a drag**: the handler of a `PointerPressed` event calls `ferro_drag_start(data,
  allowed_effects)` with a data object it built (`FERRO_DRAG_COPY`, `FERRO_DRAG_MOVE`,
  `FERRO_DRAG_LINK`, combined). The drag takes the data over; its operation ends with the effect the
  target performed as its integer (`0`: refused or canceled). Outside such a handler the call fails
  with `FERRO_INVALID_STATE`.

### 22.4 Pickers and the launcher

| Function | The result of its operation |
| --- | --- |
| `ferro_pick_files(element, title, length, filter, length, multiple)` | one text item per chosen file: its path |
| `ferro_pick_save_file(element, title, length, filter, length, suggested_name, length)` | one text item: the path to write (nothing is written) |
| `ferro_pick_folders(element, title, length, multiple)` | one text item per chosen folder |
| `ferro_launch_uri(element, uri, length)` | `1` when the platform opened the URI, `0` when it did not |
| `ferro_launch_file(element, path, length)` | `1` when the platform opened the file or folder, `0` when it did not |

A picker closed without a choice ends with `FERRO_CANCELED`, and `ferro_operation_cancel` closes it
where the platform can. A filter is one line per file type: `Name|*.png;*.jpg`. Titles, filters and
names are optional (`NULL` with a length of `0`). `ferro_launch_uri` takes an absolute URI
(`https:`, `mailto:`, a scheme of an application); anything else is `FERRO_INVALID_ARGUMENT` at once.

### 22.5 Notifications

| Function | What it does |
| --- | --- |
| `ferro_notifications_register()` | sets notifications up: registers the notification service of the platform (in a library with the desktop platform), asks the user to allow them where the platform asks (the permission of notifications), starts reporting clicks |
| `ferro_notifications_supported()` | whether notifications can be shown |
| `ferro_notification_show(title, length, body, length, arguments, length)` | shows one; a positive notification ID |
| `ferro_notification_remove(id)`, `ferro_notification_remove_all()` | removes shown notifications |
| `ferro_notification_on_invoked(function, token)` | the handler of clicks: `function(token)` on the UI thread (`NULL` removes it) |
| `ferro_notification_argument()`, `ferro_notification_input(key, length)` | inside the handler: the `key=value;...` arguments of the click, and what the user entered in an input |

Showing is synchronous: `FERRO_NOT_SUPPORTED` until notifications are registered (on macOS an
application needs a bundle), `FERRO_ACCESS_DENIED` when the user or a policy turned them off.

### 22.6 What is not here yet

- **Share** goes through the framework's `DataTransferManager`, which is not on `main` yet (#1846);
  its calls follow when it lands, with a data object as the package.
- **Other permissions** (camera, location, microphone) have no service of the framework to request
  them through; the permission of notifications is part of `ferro_notifications_register`.
- **Images on the clipboard** (`Bitmap`) go through the shared-buffer pattern of #2069.

**Tests.** `src/FerroUI.CApi/tests/services_tests.rs`: data objects with text, bytes in formats of
the application and of the platform, and files; the checks of formats; the clipboard through a
clipboard of the process that implements the framework's interface (text, bytes, formats, files, a
refused read, a clear); the services refused for an element that is not in a window, with the data
taken over; a drop target made with `ferro_drag_allow` that reads the data of a drag and sets its
effects; the pickers through a storage provider of the test (chosen files and folders, a cancel, a
platform without pickers); the launcher through a launcher of the test; notifications without a
service and with one (the ID, the arguments, the handler of clicks with its argument and input).
`abi_test.c` tests the data objects and the checks from C.

## 23. Collections, items sources and commands

Items controls (`ItemsControl`, `ListBox`, `ComboBox`, `TreeView` and the others) are fed from C
without a control per item (#2071). They are the area `collections` (a group of calls and a feature, on by
default).

**Lists.** A list is the framework's observable list (`FerroList`) of integer **keys**
(`FERRO_LIST_KEYS`) or of **texts** (`FERRO_LIST_TEXT`). A key is the caller's own: the index of
a row in its model, an ID of its database. The caller changes the list, and each change notifies
the controls that show it, which update only what changed:

| Function | Notifies |
| --- | --- |
| `ferro_list_new(kind)`, `ferro_list_release(list)` | |
| `ferro_list_insert(list, index, keys, count)`, `ferro_list_insert_key(list, index, key)`, `ferro_list_insert_text(list, index, text, length)` | an insert |
| `ferro_list_remove(list, index, count)` | a remove |
| `ferro_list_replace(list, index, key)`, `ferro_list_replace_text(list, index, text, length)` | a replace |
| `ferro_list_move(list, from, to)` | a move |
| `ferro_list_reset(list, keys, count)` | a reset, for a change too large to describe |
| `ferro_list_count(list)`, `ferro_list_key(list, index)`, `ferro_list_text(list, index)` | (reads) |

`ferro_items_set_list(control, list)` shows a list in an items control (`0` clears it). The control
holds the list, so its ID may be released; one list can feed several controls.

**Templates** make the control of an item, only for the items a control shows:

```c
typedef FerroHandle (*FerroTemplateFn)(int64_t token, int64_t key, FerroHandle existing);
typedef int64_t (*FerroChildrenFn)(int64_t token, int64_t key);
FerroStatus ferro_items_set_template(FerroHandle control, FerroTemplateFn build,
                                     FerroChildrenFn children, int64_t token);
```

- `build(token, key, 0)` returns a new control for the item `key` with one reference, which the
  template takes over.
- A virtualizing panel recycles the controls of items scrolled out of view: `build(token, key,
  existing)` gives such a control back (its handle borrowed for the call) with the key of its new
  item; the callback updates it and returns it. A list of a million keys costs eight bytes per key
  and a control per visible row.
- With `children`, the template is a tree template: a tree view asks each item it shows for the
  list of its children (`0`: none). The item holds the list; the caller keeps its ID.
- The callbacks run on the UI thread during layout: they create and set controls, and do not change
  the list being shown.
- A list of texts shows its texts without a template; a template is for lists of keys (the key of
  a text item is `-1`).

**Selection.** For a selecting items control: `ferro_selection_count(control)`,
`ferro_selection_index(control, n)` (the selected indexes in order), `ferro_selection_select`,
`ferro_selection_deselect` and `ferro_selection_clear`; `SelectedIndex` and `SelectionMode` are
properties, and `SelectionChanged` is an event (`ferro_subscribe`). The key of a selected item is
`ferro_list_key(list, index)`.

**Commands.** `ferro_command_new(execute, can_execute, token)` makes an `ICommand` whose execute and
can-execute are C callbacks (`FerroCommandFn(token, parameter)`: the parameter is the
`CommandParameter` of the control when it is an integer, else `0`; `can_execute` may be `NULL`,
which means always). `ferro_command_attach(object, property, command)` sets it as the `Command` of a
button or a menu item (any property of the type `ICommand`); `ferro_command_changed(command)` raises
`CanExecuteChanged`, after which the controls ask can-execute again; `ferro_command_release` gives
the ID back (the controls keep the command).

**Not here yet.** `TreeDataGrid` is a crate of its own with its own sources of rows and columns; its
C calls belong with that crate.

**Tests.** `src/FerroUI.CApi/tests/collections_tests.rs`: a list of keys and each change reaching a
list box, with the checks of positions and kinds and the list kept by the control after its
release; a list of texts in a combo box; a template that makes a control and updates a recycled
one; a tree template that gives an item its children; the selection by index in a list box of
multiple selection; a command with its parameter, its can-execute and `CanExecuteChanged`.
`abi_test.c` tests lists, a template, the selection and a command from C.

## 24. Themes, resources and styles at run time

The theme of an application, its resources and its styles change at run time from C (#2075). The
target `0` is the application (`ferro_app_run` or the host-driven mode makes it).
They are the area `theming` (a group of calls and a feature, on by default).

**Theme variants.** `ferro_theme_set_variant(target, variant, length)` requests `Default` (the
platform's, or the parent's), `Light`, `Dark`, `HighContrast` (where the theme in use has a high
contrast variant, else `FERRO_NOT_SUPPORTED`) or the key of a variant of the application's own theme
dictionaries, for the application or a theme variant root (a window, a `ThemeVariantScope`).
`ferro_theme_variant(element)` is the variant an element is in. `ferro_theme_set_accent(argb)` sets
the accent colour of the Fluent theme (`0xAARRGGBB`; the lighter and darker shades follow; a
negative value gives the accent back to the platform).

**Resources.** The target of a resource is `0`, a resource dictionary object, a style or a styled
element:

| Function | What it does |
| --- | --- |
| `ferro_resource_set_color(target, key, length, argb)` | a colour |
| `ferro_resource_set_f64(target, key, length, value)` | a number |
| `ferro_resource_set_str(target, key, length, text, length)` | a text |
| `ferro_resource_set_handle(target, key, length, object)` | an object (a brush, a style) |
| `ferro_resource_remove(target, key, length)` | removes one |
| `ferro_resources_add_dictionary(target, dictionary, variant, length)` | merges a dictionary object; with a variant, the theme dictionary of that variant |
| `ferro_resources_remove_dictionary(target, dictionary, variant, length)` | takes it out again |

Elements that use a resource (`{DynamicResource}` in markup) follow its changes.

**Resources for custom drawing.** `ferro_resource_find_color(element, key, length, &argb)` finds a
resource for an element in the theme variant it is in (the element's resources, its ancestors',
the application's, the theme's) and gives it as a colour: a colour, or the colour of a solid colour
brush. `ferro_resource_find_f64` gives a number and `ferro_resource_find_handle` the object.
`ferro_theme_on_changed(element, function, token)` calls `function(token, element, arg)` when what
the element reads changes: `arg` is `1` for its theme variant and `2` for its resources or an
ancestor's. The ID it returns is removed with `ferro_unsubscribe`. A control written in C reads its
colours in its render callback and invalidates itself from this callback.

**Style classes.** `ferro_style_class_add`, `ferro_style_class_remove` and `ferro_style_class_has`
change the classes that `.name` selectors match; `ferro_pseudo_class_set(element, ":name", length,
on)` sets a pseudo-class (with its `:`), as a control written in C does for its states.

**Styles from markup.** `ferro_markup_load` (section 18) loads `<Styles>` or `<Style>` markup into an
object; `ferro_styles_add(target, styles)` adds it to the styles of the application (`0`) or of an
element, where it applies at once, and `ferro_styles_remove` takes it out. A `<ResourceDictionary>`
loaded the same way is merged with `ferro_resources_add_dictionary`.

**Tests.** `src/FerroUI.CApi/tests/theming_tests.rs`: the variant of a `ThemeVariantScope` in the
element it holds, the checks of roots and names; colours, numbers, texts and brushes set and found
for an element, removed; merged dictionaries, and theme dictionaries that follow the variant;
change notifications for a variant and for a resource of an ancestor, and none after the
unsubscription; classes, pseudo-classes and styles. `abi_test.c` tests the same from C.

## 25. Screens, windows and system settings

What an application needs to place its windows and to follow the settings of the user (#2076). They
are the area `system` (a group of calls and a feature, on by default).
The screens, the safe area and the events are those of the window an element is in
(`FERRO_INVALID_STATE` for an element in none).

**Screens.**

| Function | What it gives |
| --- | --- |
| `ferro_screen_count(element)` | the number of screens (`FERRO_NOT_SUPPORTED` where the platform does not tell them) |
| `ferro_screen_primary(element)`, `ferro_screen_of(element)` | the index of the primary screen, of the screen the window is on |
| `ferro_screen_rect(element, index, kind, &x, &y, &width, &height)` | `FERRO_SCREEN_BOUNDS` or `FERRO_SCREEN_WORKING_AREA`, in physical pixels |
| `ferro_screen_scaling(element, index)` | the scaling: `1.0` at 96 DPI (DPI is 96 times it) |
| `ferro_screens_on_changed(element, function, token)` | `function(token, 0, 0)` when the screens change |

**Windows.** The state and size of a window are properties (`WindowState`, `Width`, `Height`,
`MinWidth`, `CanResize`) written with the setters of section 4.

| Function | What it does |
| --- | --- |
| `ferro_window_position(window, &x, &y)`, `ferro_window_set_position(window, x, y)` | the position in physical pixels of the desktop |
| `ferro_window_client_size(element, &width, &height, &scaling)` | the client area in device-independent pixels, and the scaling |
| `ferro_window_activate(window)` | brings it to the front where the platform lets an application |
| `ferro_window_on_event(element, function, token)` | `function(token, window, event)`: `FERRO_WINDOW_ACTIVATED`, `_DEACTIVATED`, `_MOVED`, `_RESIZED`, `_SCALING`, `_SAFE_AREA` |
| `ferro_window_on_closing(window, function, token)` | `function(token, window, reason)` when the window is asked to close; a result other than `0` keeps it open |
| `ferro_window_safe_area(element, &left, &top, &right, &bottom)` | the padding that keeps content clear of a notch and the system bars |
| `ferro_window_set_title_bar(window, extend, height)` | draws the content under the title bar, whose buttons stay |

The reason of a close request is `1` (the window), `2` (its owner), `3` (the end of the
application) or `0` (the platform does not tell), plus `256` when the application itself asked.
The IDs of the subscriptions are removed with `ferro_unsubscribe`.

**System settings.** `ferro_system_setting(setting)` reads `FERRO_SETTING_DARK_MODE`,
`FERRO_SETTING_HIGH_CONTRAST`, `FERRO_SETTING_REDUCED_MOTION`, `FERRO_SETTING_TRANSPARENCY`,
`FERRO_SETTING_ENERGY_SAVER` (each `1` or `0`) and `FERRO_SETTING_ACCENT_COLOR` (`0xAARRGGBB`)
from the platform settings of the framework; `ferro_system_on_changed(function, token)` calls
`function(token, 0, kind)` when they change (`1` the colours, `2` the accessibility settings, `3`
the energy saver). The text scale factor of the user follows when the framework has it (#1829).

**Tests.** `src/FerroUI.CApi/tests/system_tests.rs`: every window and screen call refused for an
element without a window and for an object that is not a window, with the checks of pointers and
ranges; the system settings read through the platform settings of the framework, their
notification, and the thread rule. The screens and the window events need a platform: the C hello
world and the samples run them on the desktop.

## 26. Diagnostics and logging

What a host needs to find out why something does not work (#2079). The calls are the area `diagnostics` (a
group of calls and a feature, on by default).

**The log sink.** `ferro_log_set_sink(function, token, minimum_level)` sends the framework's log
records from a level up (`FERRO_LOG_VERBOSE` `0` to `FERRO_LOG_FATAL` `5`; a failed binding is a
warning) to a C function:

```c
typedef int64_t (*FerroLogFn)(int64_t token, int64_t level, const char *area, const char *message);
```

The area (`Binding`, `Layout`, `Visual`, ...) and the message (its template with the values put
in) are NUL-terminated and borrowed for the call. Records are logged on any thread, so the function
is called on any thread. A sink the application set before keeps receiving them; a second call
replaces the function, and `NULL` takes it out. Any thread.

**Where a failure was detected.** Beside the code (`ferro_last_error_code`) and the message
(`ferro_last_error`), `ferro_last_error_location()` gives the file and line of the check in the
library that failed (`values.rs:52`), in a library built with the feature `error-locations`. The
feature is off by default, so that no call site carries the location; a build for development turns
it on. It is an empty string without the feature and for a panic.

**DevTools.** `ferro_devtools_attach(element, gesture, length)` attaches the developer tools of
FerroUI to the window of an element: the gesture (`F12` by default) opens them on the logical and
visual trees, the properties and their value sources, the routed events and the layout. In a
library built with the feature `devtools` (which brings `ferroui-diagnostics`); without it the call
returns `FERRO_NOT_SUPPORTED`.

**Performance counters.** `ferro_diagnostics_layout(element, &passes, &last_ms)` gives the layout
passes the window has run and the time of the last one; `ferro_diagnostics_set_overlays(element,
flags)` and `ferro_diagnostics_overlays(element)` set and read the debug overlays of its renderer:
`FERRO_OVERLAY_FPS`, `FERRO_OVERLAY_DIRTY_RECTS`, `FERRO_OVERLAY_LAYOUT_TIME`,
`FERRO_OVERLAY_RENDER_TIME`.

**Tests.** `src/FerroUI.CApi/tests/diagnostics_tests.rs`: the sink with its level filter, a
replaced sink and the sink of before restored; message templates; the location of a failure with
and without the feature; the window calls refused for an element without a window. `abi_test.c`
tests the same from C.

## 27. Tagged values and batches

`FerroValue` is the one shape of a value of the ABI (#2110): a kind and a union of 32 bytes, 40
bytes in all, the value at offset 8. `ferro_set_values` and `ferro_get_values` write and read many
properties of many objects in one call, from an array of `FerroValueRecord`s (64 bytes: the object,
the property ID, the value, and a status the call writes). The calls are in the full library and,
for a library built for one application, with the group `values` of its manifest (the feature
`values`, section 17); the types are in every header.

| Kind | Member | Written as |
| --- | --- | --- |
| `FERRO_VALUE_NULL` | | null (`ferro_set_handle` with `0`); asked for by a read: the kind of the property |
| `FERRO_VALUE_BOOL`, `_I64`, `_ENUM` | `integer` | `ferro_set_bool`, `ferro_set_i64` (an enumeration member by its value) |
| `FERRO_VALUE_F64` | `number` | `ferro_set_f64` |
| `FERRO_VALUE_TEXT` | `text` (`data`, `length`; negative: NUL-terminated) | `ferro_set_str` |
| `FERRO_VALUE_HANDLE` | `handle` | `ferro_set_handle` |
| `FERRO_VALUE_COLOR` | `integer`, `0xAARRGGBB` | a `Color` property directly, a brush as markup parses `#AARRGGBB` |
| `FERRO_VALUE_THICKNESS` | `thickness` | a `Thickness` or a `CornerRadius` directly, other types as text |
| `FERRO_VALUE_POINT`, `_SIZE`, `_RECT` | `point`, `size`, `rect` | the type directly, other types as text |
| `FERRO_VALUE_BUFFER` | `buffer` (`data`, `length`, `lock`) | the shape of a view of shared memory; no property takes one |
| `FERRO_VALUE_UNSET` | | `ferro_clear` |

- **Writes** go through the code of the scalar setters, so a batch converts and validates exactly as
  single calls do. A failed record does not stop the others: each record gets its status, the call
  returns the number of records that failed (or a negative status when the call itself fails: off
  the UI thread, `NULL` records), and the last failure is the error of the thread.
- **Reads** write the value in the kind the record asks for (`FERRO_VALUE_NULL`: the kind of the
  property: a number, an integer, a boolean, text, an enumeration member, a colour, a solid brush
  as its colour, a thickness or corner radius, a point, a size, a rectangle, an object). Text points
  into memory of the library, NUL-terminated, until the next read of the thread; a handle counts one
  reference.
- **Records of one object** that follow each other look the object up once (its handle is checked
  again with an index and a generation, not a lookup); the property ID is resolved per class as for
  every call.
- `ferro_set_value` and `ferro_get_value` are one record.
- **The values of an event.** `ferro_subscribe_values(object, event, value_property, function,
  token)` attaches a `FerroEventValuesFn` that receives, as values borrowed for the call, the value
  of `value_property` of the sender (index 0) and what the event carries: the position relative to
  the sender, the button and the modifiers of a pointer event; the key (the value of the member of
  `Key`) and the modifiers of a key event; the position of a tap; the text of text input. The values
  are read only for a handler subscribed this way.

What it costs (`cargo bench -p ferroui-capi --no-default-features --features values --bench
call_overhead`, the `values:` lines):

Measured 2026-12-10 on the M1 of the project with the `bench` profile, the median of 9 samples; the machine ran other builds (load 30 to 45), so single numbers moved by up to 40 % between runs: compare the lines of one run.

| Operation | Single calls | One batch |
| --- | ---: | ---: |
| 100 writes of `FontSize` | 6.80 us | 6.93 us |
| 100 reads of `FontSize` | 2.20 us | 2.29 us |
| one write (`ferro_set_f64` / `ferro_set_value`) | 71.4 ns | 66.1 ns |
| 100 texts that change (`ferro_set_str` / one batch) | 12.45 us | 12.48 us |
| the same 100 texts as a frame / one batch | 31.2 us | 12.48 us |
| raise `Click`: a handler with scalars / with values | 99.2 ns | 137.7 ns |
| Python (ctypes), a write per value: a call / `set_values` / a kept `ValueBatch` | 1005 ns | 1382 ns / 554 ns |

- **From C and Rust a batch costs what the calls cost**: the setter of the framework is most of a
  write, and a call is a few nanoseconds of it (section 13.3). A batch is not a faster setter there.
- **It pays where a call is expensive**: through ctypes a kept batch (`ValueBatch`, the records made
  once, the values changed in place) writes a value in about half the time of a call; `set_values`,
  which makes the records again on every call, does not.
- **Against a frame that changes everything** a batch of the same texts is 2.5 times faster: it
  writes what it is given, with no reconcile.
- A handler with values costs about 40 ns more per event than one with scalars (the value of the
  property, read and given as text, and the arguments of the event); `ferro_subscribe` does not pay it.
- The existing calls are unchanged within the noise (the overhead of a write of `FontSize` 16.3 ns
  against 19.3 and 46.4 ns in two runs of main, a read 9.8 ns against 9.7 and 19.5 ns).

The tests are `src/FerroUI.CApi/tests/tagged_tests.rs` and `test_tagged_values` of
`samples/CApi/abi_test.c`; the Python bindings have `set_values` and `get_values` (the binding test
prints what a batch saves through ctypes).

## 28. The function table and feature discovery

A binding that opens the library at run time (Swift with `dlopen`, Python `ctypes`, Dart, a plugin
host) resolves one symbol, `ferro_get_api`, in place of one per call (#2111):

```c
const FerroApi *api;
if (ferro_get_api(FERRO_ABI_VERSION, &api) != FERRO_OK) { /* another version of the ABI */ }
FerroHandle text = api->create(api->type_id("TextBlock", -1));
api->set_f64(text, api->property_id("FontSize", -1), 20);
```

- **The head** says what the loaded library has: `size` (the bytes of the table), `version`
  (`FERRO_ABI_VERSION`), `fingerprint` and `selection` (the fingerprints of section 3 and 17),
  `features` (`FERRO_FEATURE_*`: the tables of types, the desktop platform, markup, Android, tagged
  values, the table, handle lifetimes), `groups` (`FERRO_GROUP_*`, the groups of calls it has),
  `platform` (`FERRO_PLATFORM_*`) and `count`, the number of entries. `ferro_api_features()` gives
  the features without the table.
- **The entries**, 8 bytes each from offset 48, one per call of the header in an order that only
  grows (`scripts/capi/generate_api_table.py` writes `api_table.rs` from the header, keeps the order
  of the entries there and adds new calls at the end; CI checks it). A binding reads an entry below
  `size` only, so it reads the table of an older library as far as it goes. The class entries of
  section 16 are not in the table.
- **A null entry** is a call the library does not have: a call of an optional group it was built
  without, or a call a library for one application does not export. Such a library lists its calls
  at build time (`FERROUI_CAPI_TABLE`, `table.txt` of `app_library.py`): `build.rs` makes the other
  entries null in a constant the compiler folds, so the table names, and the linker keeps, only the
  calls of the manifest. The full library's table holds every call. The table is filled once, on
  the first call, and stays at its address; any thread.
- The calls are behind the feature `api-table` and the optional group `api` (section 17).

What a call through the table costs against a call of the symbol (`call_overhead`, the `table:`
lines, and `samples/CApi/call_overhead.c`):

Measured 2026-12-10 on the M1 of the project with the `bench` profile, the median of 9 samples; the machine ran other builds (load 30 to 45), so single numbers moved by up to 40 % between runs: compare the lines of one run.

| Operation | The symbol | The entry |
| --- | ---: | ---: |
| Rust: `ferro_retain` + `ferro_release` (through a pointer) | 10.1 ns | 10.1 ns |
| Rust: write `FontSize` | 70.1 ns | 76.1 ns |
| C, three runs: `ferro_retain` + `ferro_release` | 10.9, 13.5, 12.1 ns | 10.1, 14.1, 11.6 ns |
| Python: `ferro_retain` + `ferro_release`, two runs | 799, 706 ns | 845, 686 ns |
| Python: resolve the 31 calls of the bindings / take the table with its 168 entries | 201 to 462 us | 34 to 91 us |
| `ferro_get_api` | | 5.3 ns |

A call through an entry is the call through a resolved symbol: an indirect call either way. The
table saves the lookups when a library is opened, not anything per call, so the generated bindings
(which resolve their calls once, lazily for the optional groups) do not switch to it: it would make
them depend on the group `api`, which a library for one application has only when its manifest
names it.

## 29. Handle lifetimes for garbage-collected languages

Section 2 lets a binding release its handles once the tree is built and need no finalizer. A
language with a garbage collector (C#, Java and Kotlin, Python, Dart, Go, Swift) wants more: wrapper
objects that give their handle back when they are collected, caches that do not keep controls
alive, and the wrapper of a handle the library returns (#2112). The calls are behind the feature
`lifetimes` and the optional group `lifetimes` (section 17).

| Call | What it does |
| --- | --- |
| `ferro_release_any(object)` | gives one reference back from any thread: on the UI thread at once (as `ferro_release`), on another thread queued |
| `ferro_release_drain()` | gives the queued releases back now (UI thread); their number |
| `ferro_release_pending()` | the releases queued and not given back yet (any thread) |
| `ferro_weak_new(object)` | a weak handle: a positive ID that does not keep the object |
| `ferro_weak_get(weak)` | a handle of the object with one reference, `0` once it is gone (`FERRO_NOT_FOUND`) |
| `ferro_weak_free(weak)` | frees a weak handle (any thread, queued as a release) |
| `ferro_wrapper_set(object, data, destroy)` | one pointer of the binding per object; `destroy(data)` runs on the UI thread when the framework drops the object or another pointer replaces it |
| `ferro_wrapper_get(object)` | that pointer for any handle of the object, `NULL` when it has none |
| `ferro_handle_count()`, `ferro_handle_counts(capacity, types, counts)` | the live handles, and by class (most first) |

- **No lock.** A release on another thread is one allocation and one compare-and-swap onto a list;
  the first release of a batch posts one job to the UI thread, which takes the whole list with one
  swap and gives the references back. A release that is not valid any more is ignored there (the
  finalizer that queued it cannot be told). A host can also give them back at a point of its own
  (`ferro_release_drain`, at the end of a frame).
- **Weak handles** are a table with generations, as handles are: a freed weak handle is a checked
  error, never a dangling one.
- **Wrappers** live with the object, not with a handle: the binding's pointer is a property of the
  object that no class names, so every handle the library gives for the object (a `Content` read
  back, the sender of an event) finds the same wrapper in one call, and `destroy` runs when the
  framework drops the object (also once the binding gave every handle back, while the tree held it).
  `destroy` must not call the library for that object. Objects whose handles are still held when
  the UI thread ends are left as they are (section 2), and their wrappers with them.
- **Leaks.** `ferro_handle_counts` lists the classes of the live handles, which a test compares
  before and after a scenario (with the diagnostics of #2079 once they are there).

The Python bindings have `release_any`, `release_drain` and `WeakObject`. What it costs
(`call_overhead`, the `lifetimes:` lines):

Measured 2026-12-10 on the M1 of the project with the `bench` profile, the median of 9 samples; the machine ran other builds (load 30 to 45), so single numbers moved by up to 40 % between runs: compare the lines of one run.

| Operation | Time |
| --- | ---: |
| `ferro_retain` + `ferro_release` / + `ferro_release_any` on the UI thread | 9.7 / 9.8 ns |
| `ferro_release_any` from another thread (queued) | 28.0 ns |
| the drain on the UI thread, per release | 17.9 ns |
| `ferro_wrapper_get` | 14.4 ns |
| `ferro_weak_get` and the release of its handle | 16.4 ns |

## 30. Host integration

What an application that embeds the framework, or ships its own assets, needs from the host
(#2113).

### 30.1 Assets of the host

Fonts, images, markup and text that the application keeps in an archive, a virtual file system or
on the network are served under URI schemes of its own (`app://fonts/Inter.ttf`,
`pack://screens/main.xaml`):

| Call | What it does |
| --- | --- |
| `ferro_asset_scheme(scheme, length, loader, token)` | registers `loader` for the URIs of `scheme` (`NULL` removes it) |
| `FerroAssetFn(token, uri, length, request)` | the loader: adds the bytes to the request and returns `0`, or `FERRO_ASSET_PENDING` and completes it later, or a negative status (`FERRO_NOT_FOUND`) |
| `ferro_asset_add_bytes(request, data, length)` | adds bytes, copied |
| `ferro_asset_add_borrowed(request, data, length, release, user_data)` | adds bytes without a copy: the library reads them in place and calls `release(user_data)` once it is done (an archive mapped into memory) |
| `ferro_asset_complete(request, code, message, length)` | ends a request the loader answers later |
| `ferro_asset_fetch(uri, length, done, token)` | asks for an asset ahead of its use, asynchronously, and keeps it; `done(token, request, status)` runs from the dispatcher once it ends |
| `ferro_asset_evict(uri, length)` | forgets a kept asset |

- The library wraps the asset loader of the framework (`IAssetLoader`) once: every load of the
  framework of a URI of a registered scheme (a font family, the source of an image, an included
  document, a resource of markup), and relative references resolved against such a URI, go to the
  loader; other schemes go to the loader of the platform as before. Register the schemes once the
  application is set up (the platform binds its own loader at setup).
- The loads of the framework are synchronous: a loader that answers later cannot be waited for on
  the UI thread, so the load fails (`WouldBlock`) and what the request gets is kept for the next
  load. An application that serves assets from the network fetches them first
  (`ferro_asset_fetch`), and its callback says when a screen that uses them can be loaded.
- The request ID and its completion have the shape of the asynchronous operations of the ABI (#2073:
  an `int64_t` operation, bytes added, a completion with a status and a message, a callback from the
  dispatcher): once those land, a request is one of their operations.
- UI thread only. Behind the feature `assets` and the optional group `assets` (section 17).

### 30.2 Frames and the clock of the host

A host that owns the vertical sync of its display (a game loop, an embedding that draws its own
frames, a display link of its own) paces the frames of the framework:

| Call | What it does |
| --- | --- |
| `ferro_app_frames_from_host(request, token)` | before the application is set up: every render loop calls `request(token)` (any thread; it schedules a frame) when it has work, and renders only when the host says so |
| `ferro_app_frame(time_us)` | renders a frame at the host's time; `1` when the loops want the next one, `0` when they are idle until the next request |
| `ferro_app_wants_frame()` | whether a loop wants a frame |
| `ferro_app_set_clock(clock, token)` | before the application is set up: `clock(token)` (microseconds) is the time of the compositors, so animations run at the host's time |

The render loop and the compositor of a platform are made when it is set up, so both calls come
before `ferro_app_init_hosted` (or `ferro_app_run`). The host integration lives entirely in
`ferroui-capi` behind its `host-frames` feature (no feature on `ferroui-base`, #2260): during
platform setup, a scoped resolver on `FerroLocator` supplies the host render loop and pairs the
host's clock with it via `IRenderLoop::compositor_clock`, so the compositor picks up both without
recompiling `ferroui-base`. Rendering stays on the GPU of the platform: only who decides when a
frame starts changes. Behind the feature `host-frames` and the optional group `host`.

### 30.3 iOS and the browser

- **iOS** (the feature `ios`): the application runs `UIApplicationMain` with its own delegate and
  calls `ferro_app_init_hosted` on the main thread; the platform of `ferroui-ios` is set up without
  an application delegate (as `use_ios` sets it up for an application that embeds views), and
  `ferro_view_create(parent, FERRO_VIEW_UIVIEW)` adds a view of the framework (Metal, the input of
  UIKit, the accessibility container of its top level) to the host's `UIView`.
- **The browser** (the feature `browser`): the WebAssembly module of the page calls
  `ferro_app_init_hosted` (passing `0` or a bitwise OR of `FERRO_HOSTED_ACCESSIBILITY_ENABLED`
  and `FERRO_HOSTED_ALLOW_SOFTWARE_WEBGL`; #2371); the platform of `ferroui-browser` is set up
  without a view, with the embedded Inter font family registered as the default font, and
  `ferro_view_create(id, FERRO_VIEW_BROWSER)` shows a view in the element with that ID. Prebuilt
  static archives (`ferroui-capi-<version>-wasm32-unknown-emscripten.tar.gz`, built with
  `cargo rustc --crate-type staticlib` so `cdylib` `-sSIDE_MODULE=2` never clashes with Emscripten
  ES-module flags) ship with `ferroui.h`, `web/ferroui.js`, `web/ferroui-loader.js`,
  `share/ferroui/emcc-flags.txt`, `share/ferroui/toolchain.json`, and the `browser_hello.c` sample
  (mark host entry points with `EMSCRIPTEN_KEEPALIVE` and omit `-sEXPORTED_FUNCTIONS` so Emscripten
  discovers the `wasm-bindgen` descriptors embedded in `libferroui.a`).
- On both, `ferro_app_run` returns `FERRO_NOT_SUPPORTED`: the host owns the loop, as on Android.

The tests are `src/FerroUI.CApi/tests/assets_tests.rs`, `host_frames_tests.rs`, `hosted_tests.rs`,
and `test_host` of `samples/CApi/abi_test.c`. The iOS library is checked by building for
`aarch64-apple-ios-sim` (`capi.yml`); the browser archive (`wasm32-unknown-emscripten`) is packaged,
linked with `em++` against `samples/CApi/browser_hello.c`, and verified painting a `<canvas>` in
headless Chrome in `capi.yml` (`hosts-browser`) and `release.yml` (`capi-test-browser`). What a load
costs (`call_overhead`, the `assets:` line):

Measured 2026-12-10 on the M1 of the project with the `bench` profile, the median of 9 samples; the machine ran other builds (load 30 to 45), so single numbers moved by up to 40 % between runs: compare the lines of one run.

| Operation | Time |
| --- | ---: |
| a load of the framework of a 4 kB asset, from the loader of its scheme (lent, no copy) | 608 ns |
| the same asset kept by a fetch | 306 ns |

## 31. Compiled markup and the helpers for C

### 31.1 Compiled markup

Section 18 loads markup at run time, with the XAML compiler in the library. A library built for one
application (section 17) can compile the markup of its manifest at build time instead, so a C
program gets the start-up and the size of compiled markup (#2114):

```json
{ "classes": ["Window", "StackPanel", "TextBlock", "Button"], "markup": ["compiled/Main.xaml"] }
```

- `scripts/capi/app_library.py` writes a crate (`crate/` in its output) that depends on the C ABI
  and compiles the documents of `markup` with the build script of the framework
  (`ferroui_build::compile_xaml`), and builds the library from it. The documents are those of the
  assembly `FerroUIApp`: `ferres://FerroUIApp/compiled/Main.xaml`.
- `ferroui_app.h` registers them in `ferro_app_register_types()` (`ferro_app_register_markup`, an
  export of that library) and has, per document, its URI, an index per named element in the order of
  the document (`x:Name`, `Name`) and a function that creates it:

```c
FerroHandle elements[FERRO_APP_COMPILED_MAIN_COUNT];
FerroHandle root = ferro_app_load_compiled_main(elements);
ferro_set_str(elements[FERRO_APP_COMPILED_MAIN_TITLE], FERRO_PROP("Text"), FERRO_STR("Hello"));
```

- `ferro_compiled_load(uri, length, names, count, elements)` is the call under it: it creates the
  root with the compiled code (no parser, no run-time loader) and writes the handle of each named
  element (`0` for a name the document does not have), each with one reference. `FERRO_INVALID_VALUE`
  for a URI no registered library compiled. Behind the feature `compiled-markup` and the optional
  group `compiled`, which a manifest with `markup` has.
- `samples/CApi/compiled.c` is the sample (`make -C samples/CApi run-compiled`, macOS, run by
  `capi.yml`); the Rust tests are `tests/compiled_tests.rs`.

### 31.2 `ferroui_helpers.h`

A hand-written header for plain C on top of `ferroui.h` (in the release archives beside it): static
inline functions and macros that compile to the calls they stand for.

| Helper | What it does |
| --- | --- |
| `FERRO_STR("text")` | a literal and its length as two arguments |
| `FERRO_TYPE`, `FERRO_PROP`, `FERRO_EVENT` | the ID of a name given as a literal |
| `FERRO_TRY(call)` | returns the status from the enclosing function on a failure |
| `FERRO_CHECK(call, label)`, `FERRO_CHECK_HANDLE(call, label)` | jumps to `label` on a failure |
| `FERRO_AUTO FerroHandle x = ...` | releases the handle when the scope ends (the cleanup attribute of GCC and Clang; a plain variable elsewhere); `ferro_take(&x)` moves it out |
| `ferro_new`, `ferro_new_text_block`, `ferro_new_button`, `ferro_new_panel`, `ferro_new_window` | builders of common trees; a panel and a window take over the references of their children |
| `ferro_value_*`, `ferro_record` | tagged values and records (section 27) |

`samples/CApi/compiled.c` and `test_helpers` of `abi_test.c` use it. The hello world stays on the
plain calls, as the smallest program of the ABI.

## 32. Images and memory shared with the language

Pixels cross the ABI without a copy: a language writes the rows of a bitmap in the memory the
renderer draws from, or reads them from there, through one pattern that every part of the ABI that
shares memory uses (#2069). The headless API of #2042 hands out its frame buffers the same way.

The calls of this section are the area `images` (section 17): the Cargo feature `images` of
`ferroui-capi`, on by default, with `buffers` (the pattern alone, for a part that shares memory
without bitmaps). A library built by use names the area (`--features desktop,images`), and a
manifest names the group (`"abi": [..., "images"]`); a program that does neither links none of it.

### 32.1 The shared-buffer pattern: lock, use, release

```c
typedef struct {
    uint32_t layout;      // FERRO_BUFFER_LAYOUT (1); a later layout only adds fields at the end
    int32_t format;       // FERRO_PIXEL_BGRA8888, _RGBA8888, _RGB565, _GRAY8 (0: another format)
    int32_t alpha;        // FERRO_ALPHA_PREMUL, _UNPREMUL, _OPAQUE
    int32_t width;        // in pixels
    int32_t height;       // in pixels
    int32_t stride;       // the bytes from the start of one row to the start of the next
    uint8_t *data;        // the first byte of the first row
    int64_t length;       // stride * height
    uint64_t generation;  // raised by every release of a lock that wrote, from 1
} FerroBuffer;            // 48 bytes, 8-byte aligned; data at offset 24

int64_t ferro_buffer_lock(FerroHandle object, int32_t access, FerroBuffer *buffer);
FerroStatus ferro_buffer_release(int64_t lock);
int64_t ferro_buffer_field(int64_t lock, int32_t field);
int64_t ferro_buffer_generation(FerroHandle object);
FerroStatus ferro_buffer_read(FerroHandle object, int32_t x, int32_t y, int32_t width, int32_t height,
                              int32_t stride, uint8_t *pixels, int64_t capacity);
FerroStatus ferro_buffer_write(FerroHandle object, int32_t x, int32_t y, int32_t width, int32_t height,
                               int32_t stride, const uint8_t *pixels, int64_t length);
```

1. **Lock.** `ferro_buffer_lock(object, access, &buffer)` maps the memory of an object for
   `FERRO_BUFFER_READ`, `FERRO_BUFFER_WRITE` or `FERRO_BUFFER_READ_WRITE` and returns a positive lock
   token. The memory is described in `buffer`; a language that cannot read a structure passes `NULL`
   and asks `ferro_buffer_field(lock, FERRO_BUFFER_FIELD_DATA)` (`_STRIDE`, `_WIDTH`, `_HEIGHT`,
   `_FORMAT`, `_ALPHA`, `_LENGTH`, `_GENERATION`) for each field; the address comes back as an
   integer.
2. **Use.** Between the lock and its release the memory is the language's: it reads and writes the
   rows in place (`data + y * stride + x * bytes per pixel`), with loads and stores, from any thread,
   with no call per row or pixel. The first `width` pixels of a row are the image; the bytes after
   them up to the stride are padding.
3. **Release.** `ferro_buffer_release(lock)` unmaps the memory: the pointer is no longer valid, and
   the token is gone (`FERRO_NOT_FOUND`, never a dangling lock: a token carries a generation, as a
   handle does). After a lock that could write, the release raises the generation of the content and
   invalidates what shows it, so the next frame draws the new pixels. A lock for reading changes
   nothing.

The rules:

- **One lock per object at a time** (`FERRO_INVALID_STATE` for a second one). The lock holds a
  counted reference to its object: the memory stays valid until the release even when the language
  releases the handle of the object in between.
- **Threads.** The lock and the release are UI-thread calls, as every call on an object is. The
  memory between them is plain memory: another thread (a decoder, a synthesizer, a simulation)
  writes it, and the release is posted to the UI thread with `ferro_post` once the writes are done.
- **The generation** is the version number of the content: `ferro_buffer_generation(object)` reads it
  without a lock, and the lock reports the generation of what it maps. A reader that keeps the
  generation of what it read knows whether anything changed, with no event.
- **No copy on the fast path.** A writeable bitmap in the format the renderer keeps
  (`ferro_bitmap_native_format()`) is written where the renderer reads it; the renderer uploads the
  new pixels to its GPU texture when it next draws the bitmap. A bitmap of another supported format is
  converted once, at the release.
- **One copy for a language without pointers.** `ferro_buffer_write(object, x, y, width, height,
  stride, pixels, length)` copies the caller's rows into a rectangle of the memory and releases it as
  a lock that wrote does; `ferro_buffer_read` copies a rectangle out into `capacity` bytes. Both are a
  lock, a copy and a release in one call, in the pixel format of the memory. The bytes of the caller
  come with their count, as every block of bytes of the ABI: `stride * (height - 1)` plus one row
  are needed (the last row is not padded), and fewer are `FERRO_BUFFER_TOO_SMALL` before anything is
  copied; a copy that is refused writes nothing and leaves the generation as it was.
- **Errors** are statuses, as everywhere: `FERRO_NOT_SUPPORTED` for an object without memory (a
  button) or a write to a bitmap that is not writeable, `FERRO_INVALID_ARGUMENT` for an access, a
  field or a rectangle that is not one, `FERRO_BUFFER_TOO_SMALL` for a stride shorter than a row.

**For a later part of the ABI that shares memory** (the frames of a headless window, #2042): the
object is any object with a handle; the crate implements `BufferProvider` for it (`buffers.rs`: `lock`
gives an `ILockedFramebuffer` of the framework, `unlocked(written)` raises the generation and
invalidates, `generation` reads it) and registers a function that answers for the objects of its kind
with `register_provider` the first time it makes one. The structure, the calls, the token and the rules
above stay the same, so a binding wraps the pattern once (a `BufferLock` with its release in a
destructor, a `with` block, a `defer`).

### 32.2 Bitmaps

| Function | What it does |
| --- | --- |
| `ferro_bitmap_create(width, height, format, alpha)` | a writeable bitmap, transparent (1 to 16384 pixels each way) |
| `ferro_bitmap_from_pixels(width, height, format, alpha, stride, pixels, length)` | a bitmap with a copy of the caller's rows; it can be locked for reading |
| `ferro_bitmap_decode(data, length, flags)` | a bitmap decoded from PNG, JPEG, WebP (what the renderer decodes); `FERRO_BITMAP_WRITEABLE` makes it writeable; `FERRO_INVALID_VALUE` for bytes that do not decode |
| `ferro_bitmap_pixel_width(bitmap)`, `ferro_bitmap_pixel_height(bitmap)` | its size in pixels |
| `ferro_bitmap_native_format()` | the pixel format the renderer keeps without a conversion |

A bitmap is an object: its handle counts references and is released with `ferro_release`, and it goes
into properties with `ferro_set_handle`. It converts to the image interfaces of the framework, so it is
shown by an `Image` and by an `ImageBrush`:

```c
FerroHandle bitmap = ferro_bitmap_create(64, 64, (int32_t)ferro_bitmap_native_format(), FERRO_ALPHA_PREMUL);
ferro_set_handle(image, ferro_property_id("Source", -1), bitmap);

FerroBuffer buffer;
int64_t lock = ferro_buffer_lock(bitmap, FERRO_BUFFER_WRITE, &buffer);
for (int y = 0; y < buffer.height; y++) {
    uint8_t *row = buffer.data + (size_t)y * (size_t)buffer.stride;
    memset(row, 0xFF, (size_t)buffer.width * 4);    /* opaque white */
}
ferro_buffer_release(lock);                          /* the image shows the new pixels */
```

Bitmaps belong to the renderer of the platform: without one (a library without the desktop platform,
or before the application is set up) they are `FERRO_NOT_SUPPORTED`, never a crash. The first bitmap
registers the conversions and the buffer provider; a program that makes none links and registers
nothing of it.

### 32.3 Drawing an image in a render callback

```c
FerroStatus ferro_draw_image(int64_t context, FerroHandle image,
                             double source_x, double source_y, double source_width, double source_height,
                             double x, double y, double width, double height, int32_t interpolation);
```

draws a part of an image (a part whose width or height is not positive is all of it) into a
rectangle, with `FERRO_INTERPOLATION_DEFAULT` (the render options of the element), `_NONE` (the
nearest pixel: pixel art, a zoomed view), `_LOW`, `_MEDIUM` or `_HIGH`. `image` is a bitmap or an
object of an image class of the framework (`CroppedBitmap`, `DrawingImage`). The image is recorded
into the retained scene and drawn by the GPU renderer as an `Image` draws it; there is no CPU path.
An instance whose render callback drew a bitmap is invalidated when a write to the bitmap is
released, as an `Image` that shows it is.

### 32.4 Tests and the sample

`src/FerroUI.CApi/tests/images_tests.rs` runs the calls with a renderer of the test that keeps
bitmaps in memory: the layout of `FerroBuffer`, a lock that writes in place and its generation, a
second lock refused, a lock that outlives the handle, the copies in and out of a rectangle, bitmaps
from pixels and from encoded bytes (read-only unless writeable), a bitmap shown by an `Image`
and an `ImageBrush` and the invalidation of what shows it, `ferro_draw_image` recorded from a render
callback, the checks of arguments and of the thread. `test_images` of `samples/CApi/abi_test.c` checks
the layout from C and the rules without a renderer. `samples/CApi/pixels.c` (`make -C samples/CApi
run-pixels`) paints a bitmap from a timer through the pattern and shows it in an `Image` and in a
control written in C that zooms it with `FERRO_INTERPOLATION_NONE`; the workflow `capi.yml` runs it on
macOS.

## 33. Text and geometry for custom drawing

A control written in another language (section 15) draws more than rectangles and default text: a
knob, a fader, a piano roll or a waveform needs text it measures and places, gradients, strokes with
caps and dashes, paths it builds and hit tests, and shadows (#2074). Everything here is drawn by the
renderer of the platform into the retained scene of the element, on the GPU, as the built-in
controls draw.

The calls of this section are the area `drawing` (section 17): the Cargo feature `drawing` of
`ferroui-capi`, on by default; a library built by use names it, and a manifest names the group.
Without it the solid brushes and pens of `ferro_draw_brush` and `ferro_draw_pen` are kept as before,
so a control that draws only rectangles, ellipses, lines and text links none of this section.

### 33.1 Text layouts

A text layout is an object with a handle (retain and release as any object). It keeps its text and
its settings and lays the text out with the text layout of the framework, the one a `TextBlock`
uses, the first time it is asked after a change.

| Function | What it does |
| --- | --- |
| `ferro_text_layout_create(text, length, family, family_length, size, weight, style)` | a layout of UTF-8 text in a font family (`NULL`: the default), a size, a weight (`400` normal, `700` bold) and a style (`FERRO_FONT_NORMAL`, `_ITALIC`, `_OBLIQUE`) |
| `ferro_text_layout_set_max_size(layout, width, height)` | the box the text is laid out in (`0`: none) |
| `ferro_text_layout_set_wrapping(layout, wrapping)` | `FERRO_TEXT_WRAP_NONE`, `FERRO_TEXT_WRAP`, `FERRO_TEXT_WRAP_OVERFLOW` |
| `ferro_text_layout_set_trimming(layout, trimming)` | `FERRO_TEXT_TRIM_NONE`, `_CHARACTER`, `_WORD` (an ellipsis) |
| `ferro_text_layout_set_alignment(layout, alignment)` | `FERRO_TEXT_ALIGN_LEFT`, `_CENTER`, `_RIGHT`, `_JUSTIFY` |
| `ferro_text_layout_set_lines(layout, line_height, max_lines)` | a fixed line height and a line limit (`0`: none) |
| `ferro_text_layout_set_brush(layout, brush)` | the brush it is drawn with (a brush ID) |
| `ferro_text_layout_metrics(layout, &metrics)` | width, height, width with trailing white space, baseline, extent, line count, truncated |
| `ferro_text_layout_width(layout)`, `_height(layout)` | the same for a language that cannot pass a pointer (NaN on a failure) |
| `ferro_text_layout_line(layout, index, &line)` | a line: its text (start and length) and its box and baseline |
| `ferro_text_layout_hit_test(layout, x, y, &flags)` | the text position of the caret nearest a point; `FERRO_HIT_INSIDE`, `FERRO_HIT_TRAILING` |
| `ferro_text_layout_caret_rect(layout, offset, &rect)` | the box of the caret before a text position |
| `ferro_text_layout_range_rects(layout, start, length, rects, capacity)` | the boxes of a range of text (a selection): their number, the first `capacity` written |
| `ferro_text_measure(text, length, size, &width, &height)` | one line in the default typeface, without a layout object |
| `ferro_draw_text_layout(context, layout, x, y)` | draws it in a render callback |

**Text positions are byte offsets into the UTF-8 text**, the way C indexes a string: the library
converts them to the positions of the framework (UTF-16) and back. An offset inside a character is
`FERRO_INVALID_ARGUMENT`; a negative offset is the end of the text. Text needs the fonts of a
platform: without them (a library without the desktop platform) a layout is `FERRO_NOT_SUPPORTED`.

### 33.2 Brushes and strokes

Brushes and strokes are IDs of the drawing calls, as `ferro_draw_brush` and `ferro_draw_pen` give
(section 15.2): the same parameters are the same ID, so a control makes them once, and an ID is
valid on the UI thread for the life of the process.

```c
typedef struct { double offset; int64_t argb; } FerroGradientStop;

int64_t ferro_draw_linear_gradient(double x1, double y1, double x2, double y2,
                                   const FerroGradientStop *stops, int32_t count, int32_t spread);
int64_t ferro_draw_radial_gradient(double center_x, double center_y, double radius_x, double radius_y,
                                   double origin_x, double origin_y,
                                   const FerroGradientStop *stops, int32_t count, int32_t spread);
int64_t ferro_draw_conic_gradient(double center_x, double center_y, double angle,
                                  const FerroGradientStop *stops, int32_t count, int32_t spread);
int64_t ferro_draw_brush_object(FerroHandle brush);
int64_t ferro_draw_stroke(int64_t brush, double thickness, int32_t cap, int32_t join, double miter_limit,
                          const double *dashes, int32_t dash_count, double dash_offset);
```

- Gradients take two stops or more, in the coordinates of the drawing, with `FERRO_SPREAD_PAD`,
  `_REFLECT` or `_REPEAT` beyond their ends.
- `ferro_draw_brush_object` makes any brush object a brush ID: an `ImageBrush` that shows a
  bitmap (section 32), a gradient brush made with `ferro_create`. The ID keeps the object.
- A stroke has a brush ID (a solid colour or a gradient), a thickness, caps (`FERRO_CAP_FLAT`,
  `_ROUND`, `_SQUARE`), joins (`FERRO_JOIN_BEVEL`, `_MITER`, `_ROUND`) with a miter limit, and
  dashes: lengths of dash and gap in multiples of the thickness, from an offset. It is a pen ID for
  every call that takes one.

### 33.3 Paths and geometries

A geometry is an object of the framework (`StreamGeometry`, `RectangleGeometry`, `EllipseGeometry`,
`CombinedGeometry`), so its handle also goes into properties (`Path.Data`, `Clip`).

| Function | What it does |
| --- | --- |
| `ferro_path_begin(fill_rule)` | starts a path (`FERRO_FILL_EVEN_ODD`, `_NONZERO`): a path token |
| `ferro_path_figure(path, x, y, filled)` | starts a figure |
| `ferro_path_line_to`, `_quadratic_to`, `_cubic_to`, `_arc_to` | the segments of the figure |
| `ferro_path_end_figure(path, closed)` | ends the figure |
| `ferro_path_finish(path)` | the geometry of the path; the token is gone |
| `ferro_geometry_rectangle`, `_ellipse` | a rounded rectangle, an ellipse |
| `ferro_geometry_combine(first, second, mode)` | `FERRO_COMBINE_UNION`, `_INTERSECT`, `_XOR`, `_EXCLUDE` |
| `ferro_geometry_stroke_bounds(geometry, pen, &rect)` | the bounds of the stroke |
| `ferro_geometry_contains(geometry, x, y)`, `ferro_geometry_stroke_contains(geometry, pen, x, y)` | `1` or `0`: hit testing of the fill and of the stroke |
| `ferro_draw_geometry(context, geometry, brush, pen)` | fills and strokes it in a render callback |
| `ferro_draw_push_geometry_clip(context, geometry)` | clips what is drawn next, until `ferro_draw_pop` |

The bounds of the fill of a geometry and a geometry from path markup are calls of the generated
ABI: `ferro_geometry_bounds` and `ferro_geometry_parse` of the area `base` (docs/c-abi-generator.md),
which take and give the same handles.

A path token is checked as a lock token is (section 32.1): a finished path is `FERRO_NOT_FOUND`.
The commands are kept by the library until the finish, which builds the geometry with the renderer
of the platform (`FERRO_NOT_SUPPORTED` without one).

### 33.4 Shadows and effects

| Function | What it does |
| --- | --- |
| `ferro_draw_shadow(context, x, y, width, height, radius, brush, argb, offset_x, offset_y, blur, spread, inset)` | the box shadow of a rounded rectangle, and the rectangle over it with `brush` (`0`: the shadow alone) |
| `ferro_draw_push_blur(context, radius, x, y, width, height)` | blurs what is drawn next in the rectangle |
| `ferro_draw_push_drop_shadow(context, offset_x, offset_y, blur, argb, x, y, width, height)` | gives what is drawn next a drop shadow |

The effects are those of the renderer, run on the GPU; `ferro_draw_pop` ends them.

### 33.5 Tests and the sample

`src/FerroUI.CApi/tests/text_geometry_tests.rs` runs the calls with the text harness of the
framework (synthetic fonts with fixed advances, a render interface whose geometries are their
bounds): metrics, wrapping into lines, the settings, byte offsets around a two-byte character, hit
testing with its flags, the boxes of a range, measuring, gradients and strokes as IDs, brush objects,
paths with every segment, shapes, combination, bounds and hit testing of fills and strokes, a
geometry in a property, and a render callback that draws text, geometry, a gradient, a shadow and
effects. `test_text_and_geometry` of `samples/CApi/abi_test.c` checks the structures and the IDs from
C. `samples/CApi/knob.h` with `knob.c` (`make -C samples/CApi run-knob`) is a knob drawn with all of
it; the workflow `capi.yml` runs it on macOS.

## 34. Complete input events

A handler receives scalars (section 5); what an event carries is read from inside the handler, as
`ferro_event_x` reads a position (#2070). The same calls work in the input callbacks of a class
written in another language (`ferro_class_on_pointer`, `_on_key`, `_on_input`), whose events are the
events being handled while the callbacks run.

The calls of this section are the area `input` (section 17): the Cargo feature `input` of
`ferroui-capi`, on by default; a library built by use names it, and a manifest names the group.
Without it a control written in another language gets its presses, releases, moves and keys as
before, through `ferro_class_on_pointer` and `ferro_class_on_key`, and nothing of this section.

### 34.1 The fields of the event being handled

`double ferro_event_value(int32_t field)` reads one field as a number (integers are exact); NaN on a
failure, recorded: `FERRO_INVALID_STATE` outside a handler, `FERRO_NOT_SUPPORTED` for a field the
event does not have.

| Field | Events | What it is |
| --- | --- | --- |
| `FERRO_EVENT_MODIFIERS` | keys, pointers, focus | `FERRO_MODIFIER_ALT`, `_CONTROL`, `_SHIFT`, `_META` |
| `FERRO_EVENT_KEY`, `_PHYSICAL_KEY` | keys | the value of `Key` (the key of the layout) and of `PhysicalKey` (where it is on the keyboard) |
| `FERRO_EVENT_KEY_DEVICE` | keys | `FERRO_KEY_DEVICE_KEYBOARD`, `_GAMEPAD` (its buttons arrive as keys), `_REMOTE` |
| `FERRO_EVENT_REPEAT` | key-down | `1` for a key held down, `0` for its first press |
| `FERRO_EVENT_POINTER_ID`, `_POINTER_TYPE`, `_PRIMARY` | pointers | the ID (each touch contact has its own), `FERRO_POINTER_MOUSE`, `_TOUCH`, `_PEN`, the primary contact |
| `FERRO_EVENT_PRESSURE`, `_TWIST`, `_TILT_X`, `_TILT_Y` | pointers | the pen or touch state |
| `FERRO_EVENT_CONTACT_WIDTH`, `_CONTACT_HEIGHT` | pointers | the contact of a touch |
| `FERRO_EVENT_BUTTONS` | pointers | `FERRO_BUTTON_LEFT`, `_RIGHT`, `_MIDDLE`, `_BARREL`, `_ERASER` |
| `FERRO_EVENT_CLICK_COUNT`, `_TIMESTAMP` | presses, pointers | `2` for a double click; milliseconds |
| `FERRO_EVENT_WHEEL_X`, `_WHEEL_Y` | wheel | the deltas in lines |
| `FERRO_EVENT_WHEEL_PIXELS_X`, `_WHEEL_PIXELS_Y` | wheel | the deltas in pixels from a device that reports them (a trackpad on macOS) |
| `FERRO_EVENT_SCALE`, `_ANGLE`, `_ANGLE_DELTA` | `Pinch` | the scale and the rotation of a pinch |
| `FERRO_EVENT_DELTA_X`, `_DELTA_Y` | `ScrollGesture`, touchpad gestures | a pan, a swipe, a magnify or a rotation of a touchpad |
| `FERRO_EVENT_HANDLED`, `_ROUTE` | every routed event | the handled flag; `FERRO_ROUTE_DIRECT`, `_TUNNEL`, `_BUBBLE` |
| `FERRO_EVENT_NAVIGATION_METHOD` | focus | `0` unspecified, `1` tab, `2` directional (XY), `3` a pointer |
| `FERRO_EVENT_CARET` | composition | the caret of an input method's composition, a byte offset |
| `FERRO_EVENT_FROM_INPUT_METHOD` | `TextInput` | `1` for a committed composition |

`ferro_event_text()` is the text of the event: of text input (`TextInput`, a committed composition), of
the composition of an input method, or the character of a key; NUL-terminated and owned by the library
until the next call on the thread.

**Repeats.** The platforms report a held key as key-down events without a key-up between them. The
library tells a repeat from the first press by the keys it saw go down: a class handler of the key
events of every input element runs on the element an event is raised on, before its handlers. It is
installed by the first subscription to a key event or the first class with a key or input callback, so
a program that takes no keys has none.

### 34.2 Routes, the handled flag, the original element and capture

| Function | What it does |
| --- | --- |
| `ferro_subscribe_routes(object, event, routes, handled_too, function, token)` | a handler on the routes of a routed event: a tunnel handler on an ancestor sees the event before the element it is raised on; `handled_too` also calls it for events marked handled |
| `ferro_event_set_handled(handled)` | marks the event handled, or not |
| `ferro_event_source()` | the element the event was raised on first (one reference counted), which a handler on an ancestor tells apart from the sender |
| `ferro_event_capture(object)` | captures the pointer of a pointer event to an element (`0` releases it): its moves and release go there until the capture ends, also outside the element |
| `ferro_focus_move(from, direction)` | moves the focus of the window of `from`: `FERRO_NAVIGATE_NEXT`, `_PREVIOUS`, `_FIRST`, `_LAST` (the tab order) or `_LEFT`, `_RIGHT`, `_UP`, `_DOWN` (XY navigation, as the arrow keys, a gamepad's pad or a remote move it) |

### 34.3 Input of a class

`ferro_class_on_input(class, callback)` sets `FerroStatus callback(void *data, FerroHandle object, int32_t
kind)` for the input of an instance beyond presses, moves and keys: `FERRO_INPUT_WHEEL`, `_TEXT`,
`_GOT_FOCUS`, `_LOST_FOCUS`, `_CAPTURE_LOST`, `_POINTER_ENTERED`, `_POINTER_EXITED`, `_TAPPED`,
`_DOUBLE_TAPPED`, `_RIGHT_TAPPED`, `_HOLDING` and `_COMPOSITION`. The callback reads the fields above;
`1` marks the event handled.

**Input methods.** `ferro_class_set_text_input(class, true)` makes the instances of a class take text
from an input method while they have the focus (`Focusable`): the composition (a candidate window for
Chinese, Japanese or Korean, dead keys, dictation) goes to the callback as `FERRO_INPUT_COMPOSITION`
with its text and caret, empty when it ends, and the committed text as `FERRO_INPUT_TEXT`.
`ferro_text_input_set_caret(object, x, y, width, height)` places the caret, where the input method
shows its window.

**Not reported.** The platforms do not report the phase of a wheel or a trackpad scroll (began,
changed, momentum) to the framework yet, so the ABI has no field for it.

### 34.4 Tests and the sample

`src/FerroUI.CApi/tests/input_tests.rs`: the fields of key events with repeats, of pointer presses and
the wheel, pointer capture from a handler, a tunnel handler that handles an event, a handler that
asks for handled events with the original element, the wheel, text and composition input of a class through the
client of the input method, and the checks outside a handler. `test_input` of
`samples/CApi/abi_test.c` checks the routes, the handled flag and the original element from C. The knob of
`samples/CApi/knob.h` captures the pointer for its drag and takes the wheel (finer with Shift) and the
arrow keys.

## 35. Accessibility of classes written in another language

A knob, a fader or a piano roll drawn by a class written in another language (section 15) is read
and operated by the screen readers of every platform as a built-in control is: the instances of the
class get an automation peer whose answers come from one callback of the class (#2077).

The calls of this section are the area `accessibility` (section 17): the Cargo feature
`accessibility` of `ferroui-capi`, on by default; a library built by use names it, and a manifest
names the group. Without it the instances of a class get the automation peer of their base class.

```c
typedef FerroStatus (*FerroAutomationFn)(void *data, FerroHandle object, int32_t query, double argument);

FerroStatus ferro_class_set_automation(int64_t class_id, int32_t control_type, int64_t patterns,
                                       FerroAutomationFn callback);
FerroStatus ferro_automation_result(double value);
FerroStatus ferro_automation_result_text(const char *text, int64_t length);
FerroStatus ferro_automation_result_rect(double x, double y, double width, double height);
const char *ferro_automation_text(void);
FerroStatus ferro_automation_changed(FerroHandle object, int32_t query);
FerroStatus ferro_automation_announce(FerroHandle object, const char *text, int64_t length, int32_t politeness);
```

- **The class.** `ferro_class_set_automation` gives it a control type (`FERRO_CONTROL_SLIDER`,
  `_BUTTON`, `_CHECK_BOX`, `_LIST_ITEM`, `_CUSTOM` ..., or any member of `AutomationControlType` by its
  position) and the patterns it supports: `FERRO_PATTERN_INVOKE`, `_VALUE`, `_RANGE_VALUE`, `_TOGGLE`,
  `_EXPAND_COLLAPSE`, `_SELECTION_ITEM`, combined. The peer is a `ControlAutomationPeer` of the
  framework, so the automation ID, the labelled-by element, enabled, focus and the tree are those of
  every control, and `AutomationProperties` set on an instance (its `Name`, `HelpText`) win over the
  callback. The call also makes these attached properties known by name
  (`ferro_property_id("AutomationProperties.Name", -1)`), which a library built by use (section 16)
  otherwise does not know, since `AutomationProperties` has no entry.
- **Queries.** The screen reader asks; the callback answers with `ferro_automation_result*` before it
  returns: `FERRO_AUTOMATION_NAME`, `_HELP_TEXT`, `_VALUE` (text), `_RANGE_VALUE`, `_RANGE_MINIMUM`,
  `_RANGE_MAXIMUM`, `_RANGE_SMALL_CHANGE`, `_RANGE_LARGE_CHANGE`, `_TOGGLE_STATE` (`0` off, `1` on, `2`
  indeterminate), `_EXPAND_STATE` (`0` collapsed, `1` expanded, `2` a leaf, `3` partially),
  `_IS_SELECTED`, `_IS_READ_ONLY` (numbers), and `_BOUNDS` (`ferro_automation_result_rect`, in the
  coordinates of the instance: the key of a piano drawn in one control). A query without an answer
  gets the default (the bounds of the instance, `0`).
- **Actions.** The screen reader acts; the callback does it and returns `0`, or a negative status that
  the screen reader is told: `FERRO_AUTOMATION_INVOKE`, `_SET_VALUE` (the text is
  `ferro_automation_text()`), `_SET_RANGE_VALUE` (the value is `argument`), `_TOGGLE`, `_EXPAND`,
  `_COLLAPSE`, `_SELECT`, `_ADD_TO_SELECTION`, `_REMOVE_FROM_SELECTION`. A disabled instance is not
  acted on.
- **Changes.** `ferro_automation_changed(object, query)` tells the screen readers that an answer
  changed (the value of a knob turned with the mouse): the peer raises the change with the new answer.
  Nothing is raised before a screen reader asked for the peer.
- **Live regions.** `ferro_automation_announce(object, text, length, politeness)` makes any element a
  live region that says the text: `FERRO_LIVE_POLITE` when the reader is done with what it reads,
  `FERRO_LIVE_ASSERTIVE` at once; `FERRO_LIVE_OFF` ends it. Its automation name becomes the text.

The callback follows the rules of section 15.3: a plain C function with the data of the instance,
synchronous on the UI thread, reentrant, a status for a failure. The tests are
`src/FerroUI.CApi/tests/automation_tests.rs` (a fader's name, control type, class name, bounds, range
value read and set, a refused value, invoke, a pattern it does not have, `AutomationProperties` over
the callback, changes, a live region, a class without automation) and `test_accessibility` of
`samples/CApi/abi_test.c`. The knob of `samples/CApi/knob.h` is a slider with a range value for the
screen readers, named by `AutomationProperties.Name` in `knob.c`.

## 36. Animations

Animations of the framework, the ones of styles and markup, started and controlled from another
language (#2078).

The calls of this section are three areas (section 17), each a Cargo feature of `ferroui-capi`,
on by default, that a library built by use names and a manifest names as a group:
`animations` (`ferro_animation_*`: key frames, easings, runs and the manual clock),
`transitions` (`ferro_transition_*`) and `composition-animations` (`ferro_composition_*`). Each
links only what its own calls reach: an application that only fades an element with a transition
does not carry the animation engine of key frames, and one that animates the compositor carries
neither.

### 36.1 Key-frame animations and runs

| Function | What it does |
| --- | --- |
| `ferro_animation_create(duration)` | an animation of `duration` seconds (an object with a handle) |
| `ferro_animation_key_frame(animation, cue, property, value)` | at `cue` (`0` the start, `1` the end of an iteration) the property is the number, converted as `ferro_set_f64` converts |
| `ferro_animation_key_frame_str(animation, cue, property, text, length)` | a value written as text, as `ferro_set_str` converts it (a colour, a thickness) |
| `ferro_animation_set_easing(animation, easing, length)` | an easing of the framework by name (`LinearEasing`, `CubicEaseOut`, `BounceEaseOut`, `SpringEasing` ...) or the control points of a spline (`0.25,0.1,0.25,1`) |
| `ferro_animation_set_timing(animation, delay, iterations, direction, fill, speed)` | a delay, the iterations (`0`: until stopped), `FERRO_DIRECTION_NORMAL`, `_REVERSE`, `_ALTERNATE`, `_ALTERNATE_REVERSE`, `FERRO_ANIMATION_FILL_NONE`, `_FORWARD`, `_BACKWARD`, `_BOTH`, and the speed |
| `ferro_animation_start(animation, target, on_complete, token)` | starts it on an element: a run ID; `on_complete(token, run)` is called when it ends by itself |
| `ferro_animation_pause(run)`, `_resume(run)` | the time of the run stands still, and goes on |
| `ferro_animation_seek(run, position)` | moves the run to a time; its values apply at once, also while paused |
| `ferro_animation_stop(run)` | removes the run: the element has its own values again, no completion |

The animation keeps its key frames by property ID and becomes an animation of the framework for the
class of the element it starts on, so the IDs are checked against that class (a registered property of
a class written in another language animates as a built-in one). A run has a clock of its own, on the
clock of the platform's frames, which is what pauses, resumes and seeks it alone. A run ID carries a
generation as a lock does (section 32.1): a run that completed or was stopped is `FERRO_NOT_FOUND`.

### 36.2 Transitions

`ferro_transition_add(object, property, duration, delay, easing, length)` makes the changes of a
property of an element animate instead of jump, whoever sets the value (the language, a style, a
binding): numbers, integers, booleans, colours, brushes, thicknesses, corner radii, points, sizes,
vectors and shadows have transitions; another type is `FERRO_NOT_SUPPORTED`. `ferro_transition_clear`
removes the transitions of an element.

### 36.3 Composition animations

`ferro_composition_animate(object, property, length, keys, values, count, duration, iterations, easing,
easing_length)` animates a scalar property of the composition visual of an element (`Opacity`,
`Offset.X`, `Scale.Y`, `RotationAngleInDegrees`, `CenterPoint.X` ...) through key frames, `iterations`
times (`0`: forever). The compositor runs it on the render thread, with no work of the UI thread per
frame: a level meter, a spinner. `ferro_composition_stop(object, property, length)` stops it. An element
has a composition visual once it is in a shown window (`FERRO_INVALID_STATE` before).

### 36.4 The manual clock

`ferro_animation_clock_manual(true)` makes the runs started from then on follow a clock the language
advances with `ferro_animation_clock_advance(seconds)`, instead of the frames of the platform: a test
steps an animation to exact times, and a host that renders frames at times of its own (the headless
API of #2042) drives it. `ferro_animation_clock_attach(object, true)` makes it the clock of an element
and its descendants, so their transitions and the animations of their styles follow it too; the object
`0` stands for all elements without a clock of their own. Runs keep the clock they started with.

### 36.5 Tests and the sample

`src/FerroUI.CApi/tests/animations_tests.rs`: a run on the manual clock at its half, paused, resumed,
sought, completed with its callback and its fill; a run with key frames written as text and a spline
easing, stopped, which gives the element its values back and does not complete; the checks of the
calls, transitions and composition. `test_animations` of `samples/CApi/abi_test.c` runs an animation on
the manual clock from C. The first knob of `samples/CApi/knob.c` sweeps by itself with an alternating,
eased animation of its registered `Value`.

## 37. Headless rendering and tests

A host that tests what it draws needs the pixels and the accessibility tree, not a window on a
desktop: a screenshot to compare with a committed golden, the same on every machine and in
continuous integration without a display (#2042). The headless API runs an application on the
headless platform of the framework (`ferroui-headless`), renders it deterministically, drives it
step by step (frames, the clock, input), hands its frames out through the shared-buffer pattern of
section 32.1 without a copy, and compares them.

The calls (`ferro_headless_*` and `ferro_window_capture_png`) are the area `headless` (section
17.1); the area `capture` extends `ferro_window_capture_png` to the shown windows of the platform of
the operating system, read back from their GPU renderer (37.11). The library of a manifest that names
`headless` (`"abi": ["headless"]`) is built with the feature `headless` and exports them, and a manifest without `abi` leaves it out, so an application that
ships asks for it by name and the per-application libraries do not carry it. The headless platform,
Skia on the CPU and the embedded Inter family are in the library built with the feature `headless`,
which the full library has (a default feature). The calls exist only in such a library, as the calls
of every area exist only with its feature: a program that calls them links against such a library,
or fails to link (or, loading a library at run time, does not find the symbol). A library without
the feature does not read `FERROUI_HEADLESS`, and `ferro_app_run` runs on the platform of the
operating system.

### 37.1 Two ways to run headless

| Call | What it does |
| --- | --- |
| `ferro_headless_init(theme, accent)` | sets the framework up on the calling thread on the headless platform and returns: no loop runs, the caller drives the thread (the mode of a test), and rendering is deterministic (37.2) |
| `ferro_app_run` with `FERROUI_HEADLESS=1` | runs an application as usual (the start callback, `ferro_show`, timers, `ferro_close`, `ferro_quit`) on the headless platform, under the loop and the clock of the machine (the self-test of an application), with the text of the system (37.2) |

`ferro_headless_init` makes the calling thread the UI thread (any thread: the headless platform has
no main-thread rule), sets the application up with the Fluent theme in the variant `theme`
(`FERRO_THEME_LIGHT` or `FERRO_THEME_DARK`) and the accent colour `accent` (`0xAARRGGBB`; `0` is
`FERRO_HEADLESS_ACCENT`, `0xFF0078D7`), and returns. It is the host-driven mode (section 19) on the
headless platform: once per process, never after `ferro_app_run` or `ferro_app_init_hosted`
(`FERRO_INVALID_STATE`). Windows are created with `ferro_create` and shown with `ferro_show`; the
queued work runs with `ferro_run_jobs`.

`FERROUI_HEADLESS=1` sets the application up on the headless platform with Skia on the CPU at one
pixel per unit and the embedded Inter family as the default font, so no graphics device and no
display is needed; the theme, the clock and the text are the ones of a desktop application.

### 37.2 Deterministic rendering

Everything that reaches the pixels is fixed, so the same steps give the same pixels on macOS,
Windows and Linux:

- **The rasteriser** is Skia on the CPU, at one pixel per unit unless a window is scaled; no GPU and
  no graphics device of the machine is involved. This is the deliberate renderer of tests, not a
  fallback: a window of the platform of the system still renders on the GPU.
- **Fonts.** The embedded Inter family is the default font.
- **Text** is drawn as the outlines of its glyphs, read from the bytes of the font in font units
  (`skrifa`, the feature `outline-text` of `ferroui-skia`) and filled by Skia's own rasteriser: no
  font scaler of the system is involved, neither for the glyph masks nor for the outlines (their
  rounding differs: FreeType's outlines gave different edges than CoreText's and DirectWrite's in
  the first run of the goldens on three systems). Text is unhinted, antialiased in grey (never
  subpixel), with a fixed contrast (`0`) and gamma (`1`) and its baseline on the pixel grid. A
  simulated bold or oblique (a family without that face) keeps Skia's outlines.
- **The theme** is the variant and the accent given; the colour settings of the platform are fixed,
  never the system's.
- **The clock** (`ferro_headless_init` only) is manual: frames render when the caller asks, and the
  animations of the framework, the runs of `ferro_animation_start` (section 36) and the time of input
  events follow a time the caller advances (`ferro_headless_advance`).

Not fixed: text in a script Inter does not cover falls back to the fonts of the machine, and timers
(`ferro_timer_start`) keep the time of the machine.

**With `FERROUI_HEADLESS=1`.** `ferro_app_run` keeps the text of the system: Skia's font manager of
the platform (`FontMgr::new()`) creates the typefaces, the embedded Inter family included, and the
glyphs are rasterized by the text system of the operating system (CoreText on macOS, DirectWrite on
Windows, FreeType with fontconfig on Linux). The same program on the same operating system version,
processor architecture and fonts writes the same pixels, and two captures of the same window in the
same state write the same bytes; across operating systems and their versions the pixels of text
differ, as an update of the operating system can change hinting, antialiasing or the rasterizer
itself (#2256).

**Golden images.** Goldens of `ferro_headless_init` are one set for every platform (37.10). Captures
of `FERROUI_HEADLESS=1` keep their goldens in one of three ways: goldens per platform and operating
system version, where text differs between them; goldens rendered in one pinned Linux container
image of one processor architecture, with fixed fonts, which gives the same bytes wherever that
image runs (a developer machine or a runner); or a comparison with a small tolerance, where a pinned
environment is not practical.

### 37.3 Windows, frames and the clock

| Call | What it does |
| --- | --- |
| `ferro_headless_resize(window, width, height, scale)` | the size of the client area in units and the render scaling (`2.0`: a display of twice the density); the next frame has `ceil(width * scale)` by `ceil(height * scale)` pixels |
| `ferro_headless_render(window)` | runs the queued work, lays out and renders every headless window whose content changed; returns the number of the last frame of `window` (`1` for its first; unchanged when nothing changed) |
| `ferro_headless_advance(seconds)` | advances the clock, then runs the work and renders as above |
| `ferro_headless_time()` | the time of the clock in seconds (NaN, recorded, when the clock is the machine's) |

### 37.4 Input and focus

The input calls go through the input of the window as the platform's does (hit testing, pointer
capture, click counts, routed events with their tunnel and bubble routes), run the queued work and
render before and after. Their shapes are the ones the fields of section 34.1 read back.

| Call | What it simulates |
| --- | --- |
| `ferro_headless_pointer(window, action, x, y, button, modifiers)` | the mouse at `x`, `y` (units of the client area): `FERRO_HEADLESS_PRESS` or `_RELEASE` of `FERRO_BUTTON_LEFT`, `_RIGHT` or `_MIDDLE`, or `FERRO_HEADLESS_MOVE` (button `0`) |
| `ferro_headless_wheel(window, x, y, delta_x, delta_y, modifiers)` | the wheel, in lines (a notch is `1`) |
| `ferro_headless_touch(window, action, contact, x, y, modifiers)` | the touch contact `contact` (any number the caller picks; several at once are multi-touch): `_PRESS`, `_MOVE`, `_RELEASE`, `_CANCEL`; the handlers see `FERRO_POINTER_TOUCH` with an ID per contact |
| `ferro_headless_key(window, action, key, physical_key, modifiers, device)` | `_PRESS` or `_RELEASE` of `key` (the value of `Key`, as `FERRO_EVENT_KEY` reads it) at `physical_key` (`0` for none) from `FERRO_KEY_DEVICE_KEYBOARD`, `_GAMEPAD` or `_REMOTE` |
| `ferro_headless_text(window, text, length)` | text typed or committed by an input method, to the focused element |
| `ferro_headless_focused(window, &focused)` | the focused element (a handle, one reference counted), `0` for none |

`modifiers` combine `FERRO_MODIFIER_ALT`, `_CONTROL`, `_SHIFT` and `_META`. The arrows of a gamepad
or a remote move the focus by directional (XY) navigation, which keeps it inside an open dialog or
popup (#2037); `ferro_focus_move(from, direction)` (section 34.2) moves it directly.

### 37.5 The accessibility tree

`ferro_headless_accessibility(window, buffer, capacity, &length)` writes the tree a screen reader
reads (the automation peers of the controls, section 35) as JSON, with the length and the
too-small rule of `ferro_get_str`. One object per element, in the order of the tree:

```json
{"role":"Window","class":"Window","bounds":[0,0,240,120],"enabled":true,"focusable":true,"focused":false,
 "children":[{"role":"Button","name":"Save","class":"Button","bounds":[0,0,100,32],"enabled":true,
 "focusable":true,"focused":true}]}
```

`role` is the control type, `id` the automation ID, `bounds` `[x, y, width, height]` in units of the
window; `help`, `value`, `range` (`[minimum, value, maximum]`), `toggle`, `expand`, `selected` and
`children` come when the element has them. The keys are always in this order, numbers have at most
two decimals and empty texts are left out, so two snapshots of the same state are the same bytes: a
golden snapshot is compared as text.

### 37.6 Frames as shared buffers, captures and PNG

The last frame of a headless window is locked as any object with memory (section 32.1):
`ferro_buffer_lock(window, FERRO_BUFFER_READ, &buffer)` maps the memory of the frame itself, with no
copy, whatever its size. The frame is read only (`FERRO_NOT_SUPPORTED` for a lock that writes), its
`generation` is the frame number, `ferro_buffer_generation(window)` reads it without a lock, and the
memory stays valid until the release even while the window renders new frames (a new frame does not
reuse the memory of a locked one). `ferro_buffer_field` serves a language without structures, as
for a bitmap. Before the first frame a lock is `FERRO_INVALID_STATE`.

| Call | What it does |
| --- | --- |
| `ferro_headless_capture(element, scale)` | renders one element alone into a new bitmap (`ceil(width * scale)` by `ceil(height * scale)` pixels), read without a copy |
| `ferro_headless_png_write(object, path, length)` | writes a frame or a bitmap as a PNG file |
| `ferro_headless_png_encode(object, data, capacity, &length)` | the same into the caller's bytes, with the too-small rule of `ferro_get_str` |
| `ferro_headless_png_read(path, length)` | a bitmap of an image file, a golden to compare with |
| `ferro_window_capture_png(window, path, length)` | lays the shown window out, renders it and writes the frame to the file at `path` (UTF-8, as `ferro_set_str` takes text) as a PNG of the window's size, replacing the file, in one call (#2115); with the area `capture` also a window on the desktop (37.11) |

PNG encoding is the one copy of the pixels, made only when a file or bytes are asked for; the same
pixels give the same bytes.

`ferro_window_capture_png` refuses a `NULL` path (`FERRO_NULL_POINTER`), an empty one
(`FERRO_INVALID_ARGUMENT`), a handle that is not a window (`FERRO_TYPE_MISMATCH`), a window that is
not shown (`FERRO_INVALID_STATE`) and, in a library without the area `capture`, any platform other
than the headless one (`FERRO_NOT_SUPPORTED`: neither `ferro_headless_init` nor `FERROUI_HEADLESS=1`).
A file that cannot be written is `FERRO_ERROR` with the reason in `ferro_last_error`. `samples/CApi/capture_test.c`
(`make -C samples/CApi test-capture`) captures a window under `FERROUI_HEADLESS=1`, captures it
again unchanged, changes its text and its width, and checks each refusal.

### 37.7 Comparing with goldens

`ferro_headless_compare(actual, expected, tolerance, &diff)` compares two frames or bitmaps in
place, without a copy, and returns the number of pixels whose colour differs by more than
`tolerance` (`0` to `255`) in a channel: `0` is a match. A tolerance of `0` is an exact comparison;
a test that accepts a few pixels compares the count with its own limit. With `diff` not `NULL` it
also makes a bitmap of the differences (red over a faded copy of `actual`) for the report. Pixels
are compared as premultiplied RGBA, so a frame (BGRA) and a PNG read back (RGBA) are equal when
their colours are; 32-bit formats only, and images of different sizes are `FERRO_INVALID_ARGUMENT`
with the sizes in `ferro_last_error`.

A golden test of a scene:

```c
ferro_headless_init(FERRO_THEME_LIGHT, 0);
FerroHandle window = ferro_create(ferro_type_id("Window", -1));
/* ... content ... */
ferro_show(window);
ferro_headless_resize(window, 320, 200, 1.0);
ferro_headless_render(window);

FerroHandle golden = ferro_headless_png_read("goldens/form.png", -1);
if (golden == 0) {                                  /* first run, or an update */
    ferro_headless_png_write(window, "goldens/form.png", -1);
} else {
    FerroHandle diff = 0;
    int64_t differing = ferro_headless_compare(window, golden, 0, &diff);
    if (differing != 0) {
        ferro_headless_png_write(window, "out/form.actual.png", -1);
        ferro_headless_png_write(diff, "out/form.diff.png", -1);
    }
}
```

An accessibility snapshot is compared as text with its golden (37.5). `samples/CApi/headless_test.c`
(`make -C samples/CApi test-headless`) and `samples/CApi/python/headless_test.py` run such a
scenario from C and from Python, against the goldens in `samples/CApi/goldens`.

### 37.8 Ownership and threads

- Every call is a UI-thread call (`FERRO_WRONG_THREAD` elsewhere); the thread of `ferro_headless_init`
  is the UI thread.
- Handles that come back (`ferro_headless_focused`, `ferro_headless_capture`, `ferro_headless_png_read`,
  the diff of `ferro_headless_compare`) carry one reference each, released with `ferro_release`.
- The memory of a locked frame or bitmap is plain memory until its release: another thread may read
  it (a comparison of its own, an encoder) and the release is posted to the UI thread with
  `ferro_post`.
- A comparison or an encoding reads an object the caller locked for reading as it is, and refuses one
  locked for writing (`FERRO_INVALID_STATE`).

### 37.9 Performance

Locking a frame costs the same whatever its size: the lock hands out the memory the renderer wrote.
A comparison reads both images once, in place, row by row, with a comparison of memory for rows of
the same layout. `src/FerroUI.CApi/benches/headless.rs` (`cargo bench -p ferroui-capi --bench
headless`) measures, on frames of 800 by 600 pixels: a lock and release, a render and lock after a
change, a comparison of equal and of different frames, a comparison with the image of the
differences, and a PNG encoding.

### 37.10 Tests

`src/FerroUI.CApi/headless_tests/main.rs` (`cargo test -p ferroui-capi --test headless`, a process
of its own) runs the API through the exported functions: the setup and its checks; a frame locked
read only with its number; two windows of the same content compared equal, a PNG written, read back
and compared equal, a change counted with its diff image; the mouse, a tap, the focus, typed text,
Shift+Tab and gamepad keys; the clock; an element captured alone; the accessibility tree and its
stability. It also renders the golden scenes of `samples/CApi/goldens` and compares them exactly:
the workflow `capi.yml` runs it on macOS, Linux and Windows, so a golden made on one machine is
proved on the three.

### 37.11 Shown windows: the frame of the GPU renderer

A test of an application as it runs on the desktop (native menus, detached windows, views a GPU
draws) needs the frame the window shows, as its renderer drew it (#2257). The area `capture`
(section 17.1: `"abi": ["capture"]`, the feature `capture`, in the full library) extends
`ferro_window_capture_png` to the shown windows of the platform of the operating system. The call is
the same: on the headless platform it captures as 37.6 describes, and on any other platform it reads
the frame back from the renderer that drew it. The area has no calls of its own, so a binding has
nothing new to declare, and a library without it keeps the refusal of 37.6 for a window on the
desktop.

**What is captured.** The call asks the composition target of the window for the frame of the next
batch, which carries every change made before the call (a layout pass runs first), and writes it as a
PNG of the size of the window in device pixels: a window of 320 by 200 units at a scaling of `2.0`
gives a PNG of 640 by 400 pixels (`ferro_window_client_size`, section 25, reads both). The pixels are
read back from the renderer that drew them: from the layer of the target on the GPU device of the
Skia GPU backends (Metal with Graphite, OpenGL, Vulkan), or, for a target drawn directly on its
surface, from the same backend drawing into an offscreen target on the same device. The frame is never
drawn again by another renderer, and never on the CPU where the GPU drew: a backend that cannot read
its frames back is `FERRO_NOT_SUPPORTED` with the reason in `ferro_last_error`. A window drawn in
memory by a backend without a device is captured from that backend.

**Waiting.** The frame is drawn on the render thread. The call runs the loop of the UI thread in a
`DispatcherFrame` inside the call until the frame is read back: the window keeps drawing and taking
input, and posted work, timers and event handlers of the application can run before the call
returns, as in any modal loop. A target that has no frame yet (its surface is not ready, it has not
drawn its new size) is asked again for the next batch. The call waits at most 10 seconds:

| Result | When |
| --- | --- |
| `FERRO_OK` | the PNG is written |
| `FERRO_INVALID_STATE` | the window is not shown, it drew no frame within 10 seconds (a minimized window), or the application stopped while the call waited |
| `FERRO_NOT_SUPPORTED` | the renderer of the window cannot read its frame back, or the loop of the platform cannot run inside a call |
| `FERRO_ERROR` | the file cannot be written, or the render thread did not answer within 10 seconds |

**Goldens.** The pixels are those of the GPU and its driver on that machine: goldens of shown windows
are kept per platform and per GPU or driver, in a pinned environment or compared with a tolerance
(`ferro_headless_png_read` and `ferro_headless_compare`, 37.7, in a library with the area `headless`).
Compared with the headless capture of the same window, a capture shows what only the GPU path changes.

**Tests.** `src/FerroUI.CApi/tests/capture_tests.rs` checks the refusals and how the call waits for the
frame and maps the answers of the renderer. `samples/CApi/capture_window_test.c`
(`make -C samples/CApi test-capture-window`) runs an application on the desktop, shows a window,
captures it from a timer, checks that the PNG has the size of the window in device pixels, changes its
text and checks that the next capture shows it. Without a display, where the renderer cannot read
its frame back, or where the session never lets the shown window draw a frame (`FERRO_INVALID_STATE`
after 10 seconds, as on the desktop of a hosted macOS runner), it says it skipped; once a frame is
captured, every check of the frame must pass. The workflow `capi.yml` runs it on macOS and on Linux
under Xvfb.