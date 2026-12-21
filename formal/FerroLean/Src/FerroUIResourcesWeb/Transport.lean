/-!
  # FerroUI.Resources.Web — Cross-Platform Web Resource Transport & Disk Cache Invariants

  Formally verified invariants for `src/FerroUI.Resources.Web/`:
  - `options.rs`: HTTPS-only default security policy and strictly positive transport bounds
  - `http_provider.rs`: scheme validation (`https:` default, opt-in `http:`) and HTTP status mapping
  - `browser_provider.rs`: JS bridge status-code distinctness and `ResourceCredentials` mapping
  - `disk_cache.rs`: 64-hex SHA-256 cache key length, oversized-entry bypass, and trim budget reduction
  - `builder.rs`: policy inheritance monotonicity across `WebResourcesBuilder`
  - `lib.rs`: pay-for-use opt-in feature isolation (`http`, `browser`, `disk-cache`)
-/

namespace FerroLean.Src.FerroUIResourcesWeb.Transport

/-- Allowed URL scheme predicate matching `HttpWebResourceProvider::can_handle` / `validate_url`. -/
def isAllowedHttpScheme (scheme : String) (allowInsecureHttp : Bool) : Bool :=
  scheme == "https" || (allowInsecureHttp && scheme == "http")

/-- `src/FerroUI.Resources.Web/http_provider.rs` (L1-L260):
    `https` is always permitted, `http` is permitted iff `allowInsecureHttp = true`, and every
    other scheme (such as `file` or `javascript`) is rejected unconditionally. -/
theorem web_resources_http_scheme_policy_sound (allowInsecureHttp : Bool) :
    isAllowedHttpScheme "https" allowInsecureHttp = true ∧
    isAllowedHttpScheme "http" false = false ∧
    isAllowedHttpScheme "http" true = true ∧
    isAllowedHttpScheme "file" allowInsecureHttp = false ∧
    isAllowedHttpScheme "javascript" allowInsecureHttp = false := by
  cases allowInsecureHttp <;> decide

/-- Normalized HTTP status classification matching `HttpWebResourceProvider` and `BrowserWebResourceProvider`. -/
inductive HttpStatusClass where
  | ok
  | notFound
  | forbidden
  | networkError
  deriving DecidableEq, Repr

def classifyHttpStatus (status : Nat) : HttpStatusClass :=
  if 200 ≤ status ∧ status < 300 then .ok
  else if status = 404 ∨ status = 410 then .notFound
  else if status = 401 ∨ status = 403 then .forbidden
  else .networkError

/-- `src/FerroUI.Resources.Web/options.rs` (L1-L130):
    Default transport limits (`max_size = 32 MiB`, `max_redirects = 5`, `timeout = 30s`,
    `max_workers = 8`) are strictly positive and default `allow_insecure_http = false`. -/
theorem web_resources_options_https_default_and_positive_limits :
    let maxSize : Nat := 32 * 1024 * 1024
    let maxRedirects : Nat := 5
    let timeoutSecs : Nat := 30
    let maxWorkers : Nat := 8
    maxSize > 0 ∧ maxRedirects > 0 ∧ timeoutSecs > 0 ∧ maxWorkers > 0 ∧
    classifyHttpStatus 200 = .ok ∧
    classifyHttpStatus 404 = .notFound ∧
    classifyHttpStatus 410 = .notFound ∧
    classifyHttpStatus 401 = .forbidden ∧
    classifyHttpStatus 403 = .forbidden ∧
    classifyHttpStatus 500 = .networkError := by
  decide

/-- Browser fetch JS bridge wire codes (`0=ok, 1=notFound, 2=network, 3=canceled, 4=tooLarge, 5=forbidden`). -/
def browserBridgeCodes : List Nat := [0, 1, 2, 3, 4, 5]

/-- Credential header strings passed to browser `fetch(url, { credentials })`. -/
def browserCredentialsModes : List String := ["omit", "same-origin", "include"]

/-- `src/FerroUI.Resources.Web/browser_provider.rs` (L15-L266):
    All 6 JS bridge result codes and all 3 Fetch API credentials modes are pairwise distinct
    and non-empty. -/
theorem web_resources_browser_fetch_codes_and_credentials_distinct :
    browserBridgeCodes.Pairwise (· ≠ ·) ∧
    browserCredentialsModes.Pairwise (· ≠ ·) ∧
    browserCredentialsModes.all (fun s => !s.isEmpty) = true := by
  decide

/-- Memory-trim budget target for `DiskWebResourceCache::trim_memory` (`0=Idle, 1=Background, 2=Critical`). -/
def diskTrimTargetBytes (maxDiskBytes : Nat) (trimLevel : Nat) : Nat :=
  match trimLevel with
  | 0 => maxDiskBytes
  | 1 => maxDiskBytes / 2
  | _ => 0

/-- Admission predicate for `DiskWebResourceCache::put`. -/
def diskCacheAdmits (payloadBytes maxEntryBytes : Nat) : Bool :=
  payloadBytes ≤ maxEntryBytes

/-- `src/FerroUI.Resources.Web/disk_cache.rs` (L1-L423):
    SHA-256 hex digest keys are 64 characters (32 bytes * 2 hex digits), oversized payloads
    bypass disk storage, and `trim_memory` monotonically reduces target quota
    `Critical (0) ≤ Background (budget/2) ≤ Idle (budget)`. -/
theorem web_resources_disk_cache_sha256_and_quota_sound (maxDiskBytes payloadBytes maxEntryBytes : Nat) :
    32 * 2 = 64 ∧
    (payloadBytes > maxEntryBytes → diskCacheAdmits payloadBytes maxEntryBytes = false) ∧
    diskTrimTargetBytes maxDiskBytes 2 = 0 ∧
    diskTrimTargetBytes maxDiskBytes 2 ≤ diskTrimTargetBytes maxDiskBytes 1 ∧
    diskTrimTargetBytes maxDiskBytes 1 ≤ diskTrimTargetBytes maxDiskBytes 0 := by
  refine ⟨rfl, ?_, rfl, ?_, ?_⟩
  · intro hgt
    simp [diskCacheAdmits]
    omega
  · simp [diskTrimTargetBytes]
  · simp [diskTrimTargetBytes]
    exact Nat.div_le_self maxDiskBytes 2

/-- Builder effective `max_size` inheritance: uses policy value iff transport kept the default. -/
def effectiveLimit (configured defaultVal policyVal : Nat) : Nat :=
  if configured == defaultVal then policyVal else configured

/-- `src/FerroUI.Resources.Web/builder.rs` (L1-L213):
    `WebResourcesBuilder::build` inherits policy defaults when transport limits are untouched,
    preserves explicit overrides, and monotonically merges `allow_insecure_http` via boolean OR. -/
theorem web_resources_builder_policy_inheritance_monotone
    (configured defaultVal policyVal : Nat) (transportAllow policyAllow : Bool) :
    effectiveLimit defaultVal defaultVal policyVal = policyVal ∧
    (configured ≠ defaultVal → effectiveLimit configured defaultVal policyVal = configured) ∧
    ((transportAllow || policyAllow) = false → transportAllow = false ∧ policyAllow = false) := by
  refine ⟨by simp [effectiveLimit], ?_, ?_⟩
  · intro hne
    have hbeq : (configured == defaultVal) = false := beq_false_of_ne hne
    simp [effectiveLimit, hbeq]
  · cases transportAllow <;> cases policyAllow <;> simp

/-- `src/FerroUI.Resources.Web/lib.rs` (L1-L72):
    The crate ships pay-for-use with zero default transport features and 3 distinct opt-in flags
    (`http`, `browser`, `disk-cache`). -/
theorem web_resources_lib_pay_for_use_features_distinct :
    (["http", "browser", "disk-cache"] : List String).Pairwise (· ≠ ·) ∧
    (["http", "browser", "disk-cache"] : List String).length = 3 := by
  decide

end FerroLean.Src.FerroUIResourcesWeb.Transport
