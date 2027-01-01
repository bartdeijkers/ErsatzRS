"""Qualify a Windows beta version bump using a full run on its first parent.

Only reuse test results. Never accept binaries from a different version or
produce another ci-full marker from this proof.
"""

import json
import os
from pathlib import Path
import posixpath
import re
import subprocess
import sys
import tomllib

CAPACITY = {"Next engine", "Playwright E2E (general, chromium)", "Playwright E2E (general, firefox)"}
REQUIRED = CAPACITY | {
    "Preflight", "Format", "Documentation links", "Cargo deny", "Clippy", "Build CI artifacts",
    "Test", "Teletext 1.5", "Playwright E2E (1.5, chromium)", "Playwright E2E (1.5, firefox)", "CI ok",
}


def git(*args):
    return subprocess.check_output(["git", *args]).decode()


def version_change(base, candidate):
    """Reconstruct every allowed Cargo edit from the previous source."""
    def read(rev, path):
        return git("show", f"{rev}:{path}")

    paths = set(git("diff", "--no-renames", "--name-only", "-z", base, candidate, "--").split("\0")[:-1])
    if not {"Cargo.toml", "Cargo.lock"} <= paths or git("diff", "--summary", "--no-renames", base, candidate, "--"):
        return None
    workspace = tomllib.loads(read(base, "Cargo.toml"))["workspace"]
    old = workspace["package"]["version"]
    match = re.fullmatch(r"(\d+\.\d+\.\d+-beta\.)([1-9]\d*)", old)
    if not match:
        return None
    new = match[1] + str(int(match[2]) + 1)
    members = {}
    for directory in workspace["members"]:
        package = tomllib.loads(read(base, directory + "/Cargo.toml"))["package"]
        if package["version"] == {"workspace": True}:
            members[package["name"]] = directory
    manifests = {"Cargo.toml"} | {folder + "/Cargo.toml" for folder in members.values()}
    if not members or paths - manifests - {"Cargo.lock", "CHANGELOG.md", "docs/progress/sessions.ndjson"}:
        return None

    lock = read(base, "Cargo.lock")
    for name in members:
        entry = f'[[package]]\nname = "{name}"\nversion = "{old}"\n'
        if lock.count(entry) != 1:
            return None
        lock = lock.replace(entry, entry.replace(old, new))
    if lock != read(candidate, "Cargo.lock"):
        return None

    for path in manifests:
        text = read(base, path)
        if path == "Cargo.toml":
            header = f'[workspace.package]\nversion = "{old}"\n'
            if text.count(header) != 1:
                return None
            text = text.replace(header, header.replace(old, new))
        for name, folder in members.items():
            relative = posixpath.relpath(folder, posixpath.dirname(path) or ".")
            prefix = f'{name} = {{ path = "{relative}", version = "{old}"'
            text = re.sub("^" + re.escape(prefix), lambda m: m[0].replace(old, new), text, flags=re.M)
        if read(candidate, path) != text:
            return None
    return old, new


def api(repo, path):
    return json.loads(subprocess.check_output(["gh", "api", f"repos/{repo}/actions/{path}"], timeout=30))


def full_run(repo, base, tree, marker):
    source = marker.get("workflow_run") or {}
    run_id = source.get("id")
    if (marker.get("expired") is not False or marker.get("name") != "ci-full-" + tree
            or not source.get("repository_id") or source["repository_id"] != source.get("head_repository_id")
            or type(run_id) is not int or type(marker.get("id")) is not int):
        return None
    run = api(repo, f"runs/{run_id}")
    if (run.get("id") != run_id or run.get("path") != ".github/workflows/ci.yml"
            or run.get("status") != "completed" or run.get("conclusion") != "success"
            or run["head_repository"]["full_name"] != repo or run["head_sha"] != source["head_sha"]
            or run.get("run_attempt") != 1):
        return None
    if run["event"] == "pull_request":
        # The PR head itself is not necessarily the tested merge.
        parents = git("show", "-s", "--format=%P", base).split()
        if len(parents) != 2 or run["head_sha"] != parents[1]:
            return None
    elif run["event"] not in ("workflow_dispatch", "push", "schedule") or run["head_sha"] != base:
        return None
    response = api(repo, f"runs/{run_id}/jobs?per_page=100&filter=latest")
    jobs = {row["name"]: row for row in response["jobs"]}
    if len(jobs) != response["total_count"] or not REQUIRED <= jobs.keys():
        return None
    for name in REQUIRED:
        job = jobs[name]
        if (job["status"] != "completed" or job["conclusion"] != "success"
                or job["run_id"] != run_id or job["run_attempt"] != 1):
            return None
        if name in CAPACITY and not any(step["name"] == "Confirm capacity coverage"
                                        and step["conclusion"] == "success" for step in job["steps"]):
            return None
    return {"run_id": run_id, "marker_id": marker["id"], "jobs": {k: jobs[k]["id"] for k in sorted(REQUIRED)}}


def evidence(repo, candidate):
    if not re.fullmatch("[0-9a-f]{40}", candidate) or git("rev-parse", "HEAD").strip() != candidate:
        return None
    base = git("rev-parse", "HEAD^1").strip()
    versions = version_change(base, candidate)
    if not versions:
        return None
    tree = git("rev-parse", base + "^{tree}").strip()
    markers = api(repo, f"artifacts?name=ci-full-{tree}&per_page=100")["artifacts"]
    for marker in markers:
        proof = full_run(repo, base, tree, marker)
        if proof:
            return dict(proof, base=base, tree=tree, candidate=candidate, versions=versions)
    return None


if __name__ == "__main__":
    try:
        proof = evidence(os.environ["GITHUB_REPOSITORY"], os.environ["GITHUB_SHA"])
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError) as error:
        print(f"Beta evidence unavailable ({type(error).__name__}). Keeping normal CI.", file=sys.stderr)
        proof = None
    if proof:
        print("Verified Windows beta test provenance: " + json.dumps(proof, sort_keys=True))
        if "GITHUB_OUTPUT" in os.environ:
            with Path(os.environ["GITHUB_OUTPUT"]).open("a") as output:
                print("lane=light", file=output)
    elif "GITHUB_OUTPUT" not in os.environ:
        sys.exit("No qualifying beta evidence")
