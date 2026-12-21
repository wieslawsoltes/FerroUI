# Development environment

What a machine needs to build, test and validate FerroUI on macOS, Linux, Windows and the Windows
Subsystem for Linux (WSL 2), how to check that rendering runs on the GPU there, and how to run the
checks of a change on another machine. The policy these serve is in `CONTRIBUTING.md` ("Validate
locally, then use CI once") and `docs/ci.md`; what a user of the published crates needs is in
`docs/release.md` (section 6.1), and running the performance gates without the network on virtual
machines in section 8.4.1 there.

| | macOS | Linux | Windows | WSL 2 |
|---|---|---|---|---|
| Rust (rustup) | stable, 1.99.1 | stable, 1.99.1 | stable MSVC, 1.99.1 | stable, 1.99.1 |
| C/C++ toolchain | Xcode | `build-essential`, clang | Visual Studio Build Tools, LLVM | `build-essential`, clang |
| GPU for the tests | Metal | Mesa or the vendor driver | Direct3D 12, Vulkan, OpenGL | Mesa d3d12 (OpenGL), Mesa Dozen (Vulkan) |
| Lean 4 (elan) | `formal/lean-toolchain` | same | same | same |
| .NET SDK (the .NET bindings) | `global.json` | same | same | same |

## 1. Every platform

- **Git.** Clone the repository, then the submodule the Cargo workspace needs to resolve:
  `git submodule update --init third_party/ProGPU`. The other submodules are needed by the .NET
  bindings and the comparison benchmarks only (`git submodule update --init` takes all).
- **Rust.** Install rustup and the stable toolchain. Several CI jobs pin `1.99.1`
  (`.github/workflows/ci.yml`): install it too (`rustup toolchain install 1.99.1`) to reproduce
  them. The workspace needs at least the `rust-version` of `Cargo.toml`.
- **Python 3.10 or later** for the scripts under `scripts/` and `formal/tools/`.
- **Lean 4.** Install elan; the toolchain of `formal/lean-toolchain` is installed by elan the first
  time `lake` runs in `formal/`. The project has no packages of others: `cd formal && lake build`
  needs no network once the toolchain is there. The tests `lean_formal_tests` of `ferroui-base`
  call the oracle this builds, so build it before running them on a new machine.
- **.NET SDK** at the version of `global.json` (with its roll-forward), for the .NET bindings only.
- **One target directory for each worktree.** Worktrees that share `CARGO_TARGET_DIR` can reuse
  each other's artifacts; give each its own when several are built on one machine.

### Skia

`ferroui-skia` builds through `skia-bindings` (`external/rust-skia-bindings`), whose build script
downloads a prebuilt Skia for the target and feature set, or builds Skia from source when there is
none: a large download and a long build. Before building or testing a package, check whether it
pulls Skia, and stop where it does or where the check itself fails:

```sh
cargo tree --offline --locked -p <package> -i skia-bindings
```

The command fails with "did not match any packages" for a package without Skia; any other failure
is a reason to stop, not to go on. Offline builds of the Skia packages take the archive of the
target through `SKIA_BINARIES_URL` (`docs/release.md`, section 8.4.1).

## 2. macOS

- Xcode, or the command line tools (`xcode-select --install`): the native platform compiles
  Objective-C++ and the Metal shader libraries.
- The GPU tests of the Vello backend run on Metal:
  `FERROUI_VELLO_REQUIRE_GPU=1 cargo test -p ferroui-vello --features gpu,hybrid --lib gpu::`
  (with the variable set, a missing adapter fails the tests instead of skipping them).

## 3. Linux

The packages of the Linux jobs of CI, with the names of Ubuntu 22.04 (24.04 names a few of them
`libasound2t64` and `libgtk-3-0t64`):

```sh
sudo apt-get install -y --no-install-recommends \
  build-essential clang cmake ninja-build pkg-config libssl-dev git curl unzip ca-certificates \
  fonts-dejavu-core fonts-noto-cjk fonts-noto-color-emoji \
  libfontconfig1-dev libfreetype6-dev libicu-dev \
  libx11-dev libx11-xcb-dev libxcursor-dev libxext-dev libxfixes-dev libxi-dev libxkbcommon-dev libxrandr-dev libxtst-dev \
  libwayland-dev libegl1-mesa-dev libgl1-mesa-dev libgles-dev libgbm1 libdrm2 \
  libvulkan-dev libvulkan1 mesa-vulkan-drivers vulkan-tools mesa-utils \
  libglib2.0-dev libgtk-3-dev libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev libpipewire-0.3-dev \
  libasound2-dev libnss3 xvfb
```

Check the GPU with `glxinfo -B` (OpenGL) and `vulkaninfo --summary` (Vulkan). Without a display,
run windows under `xvfb-run`. Mesa's lavapipe (`llvmpipe`) is a CPU device: a test that reports it
did not run on the GPU.

## 4. Windows

- **Visual Studio Build Tools** (2022 or later) with "Desktop development with C++": MSVC and the
  Windows SDK. Install Rust with the MSVC toolchain (`stable-x86_64-pc-windows-msvc`).
- **LLVM** for the bindings generated with libclang (ANGLE). Where the MSVC standard library is newer
  than the clang it expects, CI sets `BINDGEN_EXTRA_CLANG_ARGS` and `CXXFLAGS` to
  `-D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH` (see the Windows job of `ci.yml`).
- **Git.** `git config core.longpaths true`. `.gitattributes` keeps Rust sources and JSON at LF in
  every checkout; other text files are checked out with CRLF where `core.autocrlf` is on, so a
  test that reads a text file of the repository accepts both line endings.
- **Over ssh.** The rustup launcher in `%USERPROFILE%\.cargo\bin` can refuse to start in a session
  of the ssh service ("the system cannot execute the specified program"). Call the toolchain
  directly, with its `bin` first on `PATH`
  (`%USERPROFILE%\.rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\cargo.exe`), or use
  `rustup run stable cargo`. The shell of the ssh service is PowerShell: send longer commands as a
  `.ps1` file and run it with `powershell -NoProfile -ExecutionPolicy Bypass -File <file>`.

## 5. WSL 2

The Linux packages of section 3, and Rust, elan and the .NET SDK in the home directory of the
user (`dotnet-install.sh --version <the version of global.json>`). Where `sudo` asks for a
password, system packages are installed from Windows with `wsl.exe -u root`. A command started
with `wsl.exe -e bash` reads no profile: source `~/.profile` in scripts.

### The GPU in WSL

WSL gives Linux the GPU through Direct3D 12 (`/dev/dxg`, the libraries in `/usr/lib/wsl/lib`), and
WSLg gives it a display (`DISPLAY=:0`, `WAYLAND_DISPLAY`).

- **OpenGL** runs on Mesa's d3d12 driver: `glxinfo -B` shows `D3D12 (<the GPU>)`.
- **Vulkan** runs on Mesa's Dozen driver (Vulkan over Direct3D 12), which the Mesa packages of
  Ubuntu 22.04 do not build. Build it from a Mesa release (25.0 was used) into a prefix of its own:

  ```sh
  sudo apt-get install -y python3-venv bison flex glslang-tools libdrm-dev libexpat1-dev libzstd-dev zlib1g-dev \
    libelf-dev libxshmfence-dev libxxf86vm-dev libxrandr-dev libx11-xcb-dev \
    libxcb-dri2-0-dev libxcb-dri3-dev libxcb-present-dev libxcb-randr0-dev libxcb-shm0-dev libxcb-sync-dev libxcb-xfixes0-dev
  python3 -m venv venv && . venv/bin/activate && pip install meson ninja mako pyyaml packaging
  meson setup build --prefix="$HOME/.local/mesa-dzn" --buildtype=release \
    -Dvulkan-drivers=microsoft-experimental -Dgallium-drivers= -Dplatforms=x11 -Dllvm=disabled \
    -Dglx=disabled -Degl=disabled -Dgbm=disabled -Dopengl=false -Dgles1=disabled -Dgles2=disabled \
    -Dvideo-codecs= -Dshared-glapi=disabled
  ninja -C build install
  sudo cp "$HOME/.local/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json" /usr/share/vulkan/icd.d/
  ```

- **Dozen alone.** The other Vulkan drivers of Mesa find no device in WSL, and with one of them
  loaded beside Dozen the Vulkan loader crashed. In `~/.profile`:

  ```sh
  export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/dzn_icd.x86_64.json
  export VK_DRIVER_FILES=$VK_ICD_FILENAMES
  export WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER=1
  ```

  Dozen says it is not a conformant implementation and lacks two capabilities of the full WebGPU
  feature set (a full range of 32-bit indices, view formats of surfaces), so `wgpu` leaves it out by
  default. With `WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER` set, the Vello backend lets `wgpu` take
  it and does not ask for that feature set (`gpu/vello_wgpu_device.rs`, `instance_flags`); without
  the variable nothing changes.

- **Check.** `vulkaninfo --summary` shows `Microsoft Direct3D12 (<the GPU>)` with the driver
  `Dozen`, and the GPU tests of the Vello backend run on it, both GPU modes against their CPU
  references:

  ```sh
  FERROUI_VELLO_REQUIRE_GPU=1 cargo test -p ferroui-vello --features gpu,hybrid --lib gpu:: -- --nocapture
  ```

  The test `a_graphics_device_is_present_when_demanded` prints the adapter it used.

## 6. Checks on another machine

- **A branch that is not pushed** goes over as a bundle of the commits the machine lacks:
  `git bundle create <file> <base>..<branch>` here, then there
  `git fetch <file> <branch>` and `git checkout -f -B <branch> FETCH_HEAD` (a fetch into the branch
  that is checked out is refused).
- **Submodules without the network**: point the submodule at a clone on that machine,
  `git config submodule.third_party/ProGPU.url <path of the clone>`, then
  `git -c protocol.file.allow=always submodule update --init third_party/ProGPU`.
- **Logs to files.** A command run remotely whose output is piped through `tail` shows nothing until
  it ends: write each step's output to a file and read the file.
- Virtual machines for the performance gates: `docs/release.md`, section 8.4.1.

## 7. Before pushing

What `CONTRIBUTING.md` asks to validate locally, as commands. Run what the change touches; check
Skia first (section 1).

```sh
cargo test -p ferroui-base --lib --features language-binding
cargo test -p ferroui-controls --lib
cargo test -p ferroui-markup-xaml-tests
FERROUI_STYLE_SEEDS=1..400 cargo test -p ferroui-base --lib --features language-binding styling::differential_tests
(cd formal && python3 tools/verify.py)
python3 scripts/conventions/upstream-name.py
python3 scripts/conventions/private-references.py
python3 scripts/android/convert-thread-locals.py --check
python3 scripts/capi/coverage_gate.py
python3 scripts/perf/style-engine.py --markdown      # the style engine, both engines case by case
```

Warnings are gated against the lists in `docs/warnings/` (`CONTRIBUTING.md`, "No compiler
warnings"), and the frame-time gates are run as `docs/release.md` describes.
