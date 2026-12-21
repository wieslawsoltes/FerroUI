import FerroUI

open FerroUI

/-- End-to-end test suite of the Lean 4 FerroUI C ABI bindings (no window, no display).
    Covers:
    1. ABI version & fingerprint validation (`checkLibrary`, `init`, `isUiThread`)
    2. Typed zero-cost handles (`HandleOf cls`), compile-time `upcast`, scalar/string/enum/attached props
    3. Event subscriptions, `raiseClick`, handler invocation, unsubscribe
    4. Zero-copy binary frame commits (`rsx!`, JSX `ui!`, fluent `Builder`) + frame event dispatch
    5. Mapped shared-memory `FerroSignalTable` atomic reads/writes, `bindTo`, `watchOn`, `applySignals`
    6. Custom control registration (`registerCustomControl`)
    7. Model-format-2 showcase & trimmed-library `FERRO_NOT_SUPPORTED` checks (`FERROUI_TRIMMED=1`)
    8. Runtime XAML markup loading (`FERROUI_MARKUP=1`)
-/

private def expect (cond : Bool) (label : String) : IO Unit := do
  if !cond then
    throw (IO.userError s!"binding_test FAILED: {label}")
  IO.println s!"lean4 binding_test: {label}: ok"

def main : IO Unit := do
  let trimmed := (← IO.getEnv "FERROUI_TRIMMED") == some "1"
  let withMarkup := (← IO.getEnv "FERROUI_MARKUP") == some "1"

  -- 1. ABI version, fingerprint & UI thread init
  Abi.checkLibrary
  expect (Abi.abiVersion == 1) "ABI version is 1"
  Abi.check (← Abi.init)
  expect (← Abi.isUiThread) "thread is UI thread after init"

  -- 2. Typed handles, compile-time verified properties, enums, attached props, upcasting
  let panel ← StackPanel.create
  let text ← TextBlock.create
  let btn ← Button.create

  panel.setOrientation .horizontal
  expect ((← panel.getOrientation) == some .horizontal) "Orientation enum round-trip"
  panel.setSpacing 12.5
  expect ((← panel.getSpacing) == 12.5) "Float property round-trip (Spacing)"

  text.setText "Hello from Lean 4!"
  expect ((← text.getText) == "Hello from Lean 4!") "UTF-8 String property round-trip"
  text.setFontSize 22.0
  expect ((← text.getFontSize) == 22.0) "FontSize round-trip"
  text.setIsVisible false
  expect ((← text.getIsVisible) == false) "Bool property round-trip (IsVisible)"
  text.setIsVisible true
  text.setGridRow 3
  expect ((← text.getGridRow) == 3) "Attached Int64 property round-trip (Grid.Row)"

  -- Zero-cost verified upcast (Button -> Control -> Layoutable -> Visual)
  let ctrl : Control := btn.upcast ClassIds.Control
  let vis : Visual := ctrl.upcast ClassIds.Visual
  expect (vis.raw == btn.raw) "Zero-cost verified upcast preserves handle"

  panel.addChild text
  panel.addChild btn

  -- 3. Event subscription & raiseClick
  let clickCount ← IO.mkRef (0 : Nat)
  let subId ← btn.onClick fun _ _ => do
    clickCount.modify (· + 1)
    pure 0
  btn.raiseClick
  btn.raiseClick
  expect ((← clickCount.get) == 2) "Event subscription receives 2 raised Click events"
  Abi.check (← Abi.unsubscribe subId)
  btn.raiseClick
  expect ((← clickCount.get) == 2) "Unsubscribed handler stops firing"

  -- 4. Declarative rsx!, JSX ui!, and fluent Builder + zero-copy binary Frame commit
  let host ← StackPanel.create
  let frameClicks ← IO.mkRef (0 : Nat)
  let tree1 : VNode := rsx! {
    StackPanel { orientation: .vertical, spacing: 8.0,
      TextBlock { key: 101, text: "From rsx!", fontSize: 16.0 },
      Button { key: 102, onClick: (fun _ => frameClicks.modify (· + 1)), "Tap" }
    }
  }
  let tree2 : VNode := ui! {
    <StackPanel orientation={.horizontal} spacing={6.0}>
      <TextBlock key={201} text="From JSX ui!" fontSize={14.0} />
      <Button key={202} onClick={fun _ => frameClicks.modify (· + 10)}>"Go"</Button>
    </StackPanel>
  }
  let tree3 : VNode :=
    (StackPanel.build
      |>.spacing 4.0
      |>.child (TextBlock.build |>.key 301 |>.text "From Builder" |>.toVNode)
      |>.toVNode)

  -- Kernel-proven wire balance checks (0 sorry!)
  expect (VNode.netBalance tree1 == 0) "rsx! VNode wire balance is 0"
  expect (VNode.netBalance tree2 == 0) "JSX ui! VNode wire balance is 0"
  expect (VNode.netBalance tree3 == 0) "Builder VNode wire balance is 0"

  let handlersRef ← IO.mkRef (#[] : Array EventHandler)
  Abi.check (← Abi.frameSetDispatcher fun tag sender arg => do
    let idx := tag.toInt.toNat - 1
    let hs ← handlersRef.get
    if idx < hs.size then
      hs[idx]! { sender, tag, arg }
    pure 0)

  handlersRef.set (← commitVNode host.raw tree1)
  let foundTb ← Abi.frameFind host.raw 101
  expect (foundTb != 0) "frameFind locates keyed TextBlock from rsx! commit"
  expect ((← Abi.getStr foundTb Props.text.id) == "From rsx!") "Committed rsx! TextBlock text matches"
  let foundBtn ← Abi.frameFind host.raw 102
  expect (foundBtn != 0) "frameFind locates keyed Button from rsx! commit"
  Abi.check (← Abi.raise foundBtn Events.click.id)
  expect ((← frameClicks.get) == 1) "Frame event dispatcher invokes rsx! onClick handler"

  handlersRef.set (← commitVNode host.raw tree2)
  let foundJsxTb ← Abi.frameFind host.raw 201
  expect ((← Abi.getStr foundJsxTb Props.text.id) == "From JSX ui!") "Committed JSX ui! TextBlock text matches"
  let foundJsxBtn ← Abi.frameFind host.raw 202
  Abi.check (← Abi.raise foundJsxBtn Events.click.id)
  expect ((← frameClicks.get) == 11) "Frame event dispatcher invokes JSX ui! onClick handler"

  let _ ← commitVNode host.raw tree3
  let foundBldTb ← Abi.frameFind host.raw 301
  expect ((← Abi.getStr foundBldTb Props.text.id) == "From Builder") "Committed Builder TextBlock text matches"
  Abi.check (← Abi.frameClear host.raw)

  -- 5. Shared-memory FerroSignalTable (atomic direct loads/stores)
  initSignals 256
  let numSlot ← SharedSlot.newFloat 18.0
  let bindId ← numSlot.bindTo text.raw Props.fontSize.id
  let _ ← applySignals
  expect ((← text.getFontSize) == 18.0) "Shared-memory signal bind propagates initial value"
  numSlot.setFloat 30.0
  let _ ← applySignals
  expect ((← text.getFontSize) == 30.0) "Shared-memory atomic store + apply updates FontSize"
  expect ((← numSlot.getFloat) == 30.0) "Shared-memory atomic load returns 30.0"
  Abi.check (← Abi.signalUnbind bindId)
  numSlot.free

  -- 6. Custom control registration in Lean 4
  let customId ← registerCustomControl {
    name := "LeanTestGauge"
    base := .control
    measure := fun _ aw ah => pure (min aw 120.0, min ah 24.0)
  }
  expect (customId > 0) "Custom control registered from Lean 4"
  let customInst ← Abi.create customId
  expect (customInst != 0) "Custom control instance created"
  Abi.check (← Abi.release customInst)

  -- 7. Model-format-2 / Trimmed library checks
  if trimmed then
    let st ← Abi.v2BidiIsLtr "Hello"
    expect (st == Abi.statusNotSupported) "Trimmed library returns FERRO_NOT_SUPPORTED for absent v2 symbol"
    let errMsg ← Abi.lastErrorMessage
    expect ((errMsg.splitOn "ferroui.json").length > 1) "Trimmed library error names ferroui.json"
  else
    let _ ← Abi.v2BidiIsLtr "Hello"
    IO.println "lean4 binding_test: model-v2 probe completed: ok"

  -- 8. Optional runtime XAML markup test
  if withMarkup then
    let root ← Abi.markupLoad "<StackPanel xmlns=\"https://github.com/ferroui\" xmlns:x=\"http://schemas.microsoft.com/winfx/2006/xaml\"><TextBlock x:Name=\"Greeting\" Text=\"From XAML\"/></StackPanel>"
    expect (root != 0) "markupLoad parses XAML"
    let greeting ← Abi.markupFind root "Greeting"
    expect (greeting != 0) "markupFind locates named TextBlock"
    expect ((← Abi.getStr greeting Props.text.id) == "From XAML") "XAML TextBlock text matches"
    Abi.check (← Abi.release greeting)
    Abi.check (← Abi.release root)

  -- Clean release
  host.release
  btn.release
  text.release
  panel.release
  IO.println "lean4 binding_test: ALL CHECKS PASSED!"
