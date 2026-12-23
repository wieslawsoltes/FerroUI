/-!
  # FerroLean.Src.FerroUIDesignerCore.RootPart02
-/

namespace FerroLean.Src.FerroUIDesignerCore.RootPart02

structure Hist where
  limit : Nat
  undo : List (Nat × Nat)
  redo : List (Nat × Nat)
  deriving DecidableEq

def Hist.commit (h : Hist) (before after : Nat) : Hist :=
  let u := (before, after) :: h.undo
  ⟨h.limit, u.take h.limit, []⟩

def Hist.doUndo (h : Hist) : Option Nat × Hist :=
  match h.undo with
  | [] => (none, h)
  | (b, a) :: tl => (some b, ⟨h.limit, tl, ((b, a) :: h.redo).take h.limit⟩)

def Hist.doRedo (h : Hist) : Option Nat × Hist :=
  match h.redo with
  | [] => (none, h)
  | (b, a) :: tl => (some a, ⟨h.limit, ((b, a) :: h.undo).take h.limit, tl⟩)

theorem source_history_bounded_undo_redo_roundtrip (h : Hist) (b a : Nat) (hl : 0 < h.limit) :
    (h.commit b a).undo.length ≤ h.limit ∧
    (h.commit b a).redo = [] ∧
    ((h.commit b a).doUndo).1 = some b ∧
    (((h.commit b a).doUndo).2.doRedo).1 = some a := by
  rcases h with ⟨lim, u, r⟩
  dsimp only at hl
  cases lim with
  | zero => omega
  | succ k =>
    refine ⟨?_, rfl, rfl, rfl⟩
    simp only [Hist.commit, List.take_succ_cons, List.length_cons]
    have hle := List.length_take_le k u
    omega

end FerroLean.Src.FerroUIDesignerCore.RootPart02
