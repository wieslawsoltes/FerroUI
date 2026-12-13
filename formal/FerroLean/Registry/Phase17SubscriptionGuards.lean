import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase17SubscriptionGuards : List LawEntry := [
  -- The guard of a subscription (src/FerroUI.System/subscription.rs, #1911)
  LawEntry.mk "FerroLean.Src.FerroUI.System.SubscriptionP17.subscription_guard_single_ending" "dataReactiveDi" "src/FerroUI.System/subscription.rs" "L20-L45" "A subscription guard ends with one operation: drop and dispose dispose the handle once, detach disposes nothing and hands the handle back.",
  LawEntry.mk "FerroLean.Src.FerroUI.System.SubscriptionP17.subscription_guards_account" "dataReactiveDi" "src/FerroUI.System/subscription.rs" "L20-L45" "Over any guards, the handles their guards dispose plus the handles detached to callers equal the number of guards."
]

end FerroLean.Registry
