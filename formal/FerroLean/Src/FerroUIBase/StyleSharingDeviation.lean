import FerroLean.Src.FerroUIBase.StyleCases

/-!
  # FerroLean.Src.FerroUIBase.StyleSharingDeviation

  The deviation from upstream for frames that elements share (`docs/porting/DEVIATIONS.md`): an element gets a style only
  where its own condition holds, whoever was styled before. The frames are the same as upstream's unless upstream gives
  an element with a condition the frame of one without.
-/

namespace FerroLean.Src.FerroUIBase.StyleSharingDeviation
open FerroLean.Src.FerroUIBase.StyleDocuments FerroLean.Src.FerroUIBase.StyleMachine FerroLean.Src.FerroUIBase.StyleCases

/-- A frame without a condition: it is the one that is shared. -/
def Unconditional (f : Frame) : Prop := f.rank = 9 + f.kind ∧ f.on = true

theorem frames_of_a_kind_have_its_rank (kind : Nat) (h : Hit) (k : kind ≤ 2) :
    (frameOf kind h).rank / 3 = 3 ↔ Unconditional (frameOf kind h) := by
  cases c : h.when_ <;> simp [Unconditional, frameOf, rankOf, c, StyleSelectors.Match.truth] <;> omega

/-- Upstream gives an element the same frames as FerroUI, unless it has a condition for a style of which some element before
    it left a frame without one. `known`: the styles that have left a frame. -/
theorem shared_frames_are_the_same_without_a_condition (apart : List Nat) (frames : List Frame) (known : List (Nat × Nat))
    (once : (frames.map (fun f => (f.style, f.kind))).Nodup)
    (free : ∀ f, f ∈ frames → known.contains (f.style, f.kind) = true → apart.contains f.style = false → Unconditional f) :
    (share apart known frames).1 = frames := by
  induction frames generalizing known with
  | nil => rfl
  | cons f rest ih =>
    obtain ⟨out, once⟩ := List.nodup_cons.mp once
    have later : ∀ g, g ∈ rest → known.contains (g.style, g.kind) = true → apart.contains g.style = false → Unconditional g :=
      fun g hg => free g (List.mem_cons_of_mem _ hg)
    unfold share
    by_cases a : apart.contains f.style = true
    · simp only [a, ite_true]; rw [ih known once later]
    · have a' : apart.contains f.style = false := by simpa using a
      by_cases k : known.contains (f.style, f.kind) = true
      · obtain ⟨rank, on⟩ := free f (List.mem_cons_self ..) k a'
        simp only [a', k, ite_true, Bool.false_eq_true, ite_false]
        rw [ih known once later, ← rank, ← on]
      · simp only [a', k, Bool.false_eq_true, ite_false]
        split
        · rw [ih _ once (fun g hg has => ?_)]
          simp only [List.contains_iff_mem, List.mem_append, List.mem_singleton, Prod.mk.injEq] at has
          rcases has with has | ⟨s, t⟩
          · exact later g hg (by simpa using has)
          · exact absurd (List.mem_map.mpr ⟨g, hg, by rw [s, t]⟩) out
        · rw [ih known once later]

/-- A style for an exact type, or for another one with a class: upstream has it on at the second element without the class. -/
theorem upstream_loses_the_condition_to_who_was_first :
    let rule_ := Doc.style 1 (some (.or (node 0 [0]) (.node .any (some (0, true)) none []))) [] (.style 2 (some .nesting) [(1, .plain 6)] .done .done) .done
    let run := fun up => ({ pair [rule_] with asUpstream := up }).run [.enter 1]
    (((run true).value 3 1, ((run true).store 3).priorityOf 1), ((run false).value 3 1, ((run false).store 3).priorityOf 1)) =
      ((6, 3), (101, 99)) := by decide

end FerroLean.Src.FerroUIBase.StyleSharingDeviation
