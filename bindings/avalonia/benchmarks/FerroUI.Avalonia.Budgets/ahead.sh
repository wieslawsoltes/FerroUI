#!/bin/sh
# ahead.sh <folder of a program> <folder> [names]: the program with all its assemblies compiled ahead with $CROSSGEN, as PublishReadyToRun has them.
# The assemblies with one of the names (in quotation marks: "Avalonia*.dll FerroUI*.dll") come together with each other, as the packages say of themselves
# (FerroUICompileAsOne in FerroUI.Avalonia.Deploy.targets). $MORE is given to the compiler as it is.
set -e
from=$1; to=$2; names=$3; framework=$(dirname "$(dotnet --list-runtimes | sed -n 's/^Microsoft.NETCore.App \(11[^ ]*\) \[\(.*\)\]$/\2\/\1\/x/p' | tail -1)")
os=$(uname -s | sed 's/Darwin/osx/;s/Linux/linux/'); arch=$(uname -m | sed 's/aarch64/arm64/;s/x86_64/x64/')
cp -R "$from" "$to"
together=; if [ -n "$names" ]; then together="--inputbubble --compilebubblegenerics"; for one in $(cd "$from" && ls $names); do together="$together --inputbubbleref $from/$one"; done; fi
for one in $(cd "$from" && ls *.dll); do
    "$CROSSGEN" "$from/$one" -o "$to/$one" -r "$framework/*.dll" -r "$from/*.dll" --targetos "$os" --targetarch "$arch" -O $together $MORE > "$to/$one.log" && continue
    # One that has machine code already stays as it is.
    grep -q "already compiled\|is not a managed" "$to/$one.log" || { tail -3 "$to/$one.log"; exit 1; }
    cp "$from/$one" "$to/$one"
done
