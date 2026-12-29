#!/usr/bin/env bash
# Installs a FerroUI sample on an Xbox in Developer Mode through Windows Device
# Portal, then launches it (docs/porting/uwp-xbox.md, section 5). Adapted from the deploy script of a
# sister project.
#
#   XBOX_HOST=<console address> scripts/uwp/console/deploy-xbox.sh          the CI build of HEAD (waits for it;
#                                                                  FERROUI_RUN_ID=<id> picks a run)
#   XBOX_HOST=<console address> scripts/uwp/console/deploy-xbox.sh <dir>    a package folder you already have
#
# The build is the artifact of the workflow xbox-uwp.yml on the branch xbox-uwp of the repository of the
# remote `origin` (FERROUI_REPO=<owner>/<name> overrides it). Set XBOX_USER and XBOX_PASS too if Device
# Portal authentication is turned on in Dev Home. The downloaded builds are kept in FERROUI_BUILD_CACHE
# (by default a folder of the temporary directory), the newest three.
#
# Use --app controller (default), --app catalog, --app probe, or --app renderers before the optional folder.
# It only installs and launches the selected sample's package. It never uninstalls a package: an older build of
# the sample is replaced by the install, as every build has a higher version.
set -euo pipefail
# On a machine that shares one console between projects, take the console lock first
# (`xbox-lock claim FerroUI "<what>" <minutes>`); this refuses to run while someone else holds it.
if command -v xbox-lock >/dev/null 2>&1; then
  xbox-lock check FerroUI || exit 3
fi

APP=controller
if [[ "${1:-}" == --app ]]; then
  APP="${2:-}"
  [[ -n "$APP" ]] || { echo "Usage: $0 [--app controller|catalog|probe|renderers] [package-dir]" >&2; exit 2; }
  shift 2
fi
case "$APP" in
  controller) ARTIFACT=xbox-controller-msix; EXPECTED_NAME=FerroUI.XboxController ;;
  catalog) ARTIFACT=control-catalog-xbox-msix; EXPECTED_NAME=FerroUI.ControlCatalog ;;
  probe) ARTIFACT=xbox-angle-probe-msix; EXPECTED_NAME=FerroUI.AngleProbe ;;
  renderers) ARTIFACT=xbox-renderer-probe-msix; EXPECTED_NAME=FerroUI.RendererProbe ;;
  *) echo "Unknown app '$APP'. Choose controller, catalog, probe or renderers." >&2; exit 2 ;;
esac
if (( $# > 1 )) || [[ "${1:-}" == -* ]]; then
  echo "Usage: $0 [--app controller|catalog|probe|renderers] [package-dir]" >&2
  exit 2
fi

HOST="${XBOX_HOST:?Set XBOX_HOST to the address of the Xbox (shown in Dev Home)}"
BASE="https://$HOST:11443"
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
WORKFLOW="xbox-uwp.yml"
BRANCH="xbox-uwp"
if [[ "$APP" == probe ]]; then BRANCH="xbox-angle-probe"; fi
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

if [[ -n "${FERROUI_REPO:-}" ]]; then
  REPO="$FERROUI_REPO"
else
  REPO="$(git -C "$ROOT" remote get-url origin | sed -E 's#^(https://github\.com/|git@github\.com:)##; s#\.git$##')"
fi

DIR="${1:-}"
if [[ -z "$DIR" ]]; then
  # Deploy the run of one exact commit, never "the newest successful run": right after a run finishes
  # the list of runs can still report the previous one as the newest, and a failed run would silently
  # fall back to an older build.
  RUN_ID="${FERROUI_RUN_ID:-}"
  if [[ -z "$RUN_ID" ]]; then
    git -C "$ROOT" fetch -q origin "$BRANCH" 2>/dev/null || true
    SHA="$(git -C "$ROOT" rev-parse HEAD)"
    if ! git -C "$ROOT" merge-base --is-ancestor "$SHA" "origin/$BRANCH" 2>/dev/null; then
      SHA="$(git -C "$ROOT" rev-parse "origin/$BRANCH")"
      echo "Warning: HEAD isn't pushed; deploying origin/$BRANCH (${SHA:0:7}) instead." >&2
    fi
    # The workflow does not run for a commit that changes documentation, or the scripts run against
    # the console (scripts/uwp/console), alone (paths-ignore in xbox-uwp.yml; keep DOCS_ONLY equal
    # to it). Every commit from HEAD back to the newest one that
    # touched anything else builds the same application, so the newest of those with a run is taken.
    DOCS_ONLY='\.md$|^docs/|^scripts/uwp/console/'
    CANDIDATES=("$SHA")
    while (( ${#CANDIDATES[@]} < 50 )); do
      LAST="${CANDIDATES[-1]}"
      CHANGED="$(git -C "$ROOT" diff-tree --no-commit-id --name-only -r --root "$LAST")"
      if [[ -z "$CHANGED" ]] || grep -qvE "$DOCS_ONLY" <<<"$CHANGED"; then break; fi
      PARENT="$(git -C "$ROOT" rev-parse -q --verify "$LAST^" 2>/dev/null)" || break
      CANDIDATES+=("$PARENT")
    done
    for _ in $(seq 40); do
      RUNS="$(gh run list -R "$REPO" --workflow "$WORKFLOW" --branch "$BRANCH" --limit 100 --json databaseId,headSha)"
      for CANDIDATE in "${CANDIDATES[@]}"; do
        RUN_ID="$(jq -r --arg sha "$CANDIDATE" 'map(select(.headSha == $sha)) | first | .databaseId // empty' <<<"$RUNS")"
        if [[ -n "$RUN_ID" ]]; then
          [[ "$CANDIDATE" != "$SHA" ]] && echo "${SHA:0:7} changes only documentation since ${CANDIDATE:0:7}; using that commit's build."
          SHA="$CANDIDATE"
          break 2
        fi
      done
      sleep 3
    done
    if [[ -z "$RUN_ID" ]]; then
      echo "No run of $WORKFLOW for ${SHA:0:7} after 2 minutes. The workflow runs only when started by hand:" >&2
      echo "  gh workflow run $WORKFLOW -R $REPO --ref $BRANCH -f apps=$APP" >&2
      echo "or build locally with scripts/uwp/linux/build-xbox.sh --app $APP and pass its folder." >&2
      exit 1
    fi
    if [[ "$(gh run view -R "$REPO" "$RUN_ID" --json status -q .status)" != completed ]]; then
      echo "Waiting for the run $RUN_ID (${SHA:0:7})..."
      gh run watch -R "$REPO" "$RUN_ID" >/dev/null || true
    fi
    CONCLUSION="$(gh run view -R "$REPO" "$RUN_ID" --json conclusion -q .conclusion)"
    if [[ "$CONCLUSION" != success ]]; then
      echo "The run $RUN_ID for ${SHA:0:7} ended '$CONCLUSION'; not deploying an older build in its place." >&2
      echo "Fix CI, or set FERROUI_RUN_ID to a specific run." >&2
      exit 1
    fi
  fi
  CACHE="${FERROUI_BUILD_CACHE:-${TMPDIR:-/tmp}/ferroui-xbox-uwp}"
  if [[ "$APP" != controller ]]; then CACHE="$CACHE/$APP"; fi
  DIR="$CACHE/build-$RUN_ID"
  if [[ ! -d "$DIR" ]]; then
    echo "Downloading the build of the run $RUN_ID..."
    gh run download -R "$REPO" "$RUN_ID" --name "$ARTIFACT" --dir "$DIR"
  fi
  # Each build is re-downloadable from CI: keep only the newest few.
  # The entries this script creates are named build-<numeric run ID>.
  # shellcheck disable=SC2012
  ls -dt "$CACHE"/build-* 2>/dev/null | tail -n +"$(( ${FERROUI_KEEP_BUILDS:-3} + 1 ))" | xargs -r rm -rf
fi

MSIX="$(find "$DIR" -name '*.msix' | head -n1)"
CER="$(find "$DIR" -name '*.cer' | head -n1)"
[[ -n "$MSIX" ]] || { echo "No .msix found in $DIR" >&2; exit 1; }

# Read the identity and version from the manifest before contacting Device Portal.
MANIFEST="$(unzip -p "$MSIX" AppxManifest.xml 2>/dev/null || true)"
IDENTITY_PATTERN='<Identity[[:space:]][^>]*>'
IDENTITY=""
[[ "$MANIFEST" =~ $IDENTITY_PATTERN ]] && IDENTITY="${BASH_REMATCH[0]}"
PACKAGE_NAME=""
NAME_PATTERN="[[:space:]]Name=[\"']([A-Za-z0-9.-]+)[\"']"
[[ "$IDENTITY" =~ $NAME_PATTERN ]] && PACKAGE_NAME="${BASH_REMATCH[1]}"
# A local Linux build (scripts/uwp/linux/build-xbox.sh) is the same sample as <name>.Local.
if [[ "$PACKAGE_NAME" != "$EXPECTED_NAME" && "$PACKAGE_NAME" != "$EXPECTED_NAME.Local" ]]; then
  echo "Selected $EXPECTED_NAME but found package identity '$PACKAGE_NAME'. Install cancelled." >&2
  exit 1
fi
EXPECTED_VERSION=""
VERSION_PATTERN="[[:space:]]Version=[\"']([0-9]+\.[0-9]+\.[0-9]+\.[0-9]+)[\"']"
[[ "$IDENTITY" =~ $VERSION_PATTERN ]] && EXPECTED_VERSION="${BASH_REMATCH[1]}"
[[ -n "$EXPECTED_VERSION" ]] || echo "Warning: the version of the package is unknown; cannot check which build was installed." >&2

JAR="$WORK/cookies"
CURL=(curl -sSk --cookie-jar "$JAR" --cookie "$JAR")
[[ -n "${XBOX_USER:-}" ]] && CURL+=(--user "$XBOX_USER:${XBOX_PASS:-}")

# Device Portal wants its CSRF cookie echoed back as a header on every POST.
"${CURL[@]}" -f -o /dev/null "$BASE/api/os/info"
# After a console restart Device Portal sets the cookie twice; the last one is the valid one.
CSRF="$(awk '$6 == "CSRF-Token" { token = $7 } END { print token }' "$JAR")"

FORM=(-F "package=@$MSIX")
[[ -n "$CER" ]] && FORM+=(-F "certificate=@$CER")

echo "Installing $(basename "$MSIX") on $HOST..."
"${CURL[@]}" -f -o /dev/null -H "X-CSRF-Token: $CSRF" "${FORM[@]}" \
  "$BASE/api/app/packagemanager/package?package=$(basename "$MSIX")"

# 204 while installing, 200 when done, 404 until the install has registered (allow a few), anything
# else is a failure with a JSON reason.
NOT_STARTED=0
while true; do
  STATUS="$("${CURL[@]}" -o "$WORK/state" -w '%{http_code}' "$BASE/api/app/packagemanager/state")"
  case "$STATUS" in
    204) sleep 2 ;;
    404) (( ++NOT_STARTED < 10 )) || { echo "Install never started: $(cat "$WORK/state")" >&2; exit 1; }; sleep 1 ;;
    200) break ;;
    *) echo "Install failed ($STATUS): $(cat "$WORK/state")" >&2; exit 1 ;;
  esac
done

# The state can report success before the list has the build: allow 20 seconds for the exact version.
for (( ATTEMPT=0; ATTEMPT<=10; ATTEMPT++ )); do
  PACKAGES="$("${CURL[@]}" -f "$BASE/api/app/packagemanager/packages" \
    | jq -c --arg prefix "${PACKAGE_NAME}_" '[.InstalledPackages[] | select(.PackageFullName | startswith($prefix))]')"
  if [[ -z "$EXPECTED_VERSION" ]]; then
    PACKAGE="$(jq -c 'max_by([.Version.Major, .Version.Minor, .Version.Build, .Version.Revision])' <<<"$PACKAGES")"
    break
  fi
  PACKAGE="$(jq -c --arg version "$EXPECTED_VERSION" \
    'map(select(([.Version.Major, .Version.Minor, .Version.Build, .Version.Revision] | join(".")) == $version)) | first' <<<"$PACKAGES")"
  [[ "$PACKAGE" != "null" ]] && break
  if (( ATTEMPT < 10 )); then sleep 2; fi
done
if [[ -z "$PACKAGE" || "$PACKAGE" == "null" ]]; then
  echo "Install reported success, but the console does not list $PACKAGE_NAME ${EXPECTED_VERSION}. Re-run the deploy." >&2
  exit 1
fi
INSTALLED_VERSION="$(jq -r '[.Version.Major, .Version.Minor, .Version.Build, .Version.Revision] | join(".")' <<<"$PACKAGE")"
echo "Installed $PACKAGE_NAME $INSTALLED_VERSION."

b64uri() { printf %s "$1" | base64 -w0 | jq -sRr @uri; }
APPID="$(b64uri "$(jq -r .PackageRelativeId <<<"$PACKAGE")")"
FULLNAME="$(b64uri "$(jq -r .PackageFullName <<<"$PACKAGE")")"

# A restart or a dev-mode update signs the console out, and the launch then fails with HTTP 400 (0x8004090a).
XBOX_HOST="$XBOX_HOST" "$(dirname "$0")/xbox-signin.sh" || echo "Warning: could not sign the console user in; the launch may fail." >&2
"${CURL[@]}" -f -o /dev/null --data '' -H "X-CSRF-Token: $CSRF" \
  "$BASE/api/taskmanager/app?appid=$APPID&package=$FULLNAME"
echo "Launched $PACKAGE_NAME $INSTALLED_VERSION."
echo "Its log: LocalAppData/${PACKAGE_NAME}_*/LocalState/ferroui-uwp.log in Device Portal's file explorer."
