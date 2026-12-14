/-!
  # FerroLean.Src.FerroUIMcp.Root
-/

namespace FerroLean.Src.FerroUIMcp.Root

/-- `FerroUI.Mcp` 4-state atomic session automaton (`0=Uninit, 1=Init, 2=Ready, 3=Closed`). -/
inductive McpEvent | initialize | initialized | ping | method | close deriving DecidableEq, Repr

def mcpStep (state : Nat) (ev : McpEvent) : Nat × Bool :=
  match ev with
  | .close => (3, true)
  | .ping  => if state < 3 then (state, true) else (3, false)
  | .initialize  => if state == 0 then (1, true) else (state, false)
  | .initialized => if state == 1 then (2, true) else (state, false)
  | .method      => if state == 2 then (2, true) else (state, false)

/-- **MCP Session Automaton Safety Theorem**:
    1. `Closed(3)` is strictly absorbing (never re-opens),
    2. `method` calls are accepted IFF `state = 2 (Ready)`,
    3. State never regresses (`state' ≥ state`). -/
theorem mcp_session_automaton_sound (state : Nat) (hState : state ≤ 3) (ev : McpEvent) :
    let (s', ok) := mcpStep state ev
    state ≤ s' ∧ s' ≤ 3 ∧
    (state = 3 → s' = 3) ∧
    (ev = .method → (ok = true ↔ state = 2)) := by
  have hCases : state = 0 ∨ state = 1 ∨ state = 2 ∨ state = 3 := by omega
  rcases hCases with rfl | rfl | rfl | rfl <;> cases ev <;> decide

end FerroLean.Src.FerroUIMcp.Root
