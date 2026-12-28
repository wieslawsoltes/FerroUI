# The C sample and the C tests of the ABI of FerroUI (docs/c-abi.md), on macOS and Linux:
#
#   make -C samples/CApi run       # the hello world window (the library with the desktop platform)
#   make -C samples/CApi run-gauge # a window with gauges, a control written in C (gauge.h)
#   make -C samples/CApi run-pixels # a bitmap a timer paints in place, shown by an image and a control
#   make -C samples/CApi run-knob  # knobs written in C, drawn with gradients, paths and text (knob.h)
#   make -C samples/CApi test      # the C tests of the ABI (no window, no display)
#   make -C samples/CApi run-compiled # compiled markup in the library of compiled.ferroui.json (macOS)
#   make -C samples/CApi test-capture # PNG captures on the headless platform (FERROUI_HEADLESS=1, no display)
#   make -C samples/CApi test-capture-window # the capture of a shown window from its GPU renderer (a display)
#   make -C samples/CApi test-headless # the golden scene from C, C++ and Python (ferro_headless_init, no display)
#   make -C samples/CApi run-cpp   # the hello world window in C++, over the generated bindings
#   make -C samples/CApi test-cpp  # the tests of the C++ bindings (no window, no display)
#   make -C samples/CApi bench-cpp # the cost of the C++ bindings against the C calls
#   make -C samples/CApi run-go    # the hello world window in Go (needs a Go toolchain)
#   make -C samples/CApi test-go   # the tests of the Go bindings (no window, no display)
#   make -C samples/CApi run-dart  # the hello world window in Dart (needs a Dart SDK; not on macOS)
#   make -C samples/CApi test-dart # the tests of the Dart bindings (no window, no display)
#   make -C samples/CApi run-csharp          # the hello world window in C# (needs a .NET SDK)
#   make -C samples/CApi test-csharp         # the tests of the C# bindings (no window, no display)
#   make -C samples/CApi test-csharp-hosted  # the host-driven C# CoreCLR sample (no window, no display)
#   make -C samples/CApi bench-csharp        # the cost of calls from C# (csharp/call_overhead)
#   make -C samples/CApi run-python  # the hello world window in Python (ctypes, no other package)
#   make -C samples/CApi test-python # the tests of the Python bindings (no window, no display)
#   make -C samples/CApi run-swift   # the hello world window in Swift (needs a Swift toolchain)
#   make -C samples/CApi test-swift  # the tests of the Swift bindings (no window, no display)
#   make -C samples/CApi run-zig     # the hello world window in Zig (needs a Zig toolchain, 0.15 or later)
#   make -C samples/CApi test-zig    # the tests of the Zig bindings (no window, no display)
#   make -C samples/CApi run-blood   # the hello world window in Blood (needs blood v0.0.25+)
#   make -C samples/CApi test-blood  # the tests of the Blood bindings (no window, no display)
#   make -C samples/CApi test-headless-blood # the golden scene from Blood (ferro_headless_init, no display)
#   make -C samples/CApi test-seven-guis-blood # all 7GUIs unit tests & live C ABI reconciliation in Blood
#   make -C samples/CApi test-crimson-pulse-blood # Crimson Pulse Blood WinUI 3 shader showcase unit tests
#   make -C samples/CApi run-crimson-pulse-blood  # launch Crimson Pulse Blood WinUI 3 shader showcase window
#   make -C samples/CApi bench-blood # the cost of calls from Blood (blood/call_overhead)
#   make -C samples/CApi bench-cranpose-c      # Cranpose benchmarks (wall/gauntlet/patchwork) in direct C11
#   make -C samples/CApi bench-cranpose-cpp    # Cranpose benchmarks in C++17
#   make -C samples/CApi bench-cranpose-zig    # Cranpose benchmarks in Zig
#   make -C samples/CApi bench-cranpose-swift  # Cranpose benchmarks in Swift
#   make -C samples/CApi bench-cranpose-csharp # Cranpose benchmarks in C#
#   make -C samples/CApi bench-cranpose-go     # Cranpose benchmarks in Go
#   make -C samples/CApi bench-cranpose-dart   # Cranpose benchmarks in Dart (AOT)
#   make -C samples/CApi bench-cranpose-python # Cranpose benchmarks in Python
#   make -C samples/CApi bench-cranpose-lua    # Cranpose benchmarks in LuaJIT
#   make -C samples/CApi bench-cranpose-lean4  # Cranpose benchmarks in Lean 4
#   make -C samples/CApi bench-cranpose-osprey # Cranpose benchmarks in Osprey
#   make -C samples/CApi bench-cranpose-blood  # Cranpose benchmarks in Blood
#   make -C samples/CApi bench CARGO_FLAGS="--release --no-default-features --features type-tables,areas" PROFILE=release
#                                  # the cost of the calls from C (call_overhead.c)
#   make -C samples/CApi bench-build CARGO_FLAGS="..." PROFILE=release
#                                  # builds it without running it: $(CARGO_TARGET_DIR)/capi/call_overhead
#                                  # (the performance gate, scripts/perf/gate.py --only capi)
#
# The library is built with cargo first. CARGO_FLAGS go to that build: `--no-default-features
# --features type-tables,areas` builds the library without the desktop platform (no renderer) and
# with the tables of types the tests and the benchmark look classes up in, and every area of the ABI
# (docs/c-abi.md, section 17), which the C tests call; `--no-default-features
# --features desktop` builds it by use (docs/c-abi.md, section 16), for the samples, which
# register their classes.
# CC, CFLAGS, CARGO_TARGET_DIR and PROFILE (the cargo profile directory, `debug` by default) are
# taken from the environment.

CARGO ?= cargo
CARGO_FLAGS ?=
ROOT := $(abspath ../..)
TARGET_DIR := $(if $(CARGO_TARGET_DIR),$(CARGO_TARGET_DIR),$(ROOT)/target)
PROFILE ?= debug
LIBDIR := $(TARGET_DIR)/$(PROFILE)
OUT := $(TARGET_DIR)/capi
INCLUDE := $(ROOT)/src/FerroUI.CApi/include
CFLAGS ?= -std=c11 -O1 -g
CXXFLAGS ?= -std=c++17 -O1 -g
GO ?= go
DART ?= dart
DOTNET ?= dotnet
PYTHON ?= python3
SWIFT ?= swift
SWIFTC ?= swiftc
ZIG ?= zig
LAKE ?= lake
BLOOD ?= blood
LUAJIT ?= luajit
OSPREY ?= osprey
LIBRARY_FILE := $(LIBDIR)/$(if $(filter Darwin,$(shell uname -s)),libferroui_capi.dylib,libferroui_capi.so)
GO_ENV = CGO_ENABLED=1 CGO_CFLAGS="-I$(INCLUDE)" CGO_LDFLAGS="-L$(LIBDIR) -lferroui_capi -Wl,-rpath,$(LIBDIR) -lpthread"
WARNINGS := -Wall -Wextra -Werror
LIBS := -L$(LIBDIR) -lferroui_capi -Wl,-rpath,$(LIBDIR) -lpthread -lm


.PHONY: all library test-capture test-capture-window test-headless test-headless-c test-headless-cpp test-headless-python test-headless-blood run run-compiled run-gauge run-pixels run-knob run-gauge-blood run-pixels-blood run-knob-blood run-crimson-pulse-blood run-cpp run-go run-dart run-csharp run-python run-swift run-zig run-lean4 run-blood test test-cpp test-go test-dart test-csharp test-csharp-hosted test-python test-swift test-zig test-lean4 test-blood test-seven-guis-lean4 test-seven-guis-blood test-crimson-pulse-blood test-trimmed-cpp test-trimmed-python test-trimmed-swift test-trimmed-dart test-trimmed-csharp test-trimmed-zig test-trimmed-go test-trimmed-lean4 test-trimmed-blood bench bench-build bench-cpp bench-csharp bench-csharp-build bench-lean4 bench-blood bench-cranpose-c bench-cranpose-cpp bench-cranpose-zig bench-cranpose-swift bench-cranpose-csharp bench-cranpose-go bench-cranpose-dart bench-cranpose-python bench-cranpose-lua bench-cranpose-lean4 bench-cranpose-osprey bench-cranpose-blood clean

all: $(OUT)/hello_world $(OUT)/gauge $(OUT)/pixels $(OUT)/knob $(OUT)/abi_test $(OUT)/capture_test $(OUT)/capture_window_test $(OUT)/headless_test

library:
	cd $(ROOT) && $(CARGO) build --locked -p ferroui-capi $(CARGO_FLAGS)
	@if [ "$$(uname -s)" = Darwin ] && [ -f "$(LIBRARY_FILE)" ] && command -v otool >/dev/null 2>&1; then \
		$(PYTHON) -c 'import re, subprocess, sys; out = subprocess.check_output(["otool", "-l", sys.argv[1]], text=True); bad = [int(v) for v in re.findall(r"^\s*stroff (\d+)$$", out, re.M) if int(v) % 8 != 0]; sys.exit(f"{sys.argv[1]}: misaligned LINKEDIT string table (stroff={bad})" if bad else 0)' "$(LIBRARY_FILE)"; \
	fi

$(OUT)/%: %.c gauge.h knob.h $(INCLUDE)/ferroui.h library
	mkdir -p $(OUT)
	$(CC) $(CFLAGS) $(WARNINGS) -I$(INCLUDE) $< -o $@ $(LIBS)

$(OUT)/hello_world_cpp: cpp/hello_world/main.cpp cpp/hello_world/ferroui/ferroui.hpp $(INCLUDE)/ferroui.h library
	mkdir -p $(OUT)
	$(CXX) $(CXXFLAGS) $(WARNINGS) -I$(INCLUDE) $< -o $@ $(LIBS)

$(OUT)/binding_test_cpp: cpp/binding_test/main.cpp $(ROOT)/bindings/cpp/full/ferroui.hpp $(INCLUDE)/ferroui.h library
	mkdir -p $(OUT)
	$(CXX) $(CXXFLAGS) $(WARNINGS) -I$(ROOT)/bindings/cpp/full -I$(INCLUDE) $< -o $@ $(LIBS)

$(OUT)/call_overhead_cpp: cpp/call_overhead/main.cpp $(ROOT)/bindings/cpp/full/ferroui.hpp $(INCLUDE)/ferroui.h library
	mkdir -p $(OUT)
	$(CXX) $(CXXFLAGS) $(WARNINGS) -I$(ROOT)/bindings/cpp/full -I$(INCLUDE) $< -o $@ $(LIBS)

test-capture: $(OUT)/capture_test
	rm -rf $(OUT)/captures && mkdir -p $(OUT)/captures
	FERROUI_HEADLESS=1 $(OUT)/capture_test $(OUT)/captures

# The capture of a shown window on the platform of the system (docs/c-abi.md, section 37.11): needs a display;
# runs both ferro_app_run and host-driven ferro_app_init_hosted modes (#2257), and says it skipped where there is
# no display or where the renderer cannot read its frame back.
test-capture-window: $(OUT)/capture_window_test
	rm -rf $(OUT)/window-captures $(OUT)/window-captures-hosted && mkdir -p $(OUT)/window-captures $(OUT)/window-captures-hosted
	env -u FERROUI_HEADLESS $(OUT)/capture_window_test $(OUT)/window-captures
	env -u FERROUI_HEADLESS $(OUT)/capture_window_test --hosted $(OUT)/window-captures-hosted

# The golden scene `form` of samples/CApi/goldens from three languages (docs/c-abi.md, section 37.7); a
# failed comparison writes the frame and the image of the differences to $(OUT)/headless.
$(OUT)/headless_test_cpp: cpp/headless_test/main.cpp $(ROOT)/bindings/cpp/full/ferroui.hpp $(INCLUDE)/ferroui.h library
	mkdir -p $(OUT)
	$(CXX) $(CXXFLAGS) $(WARNINGS) -I$(ROOT)/bindings/cpp/full -I$(INCLUDE) $< -o $@ $(LIBS)

test-headless: test-headless-c test-headless-cpp test-headless-python

test-headless-c: $(OUT)/headless_test
	mkdir -p $(OUT)/headless
	$(OUT)/headless_test $(CURDIR)/goldens $(OUT)/headless

test-headless-cpp: $(OUT)/headless_test_cpp
	mkdir -p $(OUT)/headless
	$(OUT)/headless_test_cpp $(CURDIR)/goldens $(OUT)/headless

test-headless-python: library
	mkdir -p $(OUT)/headless
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(PYTHON) python/headless_test.py $(CURDIR)/goldens $(OUT)/headless

run: $(OUT)/hello_world
	$(OUT)/hello_world

run-gauge: $(OUT)/gauge
	$(OUT)/gauge

run-pixels: $(OUT)/pixels
	$(OUT)/pixels

run-knob: $(OUT)/knob
	$(OUT)/knob

run-cpp: $(OUT)/hello_world_cpp
	$(OUT)/hello_world_cpp

test: $(OUT)/abi_test
	$(OUT)/abi_test

test-cpp: $(OUT)/binding_test_cpp
	$(OUT)/binding_test_cpp

bench bench-build: CFLAGS = -std=c11 -O2
bench: $(OUT)/call_overhead
	$(OUT)/call_overhead

bench-build: $(OUT)/call_overhead

run-go: library
	cd go/hello_world && $(GO_ENV) $(GO) run .

test-go: library
	cd go/binding_test && $(GO_ENV) $(GO) run .

run-dart: library
	cd dart/hello_world && $(DART) pub get && FERROUI_LIBRARY=$(LIBRARY_FILE) $(DART) run main.dart

test-dart: library
	cd dart/binding_test && $(DART) pub get && FERROUI_LIBRARY=$(LIBRARY_FILE) $(DART) run main.dart

run-csharp: library
	cd csharp/hello_world && FERROUI_LIBRARY=$(LIBRARY_FILE) $(DOTNET) run

test-csharp: library
	cd csharp/binding_test && FERROUI_LIBRARY=$(LIBRARY_FILE) $(DOTNET) run

test-csharp-hosted: library
	cd csharp/hosted_sample && FERROUI_LIBRARY=$(LIBRARY_FILE) $(DOTNET) run

bench-csharp-build: library
	mkdir -p $(OUT)/csharp_call_overhead
	$(DOTNET) build csharp/call_overhead/call_overhead.csproj -c Release -o $(OUT)/csharp_call_overhead

bench-csharp: bench-csharp-build
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(DOTNET) $(OUT)/csharp_call_overhead/call_overhead.dll

run-python: library
	cd python/hello_world && FERROUI_LIBRARY=$(LIBRARY_FILE) $(PYTHON) main.py

test-python: library
	cd python/binding_test && FERROUI_LIBRARY=$(LIBRARY_FILE) $(PYTHON) main.py

run-swift: library
	cd swift/hello_world && FERROUI_LIBRARY=$(LIBRARY_FILE) $(SWIFT) run

# The binding test compiles the full bindings (bindings/swift/full), which are outside its folder: a
# Swift package cannot take sources from outside its root, so it is built with swiftc.
test-swift: library
	mkdir -p $(OUT)
	$(SWIFTC) swift/binding_test/main.swift $(ROOT)/bindings/swift/full/FerroUI.swift -o $(OUT)/swift_binding_test
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/swift_binding_test

run-zig: library
	cd zig/hello_world && $(ZIG) build run -Dlib=$(LIBDIR)

test-zig: library
	cd zig/binding_test && $(ZIG) build run -Dlib=$(LIBDIR)

run-lean4: library
	cd lean4/hello_world && $(LAKE) build && FERROUI_LIBRARY=$(LIBRARY_FILE) ./.lake/build/bin/hello_world

test-lean4: library
	cd lean4/binding_test && $(LAKE) build && FERROUI_LIBRARY=$(LIBRARY_FILE) ./.lake/build/bin/binding_test

test-seven-guis-lean4: library
	cd lean4/seven_guis && $(LAKE) build verify_all && ./.lake/build/bin/verify_all && $(LAKE) env leanchecker --fresh SevenGuis

bench-lean4: library
	cd lean4/call_overhead && $(LAKE) build && FERROUI_LIBRARY=$(LIBRARY_FILE) ./.lake/build/bin/call_overhead

run-blood: library
	mkdir -p $(OUT)/blood
	cd blood/hello_world && $(BLOOD) build --release -o $(OUT)/blood/hello_world
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/blood/hello_world

test-blood: library
	mkdir -p $(OUT)/blood
	cd $(ROOT) && $(BLOOD) build binding_test.main -o $(OUT)/blood/binding_test
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/blood/binding_test

test-headless-blood: library
	mkdir -p $(OUT)/blood $(OUT)/headless
	cd $(ROOT) && $(BLOOD) build headless_test.main -o $(OUT)/blood/headless_test
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/blood/headless_test $(CURDIR)/goldens $(OUT)/headless

test-seven-guis-blood: library
	mkdir -p $(OUT)/blood
	cd $(ROOT) && $(BLOOD) test seven_guis && $(BLOOD) build seven_guis.main -o $(OUT)/blood/seven_guis
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/blood/seven_guis verify_all

test-crimson-pulse-blood:
	mkdir -p $(OUT)/blood
	cd $(ROOT) && $(BLOOD) test crimson_pulse && $(BLOOD) build crimson_pulse.main -o $(OUT)/blood/crimson_pulse
	$(OUT)/blood/crimson_pulse verify

run-crimson-pulse-blood: library
	mkdir -p $(OUT)/blood
	cd $(ROOT) && $(BLOOD) build crimson_pulse.main -o $(OUT)/blood/crimson_pulse
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/blood/crimson_pulse

run-gauge-blood: library
	mkdir -p $(OUT)/blood
	cd $(ROOT) && $(BLOOD) build gauge.main -o $(OUT)/blood/gauge
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/blood/gauge

run-pixels-blood: library
	mkdir -p $(OUT)/blood
	cd $(ROOT) && $(BLOOD) build pixels.main -o $(OUT)/blood/pixels
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/blood/pixels

run-knob-blood: library
	mkdir -p $(OUT)/blood
	cd $(ROOT) && $(BLOOD) build knob.main -o $(OUT)/blood/knob
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/blood/knob

bench-blood: library
	mkdir -p $(OUT)/blood
	cd $(ROOT) && $(BLOOD) build call_overhead.main --release -o $(OUT)/blood/call_overhead
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/blood/call_overhead

bench-cranpose-c: library
	mkdir -p $(OUT)
	$(CC) -std=c11 -O3 $(WARNINGS) -I$(INCLUDE) -Icranpose_bench cranpose_bench/main.c -o $(OUT)/cranpose_c $(LIBS)
	$(OUT)/cranpose_c

bench-cranpose-cpp: library
	mkdir -p $(OUT)
	$(CXX) -std=c++17 -O3 $(WARNINGS) -I$(ROOT)/bindings/cpp/full -I$(INCLUDE) -Icranpose_bench cpp/cranpose_bench/main.cpp -o $(OUT)/cranpose_cpp $(LIBS)
	$(OUT)/cranpose_cpp

bench-cranpose-zig: library
	cd zig/cranpose_bench && $(ZIG) build -Doptimize=ReleaseFast -Dlib=$(LIBDIR)
	FERROUI_LIBRARY=$(LIBRARY_FILE) zig/cranpose_bench/zig-out/bin/cranpose_zig

bench-cranpose-swift: library
	mkdir -p $(OUT)
	$(SWIFTC) -O -whole-module-optimization swift/cranpose_bench/main.swift $(ROOT)/bindings/swift/full/FerroUI.swift -o $(OUT)/cranpose_swift
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/cranpose_swift

bench-cranpose-csharp: library
	mkdir -p $(OUT)/csharp_cranpose
	$(DOTNET) build csharp/cranpose_bench/cranpose_bench.csproj -c Release -o $(OUT)/csharp_cranpose
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(DOTNET) $(OUT)/csharp_cranpose/cranpose_bench.dll

bench-cranpose-go: library
	mkdir -p $(OUT)
	cd go/cranpose_bench && $(GO_ENV) $(GO) build -o $(OUT)/cranpose_go .
	$(OUT)/cranpose_go

bench-cranpose-dart: library
	mkdir -p $(OUT)
	cd dart/cranpose_bench && $(DART) pub get && $(DART) compile exe main.dart -o $(OUT)/cranpose_dart
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/cranpose_dart

bench-cranpose-python: library
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(PYTHON) python/cranpose_bench/main.py

bench-cranpose-lua: library
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(LUAJIT) lua/cranpose_bench/main.lua

bench-cranpose-lean4: library
	cd lean4/cranpose_bench && $(LAKE) build cranpose_bench && FERROUI_LIBRARY=$(LIBRARY_FILE) ./.lake/build/bin/cranpose_bench

bench-cranpose-osprey: library
	mkdir -p $(OUT)
	cd osprey-bindings/cranpose_bench && LIBRARY_PATH=$(LIBDIR) $(OSPREY) build . --memory=arc --quiet -o $(OUT)/cranpose_osprey
	DYLD_LIBRARY_PATH=$(LIBDIR) LD_LIBRARY_PATH=$(LIBDIR) $(OUT)/cranpose_osprey

bench-cranpose-blood: library
	mkdir -p $(OUT)/blood
	cd $(ROOT) && $(BLOOD) test cranpose_bench && $(BLOOD) build cranpose_bench.main --release -o $(OUT)/blood/cranpose_bench
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/blood/cranpose_bench

# Trimmed-library tests (#2105): verify bindings load cleanly against a core-only trimmed library
# (without optional areas or generated area crates) and report FERRO_NOT_SUPPORTED naming
# ferroui.json for absent symbols.
$(OUT)/binding_test_cpp_trimmed: cpp/binding_test/main.cpp $(ROOT)/bindings/cpp/full/ferroui.hpp $(INCLUDE)/ferroui.h library
	mkdir -p $(OUT)
	$(CXX) $(CXXFLAGS) $(WARNINGS) -DFERROUI_TRIMMED -I$(ROOT)/bindings/cpp/full -I$(INCLUDE) $< -o $@ $(LIBS)

test-trimmed-cpp: $(OUT)/binding_test_cpp_trimmed
	FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/binding_test_cpp_trimmed

test-trimmed-python: library
	cd python/binding_test && FERROUI_TRIMMED=1 FERROUI_LIBRARY=$(LIBRARY_FILE) $(PYTHON) main.py

test-trimmed-swift: library
	mkdir -p $(OUT)
	$(SWIFTC) swift/binding_test/main.swift $(ROOT)/bindings/swift/full/FerroUI.swift -o $(OUT)/swift_binding_test
	FERROUI_TRIMMED=1 FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/swift_binding_test

test-trimmed-dart: library
	cd dart/binding_test && $(DART) pub get && FERROUI_TRIMMED=1 FERROUI_LIBRARY=$(LIBRARY_FILE) $(DART) run main.dart

test-trimmed-csharp: library
	cd csharp/binding_test && FERROUI_TRIMMED=1 FERROUI_LIBRARY=$(LIBRARY_FILE) $(DOTNET) run $(DOTNET_FLAGS)

test-trimmed-zig: library
	cd zig/binding_test && FERROUI_LIBRARY=$(LIBRARY_FILE) $(ZIG) build run -Dtrimmed=true -Dlib=$(LIBDIR)

test-trimmed-go: library
	cd go/binding_test && FERROUI_TRIMMED=1 FERROUI_LIBRARY=$(LIBRARY_FILE) $(GO_ENV) $(GO) run .

test-trimmed-lean4: library
	cd lean4/binding_test && $(LAKE) build && FERROUI_TRIMMED=1 FERROUI_LIBRARY=$(LIBRARY_FILE) ./.lake/build/bin/binding_test

test-trimmed-blood: library
	mkdir -p $(OUT)/blood
	cd $(ROOT) && $(BLOOD) build binding_test.main -o $(OUT)/blood/binding_test
	FERROUI_TRIMMED=1 FERROUI_LIBRARY=$(LIBRARY_FILE) $(OUT)/blood/binding_test

bench-cpp: CXXFLAGS = -std=c++17 -O2
bench-cpp: $(OUT)/call_overhead_cpp
	$(OUT)/call_overhead_cpp

clean:
	rm -rf $(OUT)

# Compiled markup (docs/c-abi.md, section 31): the library of compiled.ferroui.json, with the
# documents of its manifest compiled into it, built by scripts/capi/app_library.py (macOS).
COMPILED_LIBRARY := $(OUT)/compiled-library

$(COMPILED_LIBRARY)/libferroui_capi.dylib: compiled.ferroui.json compiled/Main.xaml
	mkdir -p $(OUT)
	cd $(ROOT) && $(PYTHON) scripts/capi/app_library.py samples/CApi/compiled.ferroui.json --out $(COMPILED_LIBRARY) --build

$(OUT)/compiled: compiled.c $(INCLUDE)/ferroui.h $(INCLUDE)/ferroui_helpers.h $(COMPILED_LIBRARY)/libferroui_capi.dylib
	$(CC) $(CFLAGS) $(WARNINGS) -I$(INCLUDE) -I$(COMPILED_LIBRARY) $< -o $@ -L$(COMPILED_LIBRARY) -lferroui_capi -Wl,-rpath,$(COMPILED_LIBRARY)

run-compiled: $(OUT)/compiled
	$(OUT)/compiled

