/-!
  # FerroLean.Src.Dock.FerroDockModel.Runtime
-/

namespace FerroLean.Src.Dock.FerroDockModel.Runtime

-- 23. src/Dock/FerroDock.Runtime (`value_bridge.rs:L37-96`)
inductive BridgeVal | native (id : Nat) | scalar (v : Int)
  deriving Repr, DecidableEq

def toSourceBridge (v : BridgeVal) : BridgeVal := v

def fromSourceBridge (v : BridgeVal) : BridgeVal := v

theorem dock_runtime_value_bridge_roundtrip (v : BridgeVal) :
    fromSourceBridge (toSourceBridge v) = v := rfl

end FerroLean.Src.Dock.FerroDockModel.Runtime
