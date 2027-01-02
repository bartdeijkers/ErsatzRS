"""Offline release orchestration and publication-boundary regressions."""

import argparse
import contextlib
import importlib.util
import os
from pathlib import Path
import tempfile
import threading
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("beta", Path(__file__).with_name("build-windows-beta.py"))
beta = importlib.util.module_from_spec(spec)
spec.loader.exec_module(beta)


class WindowsBeta(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.enterContext(contextlib.chdir(root))
        self.target = root / "target"
        self.cache = root / "cache"
        self.args = argparse.Namespace(serial=False, baseline=False, thin=False)
        self.enterContext(patch.dict(os.environ, GITHUB_SHA="commit", GITHUB_EVENT_NAME="push",
                                    GITHUB_STEP_SUMMARY="", CARGO_BUILD_JOBS="2",
                                    WINDOWS_BUILD_CACHE=str(self.cache), CARGO_TARGET_DIR=str(self.target)))
        self.enterContext(patch.object(beta, "prepare_css", return_value=root))
        self.enterContext(patch.object(beta.subprocess, "check_output", return_value="commit\n"))

    def test_release_builds_both_targets_in_parallel_and_propagates_failures(self):
        rendezvous = threading.Barrier(2, timeout=5)

        def run(fn, *args):
            rendezvous.wait()
            if fn == beta.native:
                raise RuntimeError("native failure")
            return 1

        with patch.object(beta, "timed", side_effect=run), self.assertRaisesRegex(RuntimeError, "native failure"):
            beta.main(self.args)

    def test_serial_stops_before_native_on_frontend_failure(self):
        self.args.serial = True
        with patch.object(beta, "timed", side_effect=RuntimeError("frontend failure")) as run:
            with self.assertRaisesRegex(RuntimeError, "frontend failure"):
                beta.main(self.args)
            self.assertEqual(run.call_count, 1)
            self.assertEqual(run.call_args.args[0], beta.frontend)

    def test_reject_stale_outputs_or_measurement_flags_in_release(self):
        with patch.object(beta, "timed") as run:
            for field in ("thin", "baseline"):
                with self.subTest(field=field), patch.object(self.args, field, True), self.assertRaises(ValueError):
                    beta.main(self.args)
            (self.target / "site").mkdir(parents=True)
            with self.assertRaises(ValueError):
                beta.main(self.args)
            run.assert_not_called()

    def test_benchmark_controls_are_native_only_and_keep_the_same_output_root(self):
        with patch.object(beta, "native_source", return_value=contextlib.nullcontext(Path.cwd())), \
                patch.object(beta, "compile_target") as run:
            beta.native(self.cache, "commit", False, True, threading.Event())
            env = run.call_args.args[2]
            self.assertEqual(env["CARGO_BUILD_BUILD_DIR"], str(self.cache / "thin"))
            self.assertEqual(env["CARGO_TARGET_DIR"], str(self.target))
            self.assertEqual(env["CARGO_PROFILE_RELEASE_LTO"], "thin")
            self.assertEqual(env["CARGO_PROFILE_RELEASE_CODEGEN_UNITS"], "8")

    def test_manual_job_has_no_release_permissions_or_upload(self):
        flows = ROOT / ".github/workflows"
        manual = (flows / "benchmark-windows-beta.yml").read_text()
        release = (flows / "release.yml").read_text().split("\n  release:", 1)[0]
        action = (ROOT / ".github/actions/windows-beta-build/action.yml").read_text()
        self.assertIn("contents: read", manual)
        self.assertIn("github.ref == 'refs/heads/main'", manual)
        self.assertNotIn("write", manual)
        self.assertNotIn("stage-beta-draft.ps1", manual + action)
        self.assertIn("stage-beta-draft.ps1", release)
        for flow in (manual, release):
            self.assertIn("uses: ./.github/actions/windows-beta-build", flow)
            self.assertIn("ersatzrs-windows-release", flow)
        for gate in ("test-beta-draft.ps1", "windows_startup", "verify-web-bundle.sh",
                     "test-stage-next.py", "stage-windows-beta.ps1"):
            self.assertIn(gate, action)
        self.assertNotIn("Swatinem/rust-cache", release + action)

    def test_release_limits_parallelism_to_the_build_step(self):
        release = (ROOT / ".github/workflows/release.yml").read_text().split("\n  release:", 1)[0]
        action = (ROOT / ".github/actions/windows-beta-build/action.yml").read_text()
        self.assertIn('CARGO_BUILD_JOBS: "2"', release)
        build = action.split("Build matched Windows binaries", 1)[1].split("    - name:", 1)[0]
        self.assertIn("-not $freeKiB", build)
        self.assertIn("-lt 32GB", build)
        self.assertIn("$options += '--serial'", build)
        self.assertIn("$env:CARGO_BUILD_JOBS = '4'", build)
        self.assertNotIn("CARGO_BUILD_JOBS", action.replace(build, ""))


if __name__ == "__main__":
    unittest.main()
