import { strict as assert } from 'node:assert';
import { createRequire } from 'node:module';
import { PassThrough, Writable } from 'node:stream';
import { test } from 'node:test';
import { setImmediate } from 'node:timers/promises';

const require = createRequire(import.meta.url);
const { createMessageConnection, ErrorCodes, StreamMessageReader, StreamMessageWriter } = require('vscode-jsonrpc/node');

for (const [part, failedWrite] of [['header', 1], ['body', 2]]) {
    test(`a closed stdio pipe rejects a request during its ${part}`, async () => {
        const reader = new PassThrough();
        let writes = 0;
        const writer = new Writable({
            write(_chunk, _encoding, done) {
                if (++writes === failedWrite) done(Object.assign(new Error('write EPIPE'), { code: 'EPIPE' }));
                else done();
            },
        });
        const connection = createMessageConnection(new StreamMessageReader(reader), new StreamMessageWriter(writer));
        connection.listen();
        try {
            await assert.rejects(connection.sendRequest('initialize'), { code: ErrorCodes.MessageWriteError, message: 'write EPIPE' });
            await setImmediate();
        } finally {
            connection.dispose();
            reader.destroy();
            writer.destroy();
        }
    });
}
