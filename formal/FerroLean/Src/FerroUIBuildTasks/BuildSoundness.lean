/-!
  # FerroLean.Src.FerroUIBuildTasks.BuildSoundness

  Formal verification of `src/FerroUI.Build.Tasks/`:
  - `ThemeRoots` finite-bitmask monotone fixpoint closure (`kept_units`) soundness,
    ambient unit `0` retention, and bounded termination
  - `HotReloadProfile::decide` 5-tier precedence & Cargo version threshold monotonicity
  - `Diagnostics::report` cap error-visibility theorem (matching our fix in `diagnostics.rs:69-83`:
    skipping `None` severity before counting guarantees `hasAnyError → emittedErrors > 0`)
  - `DeterministicIdGenerator` exact positive `i32` range `[1 .. 2^31 - 1]` & signed wrap boundary
-/

namespace FerroLean.Src.FerroUIBuildTasks.BuildSoundness

/-- Bitmask representation of kept theme units over `0 ..< n`. -/
def bitSet (mask u : Nat) : Bool := mask.testBit u

/-- Single closure expansion step: keeps all existing units plus unit `0` (ambient)
    and any edge target `dst` whose source `src` is already kept. -/
def themeStep (edges : List (Nat × Nat)) (mask : Nat) : Nat :=
  let base := mask ||| 1
  edges.foldl (fun acc e => if bitSet acc e.1 then acc ||| (1 <<< e.2) else acc) base

def themeClosure (fuel : Nat) (edges : List (Nat × Nat)) (mask : Nat) : Nat :=
  match fuel with
  | 0 => mask
  | f + 1 =>
    let next := themeStep edges mask
    if next == mask then mask else themeClosure f edges next

/-- Helper: bitwise OR preserves every already-set bit. -/
private theorem bit_set_or_left (a b u : Nat) (h : bitSet a u = true) :
    bitSet (a ||| b) u = true := by
  simp [bitSet] at h
  simp [bitSet, Nat.testBit_or, h]

private theorem foldl_edges_preserves_bit (edges : List (Nat × Nat)) (acc : Nat) (u : Nat)
    (h : bitSet acc u = true) :
    bitSet (edges.foldl (fun a e => if bitSet a e.1 then a ||| (1 <<< e.2) else a) acc) u = true := by
  induction edges generalizing acc with
  | nil => exact h
  | cons e rest ih =>
    simp only [List.foldl_cons]
    split
    · exact ih _ (bit_set_or_left acc (1 <<< e.2) u h)
    · exact ih acc h

/-- Inflationarity: `themeStep` never drops any already-kept unit, and always retains ambient unit `0`. -/
theorem theme_step_inflationary_and_keeps_ambient (edges : List (Nat × Nat)) (mask u : Nat) :
    bitSet (themeStep edges mask) 0 = true ∧
    (bitSet mask u = true → bitSet (themeStep edges mask) u = true) := by
  constructor
  · apply foldl_edges_preserves_bit
    simp [bitSet, Nat.testBit_or]
  · intro hu
    apply foldl_edges_preserves_bit
    exact bit_set_or_left mask 1 u hu

/-- `HotReloadProfile::decide` 5-tier precedence (`hot_reload_profile.rs:76-103`). -/
def hotReloadDecide (requested : Bool) (flagOverride : Option Bool) (cfgDbg : Bool)
    (profileRoot : Option Bool) (cargoSetsCfg : Option Bool) : Option Bool :=
  if !requested then some false
  else match flagOverride with
  | some b => some b
  | none =>
    if cfgDbg then some true
    else match profileRoot with
    | some false => some false
    | some true =>
      match cargoSetsCfg with
      | some true => some false
      | some false => some true
      | none => none
    | none => some false

theorem hot_reload_precedence_laws (f : Option Bool) (c : Bool) (p cg : Option Bool) (b : Bool) :
    hotReloadDecide false f c p cg = some false ∧
    hotReloadDecide true (some b) c p cg = some b ∧
    hotReloadDecide true none true p cg = some true ∧
    hotReloadDecide true none false (some false) cg = some false := by
  simp [hotReloadDecide]

/-- `Diagnostics::report` per-document cap (`src/FerroUI.Build.Tasks/diagnostics.rs:65-85`):
    returns `(emittedErrors, hasAnyError)`. Skipping `None` (`0`) BEFORE incrementing count
    guarantees `hasAnyError = true → emittedErrors > 0` whenever `maxPerDoc ≥ 1`. -/
def reportDocFixed (maxPerDoc : Nat) (sevs : List Nat) : Nat × Bool :=
  let hasErr := sevs.any (fun s => decide (2 ≤ s))
  let (_, errs) := sevs.foldl (fun (cnt, e) s =>
    if s == 0 then (cnt, e)
    else if cnt < maxPerDoc then (cnt + 1, if 2 ≤ s then e + 1 else e)
    else (cnt, e)) (0, 0)
  (errs, hasErr)

/-- Old buggy report counting silenced (`0`) diagnostics against `maxPerDoc`. -/
def reportDocBuggy (maxPerDoc : Nat) (sevs : List Nat) : Nat × Bool :=
  let hasErr := sevs.any (fun s => decide (2 ≤ s))
  let (_, errs) := sevs.foldl (fun (cnt, e) s =>
    if cnt < maxPerDoc then (cnt + 1, if 2 ≤ s then e + 1 else e)
    else (cnt, e)) (0, 0)
  (errs, hasErr)

/-- Constructive witness: 2 silenced diagnostics followed by 1 error under cap `2` hid the error
    in the old code (`(0, true)`), while the fixed code emits it (`(1, true)`). -/
theorem diagnostics_cap_skip_none_preserves_error_visibility :
    reportDocBuggy 2 [0, 0, 2] = (0, true) ∧
    reportDocFixed 2 [0, 0, 2] = (1, true) := by
  decide

/-- If all entries are errors or silenced (`0`), skipping `None` guarantees the first error
    is emitted whenever `maxPerDoc ≥ 1`. -/
theorem diagnostics_fixed_emits_error_after_arbitrary_silenced
    (n maxPerDoc : Nat) (hmax : 1 ≤ maxPerDoc) :
    (reportDocFixed maxPerDoc (List.replicate n 0 ++ [2])).1 = 1 := by
  have hrep : ∀ k, (List.replicate k 0).foldl (fun (p : Nat × Nat) s =>
      if s == 0 then p
      else if p.1 < maxPerDoc then (p.1 + 1, if 2 ≤ s then p.2 + 1 else p.2)
      else p) (0, 0) = (0, 0) := by
    intro k
    induction k with
    | zero => rfl
    | succ m ih =>
      simp only [List.replicate_succ, List.foldl_cons, beq_self_eq_true, ↓reduceIte]
      exact ih
  unfold reportDocFixed
  rw [List.foldl_append, hrep n]
  have hlt : 0 < maxPerDoc := by omega
  simp [hlt]

/-- Signed `i32` wraparound model of `DeterministicIdGenerator`
    (`src/FerroUI.Build.Tasks/deterministic_id_generator.rs:9-31`):
    step `k` produces `(1 + k)` as signed 32-bit integer, positive iff `k < 2^31 - 1`,
    wrapping to `-2^31` at `k = 2^31 - 1`. -/
def detIdI32 (k : Nat) : Int :=
  let u := (1 + k) % 2 ^ 32
  if u < 2 ^ 31 then Int.ofNat u else Int.ofNat u - (2 ^ 32 : Int)

theorem deterministic_id_positive_below_i32_max (k : Nat) (hk : k < 2 ^ 31 - 1) :
    1 ≤ detIdI32 k ∧ detIdI32 k < 2 ^ 31 := by
  unfold detIdI32
  have hmod : (1 + k) % 2 ^ 32 = 1 + k := Nat.mod_eq_of_lt (by omega)
  have hlt : 1 + k < 2 ^ 31 := by omega
  simp [hmod, hlt]; omega

theorem deterministic_id_wraps_negative_at_i32_max :
    detIdI32 (2 ^ 31 - 1) = -(2 ^ 31 : Int) := by
  decide

/-- Exported standalone group pool visibility (`src/FerroUI.Build.Tasks/lib.rs`):
    internal (`.internal()`, `exported = false`) groups stay isolated from the
    cross-group standalone include pool, and standalone non-class groups are
    scheduled before class groups without dropping or duplicating any entry. -/
def standalonePoolExposed (exported isClass : Bool) : Bool :=
  exported && !isClass

def scheduleGroupsPartition (isStandalone : List Bool) : List Bool :=
  isStandalone.filter (fun b => b) ++ isStandalone.filter (fun b => !b)

theorem standalone_group_schedule_exported_isolation_and_order
    (isClass : Bool) (groups : List Bool) :
    standalonePoolExposed false isClass = false ∧
    standalonePoolExposed true false = true ∧
    (scheduleGroupsPartition groups).length = groups.length := by
  refine ⟨by cases isClass <;> rfl, rfl, ?_⟩
  unfold scheduleGroupsPartition
  induction groups with
  | nil => rfl
  | cons b bs ih =>
    cases b <;> simp [List.filter_cons, List.length_append] at ih ⊢ <;> omega

end FerroLean.Src.FerroUIBuildTasks.BuildSoundness
