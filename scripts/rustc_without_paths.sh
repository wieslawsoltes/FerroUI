#!/bin/sh
# Calls rustc so that nothing it compiles has a path of this machine in it: the wrapper of rustc of scripts/native_build.py.
#
# A panic tells the place in the source it came from, and a generic function of another crate has the whole path of that: the folder of the
# build, of the registry of Cargo and the name of the user in it. `--remap-path-prefix` writes them from the root of the repository and of the
# registry on. It is given here and not as a flag of Cargo (RUSTFLAGS), as a build script is run again when those change, and the one of
# skia-bindings builds Skia. Cargo does not know what a wrapper adds, and compiles nothing again for it: a crate that is there keeps its paths.
#
#   FERROUI_PATHS    what is replaced, a <from>=<to> a line; of two that fit rustc takes the last
rustc=$1
shift
name=
for one in "$@"; do
  [ "$name" = next ] && name=$one && break
  [ "$one" = --crate-name ] && name=next
done
# A question to the compiler, and a build script, which reads the files it was given.
case $name in "" | next | ___ | build_script_*) exec "$rustc" "$@" ;; esac
set -f
IFS='
'
for one in $FERROUI_PATHS; do
  set -- "$@" "--remap-path-prefix=$one"
done
exec "$rustc" "$@"
