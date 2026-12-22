#!/bin/sh
# ahead.sh <folder of the program> <folder> <folder together>: the assemblies of the packages compiled ahead with $CROSSGEN, each for itself and together
set -e
from=$1; framework=$(dirname "$(dotnet --list-runtimes | sed -n 's/^Microsoft.NETCore.App \(11[^ ]*\) \[\(.*\)\]$/\2\/\1\/x/p' | tail -1)")
os=$(uname -s | sed 's/Darwin/osx/;s/Linux/linux/'); arch=$(uname -m | sed 's/aarch64/arm64/;s/x86_64/x64/')
cp -R "$from" "$2"; cp -R "$from" "$3"
ours=$(cd "$from" && ls Avalonia*.dll FerroUI.Avalonia.dll FerroUI.Avalonia.[A-Z]*.dll 2>/dev/null | grep -v Budgets | sort -u)
set -- "$2" "$3"
for one in $ours; do
    "$CROSSGEN" "$from/$one" -o "$1/$one" -r "$framework/*.dll" -r "$from/*.dll" --targetos "$os" --targetarch "$arch" -O > "$1/$one.log" || { tail -3 "$1/$one.log"; exit 1; }
done
# Together: each may have code of the others in it, so they are only good for each other.
bubble=""; for one in $ours; do bubble="$bubble --inputbubbleref $from/$one"; done
for one in $ours; do
    "$CROSSGEN" "$from/$one" -o "$2/$one" -r "$framework/*.dll" -r "$from/*.dll" --targetos "$os" --targetarch "$arch" -O --inputbubble $bubble > "$2/$one.log" || { tail -3 "$2/$one.log"; exit 1; }
done
