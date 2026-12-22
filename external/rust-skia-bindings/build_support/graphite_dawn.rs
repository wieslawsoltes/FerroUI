//! FerroUI Graphite Dawn (WebGPU) build configuration and idempotent source patching.
//!
//! Keeps Dawn-specific GN arguments, native/Emscripten source patches, and symbol
//! isolation checks isolated from upstream `skia-bindings` files so default builds
//! (without the `dawn` Cargo feature) remain completely untouched.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::build_support::{
    cargo,
    features::feature,
    platform::prelude::*,
    skia::{self, BuildConfiguration},
};

const PATCH_WINDOWS_MD: (&str, &str) = (
    "dawn-windows-md.patch",
    include_str!("../patches/dawn-windows-md.patch"),
);
const PATCH_IOS_FRAMEWORKS: (&str, &str) = (
    "dawn-ios-frameworks.patch",
    include_str!("../patches/dawn-ios-frameworks.patch"),
);
const PATCH_LINUX_WAYLAND_GL: (&str, &str) = (
    "dawn-linux-wayland-gl.patch",
    include_str!("../patches/dawn-linux-wayland-gl.patch"),
);
const PATCH_EMSCRIPTEN_PORT: (&str, &str) = (
    "dawn-emscripten-port.patch",
    include_str!("../patches/dawn-emscripten-port.patch"),
);
const PATCH_SYMBOL_PREFIX: (&str, &str) = (
    "dawn-symbol-prefix.patch",
    include_str!("../patches/dawn-symbol-prefix.patch"),
);

const SKIA_DAWN_PATCHES: &[(&str, &str)] = &[
    PATCH_WINDOWS_MD,
    PATCH_IOS_FRAMEWORKS,
    PATCH_LINUX_WAYLAND_GL,
    PATCH_EMSCRIPTEN_PORT,
];

/// Appends Dawn-specific GN arguments when the `dawn` feature is enabled.
pub fn configure_gn_args(build: &BuildConfiguration, builder: &mut GnArgsBuilder) {
    if !build.features[feature::DAWN] {
        return;
    }

    builder
        .arg("skia_use_dawn", yes())
        .arg("skia_use_webgpu", yes_if(build.target.is_emscripten()));

    if build.target.is_windows() {
        builder
            .arg("dawn_enable_d3d12", yes())
            .arg("dawn_enable_d3d11", yes())
            .arg("dawn_enable_vulkan", yes())
            .arg("dawn_msvc_crt_static", yes_if(cargo::target_crt_static()))
            .arg("dawn_use_built_dxc", no());
    } else if build.target.is_emscripten() {
        let port = skia::env::dawn_emscripten_port();
        builder.arg("dawn_emscripten_port", quote(&port));
    } else if build.target.system == "linux" {
        builder
            .arg("dawn_enable_vulkan", yes())
            .arg("dawn_enable_opengles", yes())
            .arg(
                "dawn_enable_desktop_gl",
                yes_if(skia::env::dawn_enable_desktop_gl()),
            )
            .arg("dawn_use_x11", yes())
            .arg("dawn_use_wayland", yes());
    } else if build.target.system == "android" {
        builder
            .arg("dawn_enable_vulkan", yes())
            .arg("dawn_enable_opengles", yes());
    } else if build.target.system == "darwin" || build.target.system == "ios" {
        builder.arg("dawn_enable_metal", yes());
    }
}

/// Applies the pinned FerroUI Dawn patches to Skia (and, on native targets, the
/// `skdawn_wgpu*` symbol-isolation patch to `third_party/externals/dawn`).
pub fn apply_patches(skia_source_dir: &Path, is_emscripten: bool) -> io::Result<()> {
    apply_skia_patches(skia_source_dir)?;
    if !is_emscripten {
        let dawn_dir = skia_source_dir.join("third_party/externals/dawn");
        if dawn_dir.is_dir() {
            apply_dawn_symbol_prefix(&dawn_dir)?;
        } else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "Native Dawn checkout not found at '{}'; run `python3 scripts/release/sync_dawn_deps.py --skia-dir <skia>` first",
                    dawn_dir.display()
                ),
            ));
        }
    }
    Ok(())
}

/// Applies the four Skia m153 Dawn patches idempotently in order.
pub fn apply_skia_patches(skia_source_dir: &Path) -> io::Result<()> {
    // Check if the final state of every file touched by the patch stack is already applied.
    // Because patches 1..4 modify `third_party/dawn/*` sequentially, applying each patch
    // strictly in order works when starting from stock m153; when re-running on an already
    // fully patched tree, skip if the final patch's markers are already present across
    // the patched files.
    if is_skia_dawn_fully_patched(skia_source_dir)? {
        return Ok(());
    }

    for (name, content) in SKIA_DAWN_PATCHES {
        apply_unified_patch(skia_source_dir, name, content)?;
    }
    Ok(())
}

/// Applies the Dawn `skdawn_wgpu*` generator symbol-isolation patch idempotently.
pub fn apply_dawn_symbol_prefix(dawn_dir: &Path) -> io::Result<()> {
    apply_unified_patch(dawn_dir, PATCH_SYMBOL_PREFIX.0, PATCH_SYMBOL_PREFIX.1)
}

/// Returns the include directories required by `cc` when compiling `src/graphite_dawn.cpp`
/// on native (non-Emscripten) targets.
pub fn native_cc_include_dirs(skia_source_dir: &Path, output_directory: &Path) -> Vec<PathBuf> {
    vec![
        output_directory.join("gen/third_party/dawn/include"),
        skia_source_dir.join("third_party/externals/dawn/include"),
        skia_source_dir.join("third_party/externals/dawn"),
    ]
}

fn is_skia_dawn_fully_patched(skia_source_dir: &Path) -> io::Result<bool> {
    let args_gni = fs::read_to_string(skia_source_dir.join("third_party/dawn/args.gni"))?;
    let build_gn = fs::read_to_string(skia_source_dir.join("third_party/dawn/BUILD.gn"))?;
    let build_dawn = fs::read_to_string(skia_source_dir.join("third_party/dawn/build_dawn.py"))?;
    let cmake_utils = fs::read_to_string(skia_source_dir.join("third_party/dawn/cmake_utils.py"))?;
    let dawn_buffer =
        fs::read_to_string(skia_source_dir.join("src/gpu/graphite/dawn/DawnBuffer.cpp"))?;

    Ok(args_gni.contains("dawn_emscripten_port")
        && args_gni.contains("dawn_msvc_crt_static")
        && args_gni.contains("dawn_use_wayland")
        && build_gn.contains("config(\"dawn_emscripten_config\")")
        && build_gn.contains("--ios_min_target=")
        && build_dawn.contains("-DDAWN_USE_WAYLAND=")
        && build_dawn.contains("-DDAWN_USE_BUILT_DXC=")
        && cmake_utils.contains("MultiThreadedDLL")
        && cmake_utils.contains("def optional_get")
        && !dawn_buffer.contains("WGPUBufferMapAsyncStatus"))
}

#[derive(Debug)]
struct FilePatch {
    rel_path: String,
    hunks: Vec<Hunk>,
}

#[derive(Debug)]
struct Hunk {
    old_block: String,
    new_block: String,
}

fn parse_unified_patch(patch_name: &str, patch_text: &str) -> io::Result<Vec<FilePatch>> {
    let lines: Vec<&str> = patch_text.lines().collect();
    let mut i = 0;
    let mut file_patches = Vec::new();

    while i < lines.len() {
        if !lines[i].starts_with("diff --git ") {
            i += 1;
            continue;
        }
        i += 1;
        while i < lines.len() && !lines[i].starts_with("--- ") {
            i += 1;
        }
        if i + 1 >= lines.len() || !lines[i + 1].starts_with("+++ ") {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Malformed file header in patch {patch_name}"),
            ));
        }
        let target_line = lines[i + 1];
        let rel_path = target_line
            .strip_prefix("+++ b/")
            .or_else(|| target_line.strip_prefix("+++ "))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("Malformed +++ path in patch {patch_name}: {target_line}"),
                )
            })?
            .to_string();
        i += 2;

        let mut hunks = Vec::new();
        while i < lines.len() && !lines[i].starts_with("diff --git ") {
            if !lines[i].starts_with("@@ ") {
                i += 1;
                continue;
            }
            i += 1;
            let mut old_lines = Vec::new();
            let mut new_lines = Vec::new();
            while i < lines.len()
                && !lines[i].starts_with("@@ ")
                && !lines[i].starts_with("diff --git ")
            {
                let line = lines[i];
                if let Some(rest) = line.strip_prefix('-') {
                    old_lines.push(rest);
                } else if let Some(rest) = line.strip_prefix('+') {
                    new_lines.push(rest);
                } else if let Some(rest) = line.strip_prefix(' ') {
                    old_lines.push(rest);
                    new_lines.push(rest);
                } else if line.is_empty() {
                    old_lines.push("");
                    new_lines.push("");
                } else if line.starts_with("\\ No newline at end of file") {
                    // Ignored metadata marker.
                } else {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("Unexpected diff line in {patch_name} ({rel_path}): {line}"),
                    ));
                }
                i += 1;
            }
            hunks.push(Hunk {
                old_block: old_lines.join("\n"),
                new_block: new_lines.join("\n"),
            });
        }

        if hunks.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Patch {patch_name} has no hunks for {rel_path}"),
            ));
        }
        file_patches.push(FilePatch { rel_path, hunks });
    }

    if file_patches.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Patch {patch_name} contained no file diffs"),
        ));
    }
    Ok(file_patches)
}

fn apply_unified_patch(root: &Path, patch_name: &str, patch_text: &str) -> io::Result<()> {
    let file_patches = parse_unified_patch(patch_name, patch_text)?;

    for fp in &file_patches {
        let path = root.join(&fp.rel_path);
        let original = fs::read_to_string(&path).map_err(|err| {
            io::Error::new(
                err.kind(),
                format!(
                    "Failed to read '{}' while applying {patch_name}: {err}",
                    path.display()
                ),
            )
        })?;
        let has_crlf = original.contains("\r\n");
        let normalized = if has_crlf {
            original.replace("\r\n", "\n")
        } else {
            original
        };

        let already_patched = fp.hunks.iter().all(|h| {
            normalized.contains(&h.new_block)
                && (h.old_block == h.new_block || !normalized.contains(&h.old_block))
        });
        if already_patched {
            continue;
        }

        let mut updated = normalized;
        for (idx, hunk) in fp.hunks.iter().enumerate() {
            let matches = updated.matches(&hunk.old_block).count();
            if matches != 1 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "Patch {patch_name} hunk #{} for '{}' matched {matches} times (expected 1); review the pinned Skia/Dawn revision",
                        idx + 1,
                        fp.rel_path
                    ),
                ));
            }
            updated = updated.replacen(&hunk.old_block, &hunk.new_block, 1);
        }

        let output = if has_crlf {
            updated.replace('\n', "\r\n")
        } else {
            updated
        };
        fs::write(&path, output)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_support::features::Features;

    #[test]
    fn all_embedded_dawn_patches_parse_cleanly() {
        for (name, content) in SKIA_DAWN_PATCHES
            .iter()
            .chain(std::iter::once(&PATCH_SYMBOL_PREFIX))
        {
            let parsed = parse_unified_patch(name, content)
                .unwrap_or_else(|e| panic!("failed to parse {name}: {e}"));
            assert!(!parsed.is_empty(), "{name} parsed zero file patches");
            for fp in &parsed {
                assert!(
                    !fp.hunks.is_empty(),
                    "{name} has empty hunks for {}",
                    fp.rel_path
                );
            }
        }
    }

    #[test]
    fn dawn_gn_args_windows_defaults_to_md_and_no_built_dxc() {
        let target = cargo::parse_target("x86_64-pc-windows-msvc");
        let build = BuildConfiguration {
            on_windows: true,
            opt_level: None,
            skia_debug: false,
            features: Features::from([feature::GRAPHITE, feature::DAWN]),
            cc: "clang-cl".into(),
            cxx: "clang-cl".into(),
            target: target.clone(),
        };
        let mut builder = GnArgsBuilder::new(&target);
        configure_gn_args(&build, &mut builder);
        let args = builder.into_gn_args();

        assert!(args.contains(&("skia_use_dawn".into(), "true".into())));
        assert!(args.contains(&("skia_use_webgpu".into(), "false".into())));
        assert!(args.contains(&("dawn_enable_d3d12".into(), "true".into())));
        assert!(args.contains(&("dawn_enable_d3d11".into(), "true".into())));
        assert!(args.contains(&("dawn_enable_vulkan".into(), "true".into())));
        assert!(args.contains(&("dawn_use_built_dxc".into(), "false".into())));
        assert!(args.contains(&("dawn_msvc_crt_static".into(), "false".into())));
    }

    #[test]
    fn dawn_gn_args_emscripten_sets_webgpu_and_port() {
        let target = cargo::parse_target("wasm32-unknown-emscripten");
        let build = BuildConfiguration {
            on_windows: false,
            opt_level: None,
            skia_debug: false,
            features: Features::from([feature::GRAPHITE, feature::DAWN]),
            cc: "emcc".into(),
            cxx: "em++".into(),
            target: target.clone(),
        };
        let mut builder = GnArgsBuilder::new(&target);
        configure_gn_args(&build, &mut builder);
        let args = builder.into_gn_args();

        assert!(args.contains(&("skia_use_dawn".into(), "true".into())));
        assert!(args.contains(&("skia_use_webgpu".into(), "true".into())));
        assert!(args.iter().any(|(k, _)| k == "dawn_emscripten_port"));
    }

    #[test]
    fn dawn_gn_args_linux_enables_wayland_x11_vulkan_gles() {
        let target = cargo::parse_target("x86_64-unknown-linux-gnu");
        let build = BuildConfiguration {
            on_windows: false,
            opt_level: None,
            skia_debug: false,
            features: Features::from([feature::GRAPHITE, feature::DAWN]),
            cc: "clang".into(),
            cxx: "clang++".into(),
            target: target.clone(),
        };
        let mut builder = GnArgsBuilder::new(&target);
        configure_gn_args(&build, &mut builder);
        let args = builder.into_gn_args();

        assert!(args.contains(&("skia_use_dawn".into(), "true".into())));
        assert!(args.contains(&("dawn_enable_vulkan".into(), "true".into())));
        assert!(args.contains(&("dawn_enable_opengles".into(), "true".into())));
        assert!(args.contains(&("dawn_use_wayland".into(), "true".into())));
        assert!(args.contains(&("dawn_use_x11".into(), "true".into())));
    }

    #[test]
    fn dawn_feature_requires_graphite() {
        let only_dawn = Features::from([feature::DAWN]);
        assert!(only_dawn.backend_without_engine());
        assert!(only_dawn.missing_dependencies()[feature::GRAPHITE]);

        let graphite_dawn = Features::from([feature::GRAPHITE, feature::DAWN]);
        assert!(!graphite_dawn.backend_without_engine());
        assert!(graphite_dawn.missing_dependencies().is_empty());
    }

    #[test]
    fn apply_unified_patch_is_idempotent_and_rejects_mismatch() {
        let dir = std::env::temp_dir().join(format!(
            "skia_bindings_dawn_patch_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sample.txt");
        fs::write(&file, "line1\nold_line\nline3\n").unwrap();

        let patch = "\
diff --git a/sample.txt b/sample.txt
--- a/sample.txt
+++ b/sample.txt
@@ -1,3 +1,3 @@
 line1
-old_line
+new_line
 line3
";
        apply_unified_patch(&dir, "test.patch", patch).expect("first apply");
        assert_eq!(fs::read_to_string(&file).unwrap(), "line1\nnew_line\nline3\n");
        // Second apply must be a clean idempotent no-op.
        apply_unified_patch(&dir, "test.patch", patch).expect("second idempotent apply");
        assert_eq!(fs::read_to_string(&file).unwrap(), "line1\nnew_line\nline3\n");

        // Unexpected upstream drift must be rejected.
        fs::write(&file, "line1\ndrifted_line\nline3\n").unwrap();
        assert!(apply_unified_patch(&dir, "test.patch", patch).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dawn_link_libraries_respect_platform_constraints() {
        let features = Features::from([feature::GRAPHITE, feature::DAWN]);

        let mac_libs = crate::build_support::platform::macos::MacOs.link_libraries(&features);
        assert!(mac_libs.iter().any(|l| l == "framework=Metal"));
        assert!(mac_libs.iter().any(|l| l == "framework=IOSurface"));
        assert!(mac_libs.iter().any(|l| l == "framework=QuartzCore"));
        assert!(mac_libs.iter().any(|l| l == "framework=Cocoa"));
        assert!(mac_libs.iter().any(|l| l == "framework=IOKit"));

        let android_libs = crate::build_support::platform::android::link_libraries(&features);
        assert!(android_libs.contains(&"EGL"));
        assert!(android_libs.contains(&"GLESv2"));

        let linux_libs = crate::build_support::platform::linux::link_libraries(&features);
        assert!(linux_libs.iter().any(|l| l == "dl"));
        assert!(linux_libs.iter().any(|l| l == "pthread"));

        // Verify the iOS framework patch explicitly restricts Cocoa and IOKit to macOS only.
        assert!(PATCH_IOS_FRAMEWORKS.1.contains("if (is_mac)"));
        assert!(PATCH_WINDOWS_MD.1.contains("if (dawn_msvc_crt_static)"));
    }
}
