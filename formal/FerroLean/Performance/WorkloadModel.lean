/-!
  # FerroLean.Performance.WorkloadModel

  The benchmarks of the repository as workloads: what happens in each phase of a frame, how often for a given size,
  and what one of it takes. The prediction stands beside what was measured; what the model does not explain is work
  that nobody has accounted for. Times are in tenths of a nanosecond.
-/

namespace FerroLean.Performance.WorkloadModel

inductive Phase where
  | application | boundary | styles | bindings | layout | recording | rendering | gpu | collector
  deriving DecidableEq, Repr

inductive Runner where
  | ui | render | gpu
  deriving DecidableEq, Repr

/-- Who runs a phase, or waits for it: the UI thread stands still while the collector moves objects. -/
def runner : Phase → Runner
  | .rendering => .render | .gpu => .gpu | _ => .ui

/-- Something that is done `fixed` times, and `each` times for one of the size. -/
structure Term where
  phase : Phase
  what : String
  fixed : Nat := 0
  each : Nat := 0
  weight : Nat
  deriving Repr

def Term.time (t : Term) (size : Nat) : Nat := (t.fixed + t.each * size) * t.weight

structure Reading where
  what : String
  time : Nat
  deriving Repr

inductive Evidence where
  | measured | supposed
  deriving DecidableEq, Repr

/-- What can be done: the steps of the plan for the boundary, and what is known of the engine. -/
inductive Remedy where
  | writeSlots | changeSets | islands | birthBlocks | columns | quads | oneStyleEngine | oneStore | collectorSize
  | measureHolds | shorterRecording | glyphReplay | bands | treeOrder | start
  deriving DecidableEq, Repr

structure Workload where
  key : String
  name : String
  /-- Whether the application is one of .NET on FerroUI.Avalonia. -/
  net : Bool := false
  size : Nat
  sizeName : String
  terms : List Term := []
  /-- What the prediction is compared with. -/
  reading : Option Reading := none
  others : List Reading := []
  limit : Phase
  evidence : Evidence
  remedies : List Remedy
  /-- What a user waits for now, when `reading` is another time. -/
  now : Option Reading := none
  /-- The best that can be reached, with the reason. -/
  best : Option Reading := none
  /-- The counter or the time that decides what is not explained. -/
  missing : String
  /-- The benchmarks that are this workload, with their parameters. -/
  benches : List String

def total (terms : List Term) (size : Nat) : Nat := (terms.map (·.time size)).foldr (· + ·) 0

def inPhase (w : Workload) (p : Phase) : Nat := total (w.terms.filter (·.phase == p)) w.size

/-- The share of the reading that the model explains, in percent. -/
def explained (w : Workload) : Option Nat :=
  if w.terms.isEmpty then none else w.reading.map (fun r => total w.terms w.size * 100 / r.time)

/-- What is lost against the best, in percent of what it takes now. -/
def lost (w : Workload) : Nat :=
  match w.now.orElse (fun _ => w.reading), w.best with
  | some now, some best => (now.time - best.time) * 100 / now.time
  | _, _ => 0

/-- The phases a remedy shortens. -/
def worksOn : Remedy → List Phase
  | .writeSlots => [.boundary, .collector] | .changeSets => [.boundary] | .islands => [.collector, .boundary]
  | .birthBlocks => [.boundary, .application] | .columns => [.layout] | .quads => [.recording, .rendering]
  | .oneStyleEngine => [.styles, .boundary, .collector] | .oneStore => [.boundary] | .collectorSize => [.collector]
  | .measureHolds => [.layout] | .shorterRecording => [.recording] | .glyphReplay => [.rendering] | .bands => [.rendering]
  | .treeOrder => [.layout, .styles, .application] | .start => [.application]

/-- Whether a remedy can change what limits a workload: it shortens work of the thread that sets the time. -/
def helps (r : Remedy) (w : Workload) : Bool := (worksOn r).any (fun p => runner p == runner w.limit)

theorem term_grows_no_faster (t : Term) (size times : Nat) (some_ : 1 ≤ times) : t.time (times * size) ≤ times * t.time size := by
  have inner : t.fixed + t.each * (times * size) ≤ times * (t.fixed + t.each * size) := by
    rw [Nat.mul_add, Nat.mul_left_comm t.each times size]
    exact Nat.add_le_add_right (Nat.le_mul_of_pos_left _ some_) _
  calc (t.fixed + t.each * (times * size)) * t.weight
      ≤ (times * (t.fixed + t.each * size)) * t.weight := Nat.mul_le_mul_right _ inner
    _ = times * ((t.fixed + t.each * size) * t.weight) := Nat.mul_assoc ..

/-- Whatever is made of terms grows no faster than its size: four times the size takes at most four times as long. A
    measurement that grows faster has a step that is not linear, or memory that does not fit a cache any more. -/
theorem workload_grows_no_faster (terms : List Term) (size times : Nat) (some_ : 1 ≤ times) :
    total terms (times * size) ≤ times * total terms size := by
  induction terms with
  | nil => simp [total]
  | cons t rest ih =>
    simp only [total, List.map_cons, List.foldr_cons] at *
    rw [Nat.mul_add]
    exact Nat.add_le_add (term_grows_no_faster t size times some_) ih

/-- What does not depend on the size costs the same at every size: a list that shows what is in view. -/
theorem shown_part_alone_is_constant (terms : List Term) (shown : ∀ t, t ∈ terms → t.each = 0) (one other : Nat) :
    total terms one = total terms other := by
  induction terms with
  | nil => rfl
  | cons t rest ih =>
    simp only [total, List.map_cons, List.foldr_cons] at *
    rw [ih (fun u hu => shown u (List.mem_cons_of_mem _ hu))]
    simp [Term.time, shown t (List.mem_cons_self ..)]

/-- A frame takes at least as long as its busiest thread, so work that is taken from another one does not shorten it. -/
theorem frame_is_no_shorter_than_its_busiest_thread (threads : List Nat) (frame : Nat)
    (waits : ∀ t, t ∈ threads → t ≤ frame) : threads.foldr max 0 ≤ frame := by
  induction threads with
  | nil => simp
  | cons t rest ih =>
    simp only [List.foldr_cons]
    exact Nat.max_le.mpr ⟨waits t (List.mem_cons_self ..), ih (fun u hu => waits u (List.mem_cons_of_mem _ hu))⟩

end FerroLean.Performance.WorkloadModel
