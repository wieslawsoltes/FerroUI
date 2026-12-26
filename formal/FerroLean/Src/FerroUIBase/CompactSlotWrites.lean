import FerroLean.Src.FerroUIBase.CompactSlotSteps

/-!
  # FerroLean.Src.FerroUIBase.CompactSlotWrites

  Writes to a value store, into a slot or into the rare block, keep what a reader of its memory relies on, and with
  them every history does (`src/FerroUI.Base/property_store/value_store.rs`).
-/

namespace FerroLean.Src.FerroUIBase.CompactSlotWrites
open FerroLean.Src.FerroUIBase.CompactSlotStore FerroLean.Src.FerroUIBase.CompactSlotInvariant
open FerroLean.Src.FerroUIBase.CompactSlotSteps

variable {wide : Nat → Bool} {s : Store}

theorem replace_lane_is_sound (h : Sound wide s) (i id value : Nat) (used : i < s.len) (mine : (s.lanes i).id = id) :
    Sound wide (replaceLane wide s i id value) := by
  unfold replaceLane
  split
  · exact { h with }
  · rename_i narrow
    have inPlace : (s.lanes i).arena = false := by rw [h.form i used, mine]; simpa using narrow
    have idOf : ∀ j, (if j = i then { s.lanes i with word := value } else s.lanes j).id = (s.lanes j).id := by
      intro j; split
      · rename_i e; rw [e]
      · rfl
    have arenaOf : ∀ j, (if j = i then { s.lanes i with word := value } else s.lanes j).arena = (s.lanes j).arena := by
      intro j; split
      · rename_i e; rw [e]
      · rfl
    have wordOf : ∀ j, (s.lanes j).arena = true →
        (if j = i then { s.lanes i with word := value } else s.lanes j) = s.lanes j := by
      intro j hj
      rw [ite_eq_right (fun e => by rw [e, inPlace] at hj; cases hj)]
    exact {
      small := h.small
      low := fun j hj => by simp only [idOf]; exact h.low j hj
      rest := fun j hj => by simp only; rw [ite_eq_right (by simp only at hj; omega)]; exact h.rest j hj
      once := fun a b ha hb e => by simp only [idOf] at e; exact h.once a b ha hb e
      laneSeen := fun j hj => by simp only [idOf]; exact h.laneSeen j hj
      rareSeen := h.rareSeen
      apart := fun k hk j hj => by simp only [idOf]; exact h.apart k hk j hj
      rareOnce := h.rareOnce, flag := h.flag, block := h.block
      form := fun j hj => by simp only [idOf, arenaOf]; exact h.form j hj
      cellLow := fun j hj ha => by simp only [arenaOf] at ha; simp only [wordOf j ha]; exact h.cellLow j hj ha
      cellOnce := fun a b ha hb aa ab e => by
        simp only [arenaOf] at aa ab; simp only [wordOf a aa, wordOf b ab] at e
        exact h.cellOnce a b ha hb aa ab e }

theorem add_lane_is_sound (h : Sound wide s) (id value : Nat) (room : s.len < 8) (low : id < noId)
    (noLane : ∀ i, i < s.len → (s.lanes i).id ≠ id) (noRare : id ∉ s.rare.map (·.1)) :
    Sound wide (addLane wide s id value) := by
  have wider : ∀ k, seen s.presence k = true → seen (s.presence ||| bit id) k = true := by
    intro k hk; rw [seen_or, hk]; rfl
  have own : seen (s.presence ||| bit id) id = true := by rw [seen_or]; simp
  -- The new lane by itself.
  have newId : (if wide id then (⟨id, true, s.next⟩ : Lane) else ⟨id, false, value⟩).id = id := by split <;> rfl
  have newArena : (if wide id then (⟨id, true, s.next⟩ : Lane) else ⟨id, false, value⟩).arena = wide id := by
    split <;> rename_i c <;> simp [c]
  have newWord : (if wide id then (⟨id, true, s.next⟩ : Lane) else ⟨id, false, value⟩).arena = true →
      (if wide id then (⟨id, true, s.next⟩ : Lane) else ⟨id, false, value⟩).word = s.next ∧ wide id = true := by
    intro a; rw [newArena] at a; simp [a]
  have turn : ∀ i, i < s.len + 1 → (i = s.len ∧ (addLane wide s id value).lanes i =
      if wide id then ⟨id, true, s.next⟩ else ⟨id, false, value⟩) ∨ (i < s.len ∧ (addLane wide s id value).lanes i = s.lanes i) := by
    intro i hi
    by_cases c : i = s.len
    · exact .inl ⟨c, by simp [addLane, c]⟩
    · exact .inr ⟨by omega, by simp [addLane, c]⟩
  have nextUp : s.next ≤ (addLane wide s id value).next := by simp only [addLane]; split <;> omega
  constructor
  · simp only [addLane]; omega
  · intro i hi
    rcases turn i hi with ⟨_, e⟩ | ⟨c, e⟩
    · rw [e, newId]; exact low
    · rw [e]; exact h.low i c
  · intro i hi
    have : s.len + 1 ≤ i := hi
    simp only [addLane]; rw [ite_eq_right (by omega)]; exact h.rest i (by omega)
  · intro i j hi hj same
    rcases turn i hi with ⟨ci, ei⟩ | ⟨ci, ei⟩ <;> rcases turn j hj with ⟨cj, ej⟩ | ⟨cj, ej⟩ <;> rw [ei, ej] at same
    · omega
    · rw [newId] at same; exact absurd same.symm (noLane j cj)
    · rw [newId] at same; exact absurd same (noLane i ci)
    · exact h.once i j ci cj same
  · intro i hi
    rcases turn i hi with ⟨_, e⟩ | ⟨c, e⟩
    · rw [e, newId]; exact own
    · rw [e]; exact wider _ (h.laneSeen i c)
  · exact fun k hk => wider _ (h.rareSeen k hk)
  · intro k hk i hi
    rcases turn i hi with ⟨_, e⟩ | ⟨c, e⟩
    · rw [e, newId]; exact fun q => noRare (q ▸ hk)
    · rw [e]; exact h.apart k hk i c
  · exact h.rareOnce
  · exact h.flag
  · exact h.block
  · intro i hi
    rcases turn i hi with ⟨_, e⟩ | ⟨c, e⟩
    · rw [e, newId, newArena]
    · rw [e]; exact h.form i c
  · intro i hi a
    rcases turn i hi with ⟨_, e⟩ | ⟨c, e⟩
    · rw [e] at a ⊢
      rw [(newWord a).1]; simp [addLane, (newWord a).2]
    · rw [e] at a ⊢; exact Nat.lt_of_lt_of_le (h.cellLow i c a) nextUp
  · intro i j hi hj ai aj same
    rcases turn i hi with ⟨ci, ei⟩ | ⟨ci, ei⟩ <;> rcases turn j hj with ⟨cj, ej⟩ | ⟨cj, ej⟩ <;>
      rw [ei] at ai same <;> rw [ej] at aj same
    · omega
    · rw [(newWord ai).1] at same; have := h.cellLow j cj aj; omega
    · rw [(newWord aj).1] at same; have := h.cellLow i ci ai; omega
    · exact h.cellOnce i j ci cj ai aj same

theorem promote_is_sound (h : Sound wide s) (id : Nat) : Sound wide (promote wide s id) := by
  unfold promote
  split
  · rename_i i found
    obtain ⟨used, mine⟩ := (find_lane_iff h id i).mp found
    refine insert_rare_is_sound (take_lane_is_sound h i used) id _ ?_ (fun hk => h.apart id hk i used mine)
    intro j hj; rw [← mine]; exact taken_id_is_gone h i used j hj
  · exact h

/-- After a promotion no slot has the property. -/
theorem promoted_has_no_lane (h : Sound wide s) (id : Nat) (i : Nat) (hi : i < (promote wide s id).len) :
    ((promote wide s id).lanes i).id ≠ id := by
  cases found : findLane s id with
  | some j =>
    obtain ⟨used, mine⟩ := (find_lane_iff h id j).mp found
    have shape : promote wide s id = insertRare (takeLane s j) id (readLane wide s j id) := by simp [promote, found]
    rw [shape] at hi ⊢
    rw [← mine]; exact taken_id_is_gone h j used i hi
  | none =>
    have shape : promote wide s id = s := by simp [promote, found]
    rw [shape] at hi ⊢
    exact (find_lane_none h id).mp found i hi

theorem write_rare_is_sound (h : Sound wide s) (id value : Nat) : Sound wide (writeRare wide s id value) := by
  have p := promote_is_sound h id
  unfold writeRare
  simp only
  split
  · exact set_rare_is_sound p id value
  · rename_i none_
    refine insert_rare_is_sound p id value (promoted_has_no_lane h id) ((rare_of_none_iff p id).mp ?_)
    simpa using none_

theorem step_is_sound (h : Sound wide s) (op : Op) : Sound wide (step wide s op) := by
  cases op with
  | write id value free =>
    simp only [step, slot_of_is_find_lane h]
    split
    · rename_i i found
      exact replace_lane_is_sound h i id value ((find_lane_iff h id i).mp found).1 ((find_lane_iff h id i).mp found).2
    · rename_i none_
      split
      · exact set_rare_is_sound h id value
      · split
        · rename_i fits
          exact add_lane_is_sound h id value fits.1 fits.2.1 ((find_lane_none h id).mp none_)
            ((rare_of_none_iff h id).mp (by simpa using fits.2.2.2.2))
        · exact write_rare_is_sound h id value
  | setCurrent id value => exact write_rare_is_sound h id value
  | clear id =>
    simp only [step, slot_of_is_find_lane h]
    split
    · rename_i i found; exact take_lane_is_sound h i ((find_lane_iff h id i).mp found).1
    · split
      · exact remove_rare_is_sound h id
      · exact h
  | promote id => exact promote_is_sound h id
  | makeRare => exact { h with block := fun _ => rfl }

/-- Every state a store can be in between two steps is one that can be read in place. -/
theorem every_store_is_sound (ops : List Op) : Sound wide (run wide ops) := by
  suffices ∀ s, Sound wide s → Sound wide (ops.foldl (step wide) s) from this _ new_is_sound
  induction ops with
  | nil => exact fun _ h => h
  | cons op rest ih => exact fun _ h => ih _ (step_is_sound h op)

end FerroLean.Src.FerroUIBase.CompactSlotWrites
