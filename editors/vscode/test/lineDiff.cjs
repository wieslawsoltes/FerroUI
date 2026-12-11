'use strict';

/**
 * Computes minimal UTF-16 offset replacement hunks preserving untouched lines.
 * Unchanged lines (such as those holding live editor breakpoints) are never
 * encompassed by a replacement range.
 */
function lineDiffEdits(before, after) {
    if (before === after) return [];
    const oldLines = splitLines(before);
    const newLines = splitLines(after);
    const m = oldLines.length;
    const n = newLines.length;

    let prefix = 0;
    while (prefix < m && prefix < n && oldLines[prefix] === newLines[prefix]) prefix++;
    let suffix = 0;
    while (suffix < m - prefix && suffix < n - prefix && oldLines[m - 1 - suffix] === newLines[n - 1 - suffix]) suffix++;

    const a = oldLines.slice(prefix, m - suffix);
    const b = newLines.slice(prefix, n - suffix);
    const rows = a.length;
    const cols = b.length;

    const dp = Array.from({ length: rows + 1 }, () => new Uint32Array(cols + 1));
    for (let i = rows - 1; i >= 0; i--) {
        for (let j = cols - 1; j >= 0; j--) {
            dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
        }
    }

    const offsets = new Array(m + 1);
    offsets[0] = 0;
    for (let i = 0; i < m; i++) offsets[i + 1] = offsets[i] + oldLines[i].length;

    const edits = [];
    let i = 0;
    let j = 0;
    while (i < rows || j < cols) {
        if (i < rows && j < cols && a[i] === b[j]) {
            i++;
            j++;
            continue;
        }
        const startOld = i;
        const startNew = j;
        while (i < rows || j < cols) {
            if (i < rows && j < cols && a[i] === b[j]) break;
            if (i < rows && (j === cols || dp[i + 1][j] >= dp[i][j + 1])) i++;
            else j++;
        }
        edits.push({
            start: offsets[prefix + startOld],
            end: offsets[prefix + i],
            text: b.slice(startNew, j).join(''),
        });
    }
    return edits;
}

function splitLines(text) {
    return text.match(/[^\n]*\n|[^\n]+/g) ?? [];
}

module.exports = { lineDiffEdits };
