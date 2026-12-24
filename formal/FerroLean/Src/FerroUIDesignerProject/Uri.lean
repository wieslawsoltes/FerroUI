/-!
  # FerroLean.Src.FerroUIDesignerProject.Uri
-/

namespace FerroLean.Src.FerroUIDesignerProject.Uri

inductive UriSeg | empty | dot | parent | normal (n : Nat) deriving DecidableEq

def normSegsAcc (acc : List Nat) : List UriSeg → Option (List Nat)
  | [] => some acc.reverse
  | .empty :: tl | .dot :: tl => normSegsAcc acc tl
  | .normal n :: tl => normSegsAcc (n :: acc) tl
  | .parent :: tl => match acc with
    | [] => none
    | _ :: rest => normSegsAcc rest tl

theorem norm_segs_acc_normals (acc xs : List Nat) :
    normSegsAcc acc (xs.map UriSeg.normal) = some (acc.reverse ++ xs) := by
  induction xs generalizing acc with
  | nil => simp [normSegsAcc]
  | cons x tl ih =>
    simp [normSegsAcc, ih, List.append_assoc]

theorem windows_uri_normalize_rejects_root_escape_and_idempotent (xs : List Nat) :
    normSegsAcc [] [.parent] = none ∧
    normSegsAcc [] (xs.map UriSeg.normal) = some xs := by
  refine ⟨rfl, ?_⟩
  simpa using norm_segs_acc_normals [] xs

end FerroLean.Src.FerroUIDesignerProject.Uri
