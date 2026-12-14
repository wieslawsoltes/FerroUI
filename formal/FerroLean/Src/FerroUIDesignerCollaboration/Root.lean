/-!
  # FerroLean.Src.FerroUIDesignerCollaboration.Root
-/

namespace FerroLean.Src.FerroUIDesignerCollaboration.Root

/-- **Causal-Space Neighbor Transitivity Theorem** (`Designer.Collaboration/document.rs` `validate_neighbors`):
    The neighbor check `l₂ - l₁ ≥ s₂ - s₁` is equivalent to monotonicity of the slack `(l - s)`,
    so checking ONLY immediate predecessor and successor in sequence order implies the causal-space
    inequality holds for ALL pairs `(op_i, op_j)` of that actor! -/
theorem designer_crdt_causal_space_transitive (l1 s1 l2 s2 l3 s3 : Int)
    (h12 : l2 - l1 ≥ s2 - s1) (h23 : l3 - l2 ≥ s3 - s2) :
    l3 - l1 ≥ s3 - s1 := by
  omega

/-- `UndoAttribute` strict Lamport causality (`expected_writer.lamport < op.lamport`) forbids self-undo cycles. -/
theorem designer_crdt_undo_irreflexive (l : Nat) : ¬(l < l) := Nat.lt_irrefl l

end FerroLean.Src.FerroUIDesignerCollaboration.Root
