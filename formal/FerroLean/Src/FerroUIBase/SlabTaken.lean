/-!
  # FerroLean.Src.FerroUIBase.SlabTaken

  Values larger than eight bytes lie in slabs of the thread (`src/FerroUI.Base/property_store/compact_store.rs`). The steps that do not depend on
  the type of the value are compiled once: `new_slab` gives a slab, `free_slab` takes it back, and the value is read out of the slab after that.

  * Two values never have the same slab, for every history of values that come and go.
  * What is read out of a slab after it is free is the value: nothing is written between, as the arena is of one thread and the read is next.
-/

namespace FerroLean.Src.FerroUIBase.SlabTaken

structure Arena where
  /-- What lies in each slab, also in a free one. -/
  cells : Nat → Nat := fun _ => 0
  free : List Nat := []
  next : Nat := 0
  /-- The slabs with a value, and which. -/
  live : List (Nat × Nat) := []

def put (a : Arena) (slab value : Nat) : Arena :=
  { a with cells := fun at_ => if at_ = slab then value else a.cells at_, live := (slab, value) :: a.live }

/-- `new_slab` and the write into it. -/
def store (a : Arena) (value : Nat) : Arena := match a.free with
  | slab :: rest => put { a with free := rest } slab value
  | [] => put { a with next := a.next + 1 } a.next value

/-- `free_slab`. -/
def give (a : Arena) (slab : Nat) : Arena := { a with free := slab :: a.free, live := a.live.filter (fun one => one.1 != slab) }

inductive Op where
  | store (value : Nat)
  | take (slab : Nat)

def step (a : Arena) : Op → Arena
  | .store value => store a value
  | .take slab => if slab ∈ a.live.map (·.1) then give a slab else a

def run (ops : List Op) : Arena := ops.foldl step {}

structure Sound (a : Arena) : Prop where
  own : ∀ one ∈ a.live, a.cells one.1 = one.2
  once : (a.live.map (·.1) ++ a.free).Nodup
  low : ∀ slab ∈ a.live.map (·.1) ++ a.free, slab < a.next

theorem put_is_sound (a : Arena) (slab value : Nat) (own : ∀ one ∈ a.live, a.cells one.1 = one.2)
    (once : (slab :: (a.live.map (·.1) ++ a.free)).Nodup) (low : ∀ s ∈ slab :: (a.live.map (·.1) ++ a.free), s < a.next) :
    Sound (put a slab value) where
  own := by
    intro one has
    rcases List.mem_cons.1 has with new | old
    · subst new; simp [put]
    · have other : one.1 ≠ slab := fun same => (List.nodup_cons.1 once).1 (List.mem_append_left _ (List.mem_map.2 ⟨one, old, same⟩))
      simp [put, other, own one old]
  once := once
  low := low

theorem store_is_sound (a : Arena) (value : Nat) (sound : Sound a) : Sound (store a value) := by
  have once := sound.once
  have low := sound.low
  unfold store
  split
  · rename_i slab rest is
    rw [is] at once low
    exact put_is_sound _ slab value sound.own (List.perm_middle.nodup_iff.1 once) (fun s has => low s (List.perm_middle.mem_iff.2 has))
  · refine put_is_sound _ a.next value sound.own (List.nodup_cons.2 ⟨fun has => Nat.lt_irrefl _ (low _ has), once⟩) ?_
    intro s has
    show s < a.next + 1
    rcases List.mem_cons.1 has with new | old
    · omega
    · have := low s old; omega

theorem give_is_sound (a : Arena) (slab : Nat) (there : slab ∈ a.live.map (·.1)) (sound : Sound a) : Sound (give a slab) := by
  have ⟨lives, frees, apart⟩ := List.nodup_append.1 sound.once
  have kept : ∀ s, s ∈ (a.live.filter (fun one => one.1 != slab)).map (·.1) → s ∈ a.live.map (·.1) ∧ s ≠ slab := by
    intro s has
    obtain ⟨one, stays, is⟩ := List.mem_map.1 has
    have ⟨old, other⟩ := List.mem_filter.1 stays
    subst is
    exact ⟨List.mem_map.2 ⟨one, old, rfl⟩, by simpa using other⟩
  refine ⟨fun one has => sound.own one (List.mem_filter.1 has).1, ?_, ?_⟩
  · refine List.nodup_append.2 ⟨(List.Sublist.map _ (List.filter_sublist (l := a.live))).nodup lives,
      List.nodup_cons.2 ⟨fun has => apart slab there slab has rfl, frees⟩, ?_⟩
    intro s has other free
    have ⟨old, not_⟩ := kept s has
    rcases List.mem_cons.1 free with it | before
    · rw [it]; exact not_
    · exact apart s old other before
  · intro s has
    rcases List.mem_append.1 has with stays | free
    · exact sound.low s (List.mem_append_left _ (kept s stays).1)
    · rcases List.mem_cons.1 free with it | before
      · rw [it]; exact sound.low slab (List.mem_append_left _ there)
      · exact sound.low s (List.mem_append_right _ before)

theorem every_arena_is_sound (ops : List Op) : Sound (run ops) := by
  have all : ∀ (ops : List Op) (a : Arena), Sound a → Sound (ops.foldl step a) := by
    intro ops
    induction ops with
    | nil => intro a sound; exact sound
    | cons op rest ih =>
      intro a sound
      refine ih _ ?_
      cases op with
      | store value => exact store_is_sound a value sound
      | take slab =>
        show Sound (if slab ∈ a.live.map (·.1) then give a slab else a)
        split
        · rename_i there; exact give_is_sound a slab there sound
        · exact sound
  exact all ops {} ⟨by simp, by simp, by simp⟩

/-- The value is read after its slab was given back, and is the one that was stored. -/
theorem read_after_it_is_free (ops : List Op) (slab value : Nat) (there : (slab, value) ∈ (run ops).live) :
    (step (run ops) (.take slab)).cells slab = value := by
  have own := (every_arena_is_sound ops).own _ there
  show (if slab ∈ (run ops).live.map (·.1) then give (run ops) slab else run ops).cells slab = value
  split <;> exact own

/-- Counterexample: with a write between, it is another one. The caller takes its value out right after. -/
theorem a_write_between_takes_the_slab : (store (step (run [.store 5]) (.take 0)) 6).cells 0 = 6 := by decide

end FerroLean.Src.FerroUIBase.SlabTaken
