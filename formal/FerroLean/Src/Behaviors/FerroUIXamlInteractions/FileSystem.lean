/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractions.FileSystem
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractions.FileSystem

inductive FsChange | created | deleted | changed deriving DecidableEq

structure FsEntry where
  isDir : Bool
  stamp : Nat
  deriving DecidableEq

def classifyFs : Option FsEntry → Option FsEntry → Option FsChange
  | none, some _ => some .created
  | some _, none => some .deleted
  | some p, some c => if !c.isDir && decide (p ≠ c) then some .changed else none
  | none, none => none

theorem fs_watcher_diff_noop_and_dirs_never_changed (e : Option FsEntry) (p : FsEntry) (st : Nat) :
    classifyFs e e = none ∧
    classifyFs (some p) (some ⟨true, st⟩) = none := by
  cases e with
  | none => exact ⟨rfl, rfl⟩
  | some x => simp [classifyFs]

end FerroLean.Src.Behaviors.FerroUIXamlInteractions.FileSystem
