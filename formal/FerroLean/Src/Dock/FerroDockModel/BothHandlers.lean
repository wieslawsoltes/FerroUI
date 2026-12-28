/-!
  # FerroLean.Src.Dock.FerroDockModel.BothHandlers

  A read-only list has two kinds of handlers for its changes, one that knows the type of the items and one that does not
  (`src/Dock/FerroDock.Model/collections/read_only_observable_collection.rs`). Each has the number at which it was added. A change goes over both lists at
  once, and takes from the one whose next handler was added first.

  * Every handler hears the change once.
  * They hear it in the order in which they were added, as with one list.
-/

namespace FerroLean.Src.Dock.FerroDockModel.BothHandlers

/-- `ReadOnlyObservableCollection::forward`: the numbers of the handlers in the order in which they hear a change. -/
def told : List Nat → List Nat → List Nat
  | [], untyped => untyped
  | typed, [] => typed
  | first :: typed, second :: untyped =>
    if first < second then first :: told typed (second :: untyped) else second :: told (first :: typed) untyped
termination_by typed untyped => typed.length + untyped.length

theorem everyone_hears_it_once (typed untyped : List Nat) : (told typed untyped).Perm (typed ++ untyped) := by
  induction typed, untyped using told.induct with
  | case1 untyped => simp [told]
  | case2 typed some => cases typed <;> simp [told]
  | case3 first typed second untyped before ih =>
    rw [told, ite_eq_left before]
    exact ih.cons first
  | case4 first typed second untyped after ih =>
    rw [told, ite_eq_right after]
    exact (ih.cons second).trans List.perm_middle.symm

theorem in_the_order_they_were_added (typed untyped : List Nat) (sorted : typed.Pairwise (· < ·)) (also_sorted : untyped.Pairwise (· < ·)) :
    (told typed untyped).Pairwise (· ≤ ·) := by
  induction typed, untyped using told.induct with
  | case1 untyped => simpa only [told] using also_sorted.imp Nat.le_of_lt
  | case2 typed some => cases typed <;> simp only [told] <;> exact sorted.imp Nat.le_of_lt
  | case3 first typed second untyped before ih =>
    rw [told, ite_eq_left before]
    rw [List.pairwise_cons] at sorted
    refine List.pairwise_cons.mpr ⟨fun other inside => ?_, ih sorted.2 also_sorted⟩
    rcases List.mem_append.mp ((everyone_hears_it_once _ _).mem_iff.mp inside) with own | theirs
    · exact Nat.le_of_lt (sorted.1 other own)
    · rcases List.mem_cons.mp theirs with same | later
      · omega
      · have := (List.pairwise_cons.mp also_sorted).1 other later; omega
  | case4 first typed second untyped after ih =>
    rw [told, ite_eq_right after]
    rw [List.pairwise_cons] at also_sorted
    refine List.pairwise_cons.mpr ⟨fun other inside => ?_, ih sorted also_sorted.2⟩
    rcases List.mem_append.mp ((everyone_hears_it_once _ _).mem_iff.mp inside) with theirs | own
    · rcases List.mem_cons.mp theirs with same | later
      · omega
      · have := (List.pairwise_cons.mp sorted).1 other later; omega
    · exact Nat.le_of_lt (also_sorted.1 other own)

end FerroLean.Src.Dock.FerroDockModel.BothHandlers
