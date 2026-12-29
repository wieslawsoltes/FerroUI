/-!
  # FerroLean.Src.FerroUIRenderingContracts.RecordingBlocks

  The memory of the finished recordings (`src/FerroUI.Base/rendering/composition/drawing/recording_block.rs`). Each recording has a block
  of its own. The thread that drops a recording keeps its block for its next ones, up to a limit, or gives it back to the allocator; that
  may be another thread than the one that made it. A world is what any number of threads came to by any steps in any order.

  The allocator is trusted for one thing: a block it gives begins where no block begins that it has not got back.
-/

namespace FerroLean.Src.FerroUIRenderingContracts.RecordingBlocks

/-- Where a block begins, and how many times 16 bytes it has. -/
structure Block where
  start : Nat
  steps : Nat

structure World where
  /-- The blocks of the recordings, whatever thread has them. -/
  held : List Block
  /-- The blocks a thread was given back and keeps. -/
  kept : Nat → List Block

/-- What a thread keeps at most, in steps: 64 KiB. -/
def limit : Nat := 4096

def total : List Block → Nat
  | [] => 0
  | block :: rest => block.steps + total rest

def put (kept : Nat → List Block) (thread : Nat) (blocks : List Block) : Nat → List Block :=
  fun other => if other = thread then blocks else kept other

inductive Reached : World → Prop where
  | start : Reached ⟨[], fun _ => []⟩
  /-- A thread makes a recording with a block it keeps, wherever that is in its lists. -/
  | takes {w : World} (thread : Nat) (block : Block) (before after : List Block) :
      Reached w → w.kept thread = before ++ block :: after →
      Reached ⟨block :: w.held, put w.kept thread (before ++ after)⟩
  /-- It makes one with a block of the allocator. -/
  | allocates {w : World} (block : Block) :
      Reached w → (∀ other ∈ w.held, other.start ≠ block.start) →
      (∀ thread, ∀ other ∈ w.kept thread, other.start ≠ block.start) →
      Reached ⟨block :: w.held, w.kept⟩
  /-- A thread drops a recording and keeps its block. -/
  | keeps {w : World} (thread : Nat) (block : Block) (before after : List Block) :
      Reached w → w.held = before ++ block :: after → total (w.kept thread) + block.steps ≤ limit →
      Reached ⟨before ++ after, put w.kept thread (block :: w.kept thread)⟩
  /-- A thread drops a recording, and the allocator has the block back. -/
  | frees {w : World} (block : Block) (before after : List Block) :
      Reached w → w.held = before ++ block :: after →
      Reached ⟨before ++ after, w.kept⟩
  /-- A thread gives back what it keeps: at its end, or when it is asked to. -/
  | releases {w : World} (thread : Nat) : Reached w → Reached ⟨w.held, put w.kept thread []⟩

/-- No two blocks of the list begin at the same place. -/
def Apart : List Block → Prop
  | [] => True
  | block :: rest => (∀ other ∈ rest, other.start ≠ block.start) ∧ Apart rest

/-- No block of one list begins where one of the other does. -/
def Between (a b : List Block) : Prop := ∀ x ∈ a, ∀ y ∈ b, x.start ≠ y.start

theorem apart_append (a b : List Block) : Apart (a ++ b) ↔ Apart a ∧ Apart b ∧ Between a b := by
  induction a with
  | nil => simp [Apart, Between]
  | cons block rest ih =>
    simp only [List.cons_append, Apart, ih, Between, List.mem_append, List.mem_cons]
    constructor
    · rintro ⟨first, rest, b, between⟩
      refine ⟨⟨fun other h => first other (Or.inl h), rest⟩, b, ?_⟩
      rintro x (rfl | h) y hy
      · exact fun same => first y (Or.inr hy) same.symm
      · exact between x h y hy
    · rintro ⟨⟨first, rest⟩, b, between⟩
      refine ⟨?_, rest, b, fun x h y hy => between x (Or.inr h) y hy⟩
      rintro other (h | h)
      · exact first other h
      · exact fun same => between block (Or.inl rfl) other h same.symm

/-- A block taken out of a list: the others are apart, and none of them begins where it does. -/
theorem taken_out {before after : List Block} {block : Block} (h : Apart (before ++ block :: after)) :
    Apart (before ++ after) ∧ ∀ other ∈ before ++ after, other.start ≠ block.start := by
  rw [apart_append] at h
  obtain ⟨first, ⟨own, last⟩, between⟩ := h
  constructor
  · exact (apart_append _ _).mpr ⟨first, last, fun x hx y hy => between x hx y (List.mem_cons_of_mem _ hy)⟩
  · intro other h
    rcases List.mem_append.mp h with h | h
    · exact between other h block (List.mem_cons_self ..)
    · exact own other h

theorem mem_of_rest {before after : List Block} {block other : Block} (h : other ∈ before ++ after) :
    other ∈ before ++ block :: after := by
  rcases List.mem_append.mp h with h | h
  · exact List.mem_append.mpr (Or.inl h)
  · exact List.mem_append.mpr (Or.inr (List.mem_cons_of_mem _ h))

theorem mem_of_taken (before after : List Block) (block : Block) : block ∈ before ++ block :: after :=
  List.mem_append.mpr (Or.inr (List.mem_cons_self ..))

/-- Every block is in one place: with one recording, or in the lists of one thread. -/
structure OnePlace (w : World) : Prop where
  held : Apart w.held
  kept : ∀ thread, Apart (w.kept thread)
  apart : ∀ thread, Between (w.kept thread) w.held
  threads : ∀ a b, a ≠ b → Between (w.kept a) (w.kept b)

theorem put_same (kept : Nat → List Block) (thread : Nat) (blocks : List Block) : put kept thread blocks thread = blocks := by
  simp [put]

theorem put_other (kept : Nat → List Block) {thread other : Nat} (blocks : List Block) (h : other ≠ thread) :
    put kept thread blocks other = kept other := by
  simp [put, h]

/-- Two recordings never have the same block, and the block of a recording is in the lists of no thread: whatever threads make and drop them. -/
theorem a_block_is_in_one_place {w : World} (h : Reached w) : OnePlace w := by
  induction h with
  | start => exact ⟨trivial, fun _ => trivial, fun _ _ h => by simp at h, fun _ _ _ _ h => by simp at h⟩
  | @takes w thread block before after _ is ih =>
    have all := ih.kept thread
    have others := ih.apart thread
    rw [is] at all others
    obtain ⟨rest, own⟩ := taken_out all
    refine ⟨⟨fun other h => (others block (mem_of_taken ..) other h).symm, ih.held⟩, fun t => ?_, fun t => ?_, fun a b ne => ?_⟩
    · by_cases same : t = thread
      · subst same; simp only [put_same]; exact rest
      · simp only [put_other _ _ same]; exact ih.kept t
    · intro x hx y hy
      by_cases same : t = thread
      · subst same; simp only [put_same] at hx
        rcases List.mem_cons.mp hy with rfl | hy
        · exact own x hx
        · exact others x (mem_of_rest hx) y hy
      · simp only [put_other _ _ same] at hx
        rcases List.mem_cons.mp hy with rfl | hy
        · exact ih.threads t thread same x hx _ (is ▸ mem_of_taken ..)
        · exact ih.apart t x hx y hy
    · intro x hx y hy
      by_cases first : a = thread
      · subst first; simp only [put_same] at hx; simp only [put_other _ _ (Ne.symm ne)] at hy
        exact ih.threads a b ne x (is ▸ mem_of_rest hx) y hy
      · simp only [put_other _ _ first] at hx
        by_cases second : b = thread
        · subst second; simp only [put_same] at hy
          exact ih.threads a b ne x hx y (is ▸ mem_of_rest hy)
        · simp only [put_other _ _ second] at hy
          exact ih.threads a b ne x hx y hy
  | @allocates w block _ held kept ih =>
    refine ⟨⟨held, ih.held⟩, ih.kept, fun t x hx y hy => ?_, ih.threads⟩
    rcases List.mem_cons.mp hy with rfl | hy
    · exact kept t x hx
    · exact ih.apart t x hx y hy
  | @keeps w thread block before after _ is _ ih =>
    have all := ih.held
    rw [is] at all
    obtain ⟨rest, own⟩ := taken_out all
    have there : block ∈ w.held := is ▸ mem_of_taken ..
    have still : ∀ {x}, x ∈ before ++ after → x ∈ w.held := fun h => is ▸ mem_of_rest h
    refine ⟨rest, fun t => ?_, fun t x hx y hy => ?_, fun a b ne x hx y hy => ?_⟩
    · by_cases same : t = thread
      · subst same; simp only [put_same]; exact ⟨fun other h => ih.apart t other h block there, ih.kept t⟩
      · simp only [put_other _ _ same]; exact ih.kept t
    · by_cases same : t = thread
      · subst same; simp only [put_same] at hx
        rcases List.mem_cons.mp hx with rfl | hx
        · exact (own y hy).symm
        · exact ih.apart t x hx y (still hy)
      · simp only [put_other _ _ same] at hx; exact ih.apart t x hx y (still hy)
    · by_cases first : a = thread
      · subst first; simp only [put_same] at hx; simp only [put_other _ _ (Ne.symm ne)] at hy
        rcases List.mem_cons.mp hx with rfl | hx
        · exact (ih.apart b y hy _ there).symm
        · exact ih.threads a b ne x hx y hy
      · simp only [put_other _ _ first] at hx
        by_cases second : b = thread
        · subst second; simp only [put_same] at hy
          rcases List.mem_cons.mp hy with rfl | hy
          · exact ih.apart a x hx _ there
          · exact ih.threads a b ne x hx y hy
        · simp only [put_other _ _ second] at hy; exact ih.threads a b ne x hx y hy
  | @frees w block before after _ is ih =>
    have all := ih.held
    rw [is] at all
    exact ⟨(taken_out all).1, ih.kept, fun t x hx y hy => ih.apart t x hx y (is ▸ mem_of_rest hy), ih.threads⟩
  | @releases w thread _ ih =>
    refine ⟨ih.held, fun t => ?_, fun t x hx y hy => ?_, fun a b ne x hx y hy => ?_⟩
    · by_cases same : t = thread
      · subst same; simp only [put_same]; trivial
      · simp only [put_other _ _ same]; exact ih.kept t
    · by_cases same : t = thread
      · subst same; simp only [put_same] at hx; cases hx
      · simp only [put_other _ _ same] at hx; exact ih.apart t x hx y hy
    · by_cases first : a = thread
      · subst first; simp only [put_same] at hx; cases hx
      · by_cases second : b = thread
        · subst second; simp only [put_same] at hy; cases hy
        · simp only [put_other _ _ first] at hx; simp only [put_other _ _ second] at hy; exact ih.threads a b ne x hx y hy

theorem total_append (a b : List Block) : total (a ++ b) = total a + total b := by
  induction a with
  | nil => simp [total]
  | cons block rest ih => simp only [List.cons_append, total, ih]; omega

/-- A thread keeps no more than the limit, however many recordings came and went. -/
theorem what_a_thread_keeps_has_an_end {w : World} (h : Reached w) (thread : Nat) : total (w.kept thread) ≤ limit := by
  induction h with
  | start => exact Nat.zero_le _
  | @takes w t block before after _ is ih =>
    by_cases same : thread = t
    · subst same; simp only [put_same]; rw [is, total_append, total] at ih; rw [total_append]; omega
    · simp only [put_other _ _ same]; exact ih
  | allocates _ _ _ _ ih => exact ih
  | @keeps w t block _ _ _ _ room ih =>
    by_cases same : thread = t
    · subst same; simp only [put_same, total]; omega
    · simp only [put_other _ _ same]; exact ih
  | frees _ _ _ _ _ ih => exact ih
  | releases t _ ih =>
    by_cases same : thread = t
    · subst same; simp only [put_same]; exact Nat.zero_le _
    · simp only [put_other _ _ same]; exact ih

/-- What `threads` keep, together. -/
def allKept (w : World) : List Nat → Nat
  | [] => 0
  | thread :: rest => total (w.kept thread) + allKept w rest

/-- The memory of the recordings follows the recordings there are, not those there were: it is at most their own blocks and the limit of each
thread. So a recording that stays keeps the memory of no other one. -/
theorem memory_follows_the_recordings {w : World} (h : Reached w) (threads : List Nat) :
    total w.held + allKept w threads ≤ total w.held + threads.length * limit := by
  induction threads with
  | nil => simp [allKept]
  | cons thread rest ih =>
    have one := what_a_thread_keeps_has_an_end h thread
    simp only [allKept, List.length_cons, Nat.succ_mul]
    omega

end FerroLean.Src.FerroUIRenderingContracts.RecordingBlocks
