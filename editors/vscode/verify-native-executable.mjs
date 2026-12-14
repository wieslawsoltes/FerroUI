import { open } from 'node:fs/promises';

const formats = {
    darwin: { name: 'Mach-O', architectures: { x64: 0x01000007, arm64: 0x0100000c }, matches: macho },
    linux: { name: 'ELF', architectures: { x64: 62, arm64: 183 }, matches: elf },
    win32: { name: 'PE', architectures: { x64: 0x8664, arm64: 0xaa64 }, matches: pe },
};

export async function verifyNativeExecutable(file, platform, arch, source = file) {
    const format = formats[platform];
    const machine = format?.architectures[arch];
    if (machine === undefined) throw new Error(`Unsupported native target ${platform}-${arch}.`);
    const handle = await open(file, 'r');
    try {
        const info = await handle.stat();
        const read = async (position, length) => {
            if (!Number.isSafeInteger(position) || position < 0 || length > info.size - position) return null;
            const buffer = Buffer.alloc(length);
            const { bytesRead } = await handle.read(buffer, 0, length, position);
            return bytesRead === length ? buffer : null;
        };
        if (!info.isFile() || !await format.matches(read, machine, info.size)) {
            throw new Error(`Expected a ${platform}-${arch} ${format.name} executable at ${source}.`);
        }
    } finally { await handle.close(); }
}

async function elf(read, machine) {
    const header = await read(0, 64);
    if (!header || header.readUInt32BE(0) !== 0x7f454c46) return false;
    const type = header.readUInt16LE(16);
    return header[4] === 2 && header[5] === 1 && header[6] === 1
        && (header[7] === 0 || header[7] === 3)
        && (type === 2 || type === 3) && header.readUInt16LE(18) === machine
        && header.readUInt32LE(20) === 1 && header.readUInt16LE(52) === 64
        && header.readBigUInt64LE(24) !== 0n;
}

async function pe(read, machine) {
    const dos = await read(0, 64);
    if (!dos || dos.readUInt16LE(0) !== 0x5a4d) return false;
    const location = dos.readUInt32LE(60);
    const header = location >= dos.length ? await read(location, 24) : null;
    if (!header || header.readUInt32LE(0) !== 0x4550 || header.readUInt16LE(4) !== machine) return false;
    const size = header.readUInt16LE(20);
    const characteristics = header.readUInt16LE(22);
    const optional = size >= 112 ? await read(location + header.length, size) : null;
    return Boolean(optional && optional.readUInt16LE(0) === 0x020b && (characteristics & 0x2002) === 0x0002);
}

const mach64 = 0xfeedfacf;
const mach64Swapped = 0xcffaedfe;
const universal = new Map([
    [0xcafebabe, { little: false, wide: false }], [0xbebafeca, { little: true, wide: false }],
    [0xcafebabf, { little: false, wide: true }], [0xbfbafeca, { little: true, wide: true }],
]);

async function macho(read, machine, size) {
    const header = await read(0, 8);
    if (!header) return false;
    const form = universal.get(header.readUInt32BE(0));
    if (!form) return machSlice(await read(0, 32), machine);
    const count = word(header, 4, form.little);
    if (count < 1 || count > 32) return false;
    const entrySize = form.wide ? 32 : 20;
    const table = await read(8, count * entrySize);
    if (!table) return false;
    for (let index = 0; index < count; index++) {
        const entry = index * entrySize;
        if (word(table, entry, form.little) !== machine) continue;
        const offset = sliceField(table, entry + 8, form);
        const length = sliceField(table, entry + (form.wide ? 16 : 12), form);
        if (offset >= header.length + table.length && length >= 32 && length <= size - offset
            && machSlice(await read(offset, 32), machine)) return true;
    }
    return false;
}

function machSlice(header, machine) {
    if (!header) return false;
    const magic = header.readUInt32BE(0);
    if (magic !== mach64 && magic !== mach64Swapped) return false;
    const little = magic === mach64Swapped;
    return word(header, 4, little) === machine && word(header, 12, little) === 2;
}

function sliceField(buffer, at, { little, wide }) {
    if (!wide) return word(buffer, at, little);
    return Number(little ? buffer.readBigUInt64LE(at) : buffer.readBigUInt64BE(at));
}

function word(buffer, at, little) {
    return little ? buffer.readUInt32LE(at) : buffer.readUInt32BE(at);
}
