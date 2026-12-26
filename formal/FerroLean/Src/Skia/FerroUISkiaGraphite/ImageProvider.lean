/-!
  # FerroLean.Src.Skia.FerroUISkiaGraphite.ImageProvider

  The recorder of a context asks a provider for the textures of the images somebody else draws with it (`graphite/image_provider.rs`). The provider
  is an object of the graphics library, which ends when that has no use for it. It has a reference of its own to what it asks, so that it may outlive
  the context, whose images it knows weakly.
-/

namespace FerroLean.Src.Skia.FerroUISkiaGraphite.ImageProvider

structure Images where
  /-- The context has its reference. -/
  own : Bool := true
  /-- The providers there are, with a reference each. -/
  providers : Nat := 0
  freed : Bool := false
  usedAfter : Bool := false

inductive Event where
  /-- The context makes the options of a recorder. -/
  | options
  /-- A provider is asked for a texture. -/
  | find
  /-- A provider ends (`gone`). -/
  | gone
  | contextEnds

/-- `counts`: a provider has a reference of its own. -/
def step (counts : Bool) (s : Images) : Event → Images
  | .options => if s.own then { s with providers := s.providers + 1 } else s
  | .find => if s.freed && decide (0 < s.providers) then { s with usedAfter := true } else s
  | .gone => if s.providers = 0 then s else
    { s with providers := s.providers - 1, freed := s.freed || (s.providers == 1 && !s.own) }
  | .contextEnds => { s with own := false, freed := s.freed || !counts || s.providers == 0 }

def run (counts : Bool) (events : List Event) : Images := events.foldl (step counts) {}

/-- They are freed exactly when nobody has a reference, and nobody used them after that. -/
def Right (s : Images) : Prop := s.usedAfter = false ∧ (s.freed = true ↔ s.own = false ∧ s.providers = 0)

theorem step_right (s : Images) (event : Event) (h : Right s) : Right (step true s event) := by
  obtain ⟨own, providers, freed, usedAfter⟩ := s
  obtain ⟨unused, right⟩ := h
  change usedAfter = false at unused
  change (freed = true ↔ own = false ∧ providers = 0) at right
  subst unused
  cases event <;> cases own <;> cases freed <;> cases providers <;> simp_all [step, Right]

theorem always_right (events : List Event) : Right (run true events) := by
  suffices all : ∀ s, Right s → Right (events.foldl (step true) s) from all {} ⟨rfl, by simp⟩
  induction events with
  | nil => exact fun _ h => h
  | cons event rest ih => exact fun s h => ih _ (step_right s event h)

/-- In whatever order recorders and the context end, no provider asks what is gone. -/
theorem a_provider_finds_its_images (events : List Event) : (run true events).usedAfter = false := (always_right events).1

/-- And nothing is left when the context and its recorders are gone. -/
theorem nothing_is_left (events : List Event) (context : (run true events).own = false) (providers : (run true events).providers = 0) :
    (run true events).freed = true := (always_right events).2.2 ⟨context, providers⟩

/-- Counterexample: a provider without a reference of its own asks what the context took with it. -/
theorem without_a_reference_it_asks_what_is_gone : (run false [.options, .contextEnds, .find]).usedAfter = true := by decide

end FerroLean.Src.Skia.FerroUISkiaGraphite.ImageProvider
