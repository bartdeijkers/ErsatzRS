#!/usr/bin/env python3
"""Build the four Windows release binaries in an isolated native worktree."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time


TARGET = "x86_64-pc-windows-msvc"
PROGRAMS = ("ersatzrs-web", "ersatzrs-scanner", "ersatzrs-healthcheck", "ersatzrs-launcher")
MANIFEST = Path("crates/ersatzrs-web/Cargo.toml")


def check_worktree():
    git = ["git", "-c", "core.longpaths=true"]
    if not Path(".git").is_file() or MANIFEST.is_symlink():
        raise ValueError("Run from the root of an isolated native worktree")
    head = subprocess.check_output([*git, "rev-parse", "HEAD"], text=True).strip()
    if (subprocess.run([*git, "symbolic-ref", "-q", "HEAD"], stdout=subprocess.DEVNULL).returncode != 1
            or head != os.environ.get("GITHUB_SHA", head)
            or subprocess.check_output([*git, "status", "--porcelain", "--", str(MANIFEST)])):
        raise ValueError("Expected a detached release commit with a clean web manifest")


def build(target, baseline):
    command = ["cargo", "build", "--locked", "--release", "--timings",
               "--target", TARGET, "--message-format=json-render-diagnostics"]
    for program in PROGRAMS:
        command.extend(["--bin", program])
    start = time.monotonic()
    artifacts = {}
    with subprocess.Popen(command, stdout=subprocess.PIPE, encoding="utf-8") as cargo:
        for line in cargo.stdout:
            row = json.loads(line)
            if row["reason"] != "compiler-artifact":
                continue
            name = row["target"]["name"]
            if name in (*PROGRAMS, "ersatzrs_web") and "custom-build" not in row["target"]["kind"]:
                artifacts[name] = (time.monotonic() - start, row)
        if code := cargo.wait():
            return code

    release = target / TARGET / "release"
    report = {"seconds": round(time.monotonic() - start, 3), "baseline": baseline, "artifacts": {}}
    for name in (*PROGRAMS, "ersatzrs_web"):
        if name not in artifacts:
            raise ValueError(f"Cargo did not report {name}")
        elapsed, row = artifacts[name]
        files = [Path(f) for f in row["filenames"]]
        if name in PROGRAMS:
            exe = release / (name + ".exe")
            if (not row["executable"] or Path(row["executable"]) != exe or exe not in files
                    or not exe.is_file() or not exe.stat().st_size):
                raise ValueError(f"Missing release executable for {name}")
        else:
            types = {"rlib", "cdylib"} if baseline else {"rlib"}
            if (set(row["target"]["crate_types"]) != types
                    or not any(f.suffix == ".rlib" for f in files)
                    or any(f.suffix == ".dll" for f in files) != baseline
                    or (not baseline and any(release.rglob("ersatzrs_web*.dll")))):
                raise ValueError("Unexpected native web library outputs")
        report["artifacts"][name] = {
            "seconds": round(elapsed, 3), "fresh": row["fresh"], "files": [p.name for p in files],
        }
    print("Windows native timings: " + json.dumps(report), flush=True)
    return 0


def main(baseline):
    target = Path(os.environ.get("CARGO_TARGET_DIR", ""))
    if not target.is_absolute() or os.environ.get("ERSATZRS_SKIP_STYLANCE") != "1":
        raise ValueError("Expected an absolute CARGO_TARGET_DIR and ERSATZRS_SKIP_STYLANCE=1")
    check_worktree()
    original = MANIFEST.read_bytes()
    # Keep the frontend checkout intact. Only the server consumes the rlib.
    patched, count = re.subn(rb'(?m)^(\[lib\]\r?\n)crate-type = \["cdylib", "rlib"\](?=\r?$)',
                             rb'\1crate-type = ["rlib"]', original)
    if count != 1:
        raise ValueError("Expected the dual web library declaration exactly once")
    if baseline:
        return build(target, True)
    try:
        MANIFEST.write_bytes(patched)
        return build(target, False)
    finally:
        MANIFEST.write_bytes(original)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", action="store_true", help="Also build the native web DLL for comparison")
    sys.exit(main(parser.parse_args().baseline))
