import FerroUI

open FerroUI

/-- Performance benchmark of the Lean 4 FerroUI bindings (`docs/bindings-design.md`, section 2.1):
    measures median of 9 samples (ns/op) across all three C ABI paths:
    1. Direct typed calls (setter, getter, zero-copy UTF-8 string write, event dispatch)
    2. Mapped shared-memory `FerroSignalTable` (direct C11 atomic store/load + apply)
    3. Zero-copy binary frame commits (`100` TextBlocks, 1 changing) vs bound signal update
-/

private def sortFloats (xs : Array Float) : Array Float :=
  xs.qsort (· < ·)

private def measureNs (iters : Nat) (op : Nat → IO Unit) : IO Float := do
  -- Warmup
  for i in [:iters] do
    op i
  let mut samples : Array Float := #[]
  for _ in [:9] do
    let t0 ← Abi.monoNs
    for i in [:iters] do
      op i
    let t1 ← Abi.monoNs
    let dt := (t1 - t0).toFloat / iters.toFloat
    samples := samples.push dt
  let sorted := sortFloats samples
  pure sorted[4]!

private def fmtNs (v : Float) : String :=
  let tenths := (v * 10.0).toUInt64
  s!"{tenths / 10}.{tenths % 10}"

private def printRow (name : String) (ns : Float) : IO Unit :=
  IO.println s!"{name}: {fmtNs ns} ns/op"

def main : IO Unit := do
  Abi.checkLibrary
  Abi.check (← Abi.init)
  initSignals 256

  let text ← TextBlock.create
  let btn ← Button.create
  let host ← StackPanel.create

  let iters : Nat := 100000
  let evIters : Nat := 20000
  let frameIters : Nat := 2000

  IO.println "=== FerroUI Lean 4 C ABI Call Overhead Benchmark (median of 9 samples) ==="

  -- 1. Direct calls
  let setF64Ns ← measureNs iters fun i =>
    text.setFontSize (if i % 2 == 0 then 12.0 else 13.0)
  printRow "direct write FontSize (setFontSize)   " setF64Ns

  let sinkRef ← IO.mkRef (0.0 : Float)
  let getF64Ns ← measureNs iters fun _ => do
    let v ← text.getFontSize
    sinkRef.set v
  printRow "direct read  FontSize (getFontSize)   " getF64Ns

  let setStrNs ← measureNs iters fun i =>
    text.setText (if i % 2 == 0 then "one" else "two")
  printRow "direct write Text     (zero-copy UTF8)" setStrNs

  let raiseNoHandlerNs ← measureNs evIters fun _ => btn.raiseClick
  let callsRef ← IO.mkRef (0 : Nat)
  let _ ← btn.onClick fun _ _ => do
    callsRef.modify (· + 1)
    pure 0
  let raiseWithHandlerNs ← measureNs evIters fun _ => btn.raiseClick
  printRow "event raise Click     (no handler)    " raiseNoHandlerNs
  printRow "event raise Click     (Lean closure)  " raiseWithHandlerNs

  -- 2. Mapped shared-memory signal table
  let slot ← SharedSlot.newFloat 12.0
  let bindId ← slot.bindTo text.raw Props.fontSize.id
  let sigWriteOnlyNs ← measureNs iters fun i =>
    slot.setFloat (if i % 2 == 0 then 12.0 else 13.0)
  printRow "shared-mem signal store (atomic)      " sigWriteOnlyNs

  let sigReadNs ← measureNs iters fun _ => do
    let v ← slot.getFloat
    sinkRef.set v
  printRow "shared-mem signal load  (atomic)      " sigReadNs

  let sigWriteApplyNs ← measureNs iters fun i => do
    slot.setFloat (if i % 2 == 0 then 12.0 else 13.0)
    let _ ← applySignals
  printRow "shared-mem signal store + apply       " sigWriteApplyNs
  Abi.check (← Abi.signalUnbind bindId)
  slot.free

  -- 3. 100-element zero-copy binary frame commit (1 element changes) vs bound signal in frame
  let mk100Frame (tick : Nat) : VNode :=
    let children := Array.ofFn (n := 100) fun idx =>
      let label := if idx.val == 0 then (if tick % 2 == 0 then "item-A" else "item-B") else s!"static-{idx.val}"
      VNode.element ClassIds.TextBlock.toInt64 (Int64.ofNat (idx.val + 1)) #[.text Props.text.id label] #[]
    VNode.element ClassIds.StackPanel.toInt64 1 #[] children

  let frame100Ns ← measureNs frameIters fun i => do
    let _ ← commitVNode host.raw (mk100Frame i)
  printRow "frame 100 TextBlocks (1 changes, full)" frame100Ns

  -- Reusable imperative FrameEncoder (zero VNode allocations, FBIP in-place ByteArray)
  let staticLabels := Array.ofFn (n := 100) fun idx => s!"static-{idx.val}"
  let encRef ← IO.mkRef (FrameEncoder.empty 8192)
  let frameEncOnlyNs ← measureNs (frameIters * 5) fun i => do
    let mut enc := (← encRef.get).reset
    enc := enc.openElem ClassIds.StackPanel.toInt64 1
    let firstLabel := if i % 2 == 0 then "item-A" else "item-B"
    for idx in [:100] do
      let label := if idx == 0 then firstLabel else staticLabels[idx]!
      enc := (enc.openElem ClassIds.TextBlock.toInt64 (Int64.ofNat (idx + 1))).str Props.text.id label |>.closeElem
    enc := enc.closeElem
    encRef.set enc
  printRow "FrameEncoder 100 TextBlocks (encode)  " frameEncOnlyNs

  let frameEncCommitNs ← measureNs frameIters fun i => do
    let mut enc := (← encRef.get).reset
    enc := enc.openElem ClassIds.StackPanel.toInt64 1
    let firstLabel := if i % 2 == 0 then "item-A" else "item-B"
    for idx in [:100] do
      let label := if idx == 0 then firstLabel else staticLabels[idx]!
      enc := (enc.openElem ClassIds.TextBlock.toInt64 (Int64.ofNat (idx + 1))).str Props.text.id label |>.closeElem
    enc := enc.closeElem
    enc.commit host.raw
    encRef.set enc
  printRow "FrameEncoder 100 TextBlocks (commit)  " frameEncCommitNs

  -- Bound signal inside 100-element frame
  let boundSlot ← SharedSlot.newFloat 14.0
  let boundChildren := Array.ofFn (n := 100) fun idx =>
    if idx.val == 0 then
      VNode.element ClassIds.TextBlock.toInt64 1 #[.bind Props.fontSize.id boundSlot.slot, .text Props.text.id "bound"] #[]
    else
      VNode.element ClassIds.TextBlock.toInt64 (Int64.ofNat (idx.val + 1)) #[.text Props.text.id s!"static-{idx.val}"] #[]
  let _ ← commitVNode host.raw (VNode.element ClassIds.StackPanel.toInt64 1 #[] boundChildren)
  let boundUpdateNs ← measureNs iters fun i => do
    boundSlot.setFloat (if i % 2 == 0 then 14.0 else 16.0)
    let _ ← applySignals
  printRow "frame 100 TextBlocks (bound signal)   " boundUpdateNs

  boundSlot.free
  Abi.check (← Abi.frameClear host.raw)
  host.release
  btn.release
  text.release
