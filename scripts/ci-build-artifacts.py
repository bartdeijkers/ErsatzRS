#!/usr/bin/env python3
"""Package and verify exact-source CI executables and a matched Leptos site."""

import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import platform
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import tomllib
from contextlib import suppress


REQUIRED = {
    "rust": ("nextest.tar.zst", "bin/cargo-nextest", "bin/xtask", "bin/provision_runtime", "bin/ersatzrs-web-smoke"),
    "web": ("bin/xtask", "bin/provision_runtime", "bin/ersatzrs-web",
            "site/pkg/ersatzrs-web.js", "site/pkg/ersatzrs-web.wasm",
            "site/bundle.css", "site/channel-preview.js", "site/vendor/hls/hls.mjs",
            "site/vendor/hls/LICENSE"),
}
# Schema 1 required the complete Rust product, including its smoke server.
# Schema 2 makes that optional but keeps every consumer's requirement explicit.
CAPABILITIES = {
    "rust": {"rust-tests": REQUIRED["rust"][:-1],
             "smoke-server": ("bin/ersatzrs-web-smoke",)},
    "web": {"matched-web": REQUIRED["web"]},
}
BASE_CAPABILITY = {"rust": "rust-tests", "web": "matched-web"}
LOCAL_GROUP_MARKER = ".ersatzrs-ci-artifacts"
LOCAL_GROUP_OWNER = b"ersatzrs-ci-artifacts-group-v1\n"
BUILD_FLAG_KEYS = ("RUSTFLAGS", "CARGO_PROFILE_TEST_DEBUG", "LEPTOS_OUTPUT_NAME", "LEPTOS_HASH_FILES")
# Explicit recovery-only edits that cannot change compiled/runtime inputs.
# The qualified browser spec is executed from the checkout, never compiled
# into these products. Its changes invalidate its browser suite's results.
# Rust tests, runtime pins and Cargo configuration still fail closed.
REUSE_SOURCE_EXCEPTIONS = {
    ".github/workflows/ci.yml", "scripts/ci-build-artifacts.py", "scripts/ci-build-artifacts_test.py",
    "scripts/ci-teletext-selection.py", "scripts/ci-teletext-selection_test.py",
    "BUILD.md", "docs/progress/milestones.toml", "docs/progress/phase.toml",
    "docs/progress/sessions.ndjson", "docs/progress/parity/upstream-baseline-catch-up.toml",
    "tests/e2e/ffmpeg-profiles.spec.ts",
    "tests/e2e/local-library-scan-lifecycle.spec.ts",
}


def digest(path):
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def host():
    return {"system": platform.system(), "machine": platform.machine(),
            "libc": list(platform.libc_ver())}


def capability_names(kind, names):
    if (not isinstance(names, list) or not names
            or any(not isinstance(name, str) for name in names)
            or len(set(names)) != len(names) or set(names) - CAPABILITIES[kind].keys()
            or BASE_CAPABILITY[kind] not in names):
        raise ValueError("invalid CI artifact capabilities")
    return sorted(names)


def check_required(root, kind, capabilities):
    required = {name for capability in capabilities for name in CAPABILITIES[kind][capability]}
    for name in required:
        path = root / name
        if not path.is_file() or not path.stat().st_size:
            raise ValueError(f"missing or empty CI build product: {name}")
    for name in required:
        if name.startswith("bin/") and not os.access(root / name, os.X_OK):
            raise ValueError(f"CI executable lost its executable permission: {name}")
    for name in set(REQUIRED[kind]) - required:
        if (root / name).exists():
            raise ValueError(f"undeclared CI build capability product: {name}")


def pack(root, archive, sha, kind, capabilities=None):
    capabilities = capability_names(kind, list(CAPABILITIES[kind]) if capabilities is None else capabilities)
    check_required(root, kind, capabilities)
    actual_sha = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    if sha != actual_sha:
        raise ValueError("build source SHA differs from the requested revision")
    files = {}
    for path in sorted(root.rglob("*")):
        if path.is_symlink():
            raise ValueError("CI build products must not contain symlinks")
        if path.is_file():
            name = path.relative_to(root).as_posix()
            if name == "build.json":
                raise ValueError("refusing to reuse an existing build manifest")
            files[name] = {"sha256": digest(path), "size": path.stat().st_size,
                           "executable": bool(path.stat().st_mode & 0o111)}
    manifest = {"schema_version": 2, "capabilities": capabilities,
                "source_sha": sha, "kind": kind, "host": host(), "files": files,
                "toolchain": subprocess.check_output(["rustc", "--version"], text=True).strip(),
                "build_flags": {key: os.environ.get(key, "") for key in (
                    "RUSTFLAGS", "CARGO_PROFILE_TEST_DEBUG", "LEPTOS_OUTPUT_NAME", "LEPTOS_HASH_FILES")}}
    (root / "build.json").write_text(json.dumps(manifest, indent=2) + "\n")
    with tarfile.open(archive, "w:gz", compresslevel=1) as handle:
        handle.add(root, arcname=".", recursive=True)


def verify(root, sha, kind, reference=None, required_capabilities=()):
    manifest = json.loads((root / "build.json").read_text())
    producer = reference["source_sha"] if reference else sha
    if manifest.get("schema_version") not in (1, 2) or manifest.get("source_sha") != producer or manifest.get("kind") != kind:
        raise ValueError("CI build manifest has the wrong schema or source SHA")
    if manifest["schema_version"] == 1:
        if "capabilities" in manifest:
            raise ValueError("legacy CI manifest cannot declare partial capabilities")
        capabilities = list(CAPABILITIES[kind])
    else:
        capabilities = capability_names(kind, manifest.get("capabilities"))
    if set(required_capabilities) - set(capabilities):
        raise ValueError("CI artifact lacks required consumer capabilities")
    if manifest.get("host") != host():
        raise ValueError("CI build and execution platform/libc differ")
    if any(p.is_symlink() for p in root.rglob("*")):
        raise ValueError("CI build products must not contain symlinks")
    actual = {p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file()}
    if actual != set(manifest["files"]) | {"build.json"}:
        raise ValueError("CI build product inventory differs from its manifest")
    for name, expected in manifest["files"].items():
        path = root / name
        if path.is_symlink() or path.stat().st_size != expected["size"] or digest(path) != expected["sha256"]:
            raise ValueError(f"CI build product hash/size mismatch: {name}")
        if bool(path.stat().st_mode & 0o111) != expected["executable"]:
            raise ValueError(f"CI build product permission mismatch: {name}")
    check_required(root, kind, capabilities)
    if reference:
        verify_reuse_options(manifest, reference, kind)
    return capabilities


def restore(archive, root, sha, env_file, kind, reference=None, required_capabilities=()):
    if reference and digest(archive) != reference["sha256"]:
        raise ValueError("reused CI artifact archive SHA256 differs")
    if root.exists():
        raise ValueError("CI build destination already exists; refusing stale files")
    root.mkdir(parents=True)
    try:
        with tarfile.open(archive, "r:gz") as handle:
            seen = set()
            for entry in handle.getmembers():
                path = PurePosixPath(entry.name)
                if path.is_absolute() or ".." in path.parts or not (entry.isfile() or entry.isdir()):
                    raise ValueError("unsafe CI build archive member")
                if path.as_posix() in seen:
                    raise ValueError("duplicate CI build archive member")
                seen.add(path.as_posix())
            handle.extractall(root, filter="data")
        capabilities = verify(root, sha, kind, reference, required_capabilities)
        if env_file:
            values = {
                "CI_BUILD_DIR": root,
                "CI_XTASK": root / "bin/xtask",
                "CI_PROVISION_RUNTIME": root / "bin/provision_runtime",
            }
            if kind == "rust":
                values.update({"CI_NEXTEST_ARCHIVE": root / "nextest.tar.zst",
                               "CI_NEXTEST": root / "bin/cargo-nextest"})
                if "smoke-server" in capabilities:
                    values["CI_SMOKE_SERVER"] = root / "bin/ersatzrs-web-smoke"
            else:
                values["ERSATZRS_E2E_PREBUILT_DIR"] = root
            if any(c in str(value) for value in values.values() for c in "\r\n"):
                raise ValueError("CI build path cannot be represented in an environment file")
            with env_file.open("a") as handle:
                for key, value in values.items():
                    handle.write(f"{key}={value}\n")
    except Exception:
        shutil.rmtree(root)
        raise


def reuse_reference(value, kind):
    references = json.loads(value)
    if not isinstance(references, dict) or not references or set(references) - set(REQUIRED):
        raise ValueError("reuse references must name only Rust and/or web artifacts")
    for item_kind, item in references.items():
        keys = {"source_sha", "cache_key", "sha256", "toolchain", "build_flags"}
        if not isinstance(item, dict) or set(item) != keys:
            raise ValueError("incomplete CI artifact reuse reference")
        if not isinstance(item["source_sha"], str) or not re.fullmatch(r"[0-9a-f]{40}", item["source_sha"]):
            raise ValueError("reuse requires an exact producer SHA")
        if not isinstance(item["sha256"], str) or not re.fullmatch(r"[0-9a-f]{64}", item["sha256"]):
            raise ValueError("reuse requires an exact archive SHA256")
        if not isinstance(item["cache_key"], str) or local_entry(Path("."), item["cache_key"])[2] != item_kind:
            raise ValueError("reuse cache key has the wrong artifact kind")
        if not isinstance(item["toolchain"], str) or not item["toolchain"].startswith("rustc ") or any(c in item["toolchain"] for c in "\r\n"):
            raise ValueError("reuse requires the exact recorded compiler")
        flags = item["build_flags"]
        if not isinstance(flags, dict) or set(flags) != set(BUILD_FLAG_KEYS) or any(
            not isinstance(v, str) or any(c in v for c in "\r\n") for v in flags.values()
        ):
            raise ValueError("reuse requires every recorded build flag")
    if kind not in references:
        raise ValueError("missing required CI artifact reuse reference")
    return references[kind]


def verify_source_equivalence(producer, execution):
    """Keep the producer identity and refuse any compiled/runtime/test input drift."""
    if any(not re.fullmatch(r"[0-9a-f]{40}", sha) for sha in (producer, execution)):
        raise ValueError("source equivalence requires full commit SHAs")
    available = subprocess.run(["git", "cat-file", "-e", f"{producer}^{{commit}}"],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)
    if available.returncode:
        subprocess.run(["git", "fetch", "--no-tags", "--depth=1", "origin", producer], check=True)
    changes = set()
    for revisions in ((producer, execution), ("HEAD",)):
        changed = subprocess.check_output(["git", "diff", "--name-only", "--no-renames", "-z", *revisions, "--"])
        changes.update(name for name in changed.decode().split("\0") if name)
    forbidden = changes - REUSE_SOURCE_EXCEPTIONS
    if forbidden:
        raise ValueError("CI artifact source inputs changed: " + ", ".join(sorted(forbidden)))
    return sorted(changes)


def verify_reuse_options(manifest, reference, kind):
    if manifest.get("toolchain") != reference["toolchain"] or manifest.get("build_flags") != reference["build_flags"]:
        raise ValueError("reused CI compiler/build flags differ from their pinned reference")
    installed = subprocess.check_output(["rustc", "--version"], text=True,
                                       env=dict(os.environ, RUSTUP_AUTO_INSTALL="0")).strip()
    if installed != reference["toolchain"]:
        raise ValueError("reused CI compiler differs from the execution toolchain")
    flags = reference["build_flags"]
    if flags["RUSTFLAGS"] or (kind == "rust" and flags["CARGO_PROFILE_TEST_DEBUG"] != "0"):
        raise ValueError("reused CI artifact has incompatible native/test flags")
    if kind == "web":
        source = subprocess.check_output(["git", "show", f"{reference['source_sha']}:crates/ersatzrs-web/Cargo.toml"], text=True)
        leptos = tomllib.loads(source)["package"]["metadata"]["leptos"]
        output = flags["LEPTOS_OUTPUT_NAME"] or leptos.get("output-name")
        hashed = flags["LEPTOS_HASH_FILES"] or str(leptos.get("hash-files")).lower()
        if output != "ersatzrs-web" or hashed != "false":
            raise ValueError("reused CI web artifact has incompatible Leptos output settings")


def resume_job_signature(workflow, job):
    """Compare consumer execution, allowing only its scheduling to change."""
    body = re.search(rf"^  {job}:\n(.*?)(?=^  [a-z][a-z0-9_]*:|\Z)",
                     workflow.split("\njobs:\n", 1)[1], re.M | re.S)[1]
    body = re.sub(r"^    if: .*\n", "", body, flags=re.M)
    if job == "hydration":
        body = re.sub(r"^      matrix: .*\n", "", body, flags=re.M)
    return body


def resume_source_guard(changes, old_helper, new_helper, old_workflow, new_workflow):
    """Result reuse is stricter than executable reuse: selectors cannot drift."""
    import ast

    allowed = {
        ".github/workflows/ci.yml", "scripts/ci-build-artifacts.py", "scripts/ci-build-artifacts_test.py",
        "BUILD.md", "docs/progress/milestones.toml", "docs/progress/phase.toml",
        "docs/progress/sessions.ndjson", "docs/progress/parity/upstream-baseline-catch-up.toml",
        "tests/e2e/ffmpeg-profiles.spec.ts",
        "tests/e2e/local-library-scan-lifecycle.spec.ts",
    }
    if set(changes) - allowed:
        raise ValueError("completed CI check inputs changed")
    def consumer_code(source):
        tree = ast.parse(source)
        # Qualification is independently checked above. Archive validation,
        # restoration and execution must remain byte-for-byte equivalent ASTs.
        tree.body = [node for node in tree.body if not (
            isinstance(node, ast.FunctionDef) and node.name.startswith("resume_")
            and not node.decorator_list) and not (
            isinstance(node, ast.Assign) and any(isinstance(target, ast.Name)
                and target.id == 'REUSE_SOURCE_EXCEPTIONS' for target in node.targets))]
        return ast.dump(tree, include_attributes=False)
    if consumer_code(old_helper) != consumer_code(new_helper):
        raise ValueError("CI artifact consumer implementation changed")
    # Inputs are above concurrency. Global flags, defaults and permissions
    # below it must be identical, independently of individual job signatures.
    def settings(source):
        return source.split("\nconcurrency:\n", 1)[1].split("\njobs:\n", 1)[0]
    if settings(old_workflow) != settings(new_workflow):
        raise ValueError("global CI execution settings changed")


def resume_artifacts_guard(log, references, execution_sha):
    """Bind imported results to the same fully verified immutable products."""
    for kind in ("rust", "web"):
        reference = reuse_reference(references, kind)
        records = []
        for line in log.splitlines():
            try:
                value = json.loads(line[line.index('{'):])
            except (ValueError, json.JSONDecodeError):
                continue
            if isinstance(value, dict) and f"{kind}_cache_key" in value:
                records.append(value)
        if len(records) != 1 or any(records[0].get(f"{kind}_{key}") != expected for key, expected in {
            "cache_key": reference["cache_key"], "digest": reference["sha256"],
            "source_sha": reference["source_sha"], "equivalent_execution_sha": execution_sha,
        }.items()):
            raise ValueError("completed CI check artifact provenance differs")


def resume_publications(run, producer, log, source_sha):
    """Bind ordinary self-hosted output to its successful publication steps."""
    publications = {}
    repository_id = run.get('repository', {}).get('id')
    attempt = run.get('run_attempt')
    if (type(repository_id) is not int or repository_id <= 0
            or type(attempt) is not int or attempt <= 0
            or not {'self-hosted', 'Linux', 'X64'} <= set(producer.get('labels', []))):
        raise ValueError('completed CI check needs a self-hosted artifact publisher')
    groups = re.split(r'^##\[group\]Run ', resume_log_text(log), flags=re.M)
    for kind, label in (('rust', 'Rust'), ('web', 'web')):
        step = [row for row in producer.get('steps', [])
                if row.get('name') == f'Publish local {label} artifact']
        key = f"{repository_id}-{source_sha}-{run['id']}-{attempt}-{kind}"
        prefix = (f'python3 scripts/ci-build-artifacts.py publish-local --kind {kind} '
                  f'--archive ci-artifacts/{kind}.tar.gz ')
        publish = [group for group in groups if group.startswith(prefix)]
        if (len(step) != 1 or step[0].get('status') != 'completed'
                or step[0].get('conclusion') != 'success' or len(publish) != 1
                or re.findall(r'^  CI_ARTIFACT_KEY: (\S+)$', publish[0], re.M) != [key]
                or len(digests := re.findall(r'^digest=([0-9a-f]{64})$', publish[0], re.M)) != 1):
            raise ValueError('completed CI check artifact publisher provenance differs')
        publications[kind] = dict(source_sha=source_sha, cache_key=key, sha256=digests[0])
    return publications


def resume_published_artifacts_guard(run, producer, log, references, source_sha=None):
    for kind, published in resume_publications(run, producer, log, source_sha or run['head_sha']).items():
        reference = reuse_reference(references, kind)
        if any(reference[key] != value for key, value in published.items()):
            raise ValueError('completed CI check artifact publisher provenance differs')


def resume_browser_cases(rows, logs, changes):
    """Narrow replay only after both original general suites fully reported."""
    selected = set(changes) & {'tests/e2e/ffmpeg-profiles.spec.ts',
                               'tests/e2e/local-library-scan-lifecycle.spec.ts'}
    evidence = []
    for row in rows:
        project = 'chromium' if row['name'].endswith('chromium)') else 'firefox'
        log = logs.get(row['name'], '')
        plain = re.sub(r'\x1b\[[0-9;]*[A-Za-z]', '', log)
        plain = re.sub(r'^\ufeff?\d{4}-\d\d-\d\dT\S+ ', '', plain, flags=re.M)
        runs = re.findall(r'^Running (\d+) tests? using ', plain, re.M)
        projects = set(re.findall(r'^\[\d+/\d+\] \[([^]]+)\]', plain, re.M))
        def count(word):
            matches = re.findall(rf'^\s*(\d+) {word}(?:\s|$)', plain, re.M)
            return int(matches[-1]) if matches else 0
        passed, failed, skipped = count('passed'), count('failed'), count('skipped')
        failures = re.findall(r'^\s*\d+\) \[' + re.escape(project)
                              + r'\] › (tests/e2e/[^\s:]+\.spec\.ts):', plain, re.M)
        if (len(runs) != 1 or projects != {project} or passed <= 0
                or int(runs[0]) != passed + failed + skipped
                or len(failures) != failed
                or row.get('conclusion') not in ('success', 'failure')
                or (row['conclusion'] == 'failure') != bool(failed)
                or any(not re.fullmatch(r'tests/e2e/[^/]+\.spec\.ts', path) for path in failures)):
            return '', []
        selected.update(failures)
        evidence.append({'job_id': row['id'], 'project': project, 'listed': int(runs[0]),
                         'passed': passed, 'failed': failed, 'skipped': skipped,
                         'failed_specs': sorted(set(failures)),
                         'log_sha256': hashlib.sha256(log.encode()).hexdigest()})
    if not selected or len(evidence) != 2:
        return '', []
    pattern = '(?:' + '|'.join(re.escape(path) for path in sorted(selected)) + ')$'
    return pattern, evidence


def resume_log_text(log):
    plain = re.sub(r'\x1b\[[0-9;]*[A-Za-z]', '', log)
    return re.sub(r'^\ufeff?\d{4}-\d\d-\d\dT\S+ ', '', plain, flags=re.M)


def resume_job_env_values(log, name):
    return {value.strip() for value in re.findall(rf'^  {re.escape(name)}:([^\n]*)$', log, re.M)}


def resume_full_browser_filter(value, expected_specs):
    if not value:
        return True
    # ci-domains.py emits only literal spec names separated by alternation.
    selection = re.fullmatch(r'\(\^\|/\)\(([a-z0-9|-]+)\)\\.spec\\.ts\$', value)
    return selection is not None and set(selection[1].split("|")) == expected_specs


def resume_pr_job_scope(row, log, browser_specs):
    """A ready PR may execute a subset even when its archive covers the workspace."""
    name = row["name"]
    if not {"self-hosted", "Linux"} <= set(row.get("labels", [])):
        return False
    log = resume_log_text(log)

    def env(name, *expected):
        values = resume_job_env_values(log, name)
        return bool(values) and values <= set(expected)

    capacity_skipped = re.search(r'^(?:::notice|##\[notice\]).*Capacity proofs skipped', log, re.M)
    if name == "Test":
        return env("NEXTEST_FILTER", "", "all()")
    if name == "Next engine":
        return not capacity_skipped and env("NEXT_CASE_SET", "all")
    if name.startswith("Playwright E2E ("):
        suite = "general" if name.startswith("Playwright E2E (general,") else "1.5"
        filter_name = "PR_GENERAL_FILTER" if suite == "general" else "PR_TELETEXT_FILTER"
        values = resume_job_env_values(log, filter_name)
        return (not capacity_skipped and env("COMBINED_CANDIDATE", "", "false")
                and env("BROWSER_ONLY", "", "none") and bool(values)
                and all(resume_full_browser_filter(value, browser_specs.get(suite))
                        for value in values))
    return name in {"Clippy", "Teletext 1.5"}


def resume_browser_inventory():
    import runpy

    selector = runpy.run_path("scripts/ci-teletext-selection.py")["browser_filter"]
    paths = subprocess.check_output(["git", "ls-files", "-z", "--", "tests/e2e"]).decode().split("\0")
    specs = {}
    for suite in ("general", "1.5"):
        pattern = re.compile(selector(suite))
        specs[suite] = {Path(path).name.removesuffix(".spec.ts") for path in paths if pattern.search(path)}
    return specs


def resume_plan(run, jobs, repository, sha, old_workflow, new_workflow,
                old_helper, new_helper, changes, references, producer_log, browser_logs=None, *,
                pr_source=None, job_logs=None, browser_specs=None):
    """Reuse successful jobs from a full run or proven full-scope PR jobs."""
    pr = run.get("event") == "pull_request"
    if (run.get("status") != "completed" or run.get("conclusion") not in ("success", "failure")
            or run.get("path") != ".github/workflows/ci.yml"
            or run.get("event") not in ("push", "schedule", "workflow_dispatch", "pull_request")
            or run.get("head_repository", {}).get("full_name") != repository
            or not re.fullmatch(r"[0-9a-f]{40}", run.get("head_sha", ""))
            or type(run.get("id")) is not int or run["id"] <= 0
            or not re.fullmatch(r"[0-9a-f]{40}", sha)):
        raise ValueError("resume requires a completed same-repository full CI run")
    if pr and (run["conclusion"] != "success" or changes
               or not re.fullmatch(r"[0-9a-f]{40}", pr_source or "")):
        raise ValueError("PR check reuse requires a successful unchanged merge tree")
    rows = jobs.get("jobs", [])
    by_name = {row["name"]: row for row in rows}
    browsers = [
        {"suite": suite, "project": project, "port": str(port)}
        for suite, project, port in (("general", "chromium", 18409),
                                    ("general", "firefox", 18410),
                                    ("1.5", "chromium", 18411), ("1.5", "firefox", 18412))
    ]
    browser_names = [f"Playwright E2E ({row['suite']}, {row['project']})" for row in browsers]
    required = {"Preflight", "Format", "Documentation links", "Clippy", "Commit lint",
                "Cargo deny", "Test", "Next engine", "Teletext 1.5", "CI ok", *browser_names}
    # GitHub can report a skipped reusable workflow in an ordinary full run.
    # Accept only skipped candidate jobs here. Active candidate runs have their
    # own package and runtime evidence and cannot supply ordinary resume proof.
    candidate_jobs = {"Qualify Next candidate", "Qualify Next candidate / package", "Qualify Next candidate / audit",
                      "Qualify Next candidate / Audit worker lockfile",
                      *(f"Qualify Next candidate / Candidate {rid}" for rid in
                        ("linux-x64", "linux-arm64", "linux-arm", "win-x64"))}
    required.update(name for name in candidate_jobs
                    if name in by_name and by_name[name].get("conclusion") == "skipped")
    producers = set(by_name) & {'Build CI artifacts', 'Verify reused CI artifacts'}
    if pr:
        # GitHub keeps the literal matrix expression when the entire PR job
        # was skipped. It is an inventory entry, never evidence for Level 1.5.
        placeholder = "Teletext ${{ matrix.level }}"
        if (placeholder in by_name and by_name[placeholder].get("conclusion") == "skipped"
                and by_name[placeholder].get("run_attempt") == run.get("run_attempt")
                and "Teletext 1.5" not in by_name):
            required.add(placeholder)
        inventory_ok = (producers == {"Build CI artifacts"}
                        and {"Preflight", "CI ok"} <= set(by_name)
                        and set(by_name) <= required | producers | {"Playwright E2E (smoke, chromium)"}
                        and all(by_name[name].get("run_attempt") == run.get("run_attempt")
                                for name in ("Build CI artifacts", "Preflight", "CI ok")))
    else:
        inventory_ok = len(producers) == 1 and set(by_name) == required | producers
    if (not inventory_ok
            or len(rows) != len(by_name) or jobs.get("total_count") != len(rows)
            or any(row.get("status") != "completed" for row in rows)
            or any(row.get("run_id") != run["id"] for row in rows)
            or any(type(row.get("id")) is not int or row["id"] <= 0 for row in rows)
            or len({row["id"] for row in rows}) != len(rows)):
        raise ValueError("resume requires the complete ordinary full CI job inventory")
    producer_name = next(iter(producers))
    producer = by_name[producer_name]
    if producer.get('conclusion') != 'success':
        raise ValueError('previous artifact production or verification did not pass')
    if (by_name['Preflight'].get('conclusion') != 'success'
            or by_name['CI ok'].get('conclusion') not in (('success',) if pr else ('success', 'failure'))):
        raise ValueError('previous run did not execute the full gate')
    if producer_name == 'Build CI artifacts':
        resume_published_artifacts_guard(run, producer, producer_log, references, pr_source)
    else:
        resume_artifacts_guard(producer_log, references, run['head_sha'])
    resume_source_guard(changes, old_helper, new_helper, old_workflow, new_workflow)
    scopes = {"clippy": ["Clippy"], "test": ["Test"], "next_engine": ["Next engine"],
              "teletext": ["Teletext 1.5"], "hydration": browser_names}
    def reusable(name):
        row = by_name.get(name)
        return (row is not None and row.get("conclusion") == "success"
                and (not pr or (row.get("run_attempt") == run.get("run_attempt")
                                and resume_pr_job_scope(row, (job_logs or {}).get(name, ""), browser_specs or {}))))

    reused = {}
    passed_browsers = []
    pending_browsers = list(browsers)
    for job, names in scopes.items():
        if resume_job_signature(old_workflow, job) != resume_job_signature(new_workflow, job):
            continue
        invalidated = {name for name in names if job == 'hydration'
                       and set(changes) & {'tests/e2e/ffmpeg-profiles.spec.ts',
                                           'tests/e2e/local-library-scan-lifecycle.spec.ts'}
                       and name.startswith('Playwright E2E (general,')}
        passed = [by_name[name]["id"] for name in names
                  if reusable(name) and name not in invalidated]
        if len(passed) == len(names):
            reused[job] = passed
        if job == "hydration":
            passed_browsers = passed
            pending_browsers = [row for row, name in zip(browsers, names)
                                if not reusable(name) or name in invalidated]
    replay_filter, case_proof = "", []
    if not pr:
        general = [by_name[name] for name in browser_names[:2]]
        replay_filter, case_proof = resume_browser_cases(general, browser_logs or {}, changes)
    return {"run_id": run["id"], "source_sha": pr_source or run["head_sha"], "execution_sha": sha,
            "jobs": reused, "browser_passed": passed_browsers,
            "browser_pending": pending_browsers, "general_filter": replay_filter,
            "browser_case_proof": case_proof}


def resume_pr_plan(run, artifact, repository, producer, tree, execution,
                   changes, old_helper, new_helper, old_workflow, new_workflow, *, candidate=False):
    """Bridge a completed full proof into an eligible PR check without retesting."""
    if (any(not re.fullmatch(r"[0-9a-f]{40}", value) for value in (producer, tree, execution))
            or run.get("head_sha") != producer or run.get("status") != "completed"
            or run.get("conclusion") != "success" or run.get("display_title") != "CI"
            or run.get("event") not in ("push", "schedule", "workflow_dispatch")
            or run.get("path") != ".github/workflows/ci.yml"
            or run.get("head_repository", {}).get("full_name") != repository
            or type(run.get("id")) is not int or run["id"] <= 0
            or type(artifact.get("id")) is not int or artifact["id"] <= 0
            or artifact.get("expired") is not False
            or artifact.get("name") != f"{'ci-next-qualified' if candidate else 'ci-full'}-{tree}"
            or artifact.get("workflow_run", {}).get("id") != run["id"]):
        raise ValueError("PR proof requires a completed same-source full CI marker")
    allowed = {".github/workflows/ci.yml", "scripts/ci-build-artifacts.py",
               "scripts/ci-build-artifacts_test.py", "BUILD.md",
               "docs/progress/milestones.toml", "docs/progress/phase.toml",
               "docs/progress/sessions.ndjson",
               "docs/progress/parity/upstream-baseline-catch-up.toml"}
    if set(changes) - allowed:
        raise ValueError("PR proof compiled, runtime or browser inputs changed")
    resume_source_guard(changes, old_helper, new_helper, old_workflow, new_workflow)
    if old_workflow.split("\njobs:\n", 1)[0] != new_workflow.split("\njobs:\n", 1)[0]:
        raise ValueError("PR proof workflow settings changed")
    def consumers(source):
        return {match[1]: match[2] for match in re.finditer(
            r"^  ([a-z][a-z0-9_]*):\n(.*?)(?=^  [a-z][a-z0-9_]*:|\Z)",
            source.split("\njobs:\n", 1)[1], re.M | re.S) if match[1] != "preflight"}
    if consumers(old_workflow) != consumers(new_workflow):
        raise ValueError("PR proof check execution definitions changed")
    return {"run_id": run["id"], "source_sha": producer, "execution_sha": execution,
            "source_tree": tree, "artifact_id": artifact["id"]}


def resume_pr_checks(repository, head, execution, *, candidate=False):
    """Consider only the PR head's direct parent; absent proof keeps ordinary CI."""
    if any(not re.fullmatch(r"[0-9a-f]{40}", sha) for sha in (head, execution)):
        raise ValueError("PR proof requires full commit SHAs")
    if subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip() != execution:
        raise ValueError("PR proof checkout differs from execution SHA")
    if subprocess.run(["git", "diff", "--quiet", "HEAD", "--"], check=False).returncode:
        raise ValueError("PR proof requires a clean tracked checkout")
    parents = subprocess.check_output(["git", "show", "-s", "--format=%P", head], text=True).split()
    if len(parents) != 1:
        return None
    producer = parents[0]
    tree = subprocess.check_output(["git", "rev-parse", f"{producer}^{{tree}}"], text=True).strip()
    def api(path):
        return json.loads(subprocess.check_output(["gh", "api", f"repos/{repository}/{path}"], text=True))
    try:
        prefix = "ci-next-qualified" if candidate else "ci-full"
        inventory = api(f"actions/artifacts?name={prefix}-{tree}&per_page=100")
    except subprocess.CalledProcessError:
        print("Full proof lookup unavailable; ordinary PR checks remain required", file=sys.stderr)
        return None
    if inventory.get("total_count", 0) > 100:
        return None
    def source(revision, path):
        return subprocess.check_output(["git", "show", f"{revision}:{path}"], text=True)
    for artifact in inventory.get("artifacts", []):
        if artifact.get("expired") or not artifact.get("workflow_run"):
            continue
        try:
            run = api(f"actions/runs/{artifact['workflow_run']['id']}")
        except subprocess.CalledProcessError:
            continue
        try:
            return resume_pr_plan(run, artifact, repository, producer, tree, execution,
                verify_source_equivalence(producer, execution),
                source(producer, "scripts/ci-build-artifacts.py"),
                source(execution, "scripts/ci-build-artifacts.py"),
                source(producer, ".github/workflows/ci.yml"),
                source(execution, ".github/workflows/ci.yml"), candidate=candidate)
        except ValueError as error:
            print(f"Full proof not reusable; ordinary PR checks remain required: {error}", file=sys.stderr)
    return None


def resume_checks(run, jobs, repository, sha, references, producer_log, browser_logs=None, *, job_logs=None):
    """Bind the API proof to clean exact source before exporting any skips."""
    if subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip() != sha:
        raise ValueError("resume checkout differs from the execution SHA")
    if subprocess.run(["git", "diff", "--quiet", "HEAD", "--"], check=False).returncode:
        raise ValueError("resume requires a clean tracked source checkout")
    producer = run.get("head_sha", "")
    if (not re.fullmatch(r"[0-9a-f]{40}", producer)
            or run.get("head_repository", {}).get("full_name") != repository):
        raise ValueError("resume source is not a same-repository commit")
    pr_source = None
    if run.get("event") == "pull_request":
        pr_source = reuse_reference(references, "rust")["source_sha"]
        if reuse_reference(references, "web")["source_sha"] != pr_source:
            raise ValueError("PR check reuse requires one source for both artifacts")
    source_sha = pr_source or producer
    changes = verify_source_equivalence(source_sha, sha)
    if pr_source:
        output = subprocess.check_output(["git", "cat-file", "commit", pr_source], text=True)
        header = output.split("\n\n", 1)[0]
        parents = [line.removeprefix("parent ") for line in header.splitlines() if line.startswith("parent ")]
        if len(parents) != 2 or parents[1] != producer:
            raise ValueError("Artifact source is not the tested merge of the PR head")
    def source(revision, path):
        return subprocess.check_output(["git", "show", f"{revision}:{path}"], text=True)
    return resume_plan(run, jobs, repository, sha,
                       source(source_sha, ".github/workflows/ci.yml"),
                       source(sha, ".github/workflows/ci.yml"),
                       source(source_sha, "scripts/ci-build-artifacts.py"),
                       source(sha, "scripts/ci-build-artifacts.py"), changes,
                       references, producer_log, browser_logs, pr_source=pr_source, job_logs=job_logs,
                       browser_specs=resume_browser_inventory() if pr_source else None)


def resume_api(repository, path, *, log=False):
    command = ["gh", "api", f"repos/{repository}/actions/{path}"]
    if log and "--allow-escape-sequences" in subprocess.check_output(["gh", "api", "--help"], text=True):
        command.append("--allow-escape-sequences")
    output = subprocess.check_output(command, text=True)
    return output if log else json.loads(output)


def resume_release_references(run, producer, log):
    """Use the actual PR merge from both publication steps, never the PR head."""
    keys = resume_job_env_values(resume_log_text(log), "CI_ARTIFACT_KEY")
    sources = {match[1] for key in keys if (match := re.fullmatch(
        r"[0-9]+-([0-9a-f]{40})-[0-9]+-[0-9]+-(?:rust|web)", key))}
    if len(sources) != 1:
        raise ValueError("ambiguous PR artifact source")
    publications = resume_publications(run, producer, log, sources.pop())
    compiler = subprocess.check_output(["rustc", "--version"], text=True,
                                       env=dict(os.environ, RUSTUP_AUTO_INSTALL="0")).strip()
    # Admit only the self-hosted build profile. Restore compares every field
    # against the immutable build.json before using any executable.
    flags = dict(RUSTFLAGS="", CARGO_PROFILE_TEST_DEBUG="0",
                 LEPTOS_OUTPUT_NAME="ersatzrs-web", LEPTOS_HASH_FILES="false")
    return json.dumps({kind: dict(row, toolchain=compiler, build_flags=flags)
                       for kind, row in publications.items()}, separators=(",", ":"))


def resume_run_evidence(repository, sha, run, references=None):
    """Share the exact same proof checks between explicit and automatic reuse."""
    jobs = resume_api(repository, f"runs/{run['id']}/jobs?per_page=100&filter=latest")
    producer, = [row for row in jobs["jobs"]
                 if row["name"] in ("Build CI artifacts", "Verify reused CI artifacts")]
    producer_log = resume_api(repository, f"jobs/{producer['id']}/logs", log=True)
    if references is None:
        references = resume_release_references(run, producer, producer_log)
    browser_logs, job_logs = {}, {}
    is_pr = run["event"] == "pull_request"
    for row in jobs["jobs"]:
        name = row["name"]
        if is_pr:
            if row["conclusion"] != "success" or (name not in ("Test", "Next engine")
                                                  and not name.startswith("Playwright E2E (")):
                continue
        elif name not in ("Playwright E2E (general, chromium)", "Playwright E2E (general, firefox)"):
            continue
        with suppress(subprocess.CalledProcessError):
            logs = job_logs if is_pr else browser_logs
            logs[name] = resume_api(repository, f"jobs/{row['id']}/logs", log=True)
    proof = resume_checks(run, jobs, repository, sha, references, producer_log, browser_logs,
                          job_logs=job_logs)
    return proof, references


def resume_release(repository, sha, cache):
    """Choose a verified same-tree PR before scheduling any release CI skips."""
    unavailable = (OSError, ValueError, KeyError, TypeError, tarfile.TarError, EOFError,
                   subprocess.CalledProcessError)
    parents = subprocess.check_output(["git", "show", "-s", "--format=%P", sha], text=True).split()
    if len(parents) != 2:
        return None
    head = parents[1]
    try:
        runs = resume_api(repository, "workflows/ci.yml/runs?event=pull_request&status=success"
                          f"&head_sha={head}&per_page=100")["workflow_runs"]
    except unavailable:
        print("PR lookup unavailable. Using a fresh release CI build.", file=sys.stderr)
        return None
    for run in runs:
        if (run.get("event") != "pull_request" or run.get("head_sha") != head
                or (run.get("head_repository") or {}).get("full_name") != repository
                or run.get("status") != "completed" or run.get("conclusion") != "success"
                or run.get("path") != ".github/workflows/ci.yml"):
            continue
        try:
            proof, references = resume_run_evidence(repository, sha, run)
            # Verify both products before emitting even one skip. After this
            # decision the provider and every consumer still fail closed.
            with tempfile.TemporaryDirectory(prefix="ci-release-") as directory:
                for kind in ("web", "rust"):
                    reference = reuse_reference(references, kind)
                    reuse_local(Path(directory) / f"{kind}.tar.gz", sha, kind, reference,
                                cache, full_workspace=(kind == "rust"))
            return proof, references
        except unavailable as error:
            print(f"PR run {run['id']} cannot supply release CI evidence: {error}", file=sys.stderr)
    return None


def workspace_test_targets(metadata):
    """Match Cargo's default lib/bin/integration selection without compiling."""
    packages = {package["id"]: package for package in metadata["packages"]}
    features = {node["id"]: set(node["features"]) for node in metadata["resolve"]["nodes"]}
    targets = set()
    for member in metadata["workspace_members"]:
        package = packages[member]
        for target in package["targets"]:
            if not target["test"] or not set(target.get("required-features", ())) <= features[member]:
                continue
            kinds = set(target["kind"])
            if kinds & {"lib", "rlib", "cdylib", "dylib", "staticlib", "proc-macro"}:
                kind = "lib"
            elif kinds in ({"bin"}, {"test"}):
                kind = target["kind"][0]
            else:
                continue
            targets.add((package["name"], target["name"], kind))
    if not targets:
        raise ValueError("workspace has no test targets")
    return targets


def verify_workspace_test_coverage(current, archived, binaries, catalog=None):
    """A selected-package archive must never stand in for a full workspace."""
    packages = {package["id"]: package["name"] for package in archived["packages"]}
    members = {packages[member] for member in archived["workspace_members"]}
    current_packages = {package["id"]: package["name"] for package in current["packages"]}
    if members != {current_packages[member] for member in current["workspace_members"]}:
        raise ValueError("reused archive has a different workspace membership")
    def workspace_features(metadata):
        nodes = {node["id"]: node["features"] for node in metadata["resolve"]["nodes"]}
        names = {package["id"]: package["name"] for package in metadata["packages"]}
        return {names[member]: sorted(nodes[member]) for member in metadata["workspace_members"]}
    if workspace_features(current if catalog is None else catalog) != workspace_features(archived):
        raise ValueError("reused archive has a different workspace feature graph")
    actual = set()
    for binary in binaries["rust-binaries"].values():
        package = packages[binary["package-id"]]
        if package not in members:
            raise ValueError("reused archive contains a non-workspace test binary")
        kind = "lib" if binary["kind"] == "proc-macro" else binary["kind"]
        actual.add((package, binary["binary-name"], kind))
    expected = workspace_test_targets(current)
    missing = expected - actual
    if missing:
        names = ", ".join(f"{package}::{kind}/{name}" for package, name, kind in sorted(missing))
        raise ValueError("reused archive omits workspace test targets: " + names)
    return len(expected)


def verify_full_workspace_archive(root):
    """Use the verified nextest executable to inspect, never run, its archive."""
    environment = dict(os.environ, RUSTUP_AUTO_INSTALL="0")
    current = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--offline"],
        text=True, env=environment))
    # Nextest's archived Cargo metadata is an all-features catalog, even for
    # default-feature test builds. Compare that catalog separately; eligible
    # test targets still come from the current default-feature resolution.
    catalog = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--offline", "--all-features"],
        text=True, env=environment))
    with tempfile.TemporaryDirectory(prefix="ci-full-coverage-") as temporary:
        binaries = json.loads(subprocess.check_output([
            str(root / "bin/cargo-nextest"), "nextest", "list",
            "--archive-file", str(root / "nextest.tar.zst"),
            "--extract-to", temporary, "--workspace-remap", str(Path.cwd()),
            "--list-type", "binaries-only", "--message-format", "json",
        ], text=True, env=environment))
        archived = json.loads((Path(temporary) / "target/nextest/cargo-metadata.json").read_text())
        return verify_workspace_test_coverage(current, archived, binaries, catalog)


def reuse_local(archive, sha, kind, reference, cache, full_workspace=False):
    """Verify existing immutable bytes without building, relabelling or publishing."""
    changed = verify_source_equivalence(reference["source_sha"], sha)
    if not fetch_local(archive, reference["sha256"], reference["cache_key"], cache):
        raise ValueError("required reused CI artifact is unavailable; no rebuild was started")
    with tempfile.TemporaryDirectory(prefix="ci-reuse-") as temporary:
        root = Path(temporary) / "verified"
        restore(archive, root, sha, None, kind, reference,
                required_capabilities=("rust-tests", "smoke-server") if full_workspace else ())
        if full_workspace:
            verify_full_workspace_archive(root)
    return {f"{kind}_cache_key": reference["cache_key"], f"{kind}_digest": reference["sha256"],
            f"{kind}_source_sha": reference["source_sha"],
            f"{kind}_equivalent_execution_sha": sha,
            f"{kind}_allowed_source_changes": json.dumps(changed, separators=(",", ":"))}


def local_entry(cache, key):
    """Separate producer groups from their two immutable artifact kinds."""
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,199}", key):
        raise ValueError("unsafe local CI artifact cache key")
    group, separator, kind = key.rpartition("-")
    if not separator or not group or kind not in REQUIRED:
        raise ValueError("local CI artifact cache key must end in -rust or -web")
    group_path = cache / group
    return group_path, group_path / f"{kind}.tar.gz", kind


def check_cache_directories(cache, group):
    if cache.is_symlink() or group.is_symlink():
        raise ValueError("local CI artifact cache directories must not be symlinks")


def regular_entry(path):
    """Reject symlinks and other non-file entries instead of following them."""
    try:
        mode = path.lstat().st_mode
    except FileNotFoundError:
        return False
    if not stat.S_ISREG(mode):
        raise ValueError("local CI artifact cache entry must be a regular file")
    return True


def owned_local_group(group, strict=True):
    marker = group / LOCAL_GROUP_MARKER
    try:
        if not regular_entry(marker):
            return False
        if marker.stat().st_size != len(LOCAL_GROUP_OWNER) or marker.read_bytes() != LOCAL_GROUP_OWNER:
            raise ValueError("local CI artifact cache ownership marker differs")
        return True
    except ValueError:
        if strict:
            raise
        return False


def initialize_local_group(cache, group):
    """Claim only an empty group, using one complete atomic ownership marker."""
    if owned_local_group(group):
        return
    if any(group.iterdir()):
        # Another producer may have published its marker after our first read.
        if owned_local_group(group):
            return
        raise ValueError("refusing nonempty unowned local CI artifact cache group")
    descriptor, name = tempfile.mkstemp(prefix=".owner-", dir=cache)
    temporary = Path(name)
    try:
        with os.fdopen(descriptor, "wb") as handle:
            handle.write(LOCAL_GROUP_OWNER)
            handle.flush()
            os.fsync(handle.fileno())
        try:
            os.link(temporary, group / LOCAL_GROUP_MARKER)
        except FileExistsError:
            if not owned_local_group(group):
                raise ValueError("local CI artifact cache ownership marker differs") from None
    finally:
        with suppress(OSError):
            temporary.unlink()


def prune_local(cache, current):
    """Keep at most four producer groups, preserving the just-published group."""
    groups = [path for path in cache.iterdir()
              if re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,199}", path.name)
              and not path.is_symlink() and path.is_dir()
              and owned_local_group(path, strict=False)]
    old = sorted((path for path in groups if path != current),
                 key=lambda path: path.stat().st_mtime_ns)
    for path in old[:max(0, len(groups) - 4)]:
        shutil.rmtree(path)


def publish_local(archive: Path, sha: str, kind: str, key: str, cache: Path) -> str:
    """Publish digest-bound bytes; pack/restore retain source and host authority."""
    if not re.fullmatch(r"[0-9a-f]{40}", sha) or kind not in REQUIRED:
        raise ValueError("local CI artifact publication needs a source SHA and kind")
    group, entry, key_kind = local_entry(cache, key)
    if kind != key_kind:
        raise ValueError("local CI artifact cache key has the wrong kind")
    if not regular_entry(archive):
        raise ValueError("local CI artifact archive is missing")
    expected = digest(archive)
    temporary = None
    try:
        check_cache_directories(cache, group)
        group.mkdir(parents=True, exist_ok=True)
        initialize_local_group(cache, group)
        if regular_entry(entry):
            if digest(entry) != expected:
                raise ValueError("immutable local CI artifact cache entry differs")
        else:
            descriptor, name = tempfile.mkstemp(prefix=".publish-", dir=group)
            os.close(descriptor)
            temporary = Path(name)
            shutil.copyfile(archive, temporary)
            if digest(temporary) != expected:
                raise ValueError("local CI artifact changed during publication")
            with temporary.open("rb") as handle:
                os.fsync(handle.fileno())
            try:
                os.link(temporary, entry)
            except FileExistsError:
                if not regular_entry(entry) or digest(entry) != expected:
                    raise ValueError("immutable local CI artifact cache entry differs") from None
        os.utime(group, None)
        prune_local(cache, group)
    except OSError:
        print("Local CI artifact cache unavailable; using GitHub artifact fallback", file=sys.stderr)
    finally:
        if temporary is not None:
            with suppress(OSError):
                temporary.unlink()
    return expected


def fetch_local(archive: Path, expected_digest: str, key: str, cache: Path) -> bool:
    """Expose a cache hit only after a complete temporary copy matches its hash."""
    if not re.fullmatch(r"[0-9a-f]{64}", expected_digest):
        raise ValueError("a full CI artifact SHA256 is required")
    group, entry, _ = local_entry(cache, key)
    if archive.is_symlink():
        raise ValueError("local CI artifact destination must not be a symlink")
    temporary = None
    try:
        check_cache_directories(cache, group)
        if not owned_local_group(group):
            return False
        if not regular_entry(entry):
            return False
        archive.parent.mkdir(parents=True, exist_ok=True)
        descriptor, name = tempfile.mkstemp(prefix=".fetch-", dir=archive.parent)
        os.close(descriptor)
        temporary = Path(name)
        shutil.copyfile(entry, temporary)
        if digest(temporary) != expected_digest:
            raise ValueError("local CI artifact cache hash mismatch")
        os.replace(temporary, archive)
        return True
    except OSError:
        print("Local CI artifact cache unavailable; using GitHub artifact fallback", file=sys.stderr)
        return False
    finally:
        if temporary is not None:
            with suppress(OSError):
                temporary.unlink()


def local_cache():
    return Path(os.environ.get("CI_LOCAL_ARTIFACT_CACHE") or Path.home() / ".cache/ersatzrs/ci-artifacts")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("pack", "restore", "verify", "publish-local", "fetch-local", "reuse"))
    parser.add_argument("--directory", type=Path)
    parser.add_argument("--kind", choices=("rust", "web"), required=True)
    parser.add_argument("--archive", type=Path)
    parser.add_argument("--sha", required=True)
    parser.add_argument("--env-file", type=Path)
    parser.add_argument("--cache-key")
    parser.add_argument("--expected-digest")
    parser.add_argument("--output-file", type=Path)
    parser.add_argument("--capability", action="append", help="pack: declare each provided capability")
    parser.add_argument("--require-capability", action="append", default=[],
                        help="restore/verify: refuse before exporting paths unless provided")
    parser.add_argument("--require-full-workspace", action="store_true",
                        help="reuse rust: require every current workspace test target and smoke server")
    args = parser.parse_args()
    if args.capability is not None and args.mode != "pack":
        parser.error("--capability is only valid when packing")
    if args.require_capability and args.mode not in ("restore", "verify"):
        parser.error("--require-capability is only valid when restoring or verifying")
    if args.require_full_workspace and (args.mode != "reuse" or args.kind != "rust"):
        parser.error("--require-full-workspace is only valid for Rust artifact reuse")
    if not re.fullmatch(r"[0-9a-f]{40}", args.sha):
        parser.error("a full source SHA is required")
    local = args.mode in ("publish-local", "fetch-local")
    if not local and args.mode != "reuse" and not args.directory:
        parser.error("pack/restore/verify requires --directory")
    if args.mode != "verify" and not args.archive:
        parser.error("this mode requires --archive")
    if local and not args.cache_key:
        parser.error("local cache modes require --cache-key")
    if args.mode == "fetch-local" and not args.expected_digest:
        parser.error("fetch-local requires --expected-digest")
    actual_sha = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    if args.sha != actual_sha:
        parser.error("execution checkout differs from the requested source SHA")
    reuse = os.environ.get("CI_REUSE_ARTIFACTS", "")
    reference = reuse_reference(reuse, args.kind) if reuse else None
    if reference and args.mode in ("pack", "publish-local"):
        parser.error("reuse cannot build or publish a replacement artifact")
    cache = local_cache()
    if args.mode == "reuse":
        if reference is None:
            parser.error("reuse requires explicit CI_REUSE_ARTIFACTS references")
        values = reuse_local(args.archive, args.sha, args.kind, reference, cache,
                             full_workspace=args.require_full_workspace)
        if args.output_file:
            with args.output_file.open("a") as handle:
                for key, value in values.items():
                    handle.write(f"{key}={value}\n")
        print(json.dumps(values, sort_keys=True))
        return
    if reference:
        verify_source_equivalence(reference["source_sha"], args.sha)
    if local:
        if local_entry(cache, args.cache_key)[2] != args.kind:
            parser.error("local CI artifact cache key has the wrong kind")
        if args.mode == "publish-local":
            value = "digest=" + publish_local(args.archive, args.sha, args.kind, args.cache_key, cache)
        else:
            if reference and (args.cache_key != reference["cache_key"] or args.expected_digest != reference["sha256"]):
                parser.error("reuse fetch differs from its pinned artifact reference")
            hit = fetch_local(args.archive, args.expected_digest, args.cache_key, cache)
            if reference and not hit:
                raise ValueError("required reused CI artifact is unavailable; no rebuild was started")
            value = "hit=" + str(hit).lower()
        if args.output_file:
            with args.output_file.open("a") as handle:
                handle.write(value + "\n")
        print(value)
        return
    root = args.directory.resolve()
    if args.mode == "pack":
        pack(root, args.archive, args.sha, args.kind, args.capability)
    elif args.mode == "restore":
        restore(args.archive, root, args.sha, args.env_file, args.kind, reference, args.require_capability)
    else:
        verify(root, args.sha, args.kind, reference, args.require_capability)
    if reference:
        print(f"CI build {args.mode}: verified producer {reference['source_sha']} for equivalent execution {args.sha}")
    else:
        print(f"CI build {args.mode}: verified source {args.sha}")


if __name__ == "__main__":
    main()
