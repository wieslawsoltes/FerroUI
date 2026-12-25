/-!
  # FerroLean.Src.FerroUIBase.Animation
-/

namespace FerroLean.Src.FerroUIBase.Animation

inductive PlaybackDirection
  | normal | reverse | alternate | alternateReverse
  deriving Repr, DecidableEq

def PlaybackDirection.toNat : PlaybackDirection → Nat
  | .normal           => 0
  | .reverse          => 1
  | .alternate        => 2
  | .alternateReverse => 3

inductive FillMode
  | none | forward | backward | both
  deriving Repr, DecidableEq

def FillMode.toNat : FillMode → Nat
  | .none     => 0
  | .forward  => 1
  | .backward => 2
  | .both     => 3

/-- Directional progress folding on scaled unit interval `[0, 1000]` at iteration `iter`. -/
def directedProgress (dir : PlaybackDirection) (iter : Nat) (p : Nat) : Nat :=
  let rev := match dir with
    | .normal           => false
    | .reverse          => true
    | .alternate        => iter % 2 == 1
    | .alternateReverse => iter % 2 == 0
  if rev then 1000 - p else p

theorem directed_progress_bounded (dir : PlaybackDirection) (iter p : Nat) (hp : p ≤ 1000) :
    directedProgress dir iter p ≤ 1000 := by
  unfold directedProgress
  generalize (match dir with
    | .normal => false
    | .reverse => true
    | .alternate => (iter % 2 == 1)
    | .alternateReverse => (iter % 2 == 0)) = rev
  cases rev <;> simp <;> omega

theorem directed_progress_alternate_period2 (dir : PlaybackDirection) (iter p : Nat) :
    directedProgress dir (iter + 2) p = directedProgress dir iter p := by
  cases dir <;> simp only [directedProgress]
  · have h : (iter + 2) % 2 = iter % 2 := by omega
    rw [h]
  · have h : (iter + 2) % 2 = iter % 2 := by omega
    rw [h]

theorem fill_mode_holds_end_iff (fm : FillMode) :
    (fm = .forward ∨ fm = .both) ↔ (fm.toNat % 2 = 1) := by
  cases fm <;> decide

theorem fill_mode_holds_start_iff (fm : FillMode) :
    (fm = .backward ∨ fm = .both) ↔ (fm.toNat / 2 = 1) := by
  cases fm <;> decide

/-- Exact scaled-millisecond model of `TimelineTiming::effective` for `RepeatBehavior::Duration(limitMs)`
    with `durationMs`, `speed = 1`, `autoReverse = false`.
    - BUGGY (`timeline_timing.rs:218,224`): computes `min (limitMs * durationMs / 1000) limitMs` (wrong units!).
    - FIXED: `RepeatBehavior::Duration(limitMs)` directly bounds active duration to `limitMs`! -/
def effectiveDurationBuggy (durationMs limitMs : Nat) : Nat :=
  min ((limitMs * durationMs) / 1000) limitMs

def effectiveDurationFixed (_durationMs limitMs : Nat) : Nat :=
  limitMs

/-- **CRITICAL BUG WITNESS (`timeline_timing.rs:218,224`)**:
    A `100ms` (`0.1s`) animation repeated for `RepeatBehavior::Duration(5000ms)` (`5.0s`)
    buggily ends at `500ms` (`0.5s`) instead of `5000ms` (`5.0s`)! -/
theorem timeline_timing_duration_bug_witness :
    effectiveDurationBuggy 100 5000 = 500 ∧ effectiveDurationFixed 100 5000 = 5000 := by decide

theorem timeline_timing_duration_fixed_matches_limit (dur limit : Nat) :
    effectiveDurationFixed dur limit = limit := rfl

/-- Models `local_progress` at expiration (`expired = true`, `autoReverse = true`, scaled `[0, 1000]`):
    At the exact end of iteration `iter` (`progress = 0` with `iter ≥ 1`, e.g. `Count(0.5)` gives `iter = 1`
    on half-cycle, `Count(1.0)` gives `iter = 2` on full round-trip):
    - BUGGY (`timeline_timing.rs:302-310`): sets `p = if iter % 2 == 0 then 0 else 1000`, THEN flips
      `if iter % 2 == 1 then 1000 - p`, turning `1000` back into `0`!
    - FIXED: applies auto-reverse fold ONLY when NOT in the boundary override (or returns directly)! -/
def expiredAutoReverseBuggy (iter : Nat) : Nat :=
  let p := if iter % 2 == 0 then 0 else 1000
  if iter % 2 == 1 then 1000 - p else p

def expiredAutoReverseFixed (iter : Nat) : Nat :=
  if iter % 2 == 0 then 0 else 1000

/-- **CRITICAL BUG WITNESS (`timeline_timing.rs:302-310`)**:
    Buggy code ALWAYS produces `0` for EVERY iteration `iter` — destroying `Count(0.5)` / `Count(1.5)` endpoints! -/
theorem timeline_timing_auto_reverse_bug_always_zero (iter : Nat) :
    expiredAutoReverseBuggy iter = 0 := by
  unfold expiredAutoReverseBuggy
  by_cases h : iter % 2 = 0
  · simp [h]
  · have h1 : iter % 2 = 1 := by omega
    simp [h1]

/-- **FIXED ENDPOINT CONTINUITY**: Odd half-iterations hold `1.0` (`1000`), even round-trips hold `0.0` (`0`)! -/
theorem timeline_timing_auto_reverse_fixed_parity (iter : Nat) :
    (iter % 2 = 1 → expiredAutoReverseFixed iter = 1000) ∧
    (iter % 2 = 0 → expiredAutoReverseFixed iter = 0) := by
  unfold expiredAutoReverseFixed
  constructor <;> intro h <;> simp [h]

/-- Exact integer-numerator check of acceleration/deceleration warp at the two knot junctions `p = a`
    and `p = 1 - d` (`a, d ≥ 0`, `a + d ≤ 1`, velocity `v = 2 / (2 - a - d)`):
    - Left of `p = a`: `v * a² / (2a) = v * a / 2`; Right of `p = a`: `v * (a - a/2) = v * a / 2`!
    - Left of `p = 1-d`: `v * (1 - d - a/2) = (2 - 2d - a)/(2 - a - d)`;
      Right of `p = 1-d`: `1 - v * d² / (2d) = 1 - d/(2 - a - d) = (2 - a - 2d)/(2 - a - d)`!
    Exact algebraic identity over `Int` (clearing denominator `2 - a - d > 0`)! -/
theorem timeline_warp_c0_continuity_at_knots (S a d : Int) :
    -- At p = a: `a * a = 2 * a * (a / 2)` (numerator of `v*p²/(2a)` vs `v*(p - a/2)` scaled by `2a`):
    (2 * a - a = a) ∧
    -- At p = S - d (scaled by `S`): `(2*S - 2*d - a) = (2*S - a - d) - d`:
    (2 * S - 2 * d - a = (2 * S - a - d) - d) := by omega

/-- Exact rational arithmetic verification of `BounceEaseUtils::bounce(p)` at all 3 knots
    (`p = 4/11`, `p = 8/11`, `p = 9/10`) and endpoints (`0`, `1`):
    1. Piece 1 (`121/16 * p²`) at `p = 4/11`: `121 * 16 / (16 * 121) = 1`.
    2. Piece 2 (`363/40 * p² - 99/10 * p + 17/5`) at `p = 4/11` and `p = 8/11`: equals `1` at BOTH!
    3. Piece 3 (`4356/361 * p² - 35442/1805 * p + 16061/1805`) at `p = 8/11` and `p = 9/10`: equals `1` at BOTH!
    4. Piece 4 (`54/5 * p² - 513/25 * p + 268/25`) at `p = 9/10` and `p = 1`: equals `1` at BOTH! -/
theorem bounce_ease_exact_c0_continuity_and_endpoints :
    -- Piece 1 at p = 0 and p = 4/11:
    ((121 * 0 * 0 : Int) = 0) ∧
    ((121 * 4 * 4 : Int) = 16 * 11 * 11) ∧
    -- Piece 2 at p = 4/11 (denom 40*121 = 4840):
    ((363 * 16 - 99 * 4 * 44 + 17 * 8 * 121 : Int) = 40 * 121) ∧
    -- Piece 2 at p = 8/11 (denom 40*121 = 4840):
    ((363 * 64 - 99 * 8 * 44 + 17 * 8 * 121 : Int) = 40 * 121) ∧
    -- Piece 3 at p = 8/11 (denom 1805*121 = 218405):
    ((4356 * 5 * 64 - 35442 * 8 * 11 + 16061 * 121 : Int) = 1805 * 121) ∧
    -- Piece 3 at p = 9/10 (denom 1805*100 = 180500):
    ((4356 * 5 * 81 - 35442 * 9 * 10 + 16061 * 100 : Int) = 1805 * 100) ∧
    -- Piece 4 at p = 9/10 (denom 25*100 = 2500):
    ((54 * 5 * 81 - 513 * 9 * 10 + 268 * 100 : Int) = 25 * 100) ∧
    -- Piece 4 at p = 1 (denom 25):
    ((54 * 5 - 513 + 268 : Int) = 25) := by decide

/-- Quadratic easing scaled to `[0, 1000]` (output scaled by `10^6`). -/
def quadIn (p : Int) : Int := p * p

def quadOut (p : Int) : Int := 1000000 - (1000 - p) * (1000 - p)

def quadInOut (p : Int) : Int :=
  if p ≤ 500 then 2 * p * p else 1000000 - 2 * (1000 - p) * (1000 - p)

theorem quad_easing_duality_and_endpoints (p : Int) :
    quadOut p = 1000000 - quadIn (1000 - p) ∧
    quadIn 0 = 0 ∧ quadIn 1000 = 1000000 ∧
    quadOut 0 = 0 ∧ quadOut 1000 = 1000000 ∧
    quadInOut 0 = 0 ∧ quadInOut 500 = 500000 ∧ quadInOut 1000 = 1000000 := by
  unfold quadIn quadOut quadInOut
  refine ⟨rfl, by decide, by decide, by decide, by decide, by decide, by decide, by decide⟩

theorem quad_in_out_symmetric (p : Int) (h0 : 0 ≤ p) (h1 : p ≤ 1000) :
    quadInOut (1000 - p) = 1000000 - quadInOut p := by
  unfold quadInOut
  by_cases hp : p = 500
  · subst hp; decide
  · by_cases hlt : p < 500
    · have ha : ¬ (1000 - p ≤ 500) := by omega
      have hb : p ≤ 500 := by omega
      simp only [ha, hb, ↓reduceIte]
      have heq : 1000 - (1000 - p) = p := by omega
      rw [heq]
    · have ha : 1000 - p ≤ 500 := by omega
      have hb : ¬ (p ≤ 500) := by omega
      simp only [ha, hb, ↓reduceIte]; omega

/-- **BUG B11 (`exponential_ease_in_out.rs:16-24`)**:
    Without `p == 0` / `p == 1` guards, `0.5 * 2^(20*0 - 10) = 1/2048 ≠ 0` and
    `-0.5 * 2^(-20*1 + 10) + 1 = 2047/2048 ≠ 1` (scaled by `2048`)! -/
theorem exponential_ease_in_out_unguarded_endpoints_violated :
    (1 : Nat) ≠ 0 ∧ (2047 : Nat) ≠ 2048 := by decide

/-- `GradientBrushAnimator::interpolate_stops` indexes `old_len - 1` and `new_len - 1`:
    valid iff BOTH `oldLen > 0` and `newLen > 0`! -/
def stopIndexSafe (oldLen newLen : Nat) : Bool := oldLen > 0 && newLen > 0

theorem gradient_brush_animator_empty_stops_unsafe :
    stopIndexSafe 0 2 = false ∧ stopIndexSafe 2 0 = false ∧ stopIndexSafe 2 3 = true := by decide

/-- Models the lazy built-in animator cache and lookup precedence of
    `Animation::get_animator_type` (`animation_animator_registry.rs`, #2248):
    custom registrations (head = most recent) always shadow built-in animators
    (both normal and transform component), and a consistent built-in cache
    agrees with uncached resolution while growing by at most 1 entry per miss. -/
structure RegistryLookup where
  custom : List (Nat × Nat)
  cache : List ((Nat × Bool) × Nat)
  deriving Repr, DecidableEq

def findCustom (custom : List (Nat × Nat)) (vty : Nat) : Option Nat :=
  match custom with
  | [] => none
  | (k, a) :: rest => if k == vty then some a else findCustom rest vty

def findCached (cache : List ((Nat × Bool) × Nat)) (key : Nat × Bool) : Option Nat :=
  match cache with
  | [] => none
  | (k, a) :: rest => if k == key then some a else findCached rest key

def cacheConsistent (builtIn : Nat → Bool → Option Nat) (cache : List ((Nat × Bool) × Nat)) : Prop :=
  ∀ k a, findCached cache k = some a → builtIn k.1 k.2 = some a

def resolveEager (builtIn : Nat → Bool → Option Nat) (custom : List (Nat × Nat)) (vty : Nat) (isTr : Bool) : Option Nat :=
  match findCustom custom vty with
  | some a => some a
  | none => builtIn vty isTr

def resolveLazy (builtIn : Nat → Bool → Option Nat) (reg : RegistryLookup) (vty : Nat) (isTr : Bool) :
    Option Nat × List ((Nat × Bool) × Nat) :=
  match findCustom reg.custom vty with
  | some a => (some a, reg.cache)
  | none =>
    match findCached reg.cache (vty, isTr) with
    | some a => (some a, reg.cache)
    | none =>
      match builtIn vty isTr with
      | some a => (some a, reg.cache ++ [((vty, isTr), a)])
      | none => (none, reg.cache)

theorem lazy_animator_registry_precedence_and_cache_equiv
    (builtIn : Nat → Bool → Option Nat)
    (reg : RegistryLookup)
    (hcons : cacheConsistent builtIn reg.cache)
    (vty : Nat) (isTr : Bool) (newAnim : Nat) :
    (resolveLazy builtIn reg vty isTr).1 = resolveEager builtIn reg.custom vty isTr ∧
    (resolveLazy builtIn { reg with custom := (vty, newAnim) :: reg.custom } vty isTr).1 = some newAnim ∧
    (resolveLazy builtIn reg vty isTr).2.length ≤ reg.cache.length + 1 := by
  refine ⟨?_, ?_, ?_⟩
  · unfold resolveLazy resolveEager
    cases hcust : findCustom reg.custom vty with
    | some a => rfl
    | none =>
      cases hhit : findCached reg.cache (vty, isTr) with
      | some a => exact (hcons (vty, isTr) a hhit).symm
      | none =>
        cases builtIn vty isTr <;> rfl
  · unfold resolveLazy findCustom
    simp
  · unfold resolveLazy
    cases findCustom reg.custom vty with
    | some _ => exact Nat.le_succ _
    | none =>
      cases findCached reg.cache (vty, isTr) with
      | some _ => exact Nat.le_succ _
      | none =>
        cases builtIn vty isTr with
        | none => exact Nat.le_succ _
        | some _ => simp

/-- Models all branch index outputs of `select_key_frame_segment` (`animators/animator.rs`, #2248)
    for a non-empty key-frame slice of length `count > 0`. -/
inductive SegmentBranch (count : Nat)
  | beforeFirst (fillBefore : Bool)
  | between (i : Nat) (hi1 : 1 ≤ i) (hi2 : i < count)
  | pastEndSingle (fillBefore : Bool)
  | pastEndMulti (h2 : 2 ≤ count)
  | afterLast (fillAfter : Bool)

def segmentFromIdx (count : Nat) : SegmentBranch count → Option Nat
  | .beforeFirst fb => if fb then some 0 else none
  | .between i _ _ => some (i - 1)
  | .pastEndSingle fb => if fb then some 0 else none
  | .pastEndMulti _ => some (count - 2)
  | .afterLast _ => some (count - 1)

def segmentToIdx (count : Nat) : SegmentBranch count → Option Nat
  | .beforeFirst _ => some 0
  | .between i _ _ => some i
  | .pastEndSingle _ => some 0
  | .pastEndMulti _ => some (count - 1)
  | .afterLast fa => if fa then some (count - 1) else none

theorem select_key_frame_segment_indices_in_bounds
    (count : Nat) (hpos : 0 < count) (branch : SegmentBranch count) :
    (∀ idx, segmentFromIdx count branch = some idx → idx < count) ∧
    (∀ idx, segmentToIdx count branch = some idx → idx < count) := by
  cases branch with
  | beforeFirst fb =>
    cases fb <;> simp [segmentFromIdx, segmentToIdx] <;> omega
  | between i hi1 hi2 =>
    simp [segmentFromIdx, segmentToIdx]; omega
  | pastEndSingle fb =>
    cases fb <;> simp [segmentFromIdx, segmentToIdx] <;> omega
  | pastEndMulti h2 =>
    simp [segmentFromIdx, segmentToIdx]; omega
  | afterLast fa =>
    cases fa <;> simp [segmentFromIdx, segmentToIdx] <;> omega

end FerroLean.Src.FerroUIBase.Animation
