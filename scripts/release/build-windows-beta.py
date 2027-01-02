"""Build the matched Windows release assets and binaries without sharing intermediates."""

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
from threading import Event
from contextlib import contextmanager
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

GIT = ["git", "-c", "core.longpaths=true"]
WEB = Path("crates/ersatzrs-web")


@contextmanager
def native_source(sha):
    # The native manifest edit must never affect Leptos or the release checkout.
    with tempfile.TemporaryDirectory(dir=os.environ.get("RUNNER_TEMP"), prefix="win-") as tmp:
        source = Path(tmp) / "native"
        subprocess.run([*GIT, "worktree", "add", "--detach", str(source), sha], check=True)
        try:
            yield source
        finally:
            subprocess.run([*GIT, "worktree", "remove", str(source)], check=True)


def prepare_css():
    tools = Path(os.environ["ERSATZRS_WEB_TOOLS_BIN"])
    # Cargo can reuse build.rs on a clean checkout without regenerating the CSS.
    public = WEB / "public"
    subprocess.run([tools / "stylance.exe", ".", "--output-file", "public/bundle.css"],
                   cwd=WEB, check=True)
    if not (public / "bundle.css").stat().st_size:
        raise ValueError("Empty generated stylesheet")
    return tools


def compile_target(command, cwd, env, cancelled):
    if cancelled.is_set():
        return
    with subprocess.Popen(command, cwd=cwd, env=env) as process:
        while process.poll() is None:
            if cancelled.wait(0.5):
                if process.poll() is None:
                    # Terminate only this driver's remaining compiler tree.
                    subprocess.run(["taskkill.exe", "/T", "/F", "/PID", str(process.pid)], check=False)
                return
        if process.returncode:
            raise subprocess.CalledProcessError(process.returncode, command)


def frontend(cache, target, tools, cancelled):
    env = dict(os.environ, CARGO_BUILD_BUILD_DIR=str(cache / "frontend"), CARGO_BUILD_JOBS="2",
               ERSATZRS_SKIP_STYLANCE="1")
    compile_target([tools / "cargo-leptos.exe", "leptos", "build", "--release", "--frontend-only",
                    "--lib-features", "hydrate"], WEB, env, cancelled)
    if cancelled.is_set():
        return
    subprocess.run([*GIT, "diff", "--exit-code", "--quiet", "HEAD", "--", "Cargo.lock",
                    "Cargo.toml", ":(glob)**/Cargo.toml"], check=True)
    site = target / "site"
    for suffix in ("js", "wasm"):
        if not (site / "pkg" / f"ersatzrs-web.{suffix}").stat().st_size:
            raise ValueError("Empty release web asset")
    # Verify the same complete site that will go into the archive.
    shutil.copytree(WEB / "public", site, dirs_exist_ok=True)


def native(cache, sha, variant, cancelled):
    key = {"thin": "thin", "optimized": "native", "baseline": "baseline"}[variant]
    env = dict(os.environ, CARGO_BUILD_BUILD_DIR=str(cache / key), ERSATZRS_SKIP_STYLANCE="1")
    if variant == "thin":
        env.update(CARGO_PROFILE_RELEASE_LTO="thin", CARGO_PROFILE_RELEASE_CODEGEN_UNITS="8")
    command = [sys.executable, "scripts/release/build-windows-native.py"]
    if variant == "baseline":
        command.append("--baseline")
    with native_source(sha) as source:
        try:
            compile_target(command, source, env, cancelled)
        finally:
            # A cancelled helper may not have reached its manifest cleanup.
            if cancelled.is_set():
                subprocess.run([*GIT, "restore", "--", str(WEB / "Cargo.toml")], cwd=source, check=True)


def timed(fn, *args):
    start = time.monotonic()
    fn(*args)
    seconds = round(time.monotonic() - start, 2)
    print(f"Windows {fn.__name__} finished in {seconds}s", flush=True)
    return seconds


def main(args):
    sha = os.environ["GITHUB_SHA"]
    target = Path(os.environ["CARGO_TARGET_DIR"])
    cache = Path(os.environ["WINDOWS_BUILD_CACHE"])
    jobs = os.environ["CARGO_BUILD_JOBS"]
    if not cache.is_absolute() or not target.is_absolute() or jobs not in ("2", "4", "6"):
        raise ValueError("Expected absolute CI paths and a bounded compiler job count")
    cache = cache.resolve()
    if args.variant != "thin" and os.environ.get("GITHUB_EVENT_NAME") != "workflow_dispatch":
        raise ValueError("Comparison settings require a manual non-publishing build")
    if subprocess.check_output([*GIT, "rev-parse", "HEAD"], text=True).strip() != sha:
        raise ValueError("Checkout differs from the requested source")
    if (target / "site").exists() or (target / "x86_64-pc-windows-msvc/release").exists():
        raise ValueError("Release outputs must start empty")
    started = time.monotonic()
    tools = prepare_css()
    cancelled = Event()
    if args.serial:
        web_seconds = timed(frontend, cache, target, tools, cancelled)
        native_seconds = timed(native, cache, sha, args.variant, cancelled)
    else:
        with ThreadPoolExecutor(max_workers=2) as pool:
            web = pool.submit(timed, frontend, cache, target, tools, cancelled)
            server = pool.submit(timed, native, cache, sha, args.variant, cancelled)
            try:
                for future in as_completed([web, server]):
                    future.result()
            finally:
                cancelled.set()
            web_seconds, native_seconds = web.result(), server.result()
    report = dict(sha=sha, jobs=int(jobs), **vars(args), thin=args.variant == "thin",
                  baseline=args.variant == "baseline", frontend_seconds=web_seconds,
                  native_seconds=native_seconds, wall_seconds=round(time.monotonic() - started, 2))
    print("Windows build timings: " + json.dumps(report))
    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        with Path(summary).open("a", encoding="utf-8") as file:
            print("### Windows build timings\n\n~~~json", json.dumps(report, indent=2), "~~~", sep="\n", file=file)


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.set_defaults(variant="thin")
    parser.add_argument("--serial", action="store_true", help="Run the frontend before the native build")
    choices = parser.add_mutually_exclusive_group()
    choices.add_argument("--thin", dest="variant", action="store_const", const="thin",
                         help="Use native ThinLTO with eight codegen units (default)")
    choices.add_argument("--optimized", dest="variant", action="store_const", const="optimized",
                         help="Compare full LTO with the native rlib only")
    choices.add_argument("--baseline", dest="variant", action="store_const", const="baseline",
                         help="Compare full LTO with both native crate types")
    return parser.parse_args(argv)


if __name__ == "__main__":
    main(parse_args())
