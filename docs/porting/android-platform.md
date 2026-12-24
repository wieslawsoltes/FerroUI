# The Android platform

The design of the Android backend of FerroUI, the decisions it rests on, the file table of the port and its stages. Upstream: `src/Android/Avalonia.Android` (58 files, 88 types, 447 members, 7068 lines) at the tracked commit (`TRACKING.md`), and the host of the sample, `samples/ControlCatalog.Android`.

Marks, as in the other platform documents: **[V]** verified from sources (the upstream files, the sources of a crate in the cargo registry, `cargo info`, the files of the SDK), **[M]** measured here (a build or a test run on the development machine, a Mac), **[E]** shown by a run on the emulator (the scripts of section 10, run on 2026-10-10: section 10.1), **[R]** recalled and not verified here.

## 1. What is ported, and the crate

| Crate | Directory | Upstream | Enabled by |
|---|---|---|---|
| `ferroui-android` | `src/Android/FerroUI.Android` | `Avalonia.Android` | `AppBuilder::use_android()` (`AndroidApplicationExtensions`) |

The crate depends on `ferroui-base`, `ferroui-controls`, `ferroui-opengl` (the EGL of the framework), `ferroui-skia` and `ferroui-harfbuzz` (upstream's project references Skia and HarfBuzz and `UseAndroid` selects both), `bitflags`, and on Android on `jni-sys` and `libc` (section 2). It carries a Java source tree (`java/`, section 3) that the packaging script compiles (section 9).

Upstream builds on three AndroidX libraries (AppCompat, Window, DocumentFile; the sample also on Core SplashScreen). The port uses the classes of the platform only (section 3.3).

## 2. How Rust meets the Android framework

Upstream is managed code that derives from classes of the framework: an `Application`, an `Activity`, a `FrameLayout` (the view), a `SurfaceView`, a `BaseInputConnection`, listeners and callbacks. A Rust library cannot derive from a Java class. Two ways exist.

| | A native activity (`android-activity` 0.6.1, MIT or Apache-2.0 **[V]**) | A Java layer in the repository and JNI |
|---|---|---|
| Java in the application | none with `NativeActivity`; `GameActivity` is a Java class of an AndroidX library (Gradle and Maven to get it) | six classes of the port, compiled by `javac` and `d8` of the SDK |
| Structure | one activity that owns the window; the library gives an event loop of its own on a second thread, with the Java main thread elsewhere | upstream's: an application class, activities, a view in the view hierarchy, a surface view under it |
| A view | none: no `View` of the application exists, so the framework cannot be embedded in a layout, and a second activity or a native control host has nothing to attach to | `FerroView` is a `FrameLayout`: it embeds (`AvaloniaView` is public API upstream) and hosts native views |
| Input method | `NativeActivity` has no `InputConnection` (soft keyboard text arrives as key events, no composition, no surrounding text); `GameActivity` has `GameTextInput`, a fixed editor model of its own | `onCreateInputConnection` of the view returns the port of upstream's `AvaloniaInputConnection` (stage 2) |
| Threads | the application runs on a thread that is not the main thread: the dispatcher would not be on the main looper, and every call into the view system would have to be marshalled | the UI thread of the framework is the main thread, as upstream: the dispatcher is a `Handler` of the main looper |
| Insets, storage access framework, clipboard, back button | each needs Java calls anyway (through JNI by hand, without a Java class to receive a callback) | callbacks arrive in Java classes of the port and are forwarded |
| Dependencies | `android-activity`, `ndk`, `ndk-sys`, `ndk-context`, `jni`, `libc`, and more | `jni-sys` |
| Build without Gradle | yes | yes: `javac`, `d8`, `aapt2`, `zipalign`, `apksigner` (section 9) |

**Decision: the Java layer.** The port is exact, and upstream's structure is view-based: the input connection needs a `View`, the native control host needs a `ViewGroup`, the insets, the visibility and the configuration arrive as overrides of a view, and the dispatcher is the main looper. A native activity would give a backend with another shape and without an input method. The Java layer is small because it only receives and forwards: each class mirrors one upstream class, holds no state beyond the number of its Rust object, and calls a native method for every override upstream has; the logic stays in Rust, in the file of the upstream class.

### 2.1 JNI: `jni-sys`, and one module of safe functions

| Crate | Version **[V]** | Licence **[V]** | What it is |
|---|---|---|---|
| `jni` | 0.22.4 | MIT or Apache-2.0 | a safe wrapper: environments and references with lifetimes, exceptions as errors; since 0.22 with a procedural macro crate for names and signatures; depends on `jni-sys`, `jni-macros`, `combine`, `simd_cesu8`, `thiserror`, `log`, `cfg-if` and, to build, `walkdir` |
| `jni-sys` | 0.4.1 | MIT or Apache-2.0 | the declarations of `jni.h`; depends on `jni-sys-macros` |

The backend uses **`jni-sys` 0.4.1** (pinned), for the reasons the Windows backend uses `windows-sys` and the Linux backend `x11-dl` (`win32-platform.md` 2.1, `x11-platform.md` 2):

- What the backend needs of JNI is some thirty functions (classes, method lookups, calls with an argument array, global references, strings, arrays, exceptions, native method registration, thread attachment), all called from one module.
- `interop/java.rs` is that module, the counterpart of `xlib.rs` and `unmanaged_methods.rs`: every JNI call is a safe function there, with its safety argument. A Java object is a value that owns a global reference (`JavaObject`, released when dropped) or a local reference valid for the current native call (`JavaLocal`); a method is called by name and signature, and the arguments are checked against the signature before the call, because a call with arguments of other types than the signature states is undefined behaviour in JNI; an exception after a call is described to the log, cleared and returned as an error. Outside the module there is no `unsafe` for Java.
- One dependency instead of nine, and no second model of references beside the one the module needs.

### 2.2 The NDK: declarations in the file upstream has them in

Upstream declares the functions of `libandroid` it calls itself (`AndroidFramebuffer.cs`: `ANativeWindow_fromSurface`, `ANativeWindow_lock`, `ANativeWindow_unlockAndPost`, `AChoreographer_getInstance`, `AChoreographer_postFrameCallback64` and five more). The port does the same in `interop/ndk.rs` (twelve functions of `libandroid` and `liblog`, each a safe function with its argument), so the crates `ndk` 0.9.0 and `ndk-sys` 0.6.0 (both MIT or Apache-2.0 **[V]**) are not needed. `libc` (already in the workspace) gives `dlopen` and `dlsym` for the EGL library and for the one function of the NDK that is newer than the API level the library is linked against (section 5).

### 2.3 How the library is loaded and finds its application

- The native code of an application is one shared library (`crate-type = ["cdylib"]`). The manifest of the application names it in a meta-data element (`org.ferroui.android.library`), and `FerroApplication.onCreate` loads it with `System.loadLibrary`.
- The library exports one symbol, `JNI_OnLoad`, which the application writes with a macro: `ferroui_android::android_application!(build)`, where `build` is a function that returns the application builder (upstream's `CreateAppBuilder` and `CustomizeAppBuilder` of `AvaloniaAndroidApplication<TApp>`). `JNI_OnLoad` keeps the virtual machine, resolves the classes of the Java layer and registers their native methods with `RegisterNatives`. Nothing else has to be exported, so nothing depends on how the linker treats the symbols of a dependency.
- `FerroApplication.onCreate` then calls its native method, which is upstream's `InitializeAppLifetime`: the builder, an `ApplicationLifetime`, `setup_with_lifetime`.
- A panic must not cross into Java frames. Every native method runs under a guard that catches it, writes it to the log under the tag `ferroui` and throws a Java `RuntimeException` with the message, so the application stops as an application with an uncaught managed exception does upstream.

## 3. The Java layer

Package `org.ferroui.android`, sources in `src/Android/FerroUI.Android/java/org/ferroui/android/`.

| Java class | Derives from | Upstream class | What it forwards |
|---|---|---|---|
| `FerroApplication` | `android.app.Application` | `AvaloniaAndroidApplication<TApp>` | `onCreate` (after loading the library) |
| `FerroActivity` | `android.app.Activity` | `AvaloniaActivity`, and the `BackPressedCallback` it registers | `onCreate`, `onStart`, `onStop`, `onResume`, `onDestroy`, `onNewIntent` (and the intent the activity was created with), `onActivityResult`, `onRequestPermissionsResult`, `onBackPressed`, and the back callback of the window (API 33) |
| `FerroMainActivity` | `FerroActivity` | `AvaloniaMainActivity` | states that it is the main activity |
| `FerroView` | `android.widget.FrameLayout` | `AvaloniaView` (both parts) | `onAttachedToWindow`, `onVisibilityAggregated`, `onVisibilityChanged`, `onConfigurationChanged`, the focus change of the view, the global layout, `dispatchTouchEvent`, `dispatchGenericPointerEvent`, `dispatchHoverEvent`, `dispatchKeyEvent`, `onCreateInputConnection` |
| `FerroSurfaceView` | `android.view.SurfaceView`, `SurfaceHolder.Callback2` | `InvalidationAwareSurfaceView` and `TopLevelImpl.SurfaceViewImpl` | the five callbacks of the surface holder; `dispatchDraw` clears the canvas (upstream's workaround, which is drawing code of the view and stays in Java) |
| `MainLooperBridge` | `MessageQueue.IdleHandler` | the `Handler`, the three `Runnable`s and the `IdleHandler` of `AndroidDispatcherImpl` | the signal, the timer and the idle callback of the main looper |
| `FerroInputConnection` | `android.view.inputmethod.InputConnection` | `AvaloniaInputConnection` | every call of the input method of the system that upstream answers with more than a constant (section 7.1) |
| `ConfigurationChangedReceiver` | `android.content.BroadcastReceiver` | `AndroidPlatformSettings.ConfigurationChangedReceiver` | `onReceive` of `ACTION_CONFIGURATION_CHANGED` |
| `FerroAccessHelper` | `View.AccessibilityDelegate`, with an `AccessibilityNodeProvider` | `AvaloniaAccessHelper`, and what it inherits from `ExploreByTouchHelper` of AndroidX | the node of a virtual view, its actions, the focused virtual view; the hover events and the focus changes of the view (section 7.3) |
| `NativeClickListener` | `View.OnClickListener` | (the event binding of the managed runtime) | `onClick`, for a view an application written in Rust creates (`interop::listeners`) |
| `FerroDragListener` | `View.OnDragListener` | `AndroidDragDrop` (the listener half) | `onDrag` of the surface view (action, point, result, whether the drag is the view's own, the event for its description, clip data and drop permissions); `startDrag` starts a drag of the application with the listener as its local state |
| `ClipboardChangeListener` | `ClipboardManager.OnPrimaryClipChangedListener` | (none: WinUI's `Clipboard.ContentChanged`, #1264) | `onPrimaryClipChanged`, through `NativeCallback`, for `IClipboard::content_changed` while the application listens |
| `StorageHelper` | (static) | the calls of `AndroidStorageItem` and `AndroidStorageProvider` that upstream wraps in `try`/`catch`, and the queries `DocumentFile` makes | the columns of a document, the children of a tree, create, delete and move of a document, the persistable permissions, the descriptors of the streams; an exception is caught in Java and its text kept for the native side |
| `FerroPrintAdapter` | `android.print.PrintDocumentAdapter` | (FerroUI addition, #1890, feature `printing`) | `onLayout`, `onWrite` and `onFinish` of the print UI of the system for `AndroidPrintProvider`; the native side answers through the result callbacks |
| `CredentialHelper` | (static) | (FerroUI addition, #1821) | passkeys on the credential manager of the system (API 34): the creation and get requests with the WebAuthn JSON, the outcome through `NativeCallback`; an exception is caught in Java and delivered as an error |
| `SpellCheckerHelper` | `SpellCheckerSession.SpellCheckerSessionListener` | (none: upstream's Android platform has no spell checker) | the results of `getSentenceSuggestions` of the session of the spell checker of the system: the words that look like typos with their suggestions (`spell_checker.rs`, #1261); looked up and registered only when the application asks for the spell checker (`use_platform_spell_checker`), not when the library is loaded |
| `ImageFetch` | (none) | (FerroUI addition, #1906) | one download of an `http:` or `https:` image on `HttpURLConnection` for `AndroidImageFetcher`: open, read in chunks, cancel from another thread, close; an exception is caught in Java and its text kept for the native side |
| `PlatformHelper` | (static) | calls upstream makes inline on framework objects that return more than one value, or that set fields | the insets of a window, the displays, the system features, the insets listener and the insets animation callback of the decor view, the colour and input values of the platform settings, the fields of an `EditorInfo`, an `ExtractedText`, the layout parameters of a native control |

### 3.1 Objects on both sides

A Rust object that has a Java object owns a global reference to it. A Java object that calls back holds a `long`, the number under which its Rust object is registered on the UI thread (a map of the thread, to weak references for views and top-levels and to strong references for activities, which live from `onCreate` to `onDestroy`). A native method looks its object up by the number and does nothing when it is gone. No address of a Rust object is ever given to Java.

Construction runs in upstream's order, driven from Rust: `FerroActivity::on_create` creates the Rust `FerroView`, whose constructor creates the Java view, the top-level (which creates the Java surface view), adds the surface view to the view, creates and prepares the `EmbeddableControlRoot`, sets the transparent background and sends the configuration.

### 3.2 Events are copied in Java and translated in Rust

A `MotionEvent` is a Java object with some forty getters, valid only during the call. `FerroView` copies what upstream's helper reads into primitive arguments and two arrays (per pointer: id, tool type, x, y, pressure, orientation; then the history of each pointer) and passes them in one native call; `AndroidMotionEventsHelper` in Rust translates the copy, which makes the translation a function of values that the host tests run. Upstream reads the history lazily from the event; the copy reads it eagerly, because the event is recycled after the call.

### 3.3 Without AndroidX

| Upstream uses | The port uses | Difference |
|---|---|---|
| `AppCompatActivity` | `android.app.Activity` | no AppCompat theme and no local night mode: `SetFrameThemeVariant` sets the system bar theme only. An activity of the platform has no night mode of its own (the platform has an application-wide one from API 31, `UiModeManager.setApplicationNightMode`, which upstream's comment rules out for the reason it gives against `DefaultNightMode`: the application would stop following the system). Open. |
| `OnBackPressedDispatcher`, `OnBackPressedCallback` | `OnBackInvokedDispatcher` with an `OnBackInvokedCallback` of default priority (API 33), or an `OnBackAnimationCallback` that follows the predictive back gesture (API 34), registered only while the application takes a back (#1825); `onBackPressed` below | upstream's callback disables itself and asks the dispatcher again to reach the default action; the port calls the default action of the activity (`super.onBackPressed()`), which on API 36 finishes a main activity **[E]** |
| `ViewCompat`, `WindowCompat`, `WindowInsetsCompat`, `WindowInsetsControllerCompat`, `WindowInsetsAnimationCompat` | `WindowInsets`, `WindowInsetsController`, `WindowInsetsAnimation` of the platform (API 30); below API 30 the deprecated calls the compatibility classes make themselves | below API 30 the input method counts as visible when the system window inset at the bottom exceeds the stable one, and its state follows the global layout of the decor view (written, never run: the emulator is API 36) |
| `WindowMetricsCalculator` (AndroidX Window) | `WindowManager.getMaximumWindowMetrics` (API 30), which is what the calculator calls there | none on API 30 and later |
| `ExploreByTouchHelper` (AndroidX custom view) | `View.AccessibilityDelegate` with an `AccessibilityNodeProvider` of the platform; the state and the rules of the library class in `explore_by_touch_helper.rs` | moving the keyboard focus between virtual views with the direction keys and the tab key is not built (section 7.3) |
| `DocumentFile` | `DocumentsContract` | stage 2d |
| `ContextCompat.RegisterReceiver(..., ReceiverNotExported)` | `Context.registerReceiver` with `RECEIVER_NOT_EXPORTED` (API 33), without a flag below | none: the broadcast of a configuration change is one only the system sends |
| `DragStartHelper` (AndroidX core) | `View.startDragAndDrop` (API 24) when the clip data of the drag is made | upstream starts the drag at the next drag gesture of the pointer that is down (a mouse move with the button pressed or a long press); the port starts it when `do_drag_drop_async` is first polled, while that pointer is still down, and the drag source of the framework has already decided that the gesture is a drag |

The API level: the native code is built for API 26 (the level the published Skia binaries are built for, section 5), so `minSdkVersion` is 26; upstream's is 21. The target is API 36.

## 4. Threads

| Thread | What runs on it | Upstream |
|---|---|---|
| The main thread of the application (the UI thread) | everything of the framework that is not rendering; every call into the view system; every native method of the Java layer | the same |
| `Choreographer Thread` | a looper of its own with the `AChoreographer` of the NDK; the frame callback notes the frame time and wakes the render thread | the same (`ChoreographerTimer.Loop`) |
| `Render Thread` | waits for the frame event and calls the tick of the render loop: the compositor renders here (`render-thread.md`) | the same (`ChoreographerTimer.RenderLoop`) |

**The dispatcher** (`AndroidDispatcherImpl`: explicit background processing and pending input, as upstream) is a `Handler` of the main looper, held by `MainLooperBridge`. A signal posts the signal runnable unless one is already posted (an atomic flag); the timer posts the timer runnable with a delay; the idle handler of the message queue raises the background processing and, when more was requested, looks at the queue (`MessageQueue.isIdle`) as upstream does to decide whether to run again. The part other threads use is the signal: `IDispatcherSignal` holds the bridge object and posts through JNI, attaching its thread to the virtual machine the first time (a thread that was attached this way detaches when it ends). There is no loop to run: the looper of the system is the loop, and `setup_with_lifetime` returns to it.

**The render timer** (`ChoreographerTimer`) is upstream's: two threads, a lock around the pending flag and the last frame time, an auto-reset event between them, `runs_in_background` true. The frame callback is the 64-bit one where the system has it (API 29), looked up at run time because the library is linked against API 26.

**What crosses to the render thread** is `Send + Sync` by construction: the surfaces of a top-level hold what the surface view publishes of itself (`SurfaceShared`: the native window under a lock, the size and the scaling as atomics), never the view. The native window is counted: the software framebuffer and the EGL surface each hold a reference of their own while they use it, so the surface can be destroyed on the UI thread while a frame is in flight (upstream releases the window in `SurfaceDestroyed` without that; a deviation toward safety, recorded in DEVIATIONS.md).

## 5. Skia and HarfBuzz for Android

- **A Skia binary is published for the target with Ganesh on OpenGL [M].** `cargo build -p ferroui-skia --target aarch64-linux-android` with the feature `gl` of the bindings (a target table of the manifest of the Skia backend, beside the Apple, browser and Windows tables) fetched `skia-binaries-b7f043e0b1e2a850e702-aarch64-linux-android-ganesh-gl-jpegd-jpege-pdf.tar.gz` from the release `0.153.3` of `rust-skia/skia-binaries` and linked it; nothing was built from source. The key is the commit of the bindings, the target and the sorted features (`build_support/binary_cache/binaries.rs` **[V]**). For `x86_64-linux-android` the same key with that target is asked for; whether it is published is shown by the first build for that target (the CI job of section 12 is ARM64 only until then) **[R]**.
- What the binary is **[V]** (`build_support/platform/android.rs`): built for API 26 ("the first one with full Vulkan support"), with FreeType (embedded) and the font manager of Android (`skia_enable_fontmgr_android`), which reads the font configuration of the system (`/system/etc/fonts.xml`) and the fonts under `/system/fonts`; it links `log`, `android`, `c++_static`, `c++abi`, and with `gl` also `EGL` and `GLESv2`. The C++ runtime is static: no `libc++_shared.so` is packaged.
- **A build from source must never start.** The build script of the bindings falls back to it when the download fails, and for Android it then reads the variable `ANDROID_NDK`. The scripts of this backend do not set that variable (the linker and the compilers are named through cargo's own variables), so the fall-back stops at once with "ANDROID_NDK variable not set" instead of compiling for an hour.
- **The Skia backend** gains one line of configuration: `ferro_skia_ganesh_gl` is set for `target_os = "android"` (`build.rs`), so its Ganesh GPU (`gpu/open_gl`, built for the browser and for Windows until now) is built for Android. Nothing else of the backend changed.
- **HarfBuzz builds for the target [M]**: `harfbuzz-sys` 0.8.0 compiles its bundled sources with the `cc` crate and the clang of the NDK (`CC_aarch64_linux_android`, `CXX_...`, `AR_...`).
- The base, controls and OpenGL crates compile for the target unchanged **[M]**.

### 5.1 Thread-local storage: one table per thread, and stable Rust (decided 2026-10-15)

**The problem.** Found by the first run on the emulator **[E]** (2026-10-10): the application aborted while the application object registered its services, in `std::sys::thread_local::key::racy::LazyKey::lazy_init`, reached from `std::sys::thread_local::os::Storage::get` for the cell of a routed event of the input element.

- The Android targets of Rust are not marked as having thread-local statics. The target specification of `aarch64-linux-android` says `"tls-model": "emulated"` and has no `has-thread-local`, in 1.90.0, in 1.99.0 and in the nightly of 2026-06-30 alike **[V]** (`rustc --print target-spec-json`, `rustc --print cfg`), whatever the API level.
- The standard library as it is distributed for these targets therefore keeps every `thread_local!` variable under a key of the C library of its own (`pthread_key_create`), created when the variable is first used on any thread. Bionic has 128 such keys for a process (`PTHREAD_KEYS_MAX`), and the virtual machine and the system libraries hold some of them **[R]**.
- The class model keeps its definitions per thread (`PORTING-GUIDE.md`, "Threading model"): four macros of `ferroui-base` expanded to a thread-local cell per use (`ferro_property!`, 871 uses; `ferro_routed_event!`, 110; the class registration of `ferro_class!`, 460, and of `ferro_static_type!`, 26), and 322 more `thread_local!` were written out in 31 crates. An application passed 128 before its first control existed.

Until this decision the native library was built with a nightly toolchain, `-Zbuild-std` and `-Zhas-thread-local=yes` (alternative (a) of the analysis: emulated TLS, one key for all variables). Native ELF TLS (alternative (c): bionic has it from API 29) is not reachable from stable Rust either; it becomes possible by itself if a future Rust marks the Android targets as having thread-local statics, and then needs no change here.

**The decision (alternative (b), the owner, 2026-10-15).** The framework takes no key of the C library per variable: every thread-local variable of the workspace is declared with `ferroui_base::ferro_thread_local!`, which on Android is a slot of one table per thread. The native library is built with the stable toolchain and the standard library as it is distributed (`scripts/android/apk.sh`; section 9).

**How it is done** (`src/FerroUI.Base/ferro_thread_local.rs` and `ferro_thread_local/table.rs`):

- `ferro_thread_local!` has the grammar of `thread_local!` (several declarations, attributes, visibility, `const { }` initialisers). On every target but Android it expands to `::std::thread_local!` with the declarations unchanged: nothing differs in behaviour or cost there. `ferroui_base::ferro_thread_local::LocalKey` and `AccessError` are the types of the standard library there, and those of the table on Android; a signature that names the type of a variable names these.
- On Android a declaration is a constant, as with the standard library (so it may stand in an `impl` block, and `&NAME` is a `&'static`), of type `LocalKey<T>`: it holds a function that returns the static state of the declaration, its initialiser and an index. The index is taken once, at the first use on any thread, from a static atomic counter.
- The table of a thread is a vector of slots (empty, a boxed value, or destroyed) and the list of the values with a destructor in the order of their creation. It is created at the first use on the thread and found through **one** key of the C library for the process (`pthread_key_create` with a destructor; `pthread_getspecific` on every access). A value is created by its initialiser at its first use on the thread; `set` of a `Cell` or `RefCell` variable creates it from the value given without running the initialiser, as the standard library does.
- No borrow of the table is held while an initialiser or a destructor runs: an initialiser may use other variables, which may grow the table (the values are boxed, so the references `with` hands out stay valid). An initialiser that uses its own variable creates a value that the value it returns then replaces and drops, as with `thread_local!`.
- When the thread ends, the destructor of the key sets the table back into the key (the C library cleared it before the call), destroys the values that have a destructor in the reverse order of their creation (a value created meanwhile is destroyed in its turn), marks the key destroyed and frees the table with the values that have no destructor. A destroyed variable cannot be used again on the thread: `try_with` returns `AccessError`, and `with` panics with the message of the standard library ("cannot access a Thread Local Storage value during or after destruction: AccessError"). A variable not destroyed yet, and every variable of a type without a destructor, stays usable from a destructor until the end, as with `thread_local!` on targets with thread-local statics. A panic out of a destructor aborts the process, as it does for the standard library.
- What an access costs on Android: the read of the key (`pthread_getspecific`), a bounds check and the state of the slot, on a path that is inlined even in a development build; the emulated TLS of the nightly build read a key and an array the same way (`__emutls_get_address`). Creating a value is a cold path, and costs one allocation per variable per thread. Measured on the host **[M]** (development build, macOS, 2026-10-15, three rounds each): the unit tests of `ferroui-base` and `ferroui-controls` take 1.0 to 1.2 s and 5.3 to 5.9 s with `thread_local!` (native thread-local storage) and 1.2 to 1.4 s and 6.2 to 7.5 s with the table; before the path was inlined the table was about one and a half times slower.

**What was converted.** The four macro sites (`$crate::ferro_thread_local!`) and the 322 written-out declarations, by `scripts/android/convert-thread-locals.py` (idempotent; it is run again after a rebase, and `--check` is the conventions check): ferroui-base 108, controls 51, Win32 32, browser 21, Android 16, ControlCatalog 11, headless 10, the markup loader 8, the markup tests 8, iOS 7, markup XAML 6, X11 5, Skia 5, the integration test application 4, the framebuffer 4, Native, OpenGL, Wayland and the benchmarks 3 each, the designer support and the render tests 2 each, and one in each of BindingDemo, ControlCatalog.Browser, RenderDemo, TextTestApp, the dialogs, FreeDesktop, HarfBuzz, markup, Vello and the leak tests. The crates of the platforms that never run on Android are converted too, so that the rule has no exceptions by platform. Three signatures that named `std::thread::LocalKey` name `ferroui_base::ferro_thread_local::LocalKey`. What keeps `thread_local!` (the allow-list of the script): the definition of the macro and the tests of the table (which compare it with a variable of the standard library), and XamlX (`external/XamlX`, two variables in one declaration), a third-party compiler without a dependency on the framework that no Android application of the repository links.

**The count of keys [M].** `scripts/android/tls-keys.sh` reads the symbol table of the built library and lists what creates a key: the storage of every `thread_local!` of the standard library or of a dependency, the thread-local pointers and the clean-up key of the standard library, the table, and the emulated TLS of the compiler runtime (one key for all the C++ `thread_local` variables of Skia, of libjpeg and of the C++ runtime). `apk.sh` runs it on every build and fails above 16. For the smoke application and the ControlCatalog (debug, stable 1.90.0, 2026-10-15) the count is **9**, the same for both:

| Key | From |
|---|---|
| `ferroui_base::ferro_thread_local::table::KEY` | every thread-local variable of the framework and of the application's crates that use the macro |
| `std::thread::current::CURRENT`, `std::thread::current::id::ID`, `guard::key::enable::CLEANUP` | the standard library: the current thread, its id, the clean-up of a thread |
| `OUTPUT_CAPTURE`, `LOCAL_PANIC_COUNT`, `SPAWN_HOOKS`, `RandomState::new::KEYS` | `thread_local!` of the standard library (captured output, panics, spawn hooks, the keys of `HashMap`) |
| `emutls_pthread_key` | the emulated TLS of the compiler runtime, for the C and C++ code (8 variables) |

A disassembly of the catalog library (`tls-keys.sh --callers`) finds three callers of `pthread_key_create`: the table, the lazy key of the standard library and the emulated TLS, so nothing else creates keys. No dependency that an Android application links declares a `thread_local!` there: `skia-safe` has one only for Vulkan (not built for Android) and `sysinfo` only for FreeBSD and Windows. The count is an upper bound for the library (a key is created when its variable is first used); the virtual machine and the system libraries hold their own **[R]**. The library needs the same seven system libraries as before; `__emutls_get_address` is resolved from the compiler runtime, which the clang of the NDK links last, so the link line needs nothing beyond what cargo passes (with the nightly build the runtime had to come first, `-Zpre-link-args`, because the standard library then used emulated TLS too).

**Verified.** On the host: the tests of the table (`ferroui-base`, `tests/ferro_thread_local_tests.rs`: laziness, isolation per thread, initialisers that use other variables and their own, the order of destruction, access from destructors, the error and the panic compared with those of the standard library, 140 variables in one table, a declaration in an `impl` block); and the whole framework against the table: with `RUSTFLAGS="--cfg ferro_tls_table"` every `ferro_thread_local!` of a build on Linux or macOS uses the table, and `cargo check --workspace --tests` and the test suites of `ferroui-base` (4362), `ferroui-controls` (4358), `ferroui-headless` (89), `ferroui-markup-xaml` (196), the markup tests (598) and the ControlCatalog (959) pass with it. On the emulator **[E]**: the smoke application passes every check in both rendering modes and the catalog shows its pages, as the nightly build does (section 10.6).

**The rule for new code.** A thread-local variable is declared with `ferroui_base::ferro_thread_local!` (inside `ferroui-base`, `crate::ferro_thread_local!`; inside a macro of the base crate, `$crate::ferro_thread_local!`), never with `thread_local!`, and a signature names `ferroui_base::ferro_thread_local::LocalKey`. The conventions job of CI fails on a `thread_local!` or a `std::thread::LocalKey` outside the allow-list of `scripts/android/convert-thread-locals.py`; the CI job `android` fails when a library takes more than 16 keys. An application's own `thread_local!` still works on Android: each takes one key.

## 6. Rendering

`AndroidPlatformOptions::rendering_mode` is upstream's list with upstream's default: EGL, then software. The platform takes the first mode that initialises; a list in which nothing does is an error with upstream's message.

| Mode | How it draws | Stage |
|---|---|---|
| `Software` | `FramebufferManager`: the renderer draws into the buffer `ANativeWindow_lock` returns (RGBA 8888 premultiplied, or RGB 565 opaque, as the window says) and `ANativeWindow_unlockAndPost` shows it | 1 |
| `Egl` | OpenGL ES through the EGL of the system on the native window; Skia's Ganesh on that context | 1 |
| `Vulkan` | `VulkanSupport` (`platform/vulkan/`): the platform graphics of `ferroui-vulkan` over the loader of the system (`libvulkan.so`, opened at run time), presenting through `VK_KHR_android_surface` to the native window of the surface view; Skia's Ganesh on the device | built (section 6.1); only when an application names it, with the feature `vulkan` |

**EGL.** Upstream calls `EglPlatformGraphics.TryCreate()`, whose display loads `libEGL.so` by name. The EGL of the port (`ferroui-opengl`) took a loader function instead of a library name when this backend was written (it has `EglInterface::new_default` and `EglPlatformGraphics::try_create_default` since 2026-10-15), and its platform graphics are bound to the thread that created them, because a display and a context are objects of one thread there. On Android the compositor renders on the render thread, so the backend has platform graphics of its own (`android_egl.rs`), written like the ones of ANGLE on Windows (`win32-platform.md` 6.1, "Threads"): the graphics hold nothing of a thread; a context loads the interface (`dlopen("libEGL.so")`, entry points by `dlsym` and then `eglGetProcAddress`) and creates its display object on the thread that asks for it. The display of the system is one per process and counted (`eglInitialize`/`eglTerminate`), so a display object per context is the same display. The platform probes once on the UI thread (a display, a context, made current, disposed), as `TryCreate` does by creating the display.

### 6.1 Vulkan

As upstream, the mode is in the loop of the platform and in no default order: an application names it in `AndroidPlatformOptions::rendering_mode` (with or without fallbacks behind it), and `VulkanOptions` registered with the application builder reach `VulkanSupport::try_initialize`, as upstream reads them from the locator.

- **The two files.** `vulkan_support.rs` is `VulkanSupport.cs`: the lookup of the loader, `try_initialize` (the instance extension `VK_KHR_android_surface`, the surface factory as the platform feature, no surface for asking the devices, as upstream), the factory, the surface (scaling and size of the surface view, `create_surface`) and `create_android_surface`, which refuses a null window with upstream's message. `vulkan_native_interop.rs` is `VulkanNativeInterop.cs`: the entry point `vkCreateAndroidSurfaceKHR` resolved through the instance, and the structure, both those of `ash` (`ash::khr::android_surface`, `vk::AndroidSurfaceCreateInfoKHR`), as on X11.
- **Which surface.** Upstream's factory takes any surface that is a native handle surface; the only one among the surfaces of a top-level is the surface view (`SurfaceViewHandle`), which the factory recognises by its type, as the X11 factory does its window.
- **The native window.** The surface of Vulkan is created with a counted reference to the native window held for the time of the call (`SurfaceViewHandle::native_window`), as the framebuffer and the EGL surface hold one (section 4); upstream passes the address the view holds. The Vulkan surface takes a reference of its own.
- **Skia.** The feature `vulkan` of `ferroui-android` turns on the feature `vulkan` of `ferroui-skia`: the Skia dependency then has Ganesh on OpenGL ES and Ganesh on Vulkan, the published binary `ganesh-gl-jpegd-jpege-pdf-vulkan` for the target, and nothing is compiled from source **[M]** (the build of the smoke application with the feature fetched `skia-binaries-b7f043e0b1e2a850e702-aarch64-linux-android-ganesh-gl-jpegd-jpege-pdf-vulkan.tar.gz`; the binary links no Vulkan library, so the package still needs libraries of the system only; the stripped library of the smoke application grew from 70 to 72 MB, the package stayed at 14 MB).
- **The default does not change.** Without the feature the Skia dependency is the binary with OpenGL ES alone, as before, and the default order of the rendering modes is upstream's (EGL, then software) with or without it. Without the feature a list that names `Vulkan` passes the mode over with a warning in the area `Vulkan` that names the feature: the graphics would initialise, and the Skia backend would have no GPU for them (`DEVIATIONS.md`).
- **Thread-local storage.** Nothing of the mode declares a thread-local variable (section 5.1); the loader and the bindings declare none either.

**The surface of a top-level** is, as upstream, three surfaces: an `EglGlPlatformSurface` over what the surface view publishes (handle, size, scaling; waits skipped), the framebuffer manager, and the handle of the native window. The renderer takes the first it can use.

**Emulator.** The scripts start the emulator with `-gpu swiftshader_indirect` by default: a software implementation of OpenGL ES inside the emulator, which needs neither a window nor the GPU of the host, so a headless run draws the same on every machine; `--gpu host` selects the host GPU. On Apple Silicon the default works without a window **[E]**: the emulator reports `gles_mode_selected:swangle` (ANGLE on the Vulkan of SwiftShader), and the EGL mode of the platform draws through it. `--gpu host` was not tried.

## 7. The top-level, the view and input

- **`TopLevelImpl`** (`platform/skia_platform/top_level_impl.rs`): client size and scaling from the surface view (the frame of the surface holder and the density of the display metrics), the callbacks, the surfaces, the features (stage 1: the insets manager and the input pane, the screens; the others arrive with their stage), transparency levels (stage 2 beyond `None`), `SurfaceRedrawNeeded` as a synchronous paint, and `SurfaceRedrawNeededAsync` finished when the frame of the new size is rendered. Upstream runs the `drawingFinished` of `SurfaceRedrawNeededAsync` through `Compositor.RequestCompositionUpdate`, which calls it before the next batch is committed: the system was told the drawing was finished before the frame of the new size existed and showed the old frame stretched or cropped. The port runs it when the batch of the next commit has been rendered (`rendered().on_completed`, on the render thread) and asks the render loop for that frame out of turn (issue 476, cooperative resize). Measured on the emulator (API 36) with a log of each frame's size: at the start and after each rotation, `drawingFinished` came before the frame of the new size with upstream's order and after it with the port's.
- **`FerroView`** (`ferro_view.rs`): rendering starts when the surface exists and the view is visible and stops when either ends (`on_visibility_changed`), which is also how a destroyed surface stops the renderer.
- **Pointer input** (`AndroidMotionEventsHelper`): touch, pen and mouse devices by tool type; `Move` raises one event per pointer with the history as intermediate points; down and up by action and tool type (a finger: touch begin and end with the pointer id, so several fingers are several pointers); button press and release by the action button; scroll from the two scroll axes; cancel; modifiers from the meta state and the button state; positions divided by the scaling; pressure capped at one.
- **Keyboard** (`AndroidKeyboardEventsHelper`, stage 2a): `dispatchKeyEvent` of the Java view copies what upstream reads of a `KeyEvent` (time, action, key code, scan code, the character of the key with its meta state, the repeat count, control and shift, the characters of an event of several characters, the sources and the keyboard type of the device), and the helper translates the copy: a raw key event with the key of the key code (`AndroidKeyboardDevice.ConvertKey`, 112 key codes), the physical key of the scan code (`AndroidKeyInterop`, 162 scan codes), the key symbol and the device type, then a raw text event for a key down whose character is 32 or above. The key codes, actions, sources, input types and editor flags written in the sources were compared with `android.jar` of API 36 (`javap -constants`) **[M]**. Two things are upstream's and kept: the modifiers are control and shift only, and the device type test ("any bit in common" with the sources of a joystick or a gamepad) is true for every device with keys, so a key of an alphabetic keyboard has the device type of a gamepad. A key the shell injects has no scan code: no physical key, and for the enter key no key symbol **[E]**.
- **The view takes keys when it is focusable**, which upstream's input method makes it in its constructor; before stage 2b no key reached the view **[E]**.
- **Platform settings** (`AndroidPlatformSettings`, stage 2a): the theme (the night mode of the configuration), the contrast (the high contrast text of the secure settings), the accent colours (the three accent palettes of the system at tone 500 from API 31, the accent colour of the theme below), the hold duration and the double tap time of the view configuration, tap sizes from its slops and the density, the language of the first locale. The values are read from the application context through `PlatformHelper` in two calls and when `ConfigurationChangedReceiver` receives a configuration change, 100 ms later, as upstream; what changed is raised. The platform is initialised from `FerroApplication.onCreate`, so the application context exists.
- **The input method** is section 7.1.
- **Screens** (`AndroidScreens`): the displays of the display manager, keyed by display id; bounds from the maximum window metrics, the scaling from the density of the configuration, the orientation from the rotation and the natural orientation, as upstream; refreshed on the display listener and on a configuration change.
- **Insets** (`AndroidInsetsManager`, the insets manager and the input pane of a top-level): the safe area from the insets of the root window (status bars, navigation bars and the display cutout when the window is displayed edge to edge, which is forced when the application targets API 35 on a system of API 35), the preference, the system bar visibility, theme and colour, the occluded rectangle of the input method. Stage 2: the insets animation callback (the animated state change of the input pane), with the input method.

### 7.1 The input method (stage 2b)

| Upstream | Port | What it is |
|---|---|---|
| `AndroidInputMethod<TView>`, `IAndroidInputMethod` | `platform/input/android_input_method.rs` | `ITextInputMethodImpl` of the top-level. A client (a text box that has the focus) makes the view take the focus, restarts the input of the input method manager and shows the soft keyboard (`SHOW_IMPLICIT`); no client restarts and hides it (`HIDE_IMPLICIT_ONLY`). Changes of the text and of the selection of the client are reported to the system through the connection (`updateSelection`, `updateExtractedText` when the input method monitors). `SetOptions` gives the view what the next connection is made with: the input type, the action of the enter key and the flags of the editor from the options of the text input. |
| `IInitEditorInfo`, `AvaloniaView.OnCreateInputConnection` | `i_init_editor_info.rs`, `ferro_view_input.rs` | The view is asked by the system for a connection, calls what the input method gave it, sets the fields of the `EditorInfo` (through `PlatformHelper.setEditorInfo`: JNI by name and signature has no field access here) and returns a new `FerroInputConnection` of the Java layer that holds the number of the Rust object. |
| `AvaloniaInputConnection` | `platform/input/ferro_input_connection.rs`, `FerroInputConnection.java` | Batches (a level), a queue of commands applied when the outermost batch ends, the monitor mode and token of the extracted text, the editor action (done hides the keyboard, next moves the focus, then enter down and up), the context menu actions, the text around the cursor. The Java class forwards 18 methods; the seven upstream answers with `false` whatever the argument, and the handler (null), are answered in Java. |
| `TextEditBuffer` | `platform/input/text_edit_buffer.rs` | The text and the selection are the client's (`SurroundingText`, `Selection`); the buffer adds the composing region. A replacement selects the range, dispatches a forward delete key to the view and raises a text input through the top-level, as upstream does: the text box edits itself. |
| `EditCommand` and its eight classes | `platform/input/edit_command.rs` | An enum with a variant per class. |

Positions are UTF-16 code units on both sides (the text of the framework is a `String`; the buffer counts and cuts in code units). The input method, the view and the top-level are behind three traits (`IAndroidInputMethod`, `IInputMethodHost`, `IInputConnectionTopLevel`), so the whole of the logic runs in host tests against a client that edits a text as a text box does. The connection is called on the main thread (its handler is null), so what upstream guards with interlocked operations and a concurrent queue are plain cells here.

**The input pane.** From API 30 the decor view has a `WindowInsetsAnimation.Callback` (dispatch mode "stop"); `onStart` of an animation whose type mask has the input method reports the state with the rectangles of the lower and the upper bound, the duration and the interpolator as an easing (`AnimationEasing`, which calls `getInterpolation`). Below API 30 the global layout of the decor view sets the state. Measured **[E]**: the keyboard of the emulator opens to 312.4 logical pixels (820 px) over a client of 914.3, in 285 ms.

### 7.2 Services of a top-level (stage 2d)

- **Clipboard** (`ClipboardImpl`, the two clip data wrappers, `AndroidDataFormatHelper`): the primary clip of the clipboard manager as a data transfer. Formats are the MIME types of the clip description (text, a URI list as files, images as the bitmap format, `text/*` as formats of text, anything else as formats of bytes, with the prefix `application/frn-fmt.` for the formats of an application); an item answers text with `coerceToText`, a file with the storage item of its URI, a bitmap and bytes by reading that file. Setting data makes a `ClipData` from the first value each item has (text, the URI of a file, a string). A format does not carry the type of its values at run time in the port, so where upstream asks "is this a format of text" the port looks at the MIME type when reading and at the value when writing.
- **Storage** (`AndroidStorageProvider`, `AndroidStorageItem` with its file and folder, `PlatformSupport`): the pickers of the storage access framework (`ACTION_OPEN_DOCUMENT`, `ACTION_CREATE_DOCUMENT`, `ACTION_OPEN_DOCUMENT_TREE`, started for a result with a request code; the result arrives in `onActivityResult` of the activity and completes the future), bookmarks (persistable URI permissions), the well-known folders, items from paths, and the files and folders behind document URIs: properties from the columns of the provider, children of a tree, create, delete, move, streams over the file descriptor the content resolver opens (detached and owned by a `std::fs::File`). What `DocumentFile` of AndroidX does is done with `DocumentsContract` and queries of the content resolver in `StorageHelper`. A permission is asked for with `requestPermissions` and answered in `onRequestPermissionsResult`.
- **Launcher** (`AndroidLauncher`): a view intent for a URI or for the URI of a storage item; "no activity found" and "file URI exposed" are caught in Java (`PlatformHelper.tryStartActivity`) and answer false.
- **Images over the network** (`AndroidImageFetcher`, `platform/android_image_fetcher.rs`, #1906): the `IImageFetcher` of `BitmapImage` for `http:` and `https:`, handed over by the platform when it is set up (`set_platform_image_fetcher`, a hook only the loading of a bitmap image reads, so that an application that loads no image keeps none of the fetcher) and created on the first fetch (a fetcher the application binds in the locator comes before it). Each download runs on one of at most four worker threads (started on the first fetch) through `ImageFetch` of the Java layer on `HttpURLConnection` (redirects followed, 15 s to connect, 30 s per read), and reports its progress from the declared length. A watcher thread disconnects a download whose image no longer wants it (the sink is cancelled), so a blocked connect or read ends at once. Status 404 and 410 are `NotFound`, 401, 403, 407 and 451 and refused cleartext or a missing `android.permission.INTERNET` are `Forbidden`, a body over 128 MiB is `Forbidden`, anything else is `Network`. The application needs `android.permission.INTERNET`; plain `http:` needs cleartext allowed by its network security configuration.
- **Platform feedback** (`AndroidPlatformFeedback`): the click sound of the audio manager, the haptic feedback of the view.
- **Native control host** (`AndroidNativeControlHostImpl`): a native control is a view of the system added to the Java view of the framework (a frame layout) over the surface, placed with frame layout parameters in pixels (the bounds times the scaling), hidden with visibility "gone". The default child is a frame layout. The catalog's embed page (`samples/ControlCatalog.Android/embed_sample_android.rs`) shows a button of the system that counts its clicks (its click listener is `interop::listeners::set_on_click_listener`, the stand-in for the event of the managed binding) and a web view.
- **File activation**: an intent whose data is a file or content URI raises the activation with the storage item of the URI.

### 7.3 Accessibility (stage 3)

Upstream: `AvaloniaAccessHelper` derives from `ExploreByTouchHelper` of the AndroidX library `androidx.customview` and is set as the accessibility delegate of the view (`ViewCompat.SetAccessibilityDelegate`). The library class turns four answers of a subclass (the virtual view at a point, the visible virtual views, what the node of a virtual view has, an action of a virtual view) into an accessibility node provider: a tree of virtual views under one real view, for a view that draws its own content. Upstream's subclass answers them from the automation peers: every peer it meets gets a number (its virtual view) from a counter, and a set of node info providers, one per provider contract the peer has (`Automation/`, nine files), each of which adds to the node and performs actions.

**The decision without AndroidX.** The backend uses the classes of the platform only (section 3.3), so there is no `ExploreByTouchHelper` to derive from. What the port has in its place:

| Part of the library class | Where it is in the port | Why there |
|---|---|---|
| The accessibility delegate that returns a node provider; the provider's `createAccessibilityNodeInfo`, `performAction`, `findFocus` | `FerroAccessHelper.java`: a `View.AccessibilityDelegate` whose `getAccessibilityNodeProvider` returns an `AccessibilityNodeProvider` of the platform (both exist since API 16) | They are overrides of framework classes, which only Java can be. Each forwards to a native method. |
| The node of the host view: the view's own node with the virtual views of the children of the root peer as children | Java (`createNodeForHost`), the children added by the native side | `onInitializeAccessibilityNodeInfo` of the view is a call into the view system. A view group with a node provider adds no real children to its node, so the surface view and native controls do not mix with the virtual views. |
| What the library adds to the node of a virtual view after the subclass populated it: package name, source, parent; the bounds in the parent from the bounds on the screen; the bounds clipped to the visible rectangle of the host; "visible to the user" when the window and every ancestor are visible | Java (`createNodeForChild`, `isVisibleToUser`) | Calls on the host view. Without "visible to the user" assistive technology and the window dump of the system pass a node over. |
| The defaults of a node (enabled, focusable, the class name `android.view.View`), the rules it enforces (a text or a content description, bounds, no accessibility focus action from the subclass), the accessibility focus (one virtual view, with its two actions, its events and a redraw of the host), the keyboard focus of a virtual view (needs the focus of the host; its two actions and its event), the virtual view under the finger (hover enter and exit events, only while touch exploration is on), the content change events, the click of the keyboard-focused virtual view with enter or the centre of the direction pad | `explore_by_touch_helper.rs` (`ExploreByTouchHelper`, with the contracts `IAccessibilityHost` for the calls into the system and `IExploreByTouchCallbacks` for the four answers) | It is state and rules, not calls: in Rust the host tests run it with a host that records what was sent. |
| Sending an event of a virtual view: the event made from the node (text, content description, scrollable, password, enabled, checked, class name, source, package), sent through the parent of the host (`requestSendAccessibilityEvent`) | Java (`sendEventForVirtualView`, `sendContentChanged`), asked for by the native side | Calls into the view system. |
| Moving the keyboard focus between virtual views with the direction keys and the tab key (`FocusStrategy`), and into them when the host gains the focus from a direction | **Not built** | The keyboard focus of the framework moves between its own elements, and a key the framework handled never reaches the helper; what is lost is directional navigation by the system between nodes when the framework did not handle the key. Recorded as missing. |

The rest is upstream's, file by file:

- **`FerroAccessHelper`** (`ferro_access_helper.rs`): the three maps (virtual view to peer, peer to virtual view, peer to its node info providers) and the counter; `get_or_create_node_info_providers_from_peer`, which follows `ChildrenChanged` (a subtree change) and `PropertyChanged` of the peer (name: text; help text: content description; bounding rectangle or class name: undefined) and removes the registration when the control of the peer leaves the visual tree (never for the root peer, the virtual view 0); the virtual view at a point (the peer at the point from the embedded root provider of the root peer; its parent instead when the parent is not one of the 25 container types; the focused peer when there is none at the point; never an interop peer, never the root); the visible virtual views (the children of the root peer); an action (every node info provider of the virtual view is asked, a refusal is "not performed"); the node (children, labelled by, class name, unique id and resource name from the automation id, enabled, screen reader focusable and focusable, the bounds between the two corners of the bounding rectangle on the screen, the providers, then the name as the text and the help text as the content description where no provider set one).
- **The node info providers** (`automation/`): invoke (click; clickable), toggle (click; clickable, checkable, the checked state with "partial" for indeterminate), range value (the range of the node as floats: minimum, maximum, current; **no action**: upstream's provider performs none, so a slider cannot be changed through its node), scroll (forward and backward by a small increment, vertical first; scrollable), selection item (select; selected), expand and collapse (the two actions), value (set text, which appends the text of the action to the value as upstream does; the text of the node is the value, editable unless read-only, the selection at the end, a polite live region; a change of the value is sent as a text change).
- **A node is plain data** (`automation/node_info.rs`, in place of the compatibility wrapper of a node the providers fill upstream). `write_node_info` writes it to the `AccessibilityNodeInfo` of the system in one place, with the members of the platform: `setUniqueId` from API 33, `setScreenReaderFocusable` from API 28, the three-state `setChecked(int)` from API 36 and the boolean one below.
- **The view** (`ferro_view.rs`, `ferro_view_input.rs`, `FerroView.java`): creates the helper over the peer of its top-level and sets the Java helper as its accessibility delegate; `dispatchHoverEvent` asks the helper whether the base class dispatches the event; `onFocusChanged` tells the helper; a key event the keyboard helper answered with "not handled" goes to the helper, and to the base class when the helper did not take it.

Host tests (13): the container types, the bounds, the virtual views of the children of the root in their order and a number never given twice, the node of a button (class, text, content description, ids, bounds, actions; a click raises the click; refused when disabled; the node of an unknown virtual view), a check box (checkable, the three checked states, a click toggles), a text box (the value as the text, the selection in UTF-16 units, set text, the text change event), a slider (the range, no action), an expander, the children of a node and the subtree event (and nothing sent while accessibility is off), the accessibility focus (one at a time, its events, not without touch exploration), the keyboard focus (needs the host's focus; enter clicks; cleared when the focus of the host changes), a hover outside of every peer.

## 8. File table

One row per upstream file. "Java" names the class of the Java layer that belongs to the file.

| Upstream file (`src/Android/Avalonia.Android`) | Lines | Rust file (`src/Android/FerroUI.Android`) | Java | Stage | Notes |
|---|---:|---|---|---|---|
| `AndroidDispatcherImpl.cs` | 163 | `android_dispatcher_impl.rs` | `MainLooperBridge` | 1 | |
| `AndroidPlatform.cs` | 141 | `android_platform.rs` | | 1 | options, `use_android`, the rendering mode loop |
| `AndroidRuntimePlatform.cs` | 53 | `android_runtime_platform.rs` | `PlatformHelper` | 1 | |
| `AndroidViewControlHandle.cs` | 26 | `android_view_control_handle.rs` | | 1 | |
| `ApplicationLifetime.cs` | 28 | `application_lifetime.rs` | | 1 | |
| `AvaloniaAccessHelper.cs` | 339 | `ferro_access_helper.rs` | `FerroAccessHelper` | 3 | section 7.3; with `explore_by_touch_helper.rs` for its base class |
| `AvaloniaActivity.cs` | 259 | `ferro_activity.rs` | `FerroActivity` | 1, 2c, 2d | |
| `AvaloniaAndroidApplication.cs` | 45 | `ferro_android_application.rs` | `FerroApplication` | 1 | with `android_application!` |
| `AvaloniaMainActivity.cs` | 47 | `ferro_main_activity.rs` | `FerroMainActivity` | 1 | the main activity is a kind of the activity |
| `AvaloniaView.cs` | 155 | `ferro_view.rs` | `FerroView` | 1 | |
| `AvaloniaView.Input.cs` | 72 | `ferro_view_input.rs` | `FerroView` | 1, 2a, 2b, 3 | with the hover, focus and key events of the access helper |
| `BackPressedCallback.cs` | 23 | `back_pressed_callback.rs` | (in `FerroActivity`) | 2c | |
| `ChoreographerTimer.cs` | 126 | `choreographer_timer.rs` | | 1 | |
| `CursorFactory.cs` | 21 | `cursor_factory.rs` | | 1 | |
| `IActivityResultHandler.cs` | 13 | `i_activity_result_handler.rs` | | 2c | |
| `IAndroidNavigationService.cs` | 14 | `i_android_navigation_service.rs` | | 2c | |
| `IAvaloniaActivity.cs` | 11 | `i_ferro_activity.rs` | | 1, 2c | |
| `IInitEditorInfo.cs` | 11 | `i_init_editor_info.rs` | | 2b | with the `EditorInfo` of values |
| `PlatformIconLoader.cs` | 47 | `platform_icon_loader.rs` | | 1 | |
| `Stubs.cs` | 60 | `stubs.rs` | | 1 | |
| `Automation/*.cs` (9 files) | 359 | `automation/*.rs` (the same nine names in snake case) | | 3 | the node info providers; `automation/node_info.rs` is the node they fill |
| `Platform/AndroidActivatableLifetime.cs` | 75 | `platform/android_activatable_lifetime.rs` | | 1 | |
| `Platform/AndroidDataFormatHelper.cs` | 43 | `platform/android_data_format_helper.rs` | | 2d | |
| `Platform/AndroidInsetsManager.cs` | 380 | `platform/android_insets_manager.rs` | `PlatformHelper` | 1, 2b | |
| `Platform/AndroidLauncher.cs` | 62 | `platform/android_launcher.rs` | `PlatformHelper` | 2d | |
| `Platform/AndroidNativeControlHostImpl.cs` | 137 | `platform/android_native_control_host_impl.rs` | `PlatformHelper` | 2d | |
| `Platform/AndroidPlatformFeedback.cs` | 43 | `platform/android_platform_feedback.rs` | | 2d | |
| `Platform/AndroidPlatformSettings.cs` | 205 | `platform/android_platform_settings.rs` | `ConfigurationChangedReceiver`, `PlatformHelper` | 2a | |
| `Platform/AndroidScreens.cs` | 154 | `platform/android_screens.rs` | `PlatformHelper` | 1 | |
| `Platform/AndroidSystemNavigationManager.cs` | 39 | `platform/android_system_navigation_manager.rs` | | 2c | |
| `Platform/ClipDataItemToDataTransferItemWrapper.cs` | 108 | `platform/clip_data_item_to_data_transfer_item_wrapper.rs` | | 2d | |
| `Platform/ClipDataToDataTransferWrapper.cs` | 58 | `platform/clip_data_to_data_transfer_wrapper.rs` | | 2d | |
| `Platform/ClipboardImpl.cs` | 149 | `platform/clipboard_impl.rs` | | 2d | |
| `Platform/PlatformSupport.cs` | 51 | `platform/platform_support.rs` | | 2d | with the completion that stands in for a task completion source |
| `Platform/Input/AndroidInputMethod.cs` | 235 | `platform/input/android_input_method.rs` | | 2b | |
| `Platform/Input/AndroidKeyboardDevice.cs` | 224 | `platform/input/android_keyboard_device.rs` | | 2a | |
| `Platform/Input/AvaloniaInputConnection.cs` | 341 | `platform/input/ferro_input_connection.rs` | `FerroInputConnection` | 2b | |
| `Platform/Input/EditCommand.cs` | 196 | `platform/input/edit_command.rs` | | 2b | |
| `Platform/Input/TextEditBuffer.cs` | 141 | `platform/input/text_edit_buffer.rs` | | 2b | |
| `Platform/SkiaPlatform/AndroidFramebuffer.cs` | 123 | `platform/skia_platform/android_framebuffer.rs` | | 1 | its declarations of the NDK are in `interop/ndk.rs` |
| `Platform/SkiaPlatform/FramebufferManager.cs` | 22 | `platform/skia_platform/framebuffer_manager.rs` | | 1 | |
| `Platform/SkiaPlatform/InvalidationAwareSurfaceView.cs` | 113 | `platform/skia_platform/invalidation_aware_surface_view.rs` | `FerroSurfaceView` | 1 | |
| `Platform/SkiaPlatform/TopLevelImpl.cs` | 415 | `platform/skia_platform/top_level_impl.rs` | `FerroSurfaceView` | 1, 2a to 2d | the transparency levels beyond `None` are written and never ran |
| `Platform/Specific/Helpers/AndroidKeyInterop.cs` | 198 | `platform/specific/helpers/android_key_interop.rs` | | 2a | |
| `Platform/Specific/Helpers/AndroidKeyboardEventsHelper.cs` | 180 | `platform/specific/helpers/android_keyboard_events_helper.rs` | `FerroView` | 2a | |
| `Platform/Specific/Helpers/AndroidMotionEventsHelper.cs` | 252 | `platform/specific/helpers/android_motion_events_helper.rs` | `FerroView` | 1 | |
| `Platform/Storage/AndroidStorageItem.cs` | 671 | `platform/storage/android_storage_item.rs` | `StorageHelper` | 2d | |
| `Platform/Storage/AndroidStorageProvider.cs` | 344 | `platform/storage/android_storage_provider.rs` | | 2d | |
| `Platform/Vulkan/VulkanNativeInterop.cs` | 25 | `platform/vulkan/vulkan_native_interop.rs` | | Vulkan | the table and the structure of `ash` (section 6.1) |
| `Platform/Vulkan/VulkanSupport.cs` | 71 | `platform/vulkan/vulkan_support.rs` | | Vulkan | with the feature `vulkan` (section 6.1) |

Files of the port without an upstream file: `interop/java.rs` (JNI, section 2.1), `interop/ndk.rs` (the NDK, section 2.2), `interop/natives.rs` (the table of native methods and the guard of section 2.3), `android_egl.rs` (the EGL library of the system and the platform graphics of section 6), `log.rs` (the log of the system, where the standard streams of a process go nowhere), `interop/listeners.rs` (a click listener whose handler is a closure, for the native controls of an application), `spell_checker.rs` (the spell checker of the system behind `ISpellChecker`, #1261; `winui-controls.md` section 10.15), `explore_by_touch_helper.rs` (what the access helper inherits from a library class upstream, section 7.3), `automation/node_info.rs` (the values of an accessibility node).

## 9. Packaging without Gradle

`scripts/android/apk.sh` builds an installable package from a cargo target with the tools of the SDK alone (`scripts/android/env.sh` names them and the pinned versions: NDK 28.2.13676358, build tools 36.0.0, platform `android-36`, Java 17):

1. `cargo build --target <triple>` of the example or the library, with the stable toolchain and its target (`rustup target add aarch64-linux-android` for `arm64-v8a`, `armv7-linux-androideabi` for `armeabi-v7a`, or `x86_64-linux-android` for `x86_64`; section 5.1), with the clang of the NDK as the linker and as the C and C++ compiler through cargo's variables (`CARGO_TARGET_<TRIPLE>_LINKER`, `CC_<triple>`, `CXX_...`, `AR_...`; for `armv7-linux-androideabi` the NDK compiler name uses the `armv7a-linux-androideabi` prefix), and with the static C++ runtime named for the build scripts that compile C++ (`CXXSTDLIB_<target>=c++_static`: the `cc` crate names the shared runtime by default, and the package would have to carry `libc++_shared.so`; the Skia binary links the static one, so the library has one C++ runtime). Because `rust-skia/skia-binaries` does not publish prebuilt archives for `armv7-linux-androideabi`, `apk.sh --abi armeabi-v7a` sets `ANDROID_NDK` automatically when `SKIA_BINARIES_URL` is unset so Skia builds from source when enabled (zero-Skia builds such as `--no-default-features --features progpu-rust` skip `skia-bindings` altogether; `arm64-v8a` and `x86_64` remain strictly prebuilt-only). The result is `lib<name>.so`; `llvm-strip --strip-unneeded` of the NDK removes what the loader does not need. The script refuses a library that exports no `JNI_OnLoad`, that needs anything but libraries of the system, or that takes more than 18 keys of the C library for thread-local storage (`scripts/android/tls-keys.sh`, section 5.1).
2. `javac` compiles the Java layer (and the Java sources of the application, if it has any) against `android.jar` of the platform; `d8` turns the classes into `classes.dex`.
3. `aapt2 compile` and `aapt2 link` make the package from the manifest and the resources (the manifest is a template of the script: the application id, the label, the library name, the activity class; an application may bring its own).
4. `zip` adds `classes.dex` and `lib/<abi>/lib<name>.so` (`arm64-v8a`, `armeabi-v7a`, or `x86_64`); `zipalign` aligns; `apksigner` signs with a debug key that `keytool` generates once under the build directory.

Nothing of this writes outside the build directory. A release configuration (`--release`) uses the release profile of cargo; signing for a store is the application's business.

Use `--debugger` with a debuggable `dev` APK to package the NDK’s `lldb-server` for the selected ABI as `libferroui_lldb_server.so`. Android extracts the helper with the app’s native libraries. The build adds an ELF build ID to the application library so LLDB can match its local symbols. Keep the original Cargo library for source debugging. [Debug Rust on Android in VS Code](../designer/vscode/runtime.md#debug-rust-on-android)

Set `FERROUI_ANDROID_DEBUG_KEYSTORE` to share the packager’s debug signing key across output directories. Managed VS Code builds use this to stage each APK separately and update the same installed package. [Build and redeploy Android source in VS Code](../designer/vscode/runtime.md#build-and-redeploy-android-source-in-vs-code)

## 10. Verification

Three levels, because nothing of Android runs on the development machine without the emulator, and the emulator may only run while no virtual machine does (the orchestrator serialises it).

1. **Compilation for the target** **[M]**: `cargo build -p ferroui-android --target aarch64-linux-android` with the example, and the package.
2. **Host tests** (`cargo test -p ferroui-android`): what is logic and not a call into the system compiles on every host and is tested there: the options and the loop over the rendering modes; the translation of motion events (as copies, the way the Java layer delivers them); the orientation and the bounds of a screen; the safe area and the occluded rectangle from insets; the format of a locked buffer; the check of JNI arguments against a signature; the stubs.
3. **The emulator** **[E]**: `scripts/android/emu-smoke.sh` starts the device `ferroui_api36` headless, installs the package of the smoke example, starts its activity, reads the log for the tag until the result line, pulls the report file, takes pictures with `screencap`, uninstalls and shuts the emulator down. `scripts/android/emu-catalog.sh` does the same with the ControlCatalog host and takes a picture per page.

The smoke example (`examples/android_smoke.rs`, an APK) asks the system and not only the framework, in the order of the table below; each check is a line `[ ok ]` or `[FAIL]` under the tag `ferroui-smoke` and in `files/smoke-report.txt`, and the last line is `RESULT: PASS` or `RESULT: FAIL`.

| Check | What it proves |
|---|---|
| the library loaded, the natives registered, the application set up | section 2.3; the dispatcher on the main looper |
| the activity created its view, the surface was created, with a size | sections 3.1 and 7 |
| the client size times the scaling is the surface size; the scaling is the density of the display | the top-level |
| the screen: one primary screen, bounds at least the surface, scaling equal | `AndroidScreens` |
| the insets: the window is displayed edge to edge on API 36, the safe area has a top inset (the status bar) | `AndroidInsetsManager` |
| a dispatcher timer fires and a job posted from another thread runs on the main thread | the dispatcher, the signal through JNI from a thread the virtual machine did not start |
| frames are drawn: the render timer ticks on the render thread, and pixels read back at several points have the colours drawn (from the surface with `glReadPixels` in the EGL mode, from the locked buffer in the software mode) | the choreographer, rendering, Skia and text |
| a touch sequence injected by the script (`input tap`, `input swipe`) arrives as pointer pressed, moved and released at the right logical position | pointer input |
| keys injected by the script (`input keyevent`, `input text`): the key A as key down with its symbol and key up, the text of six keys, the enter key without text (2a) | `dispatchKeyEvent`, the keyboard helper, the key table |
| the settings of the platform have accent colours, tap sizes and a language; the night mode the script switches (`cmd uimode night`) arrives as a change of the colour values, both ways (2a) | `AndroidPlatformSettings`, the receiver |
| an editor of the application takes the focus: the input pane opens with a rectangle and an animated change; two taps of the script on keys of the soft keyboard arrive as text through the input connection; without a client the pane closes (2b) | the input method, the connection, the insets animation |
| the home button deactivates the application; started again it is activated and frames are drawn to the new surface with the colours drawn (2c) | the surface lost and created again, EGL and software |
| the display rotated by a quarter turn: the client size, the orientation of the screen, frames at the new size; and back (2c) | configuration changes |
| an intent with a URI for the running activity is a protocol activation with that URI (2c) | `onNewIntent`, `HandleIntent` |
| the back button raises the back request of the top-level; handled, the activity stays; not handled, the default action of the system follows (2c) | the back callback, the navigation manager |
| the activity is started again in the process: surface, screen, insets, dispatcher, frames and pixels again (2c) | a second activity object, a second view and top-level |
| text set on the clipboard reads back, with characters outside the basic plane; cleared, the clipboard has no text (2d) | `ClipboardImpl`, the clip data wrappers |
| the feedback performs a haptic hold and a click sound, and no hold as a sound; a URI nobody handles is not launched; the storage provider can open, save and pick folders and has a documents folder (2d) | the features of the top-level, `tryStartActivity`, the well-known folders |
| a default child of the native control host, attached and shown in a rectangle, is a visible child view at those pixels; hidden it is gone; disposed it has no parent (2d) | `AndroidNativeControlHostImpl` |
| the view has an accessibility node provider and the node of the view has virtual children; the nodes of a button, a check box, a slider and a text box, asked from the provider by their virtual view: class name, text, content description, bounds on the screen equal to the control's, visible to the user, and per control clickable with the click action, checkable and not checked, the range 0 to 10 at 4, editable with the set text action (3) | the access helper, the node info providers, `write_node_info`, the Java delegate |
| `performAction` of the provider: a click on the button and on the check box, set text on the text box are performed, a scroll forward on the slider is not (upstream has no range action); afterwards one click was raised, the check box is checked and its node says so, the text box has the text and its node too, and the node of the slider has the value the application set (3) | the actions, and nodes that follow their peers |
| the script takes the window dump of the system (`uiautomator dump`) and finds four nodes by their text, each with the bounds the application printed (3) | the tree as the accessibility service of the system reads it from outside of the process: the host node, the virtual children, their text, bounds and visibility |
| the activity finishes itself and the top-level is disposed | the lifecycle of stage 1 |

The script runs the example twice: with the default options (EGL) and with `Software` (a properties file in the files directory of the application, because the platform is initialised before an activity and its intent exist). The application asks the script for what only the outside can do with lines `SCRIPT <command> <arguments>` in its log (a picture, a tap, a swipe, key codes, text, the night mode, home, start, rotate, an intent with a URI, back); the script does each once, in order (`emu-smoke.sh` lists them). The touch position is a pixel of the view, which is a pixel of the screen while the window is displayed edge to edge (always on API 35 and later).

**What an emulator run cannot show:** TalkBack, or any other assistive technology, reading and driving the tree (the runs read nodes through the provider in the process and through the window dump of the system; nobody listens to the events, moves an accessibility focus or explores by touch), a real GPU driver (the emulator's OpenGL ES is SwiftShader or a translation to the host), more than one finger (the shell injects one pointer), a stylus or a mouse, a hardware keyboard (the keys the shell injects have no scan code, so the scan code table and the key symbols of control keys are host tests only), other input methods than the one of the image (composition as an Asian input method does it: the editing commands are host tests), a remote control or a gamepad, multi-window, other API levels than 36 (everything below API 33 of the back button and below API 30 of the insets is written and never ran), other densities than the device's, 16 KB page devices, and performance.

### 10.1 Measured on the emulator (2026-10-10) **[E]**

The device `ferroui_api36` (Pixel 7, Android 16, API 36, `arm64-v8a`, 1080 by 2400 at 420 dpi), headless on an Apple Silicon Mac, `-gpu swiftshader_indirect`. Three runs:

| Run | Result |
|---|---|
| 1 | The application aborted at start, in both modes, before any code of the backend ran: the keys of thread-local storage (section 5.1, solved since by one table per thread). |
| 2, the library built with the standard library | **Software: every check passes.** EGL: every check but the last; the activity was destroyed nine seconds after `finish` (the close transition of the system), one second after the application stopped waiting. The catalog did not load: its library needed `libc++_shared.so` (section 9, step 1). |
| 3, the wait raised to 40 s, the C++ runtime static | **Both modes pass every check** (`SMOKE PASSED`), and **the ControlCatalog starts and shows its pages** (`CATALOG PASSED`: Home, Buttons, TextBlock, ListBox, Image, Calendar, a picture of each). |

What the checks of run 3 say, the same in both modes unless noted: the client size is 411.43 by 914.29 at scaling 2.625, a surface of 1080 by 2400 pixels; one screen, primary, "Built-in Screen", bounds 1080 by 2400, scaling 2.625, portrait; the window is displayed edge to edge (forced on API 36) with a safe area of 51.8 at the top and 24 at the bottom; the dispatcher timer fires and a job posted from a thread the virtual machine did not start runs on the main thread; three frames are drawn on the thread `Render Thread` and read back from a Skia surface of 1080 by 2400 pixels (EGL: a GPU surface; software: raster, the buffer of the native window); the three pixels read back are exactly the colours drawn; the line of text has 8495 nearly white pixels (8493 in software): the font manager of Skia on Android finds the default font of the system; the tap arrives as a pointer pressed within a fifth of a logical pixel of where it was injected, and the tap and the swipe as 2 pressed, 8 to 14 moved and 2 released events; the activity finishes, the view is released and the top-level disposed.

The catalog (a debug build, 230 MB of library in a package of 62 MB, EGL): five seconds from loading the library to the main view, with the Fluent theme from compiled markup, the embedded assets and the fonts of the system; no warning or error of the framework in the log during the run. Pictures: `images/control_catalog_android.png`, `images/control_catalog_android_buttons.png`, `images/android_smoke.png`.

Nothing of the platform code had to be changed for these runs: the two changes were to how the library is built, and one to how long the smoke application waits. What the runs did not exercise: more than one activity, a second start of the activity in the same process, rotation and other configuration changes, the surface lost and created again (pause and resume), the transparency levels, system bar colours and visibility set by an application, more than one pointer, a mouse or a pen, `--gpu host`.

### 10.2 Stages 2a to 2c on the emulator (2026-10-10) **[E]**

Three runs of `emu-smoke.sh` on the device of 10.1, both rendering modes each time.

| Run | Result |
|---|---|
| 1, stage 2a alone | No key reached the view: a frame layout is not focusable, and upstream makes its view focusable in the constructor of its input method, which is stage 2b. The settings check passed. The night mode check passed in the software run and timed out in the EGL run, the first after the boot: the broadcast of the configuration change was late on a device that had just booted (the wait is 60 s since). |
| 2, with 2b | Every check but one of the application's own: it expected the enter key to have the key symbol of the physical enter key, which a key without a scan code does not have (the expectation was wrong, not the port). |
| 3, with 2c | **Both modes pass every check** (`SMOKE PASSED`), and the catalog passes with the TextBox page. |

What run 3 says, the same in both modes: the key A arrives as key down with the symbol "a" and key up, seven keys go down and up, the text of the keys is "aferro", the enter key raises no text. The settings: light, no contrast preference, three accent colours of the system (96, 118, 172; 112, 119, 139; 140, 109, 140), a tap size of 16 and a double tap size of 200.4 logical pixels (slops of 21 and 263 px at 2.625). The night mode arrives as one change to dark and one back. With the editor focused the input pane opens to a rectangle of 411.4 by 312.4 at y 577.9, reported once with a duration of 285 ms and an easing; two taps on the keyboard make the text "gn" through two text inputs; without a client the pane closes, reported the same way. Home deactivates, the start activates, and frames are drawn to the new surface of 1080 by 2400 with the colours drawn (EGL: the render target made a new EGL surface for the new native window; nothing of the platform code had to change for it). Rotated, the client is 914.3 by 411.4, the screen landscape, frames of 2400 by 1080; and back. The URI `ferroui-smoke://hello/world?answer=42` arrives as a protocol activation. The back button raises one back request each time; handled, the activity stays; not handled, the system finishes the activity (API 36), and started again in the same process the new activity passes the checks of the surface, the dispatcher, the frames and the pixels again.

The catalog: the TextBox page is in the list. The first run of the script tapped where no editor is (the page is a list of samples); the script now opens the first sample, taps into its text box and takes the picture when `dumpsys input_method` says the keyboard is shown.

Not exercised by these runs: the transparency levels, system bar colours and visibility set by an application, more than one pointer, a mouse or a pen, `--gpu host`, the paths of other API levels.

### 10.3 Stage 2d on the emulator (2026-10-10) **[E]**

One run of `emu-smoke.sh` and two of `emu-catalog.sh` on the device of 10.1.

**The smoke application: both modes pass every check** (`SMOKE PASSED`). What the checks of stage 2d say, the same in both modes: the text "FerroUI żółw" with a character outside the basic plane, set on the clipboard of the system, reads back the same, and after a clear the clipboard has no text; the feedback performs a haptic hold and a click sound and refuses a hold as a sound; a URI of a scheme nobody handles is answered with false by the launcher (the exception of `startActivity` caught in Java); the storage provider can open, save and pick folders, and its documents folder is `file:///storage/emulated/0/Android/data/org.ferroui.smoke/files/Documents/`; a default child of the native control host shown in the rectangle (20, 30, 100, 50) is a visible child of the Java view at (52, 78) with 262 by 131 px, which is the rectangle times 2.625 truncated, hidden it has the visibility "gone", and disposed it has no parent.

**The catalog passes with eight pages.** The TextBox page: the script opens the first sample, taps into its text box, and `dumpsys input_method` reports the keyboard shown; the picture has the box focused with the word the script typed, the text bound to it updated beside it, and the keyboard of the system over the page (`catalog-03-TextBox-keyboard.png`).

**The Native Embed page, and what the first picture of it showed.** In the first run the page had its own controls and two empty areas where the button and the web view belong, although both views existed (the log has the web view loading its page). The second run printed the children of the Java view half way through the page, laid the main view out once more, and printed them again:

| | Button | WebView |
|---|---|---|
| before the layout | at (1132, 566), 976 by 809 px, visible | at (1132, 1473), 976 by 809 px, visible |
| after the layout | at (52, 566), 976 by 811 px, visible | at (52, 1475), 976 by 810 px, visible |

The view is 1080 px wide: before the layout both native views were exactly one view width to the right of where the page shows them. This is the case the iOS backend met (`ios-platform.md`, section 12): the page slides in with a render transform, and `NativeControlHost` places its control when its bounds or the bounds or visibility of an ancestor change, not when a render transform does (the port matches upstream there), so the controls stay where the page was when it was laid out until the next change of layout. It is not the z-order: the native views are the second and third child of the frame layout, after the surface view, whose surface is behind the window of the activity, and after the layout they are drawn over the page (`catalog-07-Native_Embed.png`: the button of the system with "Hello world", the web view with the page of android.com). The catalog host did in the smoke run of that day what the iOS host did (one more layout of the main view per page, with the two lines in the log).

**Fixed in the controls crate since (branch `native-control-host-transforms`, not yet run on the emulator).** `NativeControlHost` places its control also when a render transform of itself or of an ancestor changes (`DEVIATIONS.md`, "Native control host": an upstream defect, fixed; reproduced and tested without a device in `native_control_host_tests.rs` of the controls crate). The smoke run of the catalog host no longer lays the main view out again: it writes one line, `Native views of <header> after the transition: ..`, half way through the time of a page, followed by `PAGE-SHOWN`. The run that proves it is `scripts/android/emu-catalog.sh` with the Native Embed page: that line must have the button and the web view at x = 52 (they were at 1132), and the picture must show them in the page.

**Not proven by a run:** the pickers (they need a person, or automation of the picker of the system), and with them bookmarks, document trees, the streams of a picked file and the permission request; the file activation; the launcher with a URI that is handled (it leaves the application); a click on the native button; clipboard formats other than text.

### 10.4 Stage 3 on the emulator (2026-10-10) **[E]**

`emu-smoke.sh` and `emu-catalog.sh` on the device of 10.1, with a button, a check box, a slider and a text box added to the smoke application (it has no theme, so they are given a size and draw nothing; what the accessibility tree says of them comes from their automation peers).

**From inside the application, both modes the same.** The view has an accessibility node provider, and the node of the view has one virtual child (the content presenter of the top-level). The four controls have the virtual views 1 to 4. Their nodes, asked from the provider:

| Control | Class | Text | Bounds on the screen | Actions | Specific |
|---|---|---|---|---|---|
| Button | `Button` | "Press" | [278,738][803,843] | 0x51: click, accessibility focus, focus | clickable |
| Check box | `CheckBox` | "Agree" | [278,843][803,948] | 0x51 | clickable, checkable, not checked |
| Slider | `Slider` | "Volume" | [278,948][803,1053] | 0x41: accessibility focus, focus | the range 0 to 10 at 4 |
| Text box | `TextBox` | "NameText" (its value), content description "Your name" (its help text) | [278,1053][803,1158] | 0x200041: set text, accessibility focus, focus | editable |

Each has the bounds of its control (200 by 40 logical pixels at 2.625: 525 by 105 px) and is visible to the user. `performAction`: the click on the button and on the check box and set text on the text box are performed, the scroll forward on the slider is not (no range action upstream). Afterwards: one click of the button was raised; the check box is checked and its node says so; the text box has "NameText!" and its node too; the slider, set to 7 by the application, has a node whose range is at 7.

**From outside: `adb shell uiautomator dump`.** The window dump has 20 nodes: four of the window of the activity (the decor view and its layouts, down to the view of the framework), and under them the virtual views in the order and nesting of the peers: `ContentPresenter`, `Panel`, `Border`, `StackPanel`, then the stripe, the line of text ("FerroUI on Android" at [234,294][846,381]), the ellipse, `Button` "Press" (clickable), `CheckBox` "Agree" (checkable, **checked**: the dump was taken after the click), `Slider` "Volume", `TextBox` "NameText!", the two editors of the input method checks and the probe. The script finds the four nodes by their text with the bounds the application printed. The class of a node is the class name of the peer (`Button`, not `android.widget.Button`), as upstream sets it: assistive technology that picks a role from the class name of the platform finds none.

**The catalog passes with eight pages**, and confirms the fix of 10.3: `Native views of Native Embed after the transition: 3 child(ren) of a view 1080 px wide: FerroSurfaceView at (0, 0) 1080x2400 visible; Button at (52, 566) 976x811 visible; WebView at (52, 1475) 976x810 visible`. Both native views are at x = 52 (they were at 1132 before the fix of the controls crate).

One run of the smoke application failed a check of stage 1 in the EGL mode, the first after the boot ("touch moved and released: 1 pressed"): the system dropped the first tap the script injected (`InputDispatcher: Dropping untrusted touch event`, under the snapshot of the transition that starts the activity), so the swipe was the only gesture that arrived. The software mode of the same run passed whole. The lines of the system log:

```
W InputDispatcher: Untrusted touch due to occlusion by /1000
D InputDispatcher: Stack of obscuring windows during untrusted touch (539.0, 580.0):
D InputDispatcher:     * package=/1000, id=111, mode=BLOCK_UNTRUSTED, ... window={transition snapshot: Display{#0 state=ON size=1080x2400 ROTATION_0}#111}, inputConfig={NO_INPUT_CHANNEL}
W InputDispatcher: Dropping untrusted touch event due to /1000
I InputDispatcher: Dropping event because no targets were found: MotionEvent(... action=DOWN ... pointers=[0: (539.0, 580.0)])
```

The script injected the tap when the application asked for it, two seconds after the activity started on a device that had just booted, while the snapshot of the start transition was still over the window. `emu-smoke.sh` is robust against it since: the first tap of a mode waits until the window of the activity has the input focus (`dumpsys window`, `mCurrentFocus`), and after every tap and swipe the script counts the "Dropping untrusted touch event" lines of the log and injects the touch again when there is a new one, with a line `script: the system dropped the tap ... injected again`. A second run after a new boot, with the script as it is now, passed every check in both modes (`SMOKE PASSED`: the tap and the swipe arrived as 2 pressed, 24 or 25 moved and 2 released events); the system dropped nothing in it, so the repeated injection itself has not been seen at work.

**Not proven by a run:** TalkBack (no accessibility service was enabled: the accessibility events the helper sends had no listener, nobody moved an accessibility focus, and no hover event of touch exploration was delivered); the hover path and the focus actions are host tests only; selection items, scroll viewers and expanders through the node provider on a device (host tests); API levels below 36 (the boolean checked state, and no unique id below API 33).

### 10.5 The Vulkan mode

Built **[M]**: `scripts/android/apk.sh smoke --features ferroui-android/vulkan` (the option `--features` passes cargo features to the build) and the default package without the feature, both for `aarch64-linux-android`; the host tests of the loop (Vulkan taken when it is named and initialises, passed over when it does not, never asked in the default order). `scripts/android/emu-smoke.sh --modes "vulkan egl software"` runs the package with the feature in each mode: in the mode `vulkan` the smoke application asks for Vulkan alone (no fallback), checks the platform graphics (a context of them is a Vulkan context, with a device and its queue, the surface factory, and an instance with `VK_KHR_android_surface`), and its frame checks then read back frames drawn by Ganesh on Vulkan. The SwiftShader of the emulator offers Vulkan **[R]** (section 6: the emulator reports ANGLE on the Vulkan of SwiftShader).

Tracking after the two files: 58 of 58 files, 75 of 88 types, 353 of 447 members (4 waived: the fields of `VkAndroidSurfaceCreateInfoKHR`, which are those of the bindings). Since 2026-10-15 nothing is missing: 394 of 447 members found and 53 waived, each with where it lives (the overrides of the Java layer as aliases of the native functions they call; the sections `Avalonia.Android` of `member-waivers.toml` and `path-overrides.toml`).

**On the emulator [E]** (2026-10-15, the sources of `2b84e95c`; one emulator booted for the runs, API 36, ARM64, `-gpu swiftshader_indirect`; reports and logs kept under `ferroui-screenshots/android-vulkan/`):

- **The package with the feature passes in all three modes**: `vulkan` 64 checks, `egl` 60, `software` 60, no failure. **The default package** (Skia with OpenGL ES alone) passes `egl` and `software` with 60 checks each, as before.
- In the mode `vulkan`: the platform registered the graphics of Vulkan; a context of them has a device with the queue family 0 and the extensions `VK_KHR_external_memory VK_KHR_external_semaphore VK_KHR_dedicated_allocation VK_KHR_external_semaphore_fd VK_KHR_swapchain`, the surface factory of the platform, and an instance with `VK_KHR_android_surface VK_KHR_surface VK_KHR_get_physical_device_properties2 VK_KHR_external_memory_capabilities VK_KHR_external_semaphore_capabilities`; three frames drawn and read back on the thread `Render Thread` from a Skia surface of 1080 by 2400 pixels on Vulkan, the stripe, the ellipse and the background with the exact colours drawn, the text there. Every other check of the smoke application passed through Vulkan too: keys, the input method, the clipboard, accessibility, the background and the foreground (three frames drawn to the new surface), the rotation both ways (frames drawn to surfaces of 2400 by 1080 and 1080 by 2400), the protocol activation, back, and **the activity started a second time in the process**, after which the frame checks passed again on Vulkan: the loss and the creation of the surface work.
- **What the log shows that no check fails on**: while the screen was rotated, `vkQueuePresentKHR` answered `VK_SUBOPTIMAL_KHR` for each frame (21 frames in about two seconds, from the first rotation to the rotation back). The swap chain is created with the identity transform when the surface reports a rotation, as upstream does (the compositor of the system rotates), and Android answers such a present with `VK_SUBOPTIMAL_KHR`; the present itself has happened. Upstream treats any result but success as a failure there (`ThrowOnError`), and so does the port: each such frame ends with a panic of the render session that the compositor catches and logs (`panicked at src/FerroUI.Vulkan/vulkan_khr_surface_render_target.rs`), and the next frame is rendered. The frames read back in landscape had the colours drawn. Nothing like it is in the logs of the other modes. Fixed since in `ferroui-vulkan` (`vulkan.md`, section 6): the result is a success, and the swap chain is recreated only when the surface asks for other parameters.
- **The rerun with the fix [E]** (2026-10-15, the sources of `d9cf02c5`, a freshly booted emulator; `ferroui-screenshots/android-vulkan-2/`): `vulkan` passes all 64 checks and `egl` its 60. The log of the Vulkan run has no panic at all (none of `src/FerroUI.Vulkan`); the rotation drew 3 frames to a surface of 2400 by 1080 pixels in landscape and 4 to 1080 by 2400 back in portrait, each with the colours drawn; the second start of the activity passed again. At the start after the background the loader logs `dequeueBuffer failed: No such device` once for the window of the destroyed surface; the next frame has the new one.
- Not run: a device with a Vulkan driver of its own (SwiftShader is software), `x86_64-linux-android`, `--gpu host`.

### 10.6 Built with stable Rust (2026-10-15) **[E]**

The smoke application and the ControlCatalog built with the stable toolchain (1.90.0) and the table of section 5.1, 9 keys of the C library each (the candidate), run back to back with the same two packages of the integration branch before the change, built with the nightly toolchain and the rebuilt standard library (the baseline), on one freshly booted device `ferroui_api36` that had settled for 90 seconds with nothing else running:

| | Baseline (nightly) | Candidate (stable, the table) |
|---|---|---|
| Smoke, EGL | `RESULT: PASS`, 60 checks | `RESULT: PASS`, 60 checks |
| Smoke, software | `RESULT: PASS`, 60 checks | `RESULT: PASS`, 60 checks |
| Catalog | `CATALOG PASSED`, 8 pages with their pictures (the text box with the soft keyboard included) | the same |
| Catalog, loading the library to the main view shown | 1.73 s | 1.01 s |
| Crashes, `AccessError` or key errors in the log | none | none |

An earlier run of the candidate the same day failed checks of the insets, the input pane, the window dump, the night mode and the return to the foreground, and the catalog was ended by the system during its start: the emulator then shared the machine with a virtual machine, and the system's own processes (the system UI, the input method, the services of Google) had ANRs throughout. The run above, without the virtual machine, passes every check in both builds.

## 11. Stages

| Stage | Content | What its emulator run proves |
|---|---|---|
| **1** (built and run, 2026-10-10) | the crate, the Java layer, the bindings; platform initialisation and options; the application, the activity, the view; the top-level over the surface; the dispatcher; the choreographer timer; software and EGL rendering; pointer input; screens; insets; the smoke example; the packaging and emulator scripts | section 10, level 3 |
| **1b** (built and run, 2026-10-10) | the host of the ControlCatalog (`samples/ControlCatalog.Android`) and its script | the catalog starts with the Fluent theme, shows its pages, and a picture of each of a handful is taken |
| **2a** (built and run, 2026-10-10) | keyboard: `AndroidKeyboardEventsHelper`, `AndroidKeyInterop`, `AndroidKeyboardDevice`; the platform settings (`AndroidPlatformSettings`) | key events injected by the script arrive as key down, up and text; the theme follows `cmd uimode night` |
| **2b** (built and run, 2026-10-10) | the input method: `AndroidInputMethod`, the input connection (`AvaloniaInputConnection`), `TextEditBuffer`, `EditCommand`, `IInitEditorInfo`, the insets animation of the input pane | the soft keyboard of the emulator opens for an editor, its keys arrive as text, it closes; the editing commands and the connection in host tests |
| **2c** (built and run, 2026-10-10) | lifecycle: the surface lost and created again, `onNewIntent` and protocol activation, activity and permission results, rotation, the back button (`BackPressedCallback`, `IActivityNavigationService`, `AndroidSystemNavigationManagerImpl`) | the script sends the application to the background and back, rotates, sends an intent, presses back, starts the activity a second time |
| **2d** (built and run, 2026-10-10; with what this table had as 2e and 2f) | services: the clipboard, the launcher, the platform feedback; the storage provider and items; the native control host and the embed sample of the catalog | the checks of 10.3; the pickers themselves need a person |
| **3** (built and run, 2026-10-10) | accessibility: the access helper, the node info providers, the delegate and node provider of the platform in place of the AndroidX helper | the nodes of four controls read from the provider and from `uiautomator dump`, their actions (10.4); not TalkBack |
| **Vulkan** (built, 2026-10-15) | `VulkanSupport`, `VulkanNativeInterop`, the mode in the loop, the feature `vulkan` (section 6.1); the smoke application with `mode=vulkan` | the smoke application with the Vulkan mode alone: the platform graphics of Vulkan, a context with its device and the surface extension, and every frame check of stage 1 drawn by Ganesh on Vulkan (section 10.5) |

## 12. CI

The job `android` of `.github/workflows/ci.yml`, on the Ubuntu runner: the host tests of the crate; the tests of `ferroui-base` against the table of section 5.1 (`--cfg ferro_tls_table`); the package of the smoke application built by `scripts/android/apk.sh` with the stable toolchain (the target added with `rustup`; the keys of section 5.1 counted); the Skia feature set of the target checked; the ControlCatalog host checked for the target with the stable toolchain. The runner image has an Android SDK (`ANDROID_HOME`) with build tools, platforms and several NDK versions **[R]**; the job prints what it has and installs the pinned NDK, build tools and platform with `sdkmanager` when they are missing. The job is green with the stable toolchain (last on run 38769434562 of 2026-10-15, the integration of the third batch).

No emulator runs in CI: a hosted Linux runner can run the x86-64 emulator with KVM, but the Skia binary for `x86_64-linux-android` is not verified (section 5) and a boot costs minutes of a job that would be flaky; the emulator runs stay with the development machine (section 10.1) until that is worth it.

## 13. Deviations

Recorded in `DEVIATIONS.md`, section "Android platform": the thread-local variables in one table per thread (section 5.1); the Java layer and what stays in Java; the platform classes in place of AndroidX; events copied in Java; the counted native window; the platform graphics per thread; the names (package, classes, the meta-data key, the log tag); the API level; the Vulkan mode behind a feature, and the reference to the native window held while its Vulkan surface is created; what is not built yet and how each such place behaves.

## 14. Startup code layout: LLD symbol ordering and BOLT (#2237)

Android native libraries (`libferroui_*.so`) load via `dlopen` on devices using 4 KB or 16 KB page
sizes (`-Wl,-z,max-page-size=16384`). Because ~86 % of framework functions are cold during launch
(`docs/binary-size.md`, section 4.37), packing startup-executed symbols contiguously at the front of
`.text` reduces cold-start page faults and `.text` working-set RSS:

1. **Generate an unprefixed ELF two-tier order file** with `scripts/perf/gen_order_file.py`:
   ```sh
   python3 scripts/perf/gen_order_file.py \
     --binary target/aarch64-linux-android/release/libcontrol_catalog_android.so \
     --startup-profdata pgo/startup.profdata \
     --full-profdata pgo/full.profdata \
     --format elf \
     --out pgo/android-startup.order
   ```
2. **Pass the order file to `ld.lld`** via `RUSTFLAGS`:
   ```sh
   RUSTFLAGS="-C link-arg=-Wl,--symbol-ordering-file=$(pwd)/pgo/android-startup.order"
   ```
3. **Optional post-link `llvm-bolt` evaluation** (requires `-C link-arg=-Wl,--emit-relocs` at link
   time and `simpleperf` / `perf2bolt` `.fdata` profile capture on device):
   ```sh
   python3 scripts/perf/gen_order_file.py \
     --bolt-cmd target/aarch64-linux-android/release/libcontrol_catalog_android.so \
     --bolt-prof pgo/android.fdata \
     --bolt-out target/aarch64-linux-android/release/libcontrol_catalog_android.bolt.so
   ```
   Verify hot `.text` page consolidation with `--measure-span ... --page-size 16384`.
