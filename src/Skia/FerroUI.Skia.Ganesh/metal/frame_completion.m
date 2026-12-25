#import <Metal/Metal.h>
// Called after Skia Ganesh Metal submission on the same serial command queue.
// No wait, poll or readback occurs on the UI/render thread.
void ferro_ganesh_frame_metal_complete(void *opaqueQueue, void *context, void (*finished)(void *, int)) {
    @autoreleasepool {
        id<MTLCommandQueue> queue = (__bridge id<MTLCommandQueue>)opaqueQueue;
        id<MTLCommandBuffer> buffer = [queue commandBuffer];
        if (!buffer) { finished(context, 0); return; }
        [buffer addCompletedHandler:^(id<MTLCommandBuffer> completed) {
            finished(context, completed.status == MTLCommandBufferStatusCompleted);
        }];
        [buffer commit];
    }
}
