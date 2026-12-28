#!/bin/sh
# run.sh <library of FerroUI.DotNet> <budgets | lives | aot | micro | compare | threads | start | starts | parts> [options]: counts, checks what lives, or times (README.md)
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
    dotnet build -c Release -v q -nologo "$here/Drawn" | grep -E "error" && exit 1
    dotnet build -c Release -v q -nologo "$here" | grep -E "error" && exit 1
    for turn in 1 2 3; do
        dotnet "$here/Official/bin/Release/net11.0/Official.dll" sample "$out/official.json" "$@"
        FERROUI_AVALONIA_LIBRARY="$library" dotnet "$here/bin/Release/net11.0/FerroUI.Avalonia.Budgets.dll" sample "$out/ours.json" "$@"
        # What changes the times of all that comes after it has a process of its own.
        dotnet "$here/Official/bin/Release/net11.0/Official.dll" sample "$out/official.json" --alone "$@" --seconds 3
        FERROUI_AVALONIA_LIBRARY="$library" dotnet "$here/bin/Release/net11.0/FerroUI.Avalonia.Budgets.dll" sample "$out/ours.json" --alone "$@" --seconds 3
        # What needs pixels, with Skia in both. The first `--seconds` counts.
        dotnet "$here/Drawn/bin/Release/net11.0/Drawn.dll" sample "$out/official.json" --drawn "$@" --seconds 3
        FERROUI_AVALONIA_LIBRARY="$library" dotnet "$here/bin/Release/net11.0/FerroUI.Avalonia.Budgets.dll" sample "$out/ours.json" --drawn "$@" --seconds 3
    done
    "$here/run.sh" "$library" budgets --counts "$out/counts.json" > "$out/counts.txt" || tail -1 "$out/counts.txt"
    exec dotnet "$here/Official/bin/Release/net11.0/Official.dll" compare "$out/ours.json" "$out/official.json" "$out/counts.json"
fi
if [ "$command" = threads ]; then
    # What the official packages answer on another thread, then the lines ours answers otherwise.
    out="$here/obj/threads"; mkdir -p "$out"
    dotnet build -c Release -v q -nologo "$here/Official" | grep -E "error" && exit 1
    dotnet build -c Release -v q -nologo "$here" | grep -E "error" && exit 1
    dotnet "$here/Official/bin/Release/net11.0/Official.dll" threads > "$out/official.txt"
    FERROUI_AVALONIA_LIBRARY="$library" dotnet "$here/bin/Release/net11.0/FerroUI.Avalonia.Budgets.dll" threads > "$out/ours.txt"
    cat "$out/official.txt"; echo; diff "$out/official.txt" "$out/ours.txt" | sed -n 's/^> //p'
    exit 0
fi
if [ "$command" = start ]; then
    # Each turn is a process of its own. With CROSSGEN (the compiler of the run time's own packages) both programs are compiled ahead as well.
    out="$here/obj/start"; rm -rf "$out"; mkdir -p "$out"
    dotnet build -c Release -v q -nologo "$here/Official" | grep -E "error" && exit 1
    dotnet build -c Release -v q -nologo "$here/Ours" | grep -E "error" && exit 1
    official="$here/Official/bin/Release/net11.0"; ours="$here/Ours/bin/Release/net11.0"; programs="official ours"
    if [ -n "$CROSSGEN" ]; then
        "$here/ahead.sh" "$official" "$out/official-ahead"; "$here/ahead.sh" "$ours" "$out/ours-ahead" "Avalonia*.dll FerroUI*.dll"; programs="official ours official-ahead ours-ahead"
    fi
    for turn in 0 1 2 3 4 5 6 7 8 9 10; do
        # The first turn fills the caches of the disk.
        [ $turn = 1 ] && rm -f "$out"/*.txt
        for one in $programs; do
            case $one in official) at="$official/Official";; ours) at="$ours/Ours";; official-ahead) at="$out/$one/Official";; *) at="$out/$one/Ours";; esac
            FERROUI_AVALONIA_LIBRARY="$library" dotnet "$at.dll" start "$out/$one.txt"
        done
    done
    exec dotnet "$ours/Ours.dll" report $(for one in $programs; do echo "$out/$one.txt"; done)
fi
if [ "$command" = parts ]; then
    # What each step of the first window takes, compiled as it runs and (with CROSSGEN) ahead. The third process of each is printed: the others fill the caches of the disk.
    out="$here/obj/parts"; rm -rf "$out"; mkdir -p "$out"; project="$here/Ours"; program=Ours
    case " $* " in *" --drawn "*) project="$here"; program=FerroUI.Avalonia.Budgets;; esac
    dotnet build -c Release -v q -nologo "$project" | grep -E "error" && exit 1
    folder="$project/bin/Release/net11.0"; folders="$folder"
    if [ -n "$CROSSGEN" ]; then "$here/ahead.sh" "$folder" "$out/ahead" "Avalonia*.dll FerroUI*.dll"; folders="$folder $out/ahead"; fi
    for one in $folders; do
        for turn in 1 2 3; do FERROUI_AVALONIA_LIBRARY="$library" dotnet "$one/$program.dll" parts "$@" > "$out/parts.txt"; done
        if [ "$one" = "$folder" ]; then echo "compiled as it runs"; else echo "compiled ahead"; fi
        cat "$out/parts.txt"
    done
    exit 0
fi
if [ "$command" = starts ]; then
    # The first window of one program with this library and with others: folder/<name>/<library>. Drawn, once with the font of the system and once with Inter.
    out="$here/obj/starts"; rm -rf "$out"; mkdir -p "$out"; reports=
    dotnet build -c Release -v q -nologo "$here" | grep -E "error" && exit 1
    for turn in 0 1 2 3 4 5 6 7 8 9 10; do
        [ $turn = 1 ] && rm -f "$out"/*.txt
        for one in "$library" "$@"; do
            name=$(basename "$(dirname "$one")")
            [ $turn = 0 ] && reports="$reports $out/$name.txt $out/$name-inter.txt"
            FERROUI_AVALONIA_LIBRARY="$one" dotnet "$here/bin/Release/net11.0/FerroUI.Avalonia.Budgets.dll" start "$out/$name.txt" --drawn
            FERROUI_AVALONIA_LIBRARY="$one" dotnet "$here/bin/Release/net11.0/FerroUI.Avalonia.Budgets.dll" start "$out/$name-inter.txt" --drawn --inter
        done
    done
    exec dotnet "$here/bin/Release/net11.0/FerroUI.Avalonia.Budgets.dll" report $reports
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
