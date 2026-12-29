/-!
  # FerroLean.Src.FerroUICompositor.ItemBlocks

  The bounds of the items of a composition visual, in blocks of 32 and those in blocks of 32 again, for a hit test
  (`src/FerroUI.Compositor/item_blocks.rs`). Bounds are calculated when they are asked for and kept until an item in the block
  changes. A pass over the list goes by a whole block whose bounds do not meet what is looked for.

  The laws: whatever changed and was asked for in whatever order, the bounds that are kept have everything in them that the items of the block
  draw, and so a pass finds every item a look at each one finds, in the same order. A list has `none` for an item that draws nothing and behind
  its end. Of bounds is used that those of two have both in them, and that what is met inside is met.
-/

namespace FerroLean.Src.FerroUICompositor.ItemBlocks

/-- `BLOCK`. -/
def block_size : Nat := 32

/-- How many items a block of this level has. -/
def reach (level : Nat) : Nat := block_size ^ (level + 1)

/-- What the laws need of `LtrbRect`. -/
structure Bounds where
  Rect : Type
  union : Rect → Rect → Rect
  /-- The first one is in the second one. -/
  inside : Rect → Rect → Prop
  itself : ∀ a, inside a a
  through : ∀ {a b c}, inside a b → inside b c → inside a c
  left : ∀ a b, inside a (union a b)
  right : ∀ a b, inside b (union a b)

variable {B : Bounds}
/-- What the items of a list draw. -/
abbrev Items (B : Bounds) := Nat → Option B.Rect

/-- Bounds, or none for a block that draws nothing: they have this in them. -/
def Has (all : Option B.Rect) (one : B.Rect) : Prop := ∃ bounds, all = some bounds ∧ B.inside one bounds

/-- `reduce` with the union of two. -/
def joined : List (Option B.Rect) → Option B.Rect
  | [] => none
  | none :: rest => joined rest
  | some one :: rest => match joined rest with
    | none => some one
    | some others => some (B.union one others)

theorem joined_has (all : List (Option B.Rect)) (part : Option B.Rect) (there : part ∈ all) (one : B.Rect) (h : Has part one) :
    Has (joined all) one := by
  induction all with
  | nil => cases there
  | cons first rest ih =>
    obtain ⟨bounds, rfl, inside⟩ := h
    rcases List.mem_cons.mp there with same | there
    · subst same
      unfold joined
      split
      · exact ⟨bounds, rfl, inside⟩
      · exact ⟨_, rfl, B.through inside (B.left ..)⟩
    · obtain ⟨others, is, within⟩ := ih there
      cases first with
      | none => exact ⟨others, is, within⟩
      | some first =>
        simp only [joined, is]
        exact ⟨_, rfl, B.through within (B.right ..)⟩

/-- What is kept of a block: `none` for `Unknown`, `some none` for `Empty`. -/
abbrev Kept (B : Bounds) := Nat → Nat → Option (Option B.Rect)

/-- `ItemBlocks::bounds`: what is kept, or the bounds of what is in the block. -/
def bounds (items : Items B) (kept : Kept B) : Nat → Nat → Option B.Rect
  | 0, block => match kept 0 block with
    | some known => known
    | none => joined ((List.range' (block * block_size) block_size).map items)
  | level + 1, block => match kept (level + 1) block with
    | some known => known
    | none => joined ((List.range' (block * block_size) block_size).map (bounds items kept level))

/-- The block of a level an item is in. -/
def of_item (level item : Nat) : Nat := item / reach level

theorem of_item_above (level item : Nat) : of_item (level + 1) item = of_item level item / block_size := by
  rw [of_item, of_item, Nat.div_div_eq_div_mul, reach, reach, Nat.pow_succ block_size (level + 1)]

theorem in_block (block one : Nat) (h : one / block_size = block) : one ∈ List.range' (block * block_size) block_size := by
  rw [List.mem_range'_1]
  unfold block_size at *
  omega

/-- What is kept is right for the items there are, and a block that is known has only blocks in it that are. -/
structure Right (items : Items B) (kept : Kept B) : Prop where
  has : ∀ level block known, kept level block = some known → ∀ item one, items item = some one → of_item level item = block → Has known one
  known : ∀ level block, (kept (level + 1) (block / block_size)).isSome → (kept level block).isSome

theorem nothing_kept_is_right (items : Items B) : Right items (fun _ _ => none) := ⟨by simp, by simp⟩

/-- The bounds of a block have in them what each of its items draws. -/
theorem bounds_have (items : Items B) (kept : Kept B) (right : Right items kept) (level : Nat) : ∀ (block item : Nat) (one : B.Rect),
    items item = some one → of_item level item = block → Has (bounds items kept level block) one := by
  induction level with
  | zero =>
    intro block item one is there
    unfold bounds
    split
    · next known h => exact right.has _ _ known h item one is there
    · refine joined_has _ (items item) (List.mem_map_of_mem (in_block _ _ ?_)) one ⟨one, is, B.itself one⟩
      simpa [of_item, reach] using there
  | succ level ih =>
    intro block item one is there
    unfold bounds
    split
    · next known h => exact right.has _ _ known h item one is there
    · refine joined_has _ (bounds items kept level (of_item level item)) (List.mem_map_of_mem (in_block _ _ ?_)) one (ih _ item one is rfl)
      rw [← of_item_above, there]

/-- What is kept after the bounds of a block were asked for: those of the block and of all blocks in it. -/
def asked (items : Items B) (kept : Kept B) (level block : Nat) : Kept B := fun l b =>
  if l ≤ level ∧ b / block_size ^ (level - l) = block then some (bounds items kept l b) else kept l b

theorem asked_is_right (items : Items B) (kept : Kept B) (right : Right items kept) (level block : Nat) :
    Right items (asked items kept level block) := by
  constructor
  · intro l b known h item one is there
    unfold asked at h
    split at h
    · cases h
      exact bounds_have items kept right l b item one is there
    · exact right.has l b known h item one is there
  · intro l b h
    unfold asked at h ⊢
    split
    · rfl
    · next outside =>
      split at h
      · next inside =>
        refine absurd ⟨by omega, ?_⟩ outside
        have deeper : level - l = level - (l + 1) + 1 := by omega
        rw [deeper, Nat.pow_succ, Nat.mul_comm, ← Nat.div_div_eq_div_mul]
        exact inside.2
      · exact right.known l b h

theorem not_known_above {items : Items B} {kept : Kept B} (right : Right items kept) {level block : Nat} (h : kept level block = none) :
    kept (level + 1) (block / block_size) = none := by
  cases is : kept (level + 1) (block / block_size) with
  | none => rfl
  | some _ =>
    have := right.known level block (is ▸ rfl)
    rw [h] at this
    cases this

/-- Some blocks are not known any more. -/
def without (kept : Kept B) (gone : Nat → Nat → Prop) [∀ level block, Decidable (gone level block)] : Kept B :=
  fun level block => if gone level block then none else kept level block

/-- Some items are others now, and some blocks are not known any more: at least those with one of these items, and with a block all those it is in. -/
theorem without_is_right (items others : Items B) (kept : Kept B) (right : Right items kept) (gone : Nat → Nat → Prop)
    [∀ level block, Decidable (gone level block)]
    (around : ∀ level block, gone level block → without kept gone (level + 1) (block / block_size) = none)
    (changed : ∀ item, others item ≠ items item → ∀ level, without kept gone level (of_item level item) = none) :
    Right others (without kept gone) := by
  constructor
  · intro level block known h item one is there
    by_cases same : others item = items item
    · unfold without at h
      split at h
      · cases h
      · exact right.has level block known h item one (same ▸ is) there
    · rw [← there, changed item same level] at h
      cases h
  · intro level block h
    cases is : without kept gone level block with
    | some _ => rfl
    | none =>
      have above : without kept gone (level + 1) (block / block_size) = none := by
        by_cases own : gone level block
        · exact around level block own
        · have was := not_known_above right (by simpa only [without, own, ite_false] using is)
          simp [without, was]
      rw [above] at h; cases h

/-- `forget`: the blocks of the item, up to the first that is not known. -/
abbrev forgotten (kept : Kept B) (item level block : Nat) : Prop :=
  block = of_item level item ∧ ∀ below, below ≤ level → (kept below (of_item below item)).isSome

theorem forget_is_right (items others : Items B) (kept : Kept B) (right : Right items kept) (item : Nat)
    (same : ∀ other, other ≠ item → others other = items other) : Right others (without kept (forgotten kept item)) := by
  have gone : ∀ level, without kept (forgotten kept item) level (of_item level item) = none := by
    intro level
    unfold without
    split
    · rfl
    · next stopped =>
      -- One below was not known: then this one was not.
      have up : ∀ level, (kept level (of_item level item)).isSome → ∀ below, below ≤ level → (kept below (of_item below item)).isSome := by
        intro level
        induction level with
        | zero => intro h below le; rwa [Nat.le_zero.mp le]
        | succ level ih =>
          intro h below le
          rcases Nat.lt_or_eq_of_le le with lt | rfl
          · exact ih (right.known level _ (of_item_above level item ▸ h)) below (Nat.le_of_lt_succ lt)
          · exact h
      cases is : kept level (of_item level item) with
      | none => rfl
      | some _ => exact absurd ⟨rfl, up level (is ▸ rfl)⟩ stopped
  refine without_is_right items others kept right _ (fun level block h => ?_) (fun other differs level => ?_)
  · rw [h.1, ← of_item_above]
    exact gone (level + 1)
  · have is : other = item := Classical.byContradiction fun h => differs (same other h)
    exact is ▸ gone level

/-- `forget_all`: the blocks with one of the items from `first` on and before `past`; with `none` there `replace_from`: to the end. -/
abbrev all_forgotten (first : Nat) (past : Option Nat) (level block : Nat) : Prop :=
  of_item level first ≤ block ∧ past.all (block * reach level < ·)

theorem forget_all_is_right (items others : Items B) (kept : Kept B) (right : Right items kept) (first : Nat) (past : Option Nat)
    (same : ∀ item, ¬(first ≤ item ∧ past.all (item < ·)) → others item = items item) : Right others (without kept (all_forgotten first past)) := by
  have less : ∀ {a b : Nat}, a ≤ b → past.all (b < ·) → past.all (a < ·) := by
    cases past with
    | none => exact fun _ _ => rfl
    | some past => exact fun le h => decide_eq_true (Nat.lt_of_le_of_lt le (of_decide_eq_true h))
  refine without_is_right items others kept right _ (fun level block h => ?_) (fun item differs level => ?_)
  · refine ite_eq_left ⟨of_item_above level first ▸ Nat.div_le_div_right h.1, less ?_ h.2⟩
    rw [reach, Nat.pow_succ, Nat.mul_comm (_ ^ _), ← Nat.mul_assoc]
    exact Nat.mul_le_mul_right _ (Nat.div_mul_le_self ..)
  · have inside := Classical.byContradiction fun h => differs (same item h)
    exact ite_eq_left ⟨Nat.div_le_div_right inside.1, less (Nat.div_mul_le_self ..) inside.2⟩

/-- `pass_missed`: where a pass that comes to the item `last` goes on, at the levels below `levels`. `kept` is what is kept when a level is asked,
and `met` says whether the pass knows the block of a level already. -/
def pass_missed (items : Items B) (kept : Nat → Kept B) (met : Nat → Bool) (meets : B.Rect → Bool) (last : Nat) : Nat → Nat
  | 0 => last + 1
  | level + 1 =>
    if met level = false ∧ (bounds items (kept level) level (of_item level last)).any meets = false then of_item level last * reach level
    else pass_missed items kept met meets last level

/-- What a pass goes by is not met. -/
theorem goes_by_nothing_that_is_met (items : Items B) (kept : Nat → Kept B) (right : ∀ level, Right items (kept level)) (met : Nat → Bool)
    (meets : B.Rect → Bool) (grows : ∀ a b, B.inside a b → meets a → meets b) (last levels : Nat) :
    pass_missed items kept met meets last levels ≤ last + 1 ∧
    ∀ item, pass_missed items kept met meets last levels ≤ item → item ≤ last → (items item).any meets = false := by
  induction levels with
  | zero => exact ⟨Nat.le_refl _, fun item from_ to => absurd to (Nat.not_le.mpr from_)⟩
  | succ level ih =>
    unfold pass_missed
    split
    · next missed =>
      have begins : of_item level last * reach level ≤ last := Nat.div_mul_le_self ..
      refine ⟨Nat.le_succ_of_le begins, fun item from_ to => ?_⟩
      cases is : items item with
      | none => rfl
      | some one =>
        have positive : 0 < reach level := Nat.pow_pos (by decide)
        have there : of_item level item = of_item level last :=
          Nat.le_antisymm (Nat.div_le_div_right to) ((Nat.le_div_iff_mul_le positive).mpr from_)
        obtain ⟨all, known, inside⟩ := bounds_have items _ (right level) level _ item one is there
        have not_met := missed.2
        rw [known] at not_met
        cases one_met : meets one with
        | false => simpa using one_met
        | true => rw [Option.any_some, grows one all inside one_met] at not_met; cases not_met
    · exact ih

/-- A pass from the end of a list, that goes on where `next` says, and looks at an item where that is right before it. -/
def pass (next : Nat → Nat) (hit : Nat → Bool) : Nat → List Nat
  | 0 => []
  | last + 1 =>
    if next last ≤ last then pass next hit (next last)
    else if hit last then last :: pass next hit last else pass next hit last
termination_by last => last

/-- A pass finds the items a look at each one finds, from the last to the first. -/
theorem a_pass_finds_what_a_look_at_each_item_finds (next : Nat → Nat) (hit : Nat → Bool)
    (by_nothing : ∀ last item, next last ≤ item → item ≤ last → hit item = false) (count : Nat) :
    pass next hit count = ((List.range count).filter hit).reverse := by
  induction count using Nat.strongRecOn with
  | ind count ih =>
    cases count with
    | zero => simp [pass]
    | succ last =>
      unfold pass
      split
      · next goes =>
        rw [ih _ (Nat.lt_succ_of_le goes)]
        have rest : List.range (last + 1) = List.range (next last) ++ List.range' (next last) (last + 1 - next last) := by
          have both := @List.range'_append_1 0 (next last) (last + 1 - next last)
          rw [Nat.zero_add, Nat.add_sub_cancel' (Nat.le_succ_of_le goes)] at both
          rw [List.range_eq_range', List.range_eq_range', both]
        have none : (List.range' (next last) (last + 1 - next last)).filter hit = [] := by
          refine List.filter_eq_nil_iff.mpr fun item there => ?_
          have := List.mem_range'_1.mp there
          simp [by_nothing last item this.1 (by omega)]
        rw [rest, List.filter_append, none, List.append_nil]
      · rw [ih _ (Nat.lt_succ_self _), List.range_succ, List.filter_append]
        split
        · next h => simp [h]
        · next h => simp [h]

end FerroLean.Src.FerroUICompositor.ItemBlocks
