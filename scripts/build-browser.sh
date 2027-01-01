#!/bin/bash
# Builds a browser application and assembles its site.
#
#   scripts/build-browser.sh <application> [--debug | --debug-symbols | --unwind] [--out <directory>] [--threads | --both]
#                            [--features <list>] [--no-default-features]
#                            [--webapp-prebuilt | --reuse-webapp] [--editor-messages <file>]
#                            [--brotli [--brotli-quality <1..11>] [--keep-raw-wasm]]
#
# <application> is either an example of the browser crate (src/Browser/FerroUI.Browser/examples/
# <application>, with its host page in wwwroot/) or a binary package of the workspace with its host
# page in the wwwroot/ directory of the package (control-catalog-browser). The site is written to
# target/browser/<application> (or --out): the host page, the script modules of the platform
# (ferroui.js and storage.js, built from webapp/ with esbuild), the service worker (ferroui-sw.js, at
# the root of the site, which its scope and the save picker polyfill need), the loader the host page
# imports the script of the module through (scripts/browser/threads/ferroui-loader.js) and the
# WebAssembly module with its script, plus the files that build scripts of the application leave for the site in
# `$OUT_DIR/browser-site/` (asset files the host page downloads). Serve the directory with any
# static web server.
#
# --webapp-prebuilt reuses the shared script module validated earlier in the same build batch by
# `node scripts/browser/build-webapp.mjs build`. It verifies hashes of all script sources,
# installed dependencies and emitted files, and fails if any changed. Without the option every
# invocation installs, type checks, lints and bundles the module. --both does that
# once for its two sites when a reusable receipt can cover their shared script inputs;
# custom external tool configuration falls back to full validation in each child.
# --reuse-webapp verifies the current receipt and rebuilds the script module if it is stale.
# --editor-messages records Cargo's JSON messages and prints the rendered compiler diagnostics.
#
# An application in a repository of its own, with this repository as a submodule: set
# FERROUI_BROWSER_WORKSPACE to the directory of its cargo workspace. The binary package is looked
# up and built there (with the cargo configuration of the browser target of this repository, which
# the workspace includes from its .cargo/config.toml or which is passed with --config), the target
# directory defaults to its target/, and the site can be written below it. The workspace defines the
# `browser` profile itself (a profile is not inherited from another workspace):
# scripts/apps/sync-workspace.py copies it there (docs/apps.md).
#
# The module is built with the `browser` profile of the workspace (optimised for size, see
# docs/porting/browser-platform.md, section 18), or with the `dev` profile with --debug.
# The ordinary development output preserves function names. --debug-symbols also retains DWARF.
# --unwind builds with `browser-unwind`, the `browser` profile with unwinding, for a module that links code
# which throws exceptions (C++ compiled with -fwasm-exceptions).
#
# --features <list> turns on features of the package that is built (cargo's --features): `vello`
# adds the Vello render backend to the module beside Skia (the feature of the browser crate for its
# examples, of control-catalog-browser for the catalog; docs/porting/vello-backend.md, section 12),
# which a page then chooses with `?Renderer=Vello`. The site of such a module is written next to the
# site without the features: target/browser-<list>/<application> (browser-threads-<list> with
# --threads, browser-both-<list> with --both; a comma of the list becomes a hyphen).
# --no-default-features leaves out the default features of the package (cargo's option): with
# `--features vello` the browser crate's examples are built with Vello alone, without Skia (#1226).
#
# Needs: the Emscripten SDK activated in the shell (emsdk 6.0.10: `source emsdk_env.sh`), the Rust
# target wasm32-unknown-emscripten, the wasm-bindgen command-line tool of the version of the
# wasm-bindgen crate on PATH, node and npm. See docs/porting/browser-platform.md.
#
# --threads (opt-in, docs/porting/browser-platform.md, "Threads (opt-in)") builds a module that can
# spawn threads: the nightly toolchain that `scripts/browser/setup.sh --threads` installs, a standard
# library rebuilt with atomics (-Zbuild-std), the pthread options of Emscripten and the Skia binaries
# with a bindings shim compiled for threads, which `setup.sh --threads` builds too. The build goes to
# its own target directory (target/threads) and the site to target/browser-threads/<application>, so
# that neither replaces the output of a build without the option. The site also gets one file of
# scripts/browser/threads/, the check for cross-origin isolation (the service worker that provides
# the isolation on a host that cannot set headers is the one every site has, ferroui-sw.js); the
# other two are linked into the script of the module, for the web workers that run its threads.
# The shared memory grows on demand up to the maximum below (`-sALLOW_MEMORY_GROWTH=1`,
# with `patch-threads-memory.mjs` guarding wasm-bindgen's `HEAP_DATA_VIEW` reads via Emscripten's
# `growMemViews()` buffer-identity check; `-sGROWABLE_ARRAYBUFFERS` stays 0 because WebGL2 rejects
# resizable SharedArrayBuffers in calls such as `uniform4fv`).
# Variables of the mode:
#   FERROUI_BROWSER_THREAD_POOL_SIZE   web workers created before the application starts (default 1);
#                                      a thread beyond the pool cannot start until the main thread
#                                      returns to the browser
#   FERROUI_BROWSER_THREAD_MEMORY_MB   maximum size of the growable shared memory in megabytes
#                                      (default 512, 16..2048)
#   FERROUI_BROWSER_NIGHTLY            the nightly toolchain (default: the pin of setup.sh)
#   FERROUI_BROWSER_SKIA_THREADS       the directory of the Skia binaries of the mode (default:
#                                      skia-threads next to the Emscripten SDK, where setup.sh
#                                      --threads writes them)
#   FERROUI_BROWSER_SKIA_PUBLISHED_SHIM  set to 1 to link the published bindings shim of Skia, which
#                                      is compiled without threads, with the linker's check of
#                                      target features off: unsafe once two threads call Skia; only
#                                      for finding out whether a fault comes from the shim built here
#
# --both builds the site without threads and the site with threads, each as without the option and
# in its usual directory (--debug applies to both), and composes them into one site that carries
# both modules, in target/browser-both/<application> (or --out): scripts/browser/combine-site.mjs,
# which describes the layout and checks that the files the two share are identical. The host page of
# that site chooses the module at run time (the loader; docs/porting/browser-render-worker.md,
# "B2.8"). This is the site to publish: a module built with threads cannot start in a page that is
# not cross-origin isolated or in a browser that cannot render from a worker.
#
# --brotli (opt-in, #1550) packages the site for a static host that compresses with gzip only, such
# as GitHub Pages: each WebAssembly module is written as `<module>.wasm.br` (brotli, about a third
# smaller on the wire than gzip), which the loader of the page decodes while it downloads
# (scripts/browser/brotli-site.mjs, which says what changes in the site; the decoder is built from
# src/Browser/FerroUI.Browser.Brotli for wasm32-unknown-unknown, a target scripts/browser/setup.sh
# adds). --brotli-quality sets the quality (default 11), and --keep-raw-wasm keeps the plain `.wasm`
# beside it, as a fallback and for measuring both. With --both the two sites are built as usual and
# the composed site is packaged. A host that negotiates brotli itself should get the site without
# the option (docs/apps.md).
set -euo pipefail

APPLICATION=""
PROFILE="browser"
OUT=""
THREADS=""
BOTH=""
FEATURES=""
WEBAPP_PREBUILT=""
REUSE_WEBAPP=""
EDITOR_MESSAGES=""
DEBUG_SYMBOLS=""
NO_DEFAULT_FEATURES=""
BROTLI=""
BROTLI_QUALITY="11"
KEEP_RAW_WASM=""
while [ $# -gt 0 ]; do
  case "$1" in
    --debug) PROFILE="debug";;
    --debug-symbols) PROFILE="debug"; DEBUG_SYMBOLS="1";;
    --unwind) PROFILE="browser-unwind"; DEBUG_SYMBOLS="";;
    --out) shift; OUT="$1";;
    --threads) THREADS="1";;
    --both) BOTH="1";;
    --features) shift; FEATURES="$1";;
    --no-default-features) NO_DEFAULT_FEATURES="1";;
    --webapp-prebuilt) WEBAPP_PREBUILT="1";;
    --reuse-webapp) REUSE_WEBAPP="1";;
    --editor-messages) shift; EDITOR_MESSAGES="$1";;
    --brotli) BROTLI="1";;
    --brotli-quality) shift; BROTLI_QUALITY="${1:-}";;
    --keep-raw-wasm) KEEP_RAW_WASM="1";;
    -*) echo "unknown option: $1" >&2; exit 2;;
    *) APPLICATION="$1";;
  esac
  shift
done
if [ -z "$APPLICATION" ]; then
  echo "usage: scripts/build-browser.sh <application> [--debug | --debug-symbols | --unwind] [--out <directory>] [--threads | --both] [--features <list>] [--no-default-features] [--webapp-prebuilt | --reuse-webapp] [--editor-messages <file>] [--brotli [--brotli-quality <1..11>] [--keep-raw-wasm]]" >&2
  exit 2
fi
case "$BROTLI_QUALITY" in
  [1-9]|10|11) ;;
  *) echo "--brotli-quality takes a quality from 1 to 11: $BROTLI_QUALITY" >&2; exit 2;;
esac
if [ -z "$BROTLI" ] && { [ -n "$KEEP_RAW_WASM" ] || [ "$BROTLI_QUALITY" != "11" ]; }; then
  echo "--brotli-quality and --keep-raw-wasm go with --brotli" >&2
  exit 2
fi
# The options of scripts/browser/brotli-site.mjs.
BROTLI_OPTIONS=(--quality "$BROTLI_QUALITY")
[ -n "$KEEP_RAW_WASM" ] && BROTLI_OPTIONS+=(--keep-raw-wasm)
case "$FEATURES" in
  *[!A-Za-z0-9_,-]*) echo "--features takes a list of feature names separated by commas: $FEATURES" >&2; exit 2;;
esac
# The suffix of the site directories of a build with features.
SITE_SUFFIX="${FEATURES:+-${FEATURES//,/-}}"
if [ -n "$BOTH" ] && [ -n "$THREADS" ]; then
  echo "--both builds the site with threads too: give one of --threads and --both" >&2
  exit 2
fi
if [ -n "$BOTH" ] && [ -n "$EDITOR_MESSAGES" ]; then
  echo "write editor messages for one browser target at a time" >&2
  exit 2
fi

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CRATE="$ROOT/src/Browser/FerroUI.Browser"
# The cargo workspace of the application: this repository, or that of FERROUI_BROWSER_WORKSPACE.
WORKSPACE="$(cd "${FERROUI_BROWSER_WORKSPACE:-$ROOT}" && pwd)"
TARGET_DIR="${CARGO_TARGET_DIR:-$WORKSPACE/target}"
prepare_webapp() {
  local builder="$ROOT/scripts/browser/build-webapp.mjs"
  if [ -n "$WEBAPP_PREBUILT" ]; then
    node "$builder" verify
  elif [ -n "$REUSE_WEBAPP" ] && node "$builder" verify >/dev/null 2>&1; then
    echo "Reusing the validated browser script module."
  else
    node "$builder" build
  fi
}
# Where cargo builds. The threaded mode has its own directory: its standard library and its flags
# differ, and sharing the directory would rebuild everything at each change of mode.
BUILD_DIR="$TARGET_DIR"
# Both modules in one site: the two builds as they are, one after the other, and the composition.
# --out names the composed site; the two sites it is composed of keep their usual directories.
if [ -n "$BOTH" ]; then
  command -v node >/dev/null || { echo "node is not on PATH" >&2; exit 1; }
  MODE=()
  prepare_webapp
  if [ -n "$WEBAPP_PREBUILT" ]; then
    MODE+=(--webapp-prebuilt)
  else
    # An ordinary full build can succeed with custom external configuration whose inputs
    # cannot be bounded by a receipt. Keep --both usable in that case; each child runs all
    # validation gates. A present receipt is always verified again by the child before reuse.
    if [ -f "$CRATE/dist/.ferroui-validated-webapp.json" ]; then MODE+=(--webapp-prebuilt); fi
  fi
  if [ -n "$DEBUG_SYMBOLS" ]; then MODE+=(--debug-symbols)
  elif [ "$PROFILE" = "debug" ]; then MODE+=(--debug)
  elif [ "$PROFILE" = "browser-unwind" ]; then MODE+=(--unwind); fi
  [ -n "$FEATURES" ] && MODE+=(--features "$FEATURES")
  [ -n "$NO_DEFAULT_FEATURES" ] && MODE+=(--no-default-features)
  "$0" "$APPLICATION" ${MODE[@]+"${MODE[@]}"}
  "$0" "$APPLICATION" ${MODE[@]+"${MODE[@]}"} --threads
  echo "== site with both modules"
  # The default output directory is this script's own. Whatever is in it is replaced: a build cache
  # may restore it without the files combine-site.mjs knows an earlier output by, and that script
  # refuses to replace a directory it does not recognise. A directory given with --out is left to
  # that check.
  [ -z "$OUT" ] && rm -rf "$TARGET_DIR/browser-both$SITE_SUFFIX/$APPLICATION"
  node "$ROOT/scripts/browser/combine-site.mjs" "$TARGET_DIR/browser$SITE_SUFFIX/$APPLICATION" \
    "$TARGET_DIR/browser-threads$SITE_SUFFIX/$APPLICATION" "${OUT:-$TARGET_DIR/browser-both$SITE_SUFFIX/$APPLICATION}"
  if [ -n "$BROTLI" ]; then
    echo "== brotli"
    CARGO_TARGET_DIR="$TARGET_DIR" node "$ROOT/scripts/browser/brotli-site.mjs" \
      "${OUT:-$TARGET_DIR/browser-both$SITE_SUFFIX/$APPLICATION}" "${BROTLI_OPTIONS[@]}"
  fi
  exit 0
fi
if [ -n "$THREADS" ]; then
  BUILD_DIR="$TARGET_DIR/threads"
  OUT="${OUT:-$TARGET_DIR/browser-threads$SITE_SUFFIX/$APPLICATION}"
  THREAD_POOL_SIZE="${FERROUI_BROWSER_THREAD_POOL_SIZE:-1}"
  case "$THREAD_POOL_SIZE" in
    ''|*[!0-9]*) echo "FERROUI_BROWSER_THREAD_POOL_SIZE is not a number: $THREAD_POOL_SIZE" >&2; exit 2;;
  esac
  # Initial and maximum size of the growable shared memory (WebAssembly shared memories require an
  # explicit initial size when imported by JS under -pthread, and a static upper bound).
  # 64 MB initial accommodates large apps (ControlCatalog's static data + 8 MB stack is ~19.5 MB)
  # while staying 8x smaller than the old 512 MB fixed reservation on mobile devices; the memory
  # then grows on demand up to 512 MB (ControlCatalog 162 pages x 3 passes peaks around 153 MB,
  # leaving >3x headroom) (#2221).
  THREAD_MEMORY_MB="${FERROUI_BROWSER_THREAD_MEMORY_MB:-512}"
  case "$THREAD_MEMORY_MB" in
    ''|*[!0-9]*) echo "FERROUI_BROWSER_THREAD_MEMORY_MB is not a number: $THREAD_MEMORY_MB" >&2; exit 2;;
  esac
  if [ "$THREAD_MEMORY_MB" -lt 16 ] || [ "$THREAD_MEMORY_MB" -gt 2048 ]; then
    echo "FERROUI_BROWSER_THREAD_MEMORY_MB is not between 16 and 2048: $THREAD_MEMORY_MB" >&2; exit 2
  fi
  DEFAULT_INITIAL_MB=64
  if [ "$THREAD_MEMORY_MB" -lt "$DEFAULT_INITIAL_MB" ]; then
    DEFAULT_INITIAL_MB="$THREAD_MEMORY_MB"
  fi
  THREAD_INITIAL_MEMORY_MB="${FERROUI_BROWSER_THREAD_INITIAL_MEMORY_MB:-$DEFAULT_INITIAL_MB}"
  case "$THREAD_INITIAL_MEMORY_MB" in
    ''|*[!0-9]*) echo "FERROUI_BROWSER_THREAD_INITIAL_MEMORY_MB is not a number: $THREAD_INITIAL_MEMORY_MB" >&2; exit 2;;
  esac
  if [ "$THREAD_INITIAL_MEMORY_MB" -lt 16 ] || [ "$THREAD_INITIAL_MEMORY_MB" -gt "$THREAD_MEMORY_MB" ]; then
    echo "FERROUI_BROWSER_THREAD_INITIAL_MEMORY_MB ($THREAD_INITIAL_MEMORY_MB) must be between 16 and FERROUI_BROWSER_THREAD_MEMORY_MB ($THREAD_MEMORY_MB)" >&2; exit 2
  fi
  # The pin lives in setup.sh, next to the pin of the stable toolchain.
  NIGHTLY="${FERROUI_BROWSER_NIGHTLY:-$(sed -n 's/^RUST_NIGHTLY="\(.*\)"$/\1/p' "$ROOT/scripts/browser/setup.sh")}"
  [ -n "$NIGHTLY" ] || { echo "cannot read the nightly toolchain from scripts/browser/setup.sh" >&2; exit 1; }
  # Replaces the stable pin that env.sh exports, for every cargo and rustc call below.
  export RUSTUP_TOOLCHAIN="$NIGHTLY"
  cargo --version >/dev/null 2>&1 || { echo "the toolchain $NIGHTLY is not installed: run scripts/browser/setup.sh --threads" >&2; exit 1; }
fi
OUT="${OUT:-$TARGET_DIR/browser$SITE_SUFFIX/$APPLICATION}"

command -v node >/dev/null || { echo "node is not on PATH" >&2; exit 1; }
ROOT_REAL="$(cd "$ROOT" && pwd -P)"
WORKSPACE_REAL="$(cd "$WORKSPACE" && pwd -P)"
# Bundled examples belong to the toolkit workspace. An external workspace can use the same name.
if [ "$WORKSPACE_REAL" = "$ROOT_REAL" ] && [ -d "$CRATE/examples/$APPLICATION" ]; then
  KIND="example"
  WWWROOT="$CRATE/examples/$APPLICATION/wwwroot"
  CARGO_SELECTION=(-p ferroui-browser --example "$APPLICATION")
else
  KIND="bin"
  MANIFEST="$(cd "$WORKSPACE" && cargo metadata --no-deps --format-version 1 --locked | node -e '
    let text = ""; process.stdin.on("data", (chunk) => text += chunk).on("end", () => {
      const found = JSON.parse(text).packages.find((p) => p.name === process.argv[1]
        && p.targets.some((t) => t.kind.includes("bin") && t.name === process.argv[1]));
      if (found) console.log(found.manifest_path);
    });' "$APPLICATION")"
  [ -n "$MANIFEST" ] || { echo "$APPLICATION is neither an example of the browser crate nor a binary package of the workspace" >&2; exit 2; }
  WWWROOT="$(dirname "$MANIFEST")/wwwroot"
  CARGO_SELECTION=(-p "$APPLICATION" --bin "$APPLICATION")
fi

command -v emcc >/dev/null || { echo "emcc is not on PATH: activate the Emscripten SDK first" >&2; exit 1; }
command -v em++ >/dev/null || { echo "em++ (the linker of the target) is not on PATH: activate the Emscripten SDK first" >&2; exit 1; }
command -v wasm-bindgen >/dev/null || { echo "wasm-bindgen is not on PATH" >&2; exit 1; }
[ -d "$WWWROOT" ] || { echo "no host page at $WWWROOT" >&2; exit 1; }

# Current Windows SDKs ship native executables. cc-rs otherwise selects the
# older batch wrappers when compiling HarfBuzz and other C/C++ dependencies.
case "$OSTYPE" in
  msys*|cygwin*)
    if command -v emcc.exe >/dev/null && command -v em++.exe >/dev/null && command -v emar.exe >/dev/null; then
      export CC_wasm32_unknown_emscripten="${CC_wasm32_unknown_emscripten:-$(cygpath -m "$(command -v emcc.exe)")}"
      export CXX_wasm32_unknown_emscripten="${CXX_wasm32_unknown_emscripten:-$(cygpath -m "$(command -v em++.exe)")}"
      export AR_wasm32_unknown_emscripten="${AR_wasm32_unknown_emscripten:-$(cygpath -m "$(command -v emar.exe)")}"
    fi
    ;;
esac

# The output directory is deleted before it is written: refuse anything that is not a directory of
# its own below the repository or the cargo target directory.
# The real path of a directory that may not exist yet (nothing is created).
abspath() {
  local absolute
  absolute="$(node -e 'const fs = require("fs"), path = require("path");
    let p = path.resolve(process.argv[1]), rest = [];
    while (!fs.existsSync(p) && path.dirname(p) !== p) { rest.unshift(path.basename(p)); p = path.dirname(p); }
    console.log(path.join(fs.realpathSync(p), ...rest));' "$1")" || return
  case "$OSTYPE" in
    msys*|cygwin*) cygpath -u "$absolute" ;;
    *) printf '%s\n' "$absolute" ;;
  esac
}
[ -n "$OUT" ] || { echo "the output directory is empty" >&2; exit 2; }
TARGET_REAL="$(abspath "$TARGET_DIR")"
OUT_REAL="$(abspath "$OUT")"
case "$OUT_REAL" in
  /|"$ROOT_REAL"|"$WORKSPACE_REAL"|"$TARGET_REAL"|"$ROOT_REAL/src"*|"$ROOT_REAL/.git"*|"$WORKSPACE_REAL/.git"*)
    echo "refusing to use $OUT_REAL as the output directory" >&2; exit 2;;
esac
case "$OUT_REAL/" in
  "$ROOT_REAL"/*|"$WORKSPACE_REAL"/*|"$TARGET_REAL"/*) ;;
  *) echo "the output directory $OUT_REAL is outside the repository and the target directory" >&2; exit 2;;
esac
OUT="$OUT_REAL"

# The version of the command-line tool has to be the version of the crate.
WANTED="$(sed -n 's/^wasm-bindgen = "=\(.*\)"$/\1/p' "$ROOT/Cargo.toml")"
FOUND="$(wasm-bindgen --version | awk '{print $2}')"
if [ "$WANTED" != "$FOUND" ]; then
  echo "wasm-bindgen $FOUND is on PATH but the workspace uses $WANTED" >&2
  exit 1
fi

# Skia's prebuilt binaries leave symbols to the linker of the application. The setting is added
# to flags that are already set, not put in their place.
REQUIRED_EMCC_FLAG="-s ERROR_ON_UNDEFINED_SYMBOLS=0"
case " ${EMCC_CFLAGS:-} " in
  *"ERROR_ON_UNDEFINED_SYMBOLS=0"*) ;;
  *) export EMCC_CFLAGS="${EMCC_CFLAGS:+$EMCC_CFLAGS }$REQUIRED_EMCC_FLAG";;
esac
# Every object of a threaded link has to be compiled with threads: this reaches the C and C++ code
# that build scripts compile for the module (HarfBuzz, the setjmp bridge of ferroui-skia).
if [ -n "$THREADS" ]; then
  case " $EMCC_CFLAGS " in
    *" -pthread "*) ;;
    *) export EMCC_CFLAGS="$EMCC_CFLAGS -pthread";;
  esac
  # Build scripts that compile C or C++ without going through emcc's flags (the bindings of Skia)
  # read the compiler flags of the target: without atomics their objects cannot be linked into a
  # module with shared memory.
  export CFLAGS_wasm32_unknown_emscripten="${CFLAGS_wasm32_unknown_emscripten:+$CFLAGS_wasm32_unknown_emscripten }-pthread"
  export CXXFLAGS_wasm32_unknown_emscripten="${CXXFLAGS_wasm32_unknown_emscripten:+$CXXFLAGS_wasm32_unknown_emscripten }-pthread"
  # Those flags do not reach the bindings shim of Skia: the skia-bindings crate compiles nothing for
  # this target, it downloads one archive with Skia (libskia.a, built with -pthread by Skia's own
  # build) and the shim (libskia-bindings.a: bindings, gl, gpu, ganesh), and the published shim is
  # compiled without atomics. In such an object the reference counts that inline code touches are not
  # atomic, the guard of a local static is not thread-safe and a `thread_local` is one global for
  # all threads, and the linker refuses the object in a module with shared memory. The crate is
  # therefore pointed at a copy of the published archive in which the shim is compiled with -pthread
  # (scripts/browser/skia-threads-shim.sh, run by `setup.sh --threads`), through the variable it
  # reads for binaries from elsewhere; `{key}` is filled in by the crate with its revision, the
  # target and the features, and names the one archive of the directory. An archive that is not
  # there makes the crate build Skia from source, so the directory is checked here: it is named
  # after the version of the crate, the features and the version of Emscripten.
  # (docs/porting/browser-render-worker.md, "Skia shim".)
  NO_CHECK_FEATURES=""
  if [ "${FERROUI_BROWSER_SKIA_PUBLISHED_SHIM:-}" = "1" ]; then
    echo "warning: linking the published Skia bindings shim, compiled without threads, with the check of target features off" >&2
    # A piece of the list of flags below, as it is written there.
    NO_CHECK_FEATURES='"-Clink-arg=-Wl,--no-check-features", '
  else
    TREE_FLAGS=()
    [ -n "$FEATURES" ] && TREE_FLAGS+=(--features "$FEATURES")
    [ -n "$NO_DEFAULT_FEATURES" ] && TREE_FLAGS+=(--no-default-features)
    TREE_EDGES="normal"
    [ "$KIND" = "example" ] && TREE_EDGES="normal,dev"
    NEEDS_SKIA=1
    if ! (cd "$WORKSPACE" && cargo tree -p "${CARGO_SELECTION[1]}" ${TREE_FLAGS[@]+"${TREE_FLAGS[@]}"} \
      --target wasm32-unknown-emscripten --prefix none -e "$TREE_EDGES" 2>/dev/null | grep -q '^skia-bindings '); then
      NEEDS_SKIA=0
    fi
    if [ "$NEEDS_SKIA" = "1" ]; then
      SKIA_THREADS="${FERROUI_BROWSER_SKIA_THREADS:-${EMSDK:+$(dirname "$EMSDK")/skia-threads}}"
      [ -n "$SKIA_THREADS" ] || { echo "EMSDK is not set: activate the Emscripten SDK first, or set FERROUI_BROWSER_SKIA_THREADS" >&2; exit 1; }
      SKIA_THREADS="$SKIA_THREADS/$("$ROOT/scripts/browser/skia-threads-shim.sh" --id)"
      if [ ! -f "$SKIA_THREADS/complete" ] || ! compgen -G "$SKIA_THREADS/skia-binaries-*.tar.gz" >/dev/null; then
        echo "no Skia binaries with a bindings shim compiled for threads at $SKIA_THREADS: run scripts/browser/setup.sh --threads" >&2
        exit 1
      fi
      export SKIA_BINARIES_URL="file://$SKIA_THREADS/skia-binaries-{key}.tar.gz"
    fi
  fi
fi

echo "== script module"
prepare_webapp

echo "== WebAssembly module ($PROFILE${THREADS:+, threads}${DEBUG_SYMBOLS:+, DWARF})"
FLAGS=()
[ "$PROFILE" != "debug" ] && FLAGS+=(--profile "$PROFILE")
[ -n "$FEATURES" ] && FLAGS+=(--features "$FEATURES")
[ -n "$NO_DEFAULT_FEATURES" ] && FLAGS+=(--no-default-features)
if [ -n "$THREADS" ]; then
  # The standard library that ships with a toolchain is built without atomics and cannot be linked
  # into a module with shared memory: it is rebuilt from rust-src with the flags of the build.
  # The panic runtime is the one of the profile: `browser` inherits `panic = "abort"` from
  # `release` (#567), `browser-unwind` and the dev profile of --debug unwind.
  if [ "$PROFILE" = "browser" ]; then PANIC_RUNTIME=panic_abort; else PANIC_RUNTIME=panic_unwind; fi
  FLAGS+=(--target-dir "$BUILD_DIR" -Zbuild-std=std,$PANIC_RUNTIME)
  # Added to the flags of the target in .cargo/config.toml (an array given with --config is appended
  # to the one of the file; RUSTFLAGS in the environment would replace it). The environment of the
  # file is "web" alone, and a thread is a web worker that loads the script of the module.
  # The linker checks the target features of the objects: one compiled without atomics that uses
  # thread-local storage is refused in a module with shared memory. The check stays on; it is
  # switched off (--no-check-features) only with FERROUI_BROWSER_SKIA_PUBLISHED_SHIM=1, above.
  # PThread joins the exported runtime methods of the file (the setting given later replaces the
  # earlier one): the script side finds the web worker of a thread in its table when it transfers
  # a canvas to the thread that renders (WebRenderTargetRegistry.create).
  # The shared memory starts at -sINITIAL_MEMORY=${THREAD_INITIAL_MEMORY_MB}MB and grows on demand
  # up to -sMAXIMUM_MEMORY=${THREAD_MEMORY_MB}MB (#2221).
  # Emscripten's `growMemViews()` invalidates `HEAP8..HEAPU64` (and calls wasm-bindgen's wrapped
  # `updateMemoryViews()`, which replaces `HEAP_DATA_VIEW`) by comparing `wasmMemory.buffer`
  # identity whenever any thread grows memory; `FerroExports.heapU8()` does the same for the port's
  # script. After the link, `patch-threads-memory.mjs` guards every `HEAP_DATA_VIEW` read with
  # `(growMemViews(),HEAP_DATA_VIEW)` and verifies `TextDecoder.decode` copies out of shared memory.
  # `-sGROWABLE_ARRAYBUFFERS` is intentionally left at 0 because WebGL2 rejects resizable
  # SharedArrayBuffers (`uniform4fv` throws TypeError in Chromium).
  # The two scripts of scripts/browser/threads/ that are linked into the script of the module make
  # a web worker that runs a thread attach its own copy of ferroui.js to its own module, and start
  # the wasm-bindgen glue there (docs/porting/browser-render-worker.md, "B2.1"). The paths go into
  # a TOML string as they are: a repository path with a quote or a backslash in it would break it.
  THREADS_DIR="$ROOT/scripts/browser/threads"
  FLAGS+=(--config "target.wasm32-unknown-emscripten.rustflags=[\"-Ctarget-feature=+atomics,+bulk-memory,+mutable-globals,+sign-ext,+nontrapping-fptoint\", \"-Clink-arg=-pthread\", $NO_CHECK_FEATURES\"-Clink-arg=-sPTHREAD_POOL_SIZE=$THREAD_POOL_SIZE\", \"-Clink-arg=-sENVIRONMENT=web,worker\", \"-Clink-arg=-sEXPORTED_RUNTIME_METHODS=GL,HEAPU8,wasmMemory,PThread\", \"-Clink-arg=-sALLOW_MEMORY_GROWTH=1\", \"-Clink-arg=-sINITIAL_MEMORY=${THREAD_INITIAL_MEMORY_MB}MB\", \"-Clink-arg=-sMAXIMUM_MEMORY=${THREAD_MEMORY_MB}MB\", \"-Clink-arg=-Wno-pthreads-mem-growth\", \"-Clink-arg=--extern-pre-js=$THREADS_DIR/ferroui-worker-import.js\", \"-Clink-arg=--post-js=$THREADS_DIR/ferroui-worker-attach.js\"]")
elif [ -n "${FERROUI_BROWSER_INITIAL_MEMORY_MB:-}" ]; then
  # Non-threaded browser builds default to 64 MiB initial linear memory in .cargo/config.toml (#760).
  # Only pass a --config override when the caller explicitly requests a different size.
  INITIAL_MEMORY_MB="$FERROUI_BROWSER_INITIAL_MEMORY_MB"
  case "$INITIAL_MEMORY_MB" in
    ''|*[!0-9]*) echo "FERROUI_BROWSER_INITIAL_MEMORY_MB is not a number: $INITIAL_MEMORY_MB" >&2; exit 2;;
  esac
  if [ "$INITIAL_MEMORY_MB" -lt 16 ] || [ "$INITIAL_MEMORY_MB" -gt 2048 ]; then
    echo "FERROUI_BROWSER_INITIAL_MEMORY_MB is not between 16 and 2048: $INITIAL_MEMORY_MB" >&2; exit 2
  fi
  FLAGS+=(--config "target.wasm32-unknown-emscripten.rustflags=[\"-Clink-arg=-sINITIAL_MEMORY=${INITIAL_MEMORY_MB}MB\"]")
fi
# The messages of the build name the output directories of the build scripts.
MESSAGES="$(mktemp)"
trap 'rm -f -- "$MESSAGES"' EXIT
# Outside this repository cargo finds the configuration of the browser target only when the
# configuration of the application includes it (docs/apps.md); otherwise it is given here. Given
# twice, its link arguments would be repeated.
if [ "$WORKSPACE_REAL" != "$ROOT_REAL" ] \
    && ! grep -qsF "${ROOT_REAL#"$WORKSPACE_REAL"/}/.cargo/config.toml" "$WORKSPACE/.cargo/config.toml"; then
  FLAGS+=(--config "$ROOT/.cargo/config.toml")
fi
# Pass the flags through Cargo so a cached ordinary build cannot satisfy a DWARF build.
# cargo rustc applies them only to the selected binary or example, reusing its dependencies.
CARGO_COMMAND=build
RUSTC_FLAGS=()
if [ -n "$DEBUG_SYMBOLS" ]; then
  CARGO_COMMAND=rustc
  RUSTC_FLAGS+=(-- -Cdebuginfo=2 -Cstrip=none -Clink-arg=-g3)
elif [ "$PROFILE" = "debug" ]; then
  CARGO_COMMAND=rustc
  RUSTC_FLAGS+=(-- -Cdebuginfo=0 -Clink-arg=-g2)
fi
# Bash 3 (the macOS system shell) treats an empty array as unset under -u.
STATUS=0
(cd "$WORKSPACE" && cargo "$CARGO_COMMAND" --locked --target wasm32-unknown-emscripten "${CARGO_SELECTION[@]}" ${FLAGS[@]+"${FLAGS[@]}"} \
  --message-format=json-render-diagnostics ${RUSTC_FLAGS[@]+"${RUSTC_FLAGS[@]}"} > "$MESSAGES") || STATUS=$?
if [ -n "$EDITOR_MESSAGES" ]; then
  cp -- "$MESSAGES" "$EDITOR_MESSAGES"
  node -e 'for (const line of require("fs").readFileSync(process.argv[1], "utf8").split("\n")) {
    let message;
    try { message = JSON.parse(line); } catch { continue; }
    if (message.reason === "compiler-message" && message.message?.rendered) process.stderr.write(message.message.rendered);
  }' "$MESSAGES"
fi
[ "$STATUS" -eq 0 ] || exit "$STATUS"

echo "== site"
PROFILE_DIR="$BUILD_DIR/wasm32-unknown-emscripten/$PROFILE"
BUILT="$PROFILE_DIR"
[ "$KIND" = "example" ] && BUILT="$BUILT/examples"
# The script of the module names the WebAssembly file it loads: the name of the target with `-`
# replaced by `_` for a binary, the name of the target for an example.
# Emscripten's optimized and development output can use either quote style.
WASM="$(sed -n "s/.*locateFile(['\"]\\([^'\"]*\\.wasm\\)['\"].*/\\1/p; s/.*new URL(['\"]\\([^'\"]*\\.wasm\\)['\"].*/\\1/p" "$BUILT/$APPLICATION.js" | head -n 1)"
[ -n "$WASM" ] || WASM="$APPLICATION.wasm"
[ -f "$BUILT/$WASM" ] || { echo "the script of the module loads $WASM, which the build did not write" >&2; exit 1; }
# The threaded mode: every object that C and C++ code brought to the link (the static archives the
# build scripts gave the linker: Skia, its bindings shim, HarfBuzz, the setjmp bridge, ICU) has to be
# compiled with atomics and bulk memory, and the memory of the module has to be shared. The linker
# only refuses an object without atomics when it uses thread-local storage; this refuses all of them,
# and prints what each archive was compiled with. A build script that names its libraries
# (`rustc-link-lib`) has only those archives checked: a directory it searches can hold other
# archives that are not linked (the ICU of the Emscripten sysroot sits beside the single-threaded
# variants of the system libraries). One that names none has every archive of its directories
# checked.
if [ -n "$THREADS" ] && [ -z "$NO_CHECK_FEATURES" ]; then
  echo "== target features (threads)"
  CHECKED=("$BUILT/$WASM")
  while IFS= read -r ARCHIVE; do
    CHECKED+=("$ARCHIVE")
  done < <(node -e 'const fs = require("fs"), path = require("path");
    const archives = new Set();
    for (const line of fs.readFileSync(process.argv[1], "utf8").split("\n")) {
      if (!line.startsWith("{")) continue;
      const message = JSON.parse(line);
      if (message.reason !== "build-script-executed") continue;
      // The static libraries the script links, by the file name of their archive.
      const named = new Set();
      for (const library of message.linked_libs ?? []) {
        const [kind, name] = library.includes("=") ? library.split("=", 2) : ["", library];
        if (kind === "" || kind.split(":")[0] === "static") named.add(`lib${name.split(":")[0]}.a`);
      }
      for (const linked of message.linked_paths ?? []) {
        const directory = linked.replace(/^[a-z]+=/, "");
        if (!fs.existsSync(directory)) continue;
        for (const name of fs.readdirSync(directory)) {
          if (!name.endsWith(".a")) continue;
          if ((message.linked_libs ?? []).length > 0 && !named.has(name)) continue;
          archives.add(path.join(directory, name));
        }
      }
    }
    for (const archive of archives) console.log(archive);' "$MESSAGES")
  node "$ROOT/scripts/browser/wasm-features.mjs" --summary --require atomics,bulk-memory "${CHECKED[@]}"
fi
rm -rf -- "$OUT"
mkdir -p "$OUT"
cp -R "$WWWROOT"/. "$OUT"/
# The main script module, and the storage bundle it imports on first use from the same directory.
cp "$CRATE/dist/ferroui.js" "$CRATE/dist/ferroui.js.map" "$CRATE/dist/storage.js" "$CRATE/dist/storage.js.map" "$OUT"/
cp "$CRATE/dist/qr-worker.js" "$CRATE/dist/qr-worker.js.map" "$CRATE/dist/qr-worker.LICENSE.txt" "$OUT"/
# The worker that decodes images off the thread of the page, started by the first image (#1908).
cp "$CRATE/dist/image-decode-worker.js" "$CRATE/dist/image-decode-worker.js.map" "$OUT"/
# The service worker, registered by the application with `register_ferro_service_worker` and, in a
# threaded site on a host that does not send the headers of cross-origin isolation, by the check
# below (as `ferroui-sw.js?coi=1`, which makes it add them). It is scoped to its own directory and
# found by the polyfill through the address of the document, so it has to sit at the root of the
# site, next to the host page.
cp "$CRATE/dist/ferroui-sw.js" "$CRATE/dist/ferroui-sw.js.map" "$OUT"/
cp "$BUILT/$APPLICATION.js" "$BUILT/$WASM" "$OUT"/
# The JavaScript modules of `#[wasm_bindgen(inline_js = ..)]` and `module = ..`, which the script of
# the module imports from snippets/ next to it. wasm-bindgen writes them beside the linker output:
# under deps/ before Cargo 1.101, and under build/<crate>/<hash>/out/ from Cargo 1.101 onward
# (cargo copies the module to the profile directory but not its snippets).
node -e 'const fs = require("fs"), path = require("path");
  const [profileDir, builtDir, outDir, appJs, wasmFile] = process.argv.slice(1);
  const js = fs.readFileSync(path.join(outDir, appJs), "utf8");
  const needed = new Set();
  for (const m of js.matchAll(/["\x27]\.\/snippets\/([^"\x27]+)["\x27]/g)) needed.add(m[1]);
  const roots = [];
  const addIfDir = (p) => { if (fs.existsSync(p) && fs.statSync(p).isDirectory()) roots.push(p); };
  addIfDir(path.join(builtDir, "deps", "snippets"));
  addIfDir(path.join(builtDir, "snippets"));
  const buildRoot = path.join(profileDir, "build");
  if (fs.existsSync(buildRoot)) {
    const matched = [], other = [];
    for (const pkg of fs.readdirSync(buildRoot)) {
      const pkgDir = path.join(buildRoot, pkg);
      if (!fs.statSync(pkgDir).isDirectory()) continue;
      for (const hash of fs.readdirSync(pkgDir)) {
        const out = path.join(pkgDir, hash, "out");
        const snip = path.join(out, "snippets");
        if (!fs.existsSync(snip) || !fs.statSync(snip).isDirectory()) continue;
        const mtime = fs.statSync(snip).mtimeMs;
        if (fs.existsSync(path.join(out, wasmFile)) || fs.existsSync(path.join(out, appJs))) {
          matched.push([mtime, snip]);
        } else {
          other.push([mtime, snip]);
        }
      }
    }
    matched.sort((a, b) => b[0] - a[0]);
    other.sort((a, b) => b[0] - a[0]);
    for (const [, p] of matched) roots.push(p);
    for (const [, p] of other) roots.push(p);
  }
  if (needed.size > 0) {
    const copiedDirs = new Set();
    fs.mkdirSync(path.join(outDir, "snippets"), { recursive: true });
    for (const rel of needed) {
      const dest = path.join(outDir, "snippets", rel);
      const top = rel.split("/")[0];
      if (!fs.existsSync(dest)) {
        for (const root of roots) {
          if (fs.existsSync(path.join(root, rel))) {
            if (!copiedDirs.has(top)) {
              fs.cpSync(path.join(root, top), path.join(outDir, "snippets", top), { recursive: true });
              copiedDirs.add(top);
            }
            break;
          }
        }
      }
      if (!fs.existsSync(dest)) {
        console.error(`missing wasm-bindgen snippet imported by ${appJs}: snippets/${rel}`);
        process.exit(1);
      }
    }
  } else if (roots.length > 0) {
    fs.mkdirSync(path.join(outDir, "snippets"), { recursive: true });
    fs.cpSync(roots[0], path.join(outDir, "snippets"), { recursive: true });
  }' "$PROFILE_DIR" "$BUILT" "$OUT" "$APPLICATION.js" "$WASM"
# The loader, through which a host page imports the script of the module: in a site with one module
# it imports that one; scripts/browser/combine-site.mjs makes a site with both, where it chooses.
cp "$ROOT/scripts/browser/threads/ferroui-loader.js" "$OUT"/
# The threaded mode: the check for cross-origin isolation, which a host page written for threads
# imports before it creates the module.
if [ -n "$THREADS" ]; then
  echo "== shared memory guards (threads)"
  node "$ROOT/scripts/browser/patch-threads-memory.mjs" "$OUT/$APPLICATION.js"
  cp "$ROOT/scripts/browser/threads/ferroui-threads.js" "$OUT"/
  # The worker of a thread loads the script of the module by the name the linker gave it, which
  # is the name of the module file: for an application with a hyphen in its name that is not the
  # name Cargo gives the script (control_catalog_browser.js against control-catalog-browser.js).
  # Without the file every worker fails to load and the module never finishes starting. The
  # script under the worker's name is the script of the module itself, imported.
  WORKER_SCRIPT="$(sed -n "s/.*new Worker(new URL(['\"]\\([^'\"]*\\.js\\)['\"],[[:space:]]*import\\.meta\\.url).*/\\1/p" "$BUILT/$APPLICATION.js" | head -n 1)"
  if [ -n "$WORKER_SCRIPT" ] && [ "$WORKER_SCRIPT" != "$APPLICATION.js" ]; then
    printf 'import "./%s";\n' "$APPLICATION.js" > "$OUT/$WORKER_SCRIPT"
  fi
fi
# Files the build scripts of the application wrote for the site.
node -e 'const fs = require("fs"), path = require("path");
  const dirs = new Set();
  for (const line of fs.readFileSync(process.argv[1], "utf8").split("\n")) {
    if (!line.startsWith("{")) continue;
    const message = JSON.parse(line);
    if (message.reason === "build-script-executed" && message.out_dir) dirs.add(path.join(message.out_dir, "browser-site"));
  }
  for (const dir of dirs) if (fs.existsSync(dir)) console.log(dir);' "$MESSAGES" | while read -r SITE_FILES; do
  cp -R "$SITE_FILES"/. "$OUT"/
done
# Asset files the loader registers before the application starts (#1549): the asset lists of the
# site that say `"loader": true` (ferroui-fonts-inter with its feature `separate-assets`) are named
# in the host page, `<meta name="ferroui-assets" content='[...]'>`, which
# scripts/browser/threads/ferroui-loader.js reads. A site without such a list is unchanged.
node -e 'const fs = require("fs"), path = require("path");
  const out = process.argv[1], assets = path.join(out, "assets");
  if (!fs.existsSync(assets)) process.exit(0);
  const lists = [];
  for (const name of fs.readdirSync(assets).filter((name) => name.endsWith(".json")).sort()) {
    let list;
    try { list = JSON.parse(fs.readFileSync(path.join(assets, name), "utf8")); } catch { continue; }
    if (list?.loader !== true || typeof list.assembly !== "string" || typeof list.directory !== "string" || !Array.isArray(list.startup)) continue;
    lists.push({ assembly: list.assembly, directory: list.directory, files: list.startup });
  }
  if (lists.length === 0) process.exit(0);
  const page = path.join(out, "index.html");
  if (!fs.existsSync(page)) throw new Error(`${page}: no host page to name the asset files of the site in`);
  const html = fs.readFileSync(page, "utf8");
  if (html.includes("name=\"ferroui-assets\"")) throw new Error(`${page} names asset files already`);
  const content = JSON.stringify(lists).replaceAll("&", "&amp;").replaceAll("\x27", "&#39;");
  const at = html.indexOf("</head>");
  if (at < 0) throw new Error(`${page} has no </head>`);
  fs.writeFileSync(page, `${html.slice(0, at)}    <meta name="ferroui-assets" content=\x27${content}\x27>\n  ${html.slice(at)}`);
  console.log(`asset files the loader registers: ${lists.map((list) => `${list.assembly} (${list.files.length})`).join(", ")}`);' "$OUT"
# Brotli packaging (#1550): the module as `.wasm.br`, the decoder, the marker the loader reads and the
# preload of the module rewritten. The decoder is built into the target directory of the build.
if [ -n "$BROTLI" ]; then
  echo "== brotli"
  CARGO_TARGET_DIR="$TARGET_DIR" node "$ROOT/scripts/browser/brotli-site.mjs" "$OUT" "${BROTLI_OPTIONS[@]}"
fi
ls -la "$OUT"
echo "site written to $OUT"
