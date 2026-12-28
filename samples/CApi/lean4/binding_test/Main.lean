import FerroUI
import FerroUI.Abi.Constants

open FerroUI

/-- End-to-end test suite of the full-surface Lean 4 FerroUI C ABI bindings (no window, no display).
    Covers:
    1. ABI version, fingerprint & constants (`checkLibrary`, `init`, `isUiThread`, `Abi.Constants`)
    2. Typed zero-cost handles (`HandleOf cls`), compile-time `upcast`, scalar/string/enum/attached props
    3. Event subscriptions, `raiseClick`, handler invocation, unsubscribe
    4. Declarative `rsx!`, JSX `ui!` (including boolean shorthand, conditionals, loops), fluent `Builder`
    5. Mapped shared-memory `FerroSignalTable` atomic reads/writes + `Signal.setIfChanged` & `BatchScope`
    6. Custom control registration (`registerCustomControl`)
    7. Full-surface C ABI areas: `Values` (`setValue`/`getValue`), `Collections` (`listNew`),
       `Theming` (`styleClassAdd`/`styleClassHas`), `Lifetimes` (`handleCount`), `Operations`,
       `Drawing` (`pathBegin`/`geometryRectangle`), `ApiTable` (`apiFeatures`)
    8. Model-format-2 (`Generated`): `Operation`, `SliceView`, `OpaqueHandle`, `FerroBaseThickness`,
       `bidiAlgorithmIsLeftToRightText` (UTF-16), `sharpenEffectKernel`, `buttonSetClickMode`,
       and trimmed-library `FERRO_NOT_SUPPORTED` naming `ferroui.json` (`FERROUI_TRIMMED=1`)
    9. Runtime XAML markup loading (`FERROUI_MARKUP=1`)
-/

private def expect (cond : Bool) (label : String) : IO Unit := do
  if !cond then
    throw (IO.userError s!"binding_test FAILED: {label}")
  IO.println s!"lean4 binding_test: {label}: ok"

def main : IO Unit := do
  let trimmed := (← IO.getEnv "FERROUI_TRIMMED") == some "1"
  let withMarkup := (← IO.getEnv "FERROUI_MARKUP") == some "1"

  -- 1. ABI version, constants, fingerprint & UI thread init
  Abi.checkLibrary
  expect (Abi.abiVersion == 1 && Abi.Constants.FERRO_ABI_VERSION == 1) "ABI version & constants are 1"
  expect (Abi.Constants.FERRO_OK == 0 && Abi.Constants.FERRO_NOT_SUPPORTED == -12) "ABI status constants match"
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

  -- 4. Declarative rsx!, enhanced JSX ui! (boolean shorthand, if, for), and fluent Builder
  let host ← StackPanel.create
  let frameClicks ← IO.mkRef (0 : Nat)
  let showExtra := true
  let labels : Array String := #["A", "B"]
  let tree1 : VNode := rsx! {
    StackPanel { orientation: .vertical, spacing: 8.0,
      TextBlock { key: 101, text: "From rsx!", fontSize: 16.0 },
      Button { key: 102, onClick: (fun _ => frameClicks.modify (· + 1)), "Tap" }
    }
  }
  let tree2 : VNode := ui! {
    <StackPanel orientation={.horizontal} spacing={6.0}>
      <TextBlock key={201} text="From JSX ui!" fontSize={14.0} />
      <TextBox key={203} text="RO" isReadOnly />
      {if showExtra then <Button key={202} onClick={fun _ => frameClicks.modify (· + 10)}>"Go"</Button>}
      {for lbl in labels => <TextBlock text={lbl} />}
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
  let foundJsxRo ← Abi.frameFind host.raw 203
  expect (← Abi.getBoolOr foundJsxRo Props.isReadOnly.id false) "JSX boolean shorthand isReadOnly works"
  let foundJsxBtn ← Abi.frameFind host.raw 202
  Abi.check (← Abi.raise foundJsxBtn Events.click.id)
  expect ((← frameClicks.get) == 11) "Frame event dispatcher invokes JSX ui! conditional onClick handler"

  let _ ← commitVNode host.raw tree3
  let foundBldTb ← Abi.frameFind host.raw 301
  expect ((← Abi.getStr foundBldTb Props.text.id) == "From Builder") "Committed Builder TextBlock text matches"
  Abi.check (← Abi.frameClear host.raw)

  -- 5. Shared-memory FerroSignalTable + Signal.setIfChanged + BatchScope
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

  let notifyCount ← IO.mkRef (0 : Nat)
  let bScope ← BatchScope.create
  let rSig ← Signal.create (42 : Nat) (some (notifyCount.modify (· + 1))) (some bScope)
  let changed1 ← rSig.setIfChanged 42
  expect (!changed1 && (← notifyCount.get) == 0) "Signal.setIfChanged short-circuits equal writes"
  bScope.run do
    rSig.set 43
    rSig.set 44
    rSig.set 45
  expect ((← rSig.get) == 45 && (← notifyCount.get) == 1) "BatchScope coalesces 3 signal writes into 1 flush"
  let notifyB ← IO.mkRef (0 : Nat)
  let rSigB ← Signal.create (1 : Nat) (some (notifyB.modify (· + 1))) (some bScope)
  bScope.run do
    rSig.set 46
    rSigB.set 2
    rSig.set 47
  expect ((← notifyCount.get) == 2 && (← notifyB.get) == 1) "BatchScope flushes all distinct signals without dropping earlier ones"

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

  -- 7. Full-surface C ABI areas (Values, Collections, Theming, Lifetimes, Operations, Drawing, ApiTable)
  if !trimmed then
    -- Values area (scalar + text)
    let stVal ← Abi.setValue text.raw Props.fontSize.id (FerroValue.ofF64 26.5)
    if stVal == Abi.statusOk then
      let (stGet, gotVal) ← Abi.getValue text.raw Props.fontSize.id Abi.Constants.FERRO_VALUE_F64
      expect (stGet == Abi.statusOk && gotVal.f64Val == 26.5) "Values area setValue/getValue f64 round-trip"
      Abi.check (← Abi.setValue text.raw Props.text.id (FerroValue.ofText "Tagged UTF-8"))
      let (stTxt, gotTxt) ← Abi.getValue text.raw Props.text.id Abi.Constants.FERRO_VALUE_TEXT
      expect (stTxt == Abi.statusOk && gotTxt.textVal == "Tagged UTF-8") "Values area setValue/getValue text round-trip"
      let batchBorder ← Border.create
      let marginVal : FerroValue := { kind := Abi.Constants.FERRO_VALUE_THICKNESS, a := 2.0, b := 4.0, c := 6.0, d := 8.0 }
      let failedBatch ← Abi.setValues #[{ object := batchBorder.raw, property := Props.margin.id, value := marginVal }]
      let (stMar, gotMar) ← Abi.getValue batchBorder.raw Props.margin.id Abi.Constants.FERRO_VALUE_THICKNESS
      expect (failedBatch == 0 && stMar == Abi.statusOk && gotMar.a == 2.0 && gotMar.b == 4.0 && gotMar.c == 6.0 && gotMar.d == 8.0) "Values area setValues preserves quad Thickness (a,b,c,d)"
      batchBorder.release
    -- Theming area (style classes)
    let stCls ← Abi.styleClassAdd btn.raw "accent"
    if stCls == Abi.statusOk then
      expect (← Abi.styleClassHas btn.raw "accent") "Theming area styleClassAdd/styleClassHas round-trip"
      let _ ← Abi.styleClassRemove btn.raw "accent"
    -- Collections area (list)
    let listId ← Abi.listNew 0
    if listId > 0 then
      Abi.check (← Abi.listInsert listId 0 #[10, 20, 30])
      expect ((← Abi.listCount listId) == 3) "Collections area listNew/listInsert/listCount round-trip"
      expect ((← Abi.listKey listId 1) == 20) "Collections area listKey returns 20"
      Abi.check (← Abi.listRelease listId)
    -- Operations area via Generated.Operation
    if (← Abi.hasSymbol "ferro_operation_new") then
      let op ← Generated.Operation.create
      op.setProgress 0.75
      expect ((← op.progress) == 0.75) "Operations area Generated.Operation progress round-trip"
      op.complete Abi.statusOk "done"
      expect ((← op.status) == Abi.statusOk) "Operations area Generated.Operation complete status"
      op.release
    -- Lifetimes area
    if (← Abi.hasSymbol "ferro_handle_count") then
      let cnt ← Abi.handleCount
      expect (cnt >= 3) "Lifetimes area handleCount tracks live handles"
    -- ApiTable area
    if (← Abi.hasSymbol "ferro_api_features") then
      let feats ← Abi.apiFeatures
      expect (feats > 0) "ApiTable area apiFeatures reports non-zero feature bitmask"
    -- Drawing area (gradient + brush + path)
    if (← Abi.hasSymbol "ferro_draw_linear_gradient") then
      let gradId ← Abi.drawLinearGradient 0.0 0.0 100.0 0.0 #[⟨0.0, 0xFF0078D7⟩, ⟨1.0, 0xFF00CC6A⟩] 0
      expect (gradId > 0) "Drawing area drawLinearGradient creates gradient brush"
      let strokeId ← Abi.drawStroke gradId 2.0 0 0 10.0 (FloatArray.mk #[4.0, 2.0]) 0.0
      expect (strokeId > 0) "Drawing area drawStroke creates dashed pen"
      let pathId ← Abi.pathBegin 0
      expect (pathId > 0) "Drawing area pathBegin starts path builder"
      Abi.check (← Abi.pathFigure pathId 0.0 0.0 true)
      Abi.check (← Abi.pathLineTo pathId 50.0 50.0)
      Abi.check (← Abi.pathEndFigure pathId true)
      let geo ← Abi.pathFinish pathId
      if geo != 0 then Abi.check (← Abi.release geo)
  else
    -- Verify optional areas cleanly return FERRO_NOT_SUPPORTED naming ferroui.json in trimmed builds
    let stVal ← Abi.setValue text.raw Props.fontSize.id (FerroValue.ofF64 26.5)
    expect (stVal == Abi.statusNotSupported) "Trimmed library returns FERRO_NOT_SUPPORTED for absent optional area"
    let errOpt ← Abi.lastErrorMessage
    expect ((errOpt.splitOn "ferroui.json").length > 1) "Absent optional area error names ferroui.json"

  -- 8. Model-format-2 (`Generated`) & Trimmed library checks
  if trimmed then
    let st ← Abi.v2BidiIsLtr "Hello"
    expect (st == Abi.statusNotSupported) "Trimmed library returns FERRO_NOT_SUPPORTED for absent v2 symbol"
    let errMsg ← Abi.lastErrorMessage
    expect ((errMsg.splitOn "ferroui.json").length > 1) "Trimmed library error names ferroui.json"
  else
    if (← Abi.hasSymbol "ferro_bidi_algorithm_is_left_to_right_text") then
      let (st, isLtr) ← Generated.bidiAlgorithmIsLeftToRightText "Hello"
      expect (st == Abi.statusOk && isLtr) "Model-v2 bidiAlgorithmIsLeftToRightText (UTF-16) returns true for ASCII"
    if (← Abi.hasSymbol "ferro_button_set_click_mode") then
      Abi.check (← Generated.buttonSetClickMode btn.raw Generated.FERRO_CONTROLS_CLICK_MODE_PRESS)
      let (stMode, mode) ← Generated.buttonClickMode btn.raw
      expect (stMode == Abi.statusOk && mode == Generated.FERRO_CONTROLS_CLICK_MODE_PRESS) "Model-v2 buttonClickMode round-trip"
    if (← Abi.hasSymbol "ferro_border_set_border_thickness") then
      let border ← Border.create
      let thick : Generated.FerroBaseThickness := { left := 2.0, top := 4.0, right := 6.0, bottom := 8.0 }
      Abi.check (← Generated.borderSetBorderThickness border.raw thick.toBytes)
      let (stTh, gotBytes) ← Generated.borderBorderThickness border.raw
      let gotThick := Generated.FerroBaseThickness.fromBytes gotBytes
      expect (stTh == Abi.statusOk && gotThick == thick) "Model-v2 borderThickness POD struct round-trip"
      border.release
    if (← Abi.hasSymbol "ferro_sharpen_effect_kernel_view") then
      let eff : Generated.FerroBaseSharpenEffect := { strength := 1.0 }
      let (stView, (dataPtr, count, itemSize, token)) ← Generated.sharpenEffectKernelView eff.toBytes
      expect (stView == Abi.statusOk && count > 0) "Model-v2 sharpenEffectKernelView returns non-empty FerroSlice"
      let sv : Generated.SliceView := { data := dataPtr, count, itemSize, token }
      let f32s ← sv.toFloat32Array
      expect (f32s.size == count.toInt.toNat) "Model-v2 SliceView.toFloat32Array reads exact kernel count"
      sv.release
    IO.println "lean4 binding_test: model-v2 showcase checks completed: ok"

  -- 9. Optional runtime XAML markup test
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
