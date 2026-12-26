import FerroLean.Src.FerroUIBase.CompactSlotInvariant

/-!
  # FerroLean.Src.FerroUIBase.CompactSlotSteps

  Each step of a value store keeps what a reader of its memory relies on (`CompactSlotInvariant`), so every state
  between two steps is one it can read (`src/FerroUI.Base/property_store/value_store.rs`).
-/

namespace FerroLean.Src.FerroUIBase.CompactSlotSteps
open FerroLean.Src.FerroUIBase.CompactSlotStore FerroLean.Src.FerroUIBase.CompactSlotInvariant

variable {wide : Nat → Bool} {s : Store}

theorem take_lane_is_sound (h : Sound wide s) (at_ : Nat) (used : at_ < s.len) : Sound wide (takeLane s at_) := by
  -- Which lane of before is behind a used lane of after.
  have from_ : ∀ i, i < s.len - 1 → ∃ j, j < s.len ∧ (takeLane s at_).lanes i = s.lanes j ∧ j ≠ at_ ∧
      (j = i ∨ (i = at_ ∧ j = s.len - 1)) := by
    intro i hi
    by_cases c : i = at_
    · refine ⟨s.len - 1, by omega, ?_, by omega, .inr ⟨c, rfl⟩⟩
      simp only [takeLane]; rw [ite_eq_right (by omega), ite_eq_left c]
    · refine ⟨i, by omega, ?_, c, .inl rfl⟩
      simp only [takeLane]; rw [ite_eq_right (by omega), ite_eq_right c]
  have same : ∀ i j a b, i < s.len - 1 → j < s.len - 1 → (a = i ∨ (i = at_ ∧ a = s.len - 1)) →
      (b = j ∨ (j = at_ ∧ b = s.len - 1)) → a = b → i = j := by omega
  have small := h.small
  constructor
  · simp only [takeLane]; omega
  · intro i hi
    obtain ⟨j, hj, e, _⟩ := from_ i hi
    rw [e]; exact h.low j hj
  · intro i hi
    simp only [takeLane] at hi ⊢
    by_cases c : i = s.len - 1
    · rw [ite_eq_left c]
    · rw [ite_eq_right c, ite_eq_right (by omega)]; exact h.rest i (by omega)
  · intro i j hi hj e
    obtain ⟨a, ha, ea, _, ca⟩ := from_ i hi
    obtain ⟨b, hb, eb, _, cb⟩ := from_ j hj
    rw [ea, eb] at e
    exact same i j a b hi hj ca cb (h.once a b ha hb e)
  · intro i hi
    have here : (takeLane s at_).len = s.len - 1 := rfl
    have member : ((takeLane s at_).lanes i).id ∈ usedIds (takeLane s at_) := (used_ids_mem _ _).mpr ⟨i, hi, rfl⟩
    have some_ : ¬(s.len - 1 = 0 ∧ s.rareFlag = false) := by rw [here] at hi; omega
    show seen (if s.len - 1 = 0 ∧ s.rareFlag = false then 0#64 else _) _ = true
    rw [ite_eq_right some_]
    exact mask_has_its_members _ _ (List.mem_append.mpr (.inl member))
  · intro id hid
    have on : s.rareFlag = true := by rw [h.flag]; cases hr : s.rare with
      | nil => rw [show (takeLane s at_).rare = s.rare from rfl, hr] at hid; simp at hid
      | cons => rfl
    show seen (if s.len - 1 = 0 ∧ s.rareFlag = false then 0#64 else _) _ = true
    rw [ite_eq_right (by simp [on])]
    refine mask_has_its_members _ _ (List.mem_append.mpr (.inr ?_))
    rw [on]; exact hid
  · intro id hid i hi
    obtain ⟨j, hj, e, _⟩ := from_ i hi
    rw [e]; exact h.apart id hid j hj
  · exact h.rareOnce
  · exact h.flag
  · exact h.block
  · intro i hi
    obtain ⟨j, hj, e, _⟩ := from_ i hi
    rw [e]; exact h.form j hj
  · intro i hi
    obtain ⟨j, hj, e, _⟩ := from_ i hi
    rw [e]; exact h.cellLow j hj
  · intro i j hi hj ai aj e
    obtain ⟨a, ha, ea, _, ca⟩ := from_ i hi
    obtain ⟨b, hb, eb, _, cb⟩ := from_ j hj
    rw [ea] at ai e; rw [eb] at aj e
    exact same i j a b hi hj ca cb (h.cellOnce a b ha hb ai aj e)

/-- The lane that went is the only one that had its number. -/
theorem taken_id_is_gone (h : Sound wide s) (at_ : Nat) (used : at_ < s.len) (i : Nat) (hi : i < (takeLane s at_).len) :
    ((takeLane s at_).lanes i).id ≠ (s.lanes at_).id := by
  simp only [takeLane] at hi ⊢
  intro e
  by_cases c : i = at_
  · rw [ite_eq_right (by omega), ite_eq_left c] at e
    have := h.once (s.len - 1) at_ (by omega) used e; omega
  · rw [ite_eq_right (by omega), ite_eq_right c] at e
    exact c (h.once i at_ (by omega) used e)

theorem insert_rare_is_sound (h : Sound wide s) (id value : Nat) (noLane : ∀ i, i < s.len → (s.lanes i).id ≠ id)
    (noRare : id ∉ s.rare.map (·.1)) : Sound wide (insertRare s id value) := by
  have wider : ∀ k, seen s.presence k = true → seen (s.presence ||| bit id) k = true := by
    intro k hk; rw [seen_or, hk]; rfl
  exact {
    small := h.small, low := h.low, rest := h.rest, once := h.once
    laneSeen := fun i hi => wider _ (h.laneSeen i hi)
    rareSeen := by
      intro k hk
      rcases List.mem_cons.mp hk with e | e
      · show seen (s.presence ||| bit id) k = true
        rw [seen_or, e]; simp
      · exact wider _ (h.rareSeen k e)
    apart := by
      intro k hk i hi
      rcases List.mem_cons.mp hk with e | e
      · rw [e]; exact noLane i hi
      · exact h.apart k e i hi
    rareOnce := List.nodup_cons.mpr ⟨noRare, h.rareOnce⟩
    flag := rfl, block := fun _ => rfl, form := h.form, cellLow := h.cellLow, cellOnce := h.cellOnce }

theorem remove_rare_is_sound (h : Sound wide s) (id : Nat) : Sound wide (removeRare s id) := by
  have less : ∀ k, k ∈ (s.rare.filter (fun e => e.1 != id)).map (·.1) → k ∈ s.rare.map (·.1) := by
    intro k hk
    obtain ⟨e, he, rfl⟩ := List.mem_map.mp hk
    exact List.mem_map.mpr ⟨e, (List.mem_filter.mp he).1, rfl⟩
  exact {
    small := h.small, low := h.low, rest := h.rest, once := h.once
    laneSeen := by
      intro i hi
      have : ¬((s.rare.filter (fun e => e.1 != id)).isEmpty = true ∧ s.len = 0) := by
        have : i < s.len := hi
        omega
      show seen (if _ then _ else _) _ = true
      rw [ite_eq_right this]
      exact mask_has_its_members _ _ (List.mem_append.mpr (.inl ((used_ids_mem s _).mpr ⟨i, hi, rfl⟩)))
    rareSeen := by
      intro k hk
      have : ¬((s.rare.filter (fun e => e.1 != id)).isEmpty = true ∧ s.len = 0) := by
        rintro ⟨e, _⟩
        have hk' : k ∈ (s.rare.filter (fun e => e.1 != id)).map (·.1) := hk
        rw [List.isEmpty_iff.mp e] at hk'; simp at hk'
      show seen (if _ then _ else _) _ = true
      rw [ite_eq_right this]
      exact mask_has_its_members _ _ (List.mem_append.mpr (.inr hk))
    apart := fun k hk i hi => h.apart k (less k hk) i hi
    rareOnce := (List.Sublist.map _ (List.filter_sublist (l := s.rare))).nodup h.rareOnce
    flag := rfl
    block := by
      intro on
      apply h.block
      rw [h.flag]
      cases hr : s.rare with
      | nil => simp [removeRare, hr] at on
      | cons => rfl
    form := h.form, cellLow := h.cellLow, cellOnce := h.cellOnce }

theorem set_rare_is_sound (h : Sound wide s) (id value : Nat) : Sound wide (setRare s id value) := by
  have keys : (setRare s id value).rare.map (·.1) = s.rare.map (·.1) := by
    simp only [setRare, List.map_map]
    apply List.map_congr_left
    intro e _
    simp only [Function.comp]
    split
    · rename_i c; exact c.symm
    · rfl
  exact {
    small := h.small, low := h.low, rest := h.rest, once := h.once, laneSeen := h.laneSeen
    rareSeen := by rw [keys]; exact h.rareSeen
    apart := by rw [keys]; exact h.apart
    rareOnce := by rw [keys]; exact h.rareOnce
    flag := by rw [show (setRare s id value).rareFlag = s.rareFlag from rfl, h.flag]; simp [setRare]
    block := h.block, form := h.form, cellLow := h.cellLow, cellOnce := h.cellOnce }

/-- The mask after a value went (`rebuild_bloom_mask_with_rare`): the bits of what the style and the template of the element give
(`given_presence`), and those of the numbers it has a value of its own for. Where it has none left, the first two are written alone. -/
def maskAfter (style template : BitVec 64) (own : List Nat) : BitVec 64 :=
  if own = [] then style ||| template else (style ||| template) ||| maskOf own

theorem seen_or_mask (a b : BitVec 64) (id : Nat) : seen (a ||| b) id = (seen a id || seen b id) := by
  simp only [seen_is_the_bit, BitVec.getLsbD_or]

/-- A value of the style or of the template is seen whatever values of its own the element had and has: also when the last one went. -/
theorem what_is_given_stays_seen (style template : BitVec 64) (own : List Nat) (id : Nat)
    (given : seen style id = true ∨ seen template id = true) : seen (maskAfter style template own) id = true := by
  have both : seen (style ||| template) id = true := by
    rw [seen_or_mask]
    rcases given with h | h <;> simp [h]
  unfold maskAfter
  split
  · exact both
  · rw [seen_or_mask, both, Bool.true_or]

end FerroLean.Src.FerroUIBase.CompactSlotSteps
