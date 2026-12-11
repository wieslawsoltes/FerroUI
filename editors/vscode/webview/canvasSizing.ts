import type { SizingEdit, SizingModel, SizingRequest } from '../src/sizingProtocol';
import { CanvasPropertyEditor } from './canvasPropertyEditor';
import { sizingAxis } from './sizingFields';

export function canvasSizing(post: (message: SizingRequest) => void): CanvasPropertyEditor<SizingModel, SizingEdit> {
    return new CanvasPropertyEditor('canvas-sizing', {
        empty: 'Select an authored control with measured layout.',
        matches: (model, [selected]) => model.node === selected,
        send: request => post({ type: 'sizing', ...request }),
        render: (model, _selected, apply) => ({
            name: model.owner?.name,
            type: model.owner?.type ?? 'Preview root',
            fields: model.axes.map(axis => sizingAxis(axis, model.node, apply)),
        }),
    });
}
