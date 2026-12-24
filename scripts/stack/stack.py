#!/usr/bin/env python3
"""Stacked pull requests: show a stack and merge it from the bottom up (docs/stacked-pull-requests.md).

A stack is a chain of open pull requests, each based on the head branch of the one below it, the
lowest based on the default branch. Name any pull request of the stack; the chain is followed down
from it to the default branch (and up from it, for `list`).

  scripts/stack/stack.py list 290            # the stack of #290, bottom first, with the state of each
  scripts/stack/stack.py merge 290           # merges the stack up to #290 while each one is ready
  scripts/stack/stack.py merge 290 --wait    # and waits for the checks of the next one between merges
  scripts/stack/stack.py merge 290 --dry-run # says what it would merge
  scripts/stack/stack.py land 290            # GitHub's atomic stack merge, on the checks of the top part
  scripts/stack/stack.py land 290 --dry-run  # says how far it would land

`land` is the fast way (docs/stacked-pull-requests.md, "GitHub stacks"): it links the stack on
GitHub (`gh stack link`, the stacks of the `gh-stack` extension), takes the highest part that can
land, and merges it and every part below it into the default branch in one all-or-nothing operation
(`gh stack merge <pr> --merge --yes`): no retarget, no second run of the checks against the default
branch, no waiting between the parts. A part can land when its base is the branch of the one below
it (the default branch for the lowest) and it has no conflict. The top part that lands is the
highest one that is not a draft; the parts below it may be drafts (only the top of a stack is
marked ready, so that only it runs the checks, docs/ci.md), and `land` marks them ready just before
the merge, because GitHub merges no draft.

Only the checks of the top part decide, because its head contains the code of every part below it:
all of them must have passed on runs that started after the last change of its base, and GitHub must
say it can be merged (CLEAN). Two guards keep that true. The head of every lower part must be an
ancestor of the top head, so a part that was pushed and not merged up stops the landing. And when the
default branch has moved since the top was last merged with it, the files changed there must not
overlap the files of the stack (`CHANGELOG.md` aside), since the checks did not see the two together;
the top is then brought up to date first. GitHub checks nothing more than open and not a draft before
an atomic merge (the default branch has no required checks), so the script is what keeps a failing
stack out. The parts are merged with merge commits, as `merge` does.

A pull request is merged only when:
- its base is the default branch and GitHub says it can be merged without conflicts (CLEAN);
- every check of its head commit has ended in success, was skipped or neutral, and the latest run
  of each check started after the last change of its base (so a pull request that was retargeted
  from the branch below it is merged on checks against the default branch, not the old base);
  a check whose latest run was cancelled (a newer run of the workflow superseded it, as the retarget
  does) is not a failure: it is waited for, as a running one, until a newer run of it ends;
- it is not a draft.

It is merged with a merge commit (never squashed or rebased: that would rewrite the commits the
pull requests above it contain) and only if its head is still the commit that was checked
(`--match-head-commit`). The repository deletes the head branch of a merged pull request, and
GitHub then retargets the pull request above it to the default branch; the script waits for that
(and retargets it itself if GitHub has not within two minutes), then brings its branch up to date
with the new base (`gh pr update-branch`, a merge commit), which runs the checks again on a new
head: the CI does not run for `edited`, since the skipped checks of such a run would replace the
results of the real one. Without `--wait` the script stops there and says so; with it, it polls
until they end.

Needs the GitHub CLI (`gh`), signed in with write access to the repository.
"""

import argparse
import json
import re
import subprocess
import sys
import time
from datetime import datetime, timezone

FIELDS = "number,title,state,isDraft,baseRefName,headRefName,headRefOid,mergeable,mergeStateStatus,statusCheckRollup,url"
GOOD = {"SUCCESS", "SKIPPED", "NEUTRAL"}
# A run cancelled by a newer run of its workflow (the concurrency group of the CI cancels the run of
# the old base when a retarget starts one on the new base): neither passed nor failed.
SUPERSEDED = {"CANCELLED", "STALE"}
# The check of a CI run that left the build and test jobs to the pull request above (ci.yml). Its
# other checks pass or are skipped, so a part whose latest run has it must not be merged on them.
REDUCED_CHECK = "Reduced CI (the pull request above runs the full checks)"


def gh(*args, parse=True):
    result = subprocess.run(["gh", *args], capture_output=True, text=True)
    if result.returncode != 0:
        raise SystemExit(f"gh {' '.join(args)}: {result.stderr.strip()}")
    return json.loads(result.stdout) if parse else result.stdout


def repository():
    return gh("repo", "view", "--json", "nameWithOwner,defaultBranchRef")


def pull(number):
    return gh("pr", "view", str(number), "--json", FIELDS)


def pull_with_head(branch):
    found = gh("pr", "list", "--state", "open", "--head", branch, "--json", "number")
    return pull(found[0]["number"]) if found else None


def pulls_based_on(branch):
    """The open pull requests that are parts of the stack above `branch`. One labelled
    `stack-independent` is based on the branch without being a part of its stack."""
    found = gh("pr", "list", "--state", "open", "--base", branch, "--json", "number,labels")
    return [
        pull(item["number"])
        for item in found
        if not any(label["name"] == "stack-independent" for label in item["labels"])
    ]


def stack_below(top, default):
    """The pull requests from the bottom of the stack up to `top`."""
    chain = [top]
    while chain[0]["baseRefName"] != default:
        below = pull_with_head(chain[0]["baseRefName"])
        if below is None:
            raise SystemExit(
                f"#{chain[0]['number']} is based on {chain[0]['baseRefName']}, which is neither "
                f"{default} nor the head of an open pull request: not a stack on {default}"
            )
        if any(p["number"] == below["number"] for p in chain):
            raise SystemExit(f"the bases of #{below['number']} make a cycle")
        chain.insert(0, below)
    return chain


def stack_above(top):
    """The pull requests above `top`, following the first one based on each head."""
    chain = []
    current = top
    while True:
        above = pulls_based_on(current["headRefName"])
        if not above:
            return chain
        if len(above) > 1:
            print(f"note: several pull requests are based on {current['headRefName']}; following #{above[0]['number']}")
        chain.append(above[0])
        current = above[0]


def parse_time(text):
    return datetime.fromisoformat(text.replace("Z", "+00:00")) if text else None


def base_changed_at(repo, number):
    """When the base of the pull request was last changed (None if it never was)."""
    lines = gh("api", "--paginate", f"repos/{repo}/issues/{number}/timeline", "--jq",
               '.[] | select(.event == "base_ref_changed") | .created_at', parse=False)
    return max((parse_time(line.strip()) for line in lines.splitlines() if line.strip()), default=None)


def checks(pr, since):
    """(ready, summary): whether every check passed on runs newer than `since`, and a summary."""
    latest = {}
    for item in pr["statusCheckRollup"] or []:
        if item.get("__typename") == "StatusContext":
            name, state, started = item.get("context"), item.get("state"), item.get("startedAt")
            done = state not in ("PENDING", "EXPECTED")
            conclusion = "SUCCESS" if state == "SUCCESS" else state
        else:
            name, started = item.get("name"), item.get("startedAt")
            done = item.get("status") == "COMPLETED"
            conclusion = item.get("conclusion") or ""
        # A matrix job cancelled before its matrix was expanded keeps the unexpanded name
        # (`${{ matrix.os }}`); its expanded jobs are checks of their own, and no newer run ever
        # has that name.
        if "${{" in (name or "") and conclusion in SUPERSEDED:
            continue
        started = parse_time(started)
        previous = latest.get(name)
        # A run that has not started yet is newer than one that has ended.
        newer = started is None and not done and previous is not None and previous[1]
        if previous is None or newer or (started and previous[0] and started > previous[0]):
            latest[name] = (started, done, conclusion)
    if not latest:
        return False, "no checks"
    pending = [n for n, (_, done, _) in latest.items() if not done]
    cancelled = [n for n, (_, done, c) in latest.items() if done and c in SUPERSEDED]
    failed = [n for n, (_, done, c) in latest.items() if done and c not in GOOD and c not in SUPERSEDED]
    stale = [n for n, (s, _, _) in latest.items() if since and (s is None or s < since)]
    passed = len(latest) - len(pending) - len(cancelled) - len(failed)
    summary = f"{passed}/{len(latest)} passed"
    if failed:
        summary += f", failed: {', '.join(sorted(failed))}"
    if pending:
        summary += f", {len(pending)} running"
    if cancelled:
        summary += f", cancelled (waiting for a newer run): {', '.join(sorted(cancelled))}"
    if stale:
        summary += f", {len(stale)} older than the last change of the base"
    return not pending and not cancelled and not failed and not stale, summary


def has_reduced_ci(pr):
    """Whether the latest CI run of the head left its build and test jobs to a part above it."""
    runs = [item for item in pr["statusCheckRollup"] or [] if item.get("name") == REDUCED_CHECK]
    if not runs:
        return False
    latest = max(runs, key=lambda item: parse_time(item.get("startedAt")) or datetime.min.replace(tzinfo=timezone.utc))
    return latest.get("conclusion") == "SUCCESS"


def full_ci_hint(pr):
    # Marking it ready again starts every pull request workflow on it, as the top part it now is
    # (a manual run of ci.yml would leave out the workflows of the areas, docs/ci.md).
    return (f"its CI was reduced: run `gh pr ready {pr['number']} --undo && gh pr ready {pr['number']}` "
            "for the full checks")


def readiness(repo, pr, default):
    """(ready, reasons) of a pull request for merging now."""
    reasons = []
    if pr["state"] != "OPEN":
        reasons.append(pr["state"].lower())
    if pr["isDraft"]:
        reasons.append("a draft")
    if pr["baseRefName"] != default:
        reasons.append(f"based on {pr['baseRefName']}")
    if pr["mergeStateStatus"] != "CLEAN":
        reasons.append(f"merge state {pr['mergeStateStatus']}")
    ready, summary = checks(pr, base_changed_at(repo, pr["number"]))
    if not ready:
        reasons.append(f"checks: {summary}")
    if has_reduced_ci(pr):
        reasons.append(full_ci_hint(pr))
    return not reasons, reasons, summary


def wait_for_retarget(number, default, seconds=120):
    deadline = time.time() + seconds
    while time.time() < deadline:
        if pull(number)["baseRefName"] == default:
            break
        time.sleep(5)
    else:
        print(f"#{number} was not retargeted by GitHub; retargeting it to {default}")
        gh("pr", "edit", str(number), "--base", default, parse=False)
    # The new head runs the checks against the new base.
    result = subprocess.run(["gh", "pr", "update-branch", str(number)], capture_output=True, text=True)
    print(f"#{number}: {(result.stdout or result.stderr).strip() or 'branch updated'}")
    return pull(number)


def command_list(args):
    repo = repository()
    default = repo["defaultBranchRef"]["name"]
    top = pull(args.pr)
    chain = stack_below(top, default) + stack_above(top)
    print(f"the stack on {default}, bottom first:")
    for pr in chain:
        _, reasons, summary = readiness(repo["nameWithOwner"], pr, default)
        state = "ready to merge" if not reasons else "; ".join(reasons)
        print(f"  #{pr['number']} {pr['headRefName']} -> {pr['baseRefName']}: {pr['title']}")
        print(f"      checks {summary}; {state}")


def command_merge(args):
    repo = repository()
    name, default = repo["nameWithOwner"], repo["defaultBranchRef"]["name"]
    chain = stack_below(pull(args.pr), default)
    print("merging, bottom first: " + ", ".join(f"#{pr['number']}" for pr in chain))
    for index, pr in enumerate(chain):
        pr = pull(pr["number"])
        if index > 0 and pr["baseRefName"] != default:
            pr = wait_for_retarget(pr["number"], default)
        deadline = time.time() + args.timeout * 60
        while True:
            ready, reasons, _ = readiness(name, pr, default)
            if ready:
                break
            if not args.wait or any(r.startswith("checks:") and "failed" in r for r in reasons) or time.time() > deadline:
                print(f"#{pr['number']} is not ready: {'; '.join(reasons)}")
                if index > 0:
                    print(f"merged #{', #'.join(str(p['number']) for p in chain[:index])}; run this again when #{pr['number']} is ready")
                return 1
            print(f"#{pr['number']}: waiting ({'; '.join(reasons)})")
            time.sleep(60)
            pr = pull(pr["number"])
        if args.dry_run:
            print(f"would merge #{pr['number']} at {pr['headRefOid'][:10]} ({pr['title']})")
            if index + 1 < len(chain):
                print(f"would then wait for #{chain[index + 1]['number']} to be retargeted to {default} and checked again; stopping")
            return 0
        gh("pr", "merge", str(pr["number"]), "--merge", "--match-head-commit", pr["headRefOid"], parse=False)
        print(f"merged #{pr['number']} ({pr['title']})")
    print("the stack is merged")
    return 0


def merged_parts_to_keep(output, numbers):
    """The parts `gh stack link` would remove from an existing GitHub stack, bottom first, from its
    message "this would remove #1702, #1703 from the stack": the merged parts below the chain."""
    match = re.search(r"would remove ((?:#\d+(?:,\s*)?)+)", output)
    if not match:
        raise SystemExit(f"gh stack link {' '.join(numbers)}: {output.strip()}")
    return [n for n in re.findall(r"#(\d+)", match.group(1)) if n not in numbers]


# The merge states of a part below the top: its own checks may still run or have failed (UNSTABLE),
# since the top's checks decide, but it cannot have a conflict.
LOWER_PART_STATES = {"CLEAN", "UNSTABLE", "HAS_HOOKS"}
# Files that many changes add a line to, and that merge without a meaning of their own.
OVERLAP_IGNORED = {"CHANGELOG.md"}


def part_reasons(pr, expected_base):
    """Why a part of a GitHub stack cannot land, whatever its own checks say. A draft can land
    below the top part (`land` marks it ready first), not as the top."""
    reasons = []
    if pr["state"] != "OPEN":
        reasons.append(pr["state"].lower())
    if pr["baseRefName"] != expected_base:
        reasons.append(f"based on {pr['baseRefName']}, not {expected_base}")
    if pr["mergeStateStatus"] not in LOWER_PART_STATES:
        reasons.append(f"merge state {pr['mergeStateStatus']}")
    return reasons


def git(*args):
    return subprocess.run(["git", *args], capture_output=True, text=True)


def git_lines(*args):
    result = git(*args)
    if result.returncode != 0:
        raise SystemExit(f"git {' '.join(args)}: {result.stderr.strip()}")
    return {line.strip() for line in result.stdout.splitlines() if line.strip()}


def top_guards(parts, default):
    """Why the checks of the top part do not speak for the whole stack (empty when they do)."""
    top = parts[-1]["headRefOid"]
    fetched = git("fetch", "-q", "origin", f"+refs/heads/{default}:refs/remotes/origin/{default}",
                  *[part["headRefOid"] for part in parts])
    if fetched.returncode != 0:
        raise SystemExit(f"git fetch: {fetched.stderr.strip()}")
    reasons = [
        f"the head of #{part['number']} is not in the top: merge it up"
        for part in parts[:-1]
        if git("merge-base", "--is-ancestor", part["headRefOid"], top).returncode != 0
    ]
    main = f"refs/remotes/origin/{default}"
    base = git("merge-base", main, top).stdout.strip()
    if not base:
        raise SystemExit(f"{top} has no common history with {default}")
    moved = git_lines("diff", "--name-only", base, main)
    overlap = sorted((moved & git_lines("diff", "--name-only", base, top)) - OVERLAP_IGNORED)
    if overlap:
        shown = ", ".join(overlap[:5]) + (f" and {len(overlap) - 5} more" if len(overlap) > 5 else "")
        reasons.append(f"{default} has moved and changed files of the stack ({shown}): merge {default} into the bottom part and up the stack")
    return reasons


def command_land(args):
    repo = repository()
    name, default = repo["nameWithOwner"], repo["defaultBranchRef"]["name"]
    top = pull(args.pr)
    chain = stack_below(top, default) + stack_above(top)
    parts = []
    expected_base = default
    for pr in chain:
        reasons = part_reasons(pr, expected_base)
        print(f"  #{pr['number']} {pr['headRefName']} -> {pr['baseRefName']}: "
              f"{'can land' if not reasons else '; '.join(reasons)}")
        if reasons:
            break
        parts.append(pr)
        expected_base = pr["headRefName"]
    # The top part is the highest one that is not a draft: the drafts above it stay open.
    while parts and parts[-1]["isDraft"]:
        print(f"  #{parts[-1]['number']} is a draft: it stays open above the top part")
        parts.pop()
    if not parts:
        print("nothing to land: no part of the stack can land as its top (a draft, or the lowest cannot land)")
        return 1
    landed = parts[-1]
    passed, summary = checks(landed, base_changed_at(name, landed["number"]))
    print(f"  top #{landed['number']}: {summary}, merge state {landed['mergeStateStatus']}")
    if not passed or landed["mergeStateStatus"] != "CLEAN":
        print(f"nothing landed: the checks of the top part #{landed['number']} have not all passed")
        return 1
    if has_reduced_ci(landed):
        print(f"nothing landed: #{landed['number']} is the top part here, but {full_ci_hint(landed)}")
        return 1
    guards = top_guards(parts, default)
    if guards:
        for reason in guards:
            print(f"  not landed: {reason}")
        return 1
    numbers = [str(pr["number"]) for pr in chain]
    upto = [pr["number"] for pr in chain[:chain.index(landed) + 1]]
    if args.dry_run:
        drafts = [f"#{pr['number']}" for pr in parts[:-1] if pr["isDraft"]]
        if drafts:
            print(f"would mark {', '.join(drafts)} ready for review")
        if len(chain) > 1:
            print(f"would link {', '.join('#' + n for n in numbers)} as a GitHub stack and merge "
                  f"{', '.join(f'#{n}' for n in upto)} into {default} at once")
        else:
            print(f"would merge #{landed['number']} into {default}")
        return 0
    if len(chain) > 1:
        # A stack that already exists on GitHub keeps its merged parts, and `gh stack link` refuses a
        # list without them ("this would remove #N, #M"). Link again with those parts first: parts
        # added above the stack since it was linked join it, and `gh stack merge` of the top works.
        result = subprocess.run(["gh", "stack", "link", *numbers], capture_output=True, text=True)
        output = result.stdout + result.stderr
        if result.returncode != 0 and "would remove" in output:
            kept = merged_parts_to_keep(output, numbers)
            result = subprocess.run(["gh", "stack", "link", *kept, *numbers], capture_output=True, text=True)
            output = result.stdout + result.stderr
        if result.returncode == 0:
            print(result.stdout.strip())
        else:
            raise SystemExit(f"gh stack link {' '.join(numbers)}: {output.strip()}")
    # GitHub merges no draft. The checks of a part marked ready now are reduced (a part is above
    # it), and the merge does not wait for them: the top part's checks decided.
    for pr in parts[:-1]:
        if pr["isDraft"]:
            gh("pr", "ready", str(pr["number"]), parse=False)
            print(f"marked #{pr['number']} ready for review")
    if len(chain) > 1:
        print(gh("stack", "merge", str(landed["number"]), "--merge", "--yes", parse=False).strip())
    else:
        # A single pull request is no GitHub stack (`gh stack merge` refuses it): a plain merge
        # commit, pinned to the head whose checks were read.
        print(gh("pr", "merge", str(landed["number"]), "--merge", "--match-head-commit",
                 landed["headRefOid"], parse=False).strip())
    print(f"landed {', '.join(f'#{n}' for n in upto)}")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    show = sub.add_parser("list", help="show the stack of a pull request")
    show.add_argument("pr", type=int)
    merge = sub.add_parser("merge", help="merge the stack up to a pull request, bottom first")
    merge.add_argument("pr", type=int)
    merge.add_argument("--wait", action="store_true", help="wait for the checks of each pull request")
    merge.add_argument("--timeout", type=int, default=180, help="minutes to wait for one pull request (with --wait)")
    merge.add_argument("--dry-run", action="store_true", help="say what would be merged first, and merge nothing")
    land = sub.add_parser("land", help="merge the stack at once, when the checks of its top part passed (GitHub stacks)")
    land.add_argument("pr", type=int)
    land.add_argument("--dry-run", action="store_true", help="say how far it would land, and merge nothing")
    args = parser.parse_args()
    return {"list": command_list, "merge": command_merge, "land": command_land}[args.command](args)


if __name__ == "__main__":
    sys.exit(main() or 0)
