#!/bin/sh
# run.sh <library of FerroUI.Avalonia> <budgets | lives | aot | micro | compare | start> [options]: counts, checks what lives, or times (README.md)
set -e
here=$(cd "$(dirname "$0")" && pwd)
library=$1; command=$2; shift 2
if [ "$command" = aot ]; then
    # What is looked up by name under the JIT may be gone in a program that is compiled ahead.
    out="$here/obj/aot"
    dotnet publish -c Release --use-current-runtime -p:Aot=true -o "$out" -v q -nologo "$here" | grep -E "error" && exit 1
    FERROUI_AVALONIA_LIBRARY="$library" exec "$out/FerroUI.Avalonia.Budgets" lives "$@"
fi
if [ "$command" = compare ]; then
    # Three turns of both, so that what else the machine does meets both, then the counts.
    out="$here/obj/compare"; rm -rf "$out"; mkdir -p "$out"
    dotnet build -c Release -v q -nologo "$here/Official" | grep -E "error" && exit 1
    dotnet build -c Release -v q -nologo "$here" | grep -E "error" && exit 1
    for turn in 1 2 3; do
        dotnet "$here/Official/bin/Release/net11.0/Official.dll" sample "$out/official.json" "$@"
        FERROUI_AVALONIA_LIBRARY="$library" dotnet "$here/bin/Release/net11.0/FerroUI.Avalonia.Budgets.dll" sample "$out/ours.json" "$@"
    done
    "$here/run.sh" "$library" budgets --counts "$out/counts.json" > "$out/counts.txt" || tail -1 "$out/counts.txt"
    exec dotnet "$here/Official/bin/Release/net11.0/Official.dll" compare "$out/ours.json" "$out/official.json" "$out/counts.json"
fi
if [ "$command" = start ]; then
    # Each turn is a process of its own. With CROSSGEN (the compiler of the run time's own packages) the assemblies are compiled ahead as well.
    out="$here/obj/start"; rm -rf "$out"; mkdir -p "$out"
    dotnet build -c Release -v q -nologo "$here/Official" | grep -E "error" && exit 1
    dotnet build -c Release -v q -nologo "$here" | grep -E "error" && exit 1
    ours="$here/bin/Release/net11.0"
    [ -n "$CROSSGEN" ] && "$here/ahead.sh" "$ours" "$out/ahead" "$out/ahead-together"
    for turn in 0 1 2 3 4 5 6 7 8 9 10; do
        # The first turn fills the caches of the disk.
        [ $turn = 1 ] && rm -f "$out"/*.txt
        dotnet "$here/Official/bin/Release/net11.0/Official.dll" start "$out/official.txt"
        for one in "$ours" ${CROSSGEN:+"$out/ahead" "$out/ahead-together"}; do
            name=$(basename "$one"); [ "$one" = "$ours" ] && name=ours
            FERROUI_AVALONIA_LIBRARY="$library" dotnet "$one/FerroUI.Avalonia.Budgets.dll" start "$out/$name.txt"
        done
    done
    exec dotnet "$ours/FerroUI.Avalonia.Budgets.dll" report "$out/official.txt" "$out/ours.txt" ${CROSSGEN:+"$out/ahead.txt" "$out/ahead-together.txt"}
fi
dotnet build -c Release -v q -nologo "$here" | grep -E "error" && exit 1
export FERROUI_AVALONIA_LIBRARY="$library"
if [ "$command" = budgets ]; then
    # The library between the two counts every crossing; it is made again when a function comes or goes.
    counting="$here/obj/libferroui_counting.${library##*.}"
    python3 "$here/../../tools/counting/build.py" "$counting" > /dev/null
    export FERROUI_COUNTED_LIBRARY="$library" FERROUI_AVALONIA_LIBRARY="$counting"
fi
exec dotnet "$here/bin/Release/net11.0/FerroUI.Avalonia.Budgets.dll" "$command" --files "$here" "$@"
