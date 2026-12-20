#!/bin/sh
# run.sh <library of FerroUI.Avalonia> <budgets | lives | micro> [options]: counts, checks what lives, or times (README.md)
set -e
here=$(cd "$(dirname "$0")" && pwd)
library=$1; command=$2; shift 2
dotnet build -c Release -v q -nologo "$here" | grep -E "error" && exit 1
export FERROUI_AVALONIA_LIBRARY="$library"
if [ "$command" = budgets ]; then
    # The library between the two counts every crossing; it is made again when a function comes or goes.
    counting="$here/obj/libferroui_counting.${library##*.}"
    python3 "$here/../tools/counting/build.py" "$counting" > /dev/null
    export FERROUI_COUNTED_LIBRARY="$library" FERROUI_AVALONIA_LIBRARY="$counting"
fi
exec dotnet "$here/bin/Release/net11.0/FerroUI.Avalonia.Benchmarks.dll" "$command" --files "$here" "$@"
