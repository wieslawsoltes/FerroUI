#!/bin/sh
# sizes.sh <folder> [ours | official] [form...]: publishes the program in each form and prints what its folder takes, stripped.
#   portable   the program and its libraries; .NET is on the machine      trimmed   with a .NET of its own that has what the program uses
#   aot        compiled ahead into one program
# Each line: the form, all of it, what .NET made, the native libraries, in bytes.
set -e
here=$(cd "$(dirname "$0")" && pwd)
out=$1; which=${2:-ours}; [ $# -ge 2 ] && shift 2 || shift
[ $# -gt 0 ] || set -- portable trimmed aot
official=; [ "$which" = official ] && official=-p:Official=true
for form in "$@"; do
    case $form in portable) how="--no-self-contained";; trimmed) how=-p:Trim=true;; aot) how="-p:Aot=true";; *) echo "unknown: $form"; exit 2;; esac
    to="$out/$which-$form"; rm -rf "$to"
    dotnet publish "$here/HelloWorld.csproj" -c Release --use-current-runtime $how $official $PUBLISH_OPTIONS -o "$to" -v q -nologo > "$to.log" 2>&1 || { grep -E "error" "$to.log" | sort -u | head -20; exit 1; }
    find "$to" \( -name '*.pdb' -o -name '*.dbg' -o -name '*.xml' \) -delete; rm -rf "$to"/*.dSYM
    native=0; managed=0
    for file in $(find "$to" -type f); do
        case $file in *.dylib | *.so | */HelloWorld) strip -x "$file" 2> /dev/null || true;; esac
        size=$(wc -c < "$file")
        case $file in *.dylib | *.so) native=$((native + size));; *) managed=$((managed + size));; esac
    done
    echo "$which $form: $((native + managed)) all, $managed of .NET, $native native"
    find "$to" -type f \( -name '*.dylib' -o -name '*.so' -o -name HelloWorld \) -exec ls -l {} + | awk '{print "    " $5, $NF}' | sed "s|$to/||"
done
