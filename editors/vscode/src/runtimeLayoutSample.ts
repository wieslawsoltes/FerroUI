import type { RuntimeLayoutSample } from './layoutSampleProtocol';
import type { RuntimeClient } from './runtimeClient';
import type { RuntimeNode } from './runtimeProtocol';

export async function runtimeLayoutAvailable(client: RuntimeClient, signal?: AbortSignal): Promise<boolean> {
    return (await client.tools(signal)).some(tool => tool.name === 'get_layout_sample' && tool.annotations?.readOnlyHint === true);
}

export async function readRuntimeLayoutSample(client: RuntimeClient, node: RuntimeNode, window: RuntimeNode,
    signal: AbortSignal, ensureCurrent: () => void): Promise<RuntimeLayoutSample> {
    if (!await runtimeLayoutAvailable(client, signal)) throw new Error('Rebuild the application with the current FerroUI inspector to compare layout.');
    ensureCurrent();
    const sample = await client.call<RuntimeLayoutSample>('get_layout_sample', {
        node_id: node.node_id, window_id: window.node_id,
    }, signal);
    ensureCurrent();
    if (sample?.node_id !== node.node_id || sample.window_id !== window.node_id || sample.type !== node.type) {
        throw new Error('The live control or window changed. Select the current control and compare again.');
    }
    return sample;
}
