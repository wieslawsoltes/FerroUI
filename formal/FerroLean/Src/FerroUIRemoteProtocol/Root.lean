/-!
  # FerroLean.Src.FerroUIRemoteProtocol.Root
-/

namespace FerroLean.Src.FerroUIRemoteProtocol.Root

/-- Checked BSON `digested` accounting (fixes BUG 3 in `metsys_bson.rs`!):
    rejecting `read < 0` or `digested + read ≥ docLen` eliminates `i32` overflow panic & wraparound! -/
def bsonCheckedAdvance (digested read docLen : Int) : Option Int :=
  if digested < 0 ∨ read < 0 ∨ docLen ≤ 0 then none
  else if digested + read < docLen then some (digested + read)
  else none

theorem remote_bson_checked_advance_safe (digested read docLen next : Int)
    (h : bsonCheckedAdvance digested read docLen = some next) :
    0 ≤ next ∧ next < docLen ∧ digested ≤ next := by
  unfold bsonCheckedAdvance at h
  split at h
  · contradiction
  · split at h
    · cases h; omega
    · contradiction

end FerroLean.Src.FerroUIRemoteProtocol.Root
