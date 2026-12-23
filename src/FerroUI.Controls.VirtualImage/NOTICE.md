# NOTICE

## VirtualImageLoader.Avalonia

The high-level architectural concepts of `ferroui-controls-virtual-image` (bounded LRU memory cache
with active-handle leases and shared waiter cancellation, quantized decode-size calculation,
priority-aware load/decode concurrency limiters, streaming disk byte cache, viewport-gated
`VirtualImage` control with offscreen release, attached loaders for `Image` and `ImageBrush`, and
low-priority `ImagePrefetcher`) are inspired by `VirtualImageLoader.Avalonia`
(<https://github.com/victorhugorl/VirtualImageLoader.Avalonia>, authors Victor Lima and Jayme
Fernandes) and implemented from scratch in idiomatic Rust for FerroUI's RAII ownership and
rendering model.
