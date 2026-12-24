import test from 'node:test';
import { strict as assert } from 'node:assert';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { lineDiffEdits } from './lineDiff.cjs';

const testDir = fileURLToPath(new URL('./', import.meta.url));

function applyEdits(source, edits) {
    let result = source;
    for (let i = edits.length - 1; i >= 0; i--) {
        const { start, end, text } = edits[i];
        result = result.slice(0, start) + text + result.slice(end);
    }
    return result;
}

test('lineDiffEdits preserves the installed-runtime breakpoint line across all hot-reload saves', async () => {
    const initial = await readFile(join(testDir, 'native/installed-runtime/main.rs'), 'utf8');
    const breakpointNeedle = 'std::fs::write(state, count.to_string())';
    const rsxUpdated = initial.replace('text: "Initial RSX status", width: 144.0', 'text: "Approved RSX status", width: 192.0');
    const compileError = rsxUpdated + '\ncompile_error!("Rejected installed release build");\n';
    const rejectedStartup = rsxUpdated.replace('Original build', 'Rejected startup');
    const acceptedReplacement = rsxUpdated.replace('Original build', 'Accepted replacement');

    const transitions = [
        ['in-place RSX update', initial, rsxUpdated],
        ['append compile_error', rsxUpdated, compileError],
        ['switch to rejected startup and remove compile_error', compileError, rejectedStartup],
        ['switch to accepted replacement', rejectedStartup, acceptedReplacement],
    ];

    for (const [label, before, after] of transitions) {
        const edits = lineDiffEdits(before, after);
        assert.ok(edits.length >= 1, `${label}: expected at least one edit`);
        assert.equal(applyEdits(before, edits), after, `${label}: edits must produce exact target source`);
        const bpOffset = before.indexOf(breakpointNeedle);
        assert.ok(bpOffset >= 0);
        for (const edit of edits) {
            assert.ok(
                edit.end <= bpOffset || edit.start >= bpOffset + breakpointNeedle.length,
                `${label}: edit [${edit.start}, ${edit.end}) overlaps breakpoint at ${bpOffset}`,
            );
        }
    }
});

test('lineDiffEdits handles empty, identical, and multi-hunk CRLF inputs', () => {
    assert.deepEqual(lineDiffEdits('same\n', 'same\n'), []);
    const before = 'a\r\nb\r\nc\r\nd\r\n';
    const after = 'A\r\nb\r\nc\r\nD\r\n';
    const edits = lineDiffEdits(before, after);
    assert.equal(edits.length, 2);
    assert.equal(applyEdits(before, edits), after);
});
