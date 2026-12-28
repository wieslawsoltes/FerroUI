// Low-level C ABI call overhead microbenchmarks for Swift bindings (Issue #2553, Epic #2549).
#if canImport(Darwin)
import Darwin
#elseif canImport(Glibc)
import Glibc
#endif

@inline(__always)
func nowNs() -> Int64 {
    var ts = timespec()
    clock_gettime(CLOCK_MONOTONIC, &ts)
    return Int64(ts.tv_sec) * 1_000_000_000 + Int64(ts.tv_nsec)
}

var sink: Double = 0.0

func measure(_ name: String, _ iterations: Int, _ body: (Int) throws -> Void) rethrows {
    var samples = [Double](repeating: 0.0, count: 9)
    for i in 0..<iterations { try body(i) }
    for s in 0..<9 {
        let t0 = nowNs()
        for i in 0..<iterations { try body(i) }
        let dt = nowNs() - t0
        samples[s] = Double(dt) / Double(iterations)
    }
    samples.sort()
    let pad = name.count < 44 ? String(repeating: " ", count: 44 - name.count) : " "
    let t10 = Int64((samples[4] * 10.0).rounded())
    let raw = "\(t10 / 10).\(abs(t10 % 10))"
    let v = raw.count < 9 ? String(repeating: " ", count: 9 - raw.count) + raw : raw
    print("\(name)\(pad)\(v) ns/op")
}

// Note: uses headless init so Bitmap.create & BufferLock are benchmarked too!
_ = try FerroAbi.Headless.headlessInit(Int32(FerroConstants.FERRO_THEME_LIGHT), 0)
let tb = TextBlock()
let btn = Button()
let root = Border()
let bmp = try Bitmap.create(width: 16, height: 16)

print("call_overhead (Swift): the median of 9 samples")

measure("write FontSize (Double)", 200_000) { i in
    tb.fontSize = (i & 1) != 0 ? 13.0 : 12.0
}
measure("read FontSize (Double)", 200_000) { _ in
    sink = tb.fontSize
}
measure("write Text (String UTF-8)", 200_000) { i in
    tb.text = (i & 1) != 0 ? "Hello, World!" : "Clicked 1 time"
}

let clickId = eventId("Click")
try measure("raise Click (no handler)", 50_000) { _ in
    try raiseEvent(btn, clickId)
}
var clicks: Int64 = 0
let sub = btn.onClick { _ in clicks &+= 1 }
try measure("raise Click (1 Swift closure)", 50_000) { _ in
    try raiseEvent(btn, clickId)
}
try sub.cancel()

try measure("Bitmap.create + release (16x16)", 10_000) { _ in
    let b = try Bitmap.create(width: 16, height: 16)
    try b.release()
}
try measure("BufferLock lock + release", 50_000) { _ in
    let lk = try bmp.lock(BufferLock.write)
    sink = Double(lk.stride)
    try lk.release()
}

let table = try FerroSignalTable(capacity: 1024)
var sig = try table.createF64(12.0)
_ = try sig.bind(tb, property: FerroProps.fontSize)
_ = try table.apply()

measure("signal load (atomic)", 1_000_000) { _ in
    sink = sig.getF64()
}
measure("signal store (atomic)", 1_000_000) { i in
    sig.setF64((i & 1) != 0 ? 13.0 : 12.0)
}
try measure("signal store + apply (1024 slots)", 200_000) { i in
    sig.setF64((i & 1) != 0 ? 13.0 : 12.0)
    _ = try table.apply()
}

let enc = FerroFrameEncoder(capacity: 8192)
let labels = (0..<100).map { "Item \($0)" }
measure("FerroFrameEncoder 100-tb encode only", 20_000) { i in
    enc.reset()
    enc.open(typeId: FerroTypes.StackPanel, key: 0)
    for n in 0..<100 {
        enc.open(typeId: FerroTypes.TextBlock, key: Int64(n + 1))
        enc.str(property: FerroProps.text, n == 0 ? ((i & 1) != 0 ? "Hello, World!" : "Clicked 1 time") : labels[n])
        enc.close()
    }
    enc.close()
    sink = Double(enc.count)
}
try measure("FerroFrameEncoder 100-tb encode + commit", 10_000) { i in
    enc.reset()
    enc.open(typeId: FerroTypes.StackPanel, key: 0)
    for n in 0..<100 {
        enc.open(typeId: FerroTypes.TextBlock, key: Int64(n + 1))
        enc.str(property: FerroProps.text, n == 0 ? ((i & 1) != 0 ? "Hello, World!" : "Clicked 1 time") : labels[n])
        enc.close()
    }
    enc.close()
    try enc.commit(root: root)
}
try FerroFrameEncoder.clear(root: root)
sig.free()
try bmp.release()
try root.release()
try btn.release()
try tb.release()
