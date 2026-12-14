import { strict as assert } from 'node:assert';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { verifyNativeExecutable } from '../verify-native-executable.mjs';

test('native packaging checks the executable format and its actual machine', async t => {
    const directory = await mkdtemp(join(tmpdir(), 'ferroui-executable-'));
    t.after(() => rm(directory, { recursive: true, force: true }));
    const path = join(directory, 'helper');
    const elf = Buffer.alloc(64);
    elf.writeUInt32BE(0x7f454c46);
    elf.set([2, 1, 1, 3], 4);
    elf.writeUInt16LE(3, 16);
    elf.writeUInt16LE(183, 18);
    elf.writeUInt32LE(1, 20);
    elf.writeBigUInt64LE(4096n, 24);
    elf.writeUInt16LE(64, 52);
    await writeFile(path, elf);
    await verifyNativeExecutable(path, 'linux', 'arm64');
    await assert.rejects(verifyNativeExecutable(path, 'linux', 'x64'), /linux-x64 ELF/);
    await assert.rejects(verifyNativeExecutable(path, 'win32', 'arm64'), /win32-arm64 PE/);

    const pe = Buffer.alloc(64 + 24 + 112);
    pe.writeUInt16LE(0x5a4d, 0);
    pe.writeUInt32LE(64, 60);
    pe.writeUInt32LE(0x4550, 64);
    pe.writeUInt16LE(0x8664, 68);
    pe.writeUInt16LE(112, 84);
    pe.writeUInt16LE(2, 86);
    pe.writeUInt16LE(0x020b, 88);
    await writeFile(path, pe);
    await verifyNativeExecutable(path, 'win32', 'x64');
    await assert.rejects(verifyNativeExecutable(path, 'win32', 'arm64'), /win32-arm64 PE/);
    await writeFile(path, pe.subarray(0, 90));
    await assert.rejects(verifyNativeExecutable(path, 'win32', 'x64'), /win32-x64 PE/);
});

test('a Mach-O universal entry must contain a matching executable slice', async t => {
    const directory = await mkdtemp(join(tmpdir(), 'ferroui-mach-'));
    t.after(() => rm(directory, { recursive: true, force: true }));
    const path = join(directory, 'helper');
    const slots = [{ offset: 48, cpu: 0x01000007 }, { offset: 80, cpu: 0x0100000c }];
    const fat = Buffer.alloc(112);
    fat.writeUInt32BE(0xcafebabe, 0);
    fat.writeUInt32BE(slots.length, 4);
    for (const [index, { offset, cpu }] of slots.entries()) {
        const entry = 8 + index * 20;
        fat.writeUInt32BE(cpu, entry);
        fat.writeUInt32BE(offset, entry + 8);
        fat.writeUInt32BE(32, entry + 12);
        fat.writeUInt32LE(0xfeedfacf, offset);
        fat.writeUInt32LE(cpu, offset + 4);
        fat.writeUInt32LE(2, offset + 12);
    }
    await writeFile(path, fat);
    await verifyNativeExecutable(path, 'darwin', 'x64');
    await verifyNativeExecutable(path, 'darwin', 'arm64');
    fat.writeUInt32LE(slots[0].cpu, slots[1].offset + 4);
    await writeFile(path, fat);
    await verifyNativeExecutable(path, 'darwin', 'x64');
    await assert.rejects(verifyNativeExecutable(path, 'darwin', 'arm64'), /darwin-arm64 Mach-O/);
});
