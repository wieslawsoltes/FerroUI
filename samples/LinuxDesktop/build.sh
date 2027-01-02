#!/usr/bin/env bash
# Build or run Ferro Desktop on Linux (Vulkan by default; pass --graphite for Skia Graphite over Vulkan).
set -euo pipefail

usage() {
    printf 'Usage: %s [build|run|check|test] [--graphite] [--progpu] [--progpu-rust] [Cargo arguments] [-- program arguments]\n' "$0"
}
case ${1:-build} in
    -h|--help) usage; exit 0 ;;
    build|run|check|test) action=${1:-build} ;;
    *) usage >&2; exit 2 ;;
esac
if (($# > 0)); then shift; fi
if [[ $(uname -s) != Linux ]]; then
    echo 'The Linux desktop build requires a Linux host.' >&2
    exit 1
fi

feature_list=()
cargo_args=()
passthrough=0
for arg in "$@"; do
    if ((passthrough)); then
        cargo_args+=("$arg")
        continue
    fi
    case $arg in
        --) passthrough=1; cargo_args+=("$arg") ;;
        --graphite) feature_list+=(graphite-vulkan) ;;
        --progpu) feature_list+=(progpu) ;;
        --progpu-rust) feature_list+=(progpu-rust) ;;
        *) cargo_args+=("$arg") ;;
    esac
done
features=()
if ((${#feature_list[@]} > 0)); then
    IFS=, features=(--features "${feature_list[*]}")
fi

profile=(--release)
for arg in "${cargo_args[@]}"; do
    case $arg in
        --) break ;;
        -r|--release|--profile|--profile=*) profile=(); break ;;
    esac
done

root=$(cd -- "$(dirname -- "$0")/../.." && pwd)
cd -- "$root"
exec cargo "$action" --locked -p ferro-desktop "${features[@]}" "${profile[@]}" "${cargo_args[@]}"
