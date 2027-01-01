#!/usr/bin/env python3
"""Exercise the native release driver with Cargo JSON fixtures, without compiling."""
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch


spec = importlib.util.spec_from_file_location("native", Path(__file__).with_name("build-windows-native.py"))
native = importlib.util.module_from_spec(spec)
spec.loader.exec_module(native)
ORIGINAL = b'[lib]\r\ncrate-type = ["cdylib", "rlib"]\r\n'


class NativeBuild(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.enterContext(contextlib.chdir(root))
        self.target = root / "target"
        self.release = self.target / native.TARGET / "release"
        self.release.mkdir(parents=True)
        self.enterContext(patch.dict(os.environ, CARGO_TARGET_DIR=str(self.target), ERSATZRS_SKIP_STYLANCE="1"))
        native.MANIFEST.parent.mkdir(parents=True)
        native.MANIFEST.write_bytes(ORIGINAL)
        self.output = self.enterContext(contextlib.redirect_stdout(io.StringIO()))

    def run_driver(self, baseline=False, missing=None, code=0):
        with patch.object(native, "check_worktree"), patch.object(subprocess, "Popen") as popen:
            def rows():
                expected = ORIGINAL if baseline else b'[lib]\r\ncrate-type = ["rlib"]\r\n'
                self.assertEqual(native.MANIFEST.read_bytes(), expected)
                for name in native.PROGRAMS:
                    exe = str(self.release / (name + ".exe"))
                    if name != missing:
                        Path(exe).write_bytes(b"MZ")
                    yield json.dumps(dict(reason="compiler-artifact", target=dict(kind=["bin"], name=name),
                                          filenames=[exe], executable=exe, fresh=False))
                types = ["rlib", "cdylib"] if baseline else ["rlib"]
                files = ["libersatzrs_web.rlib"] + (["ersatzrs_web.dll"] if baseline else [])
                yield json.dumps(dict(reason="compiler-artifact", target=dict(kind=types, name="ersatzrs_web",
                                      crate_types=types), filenames=files, executable=None, fresh=True))
            cargo = popen.return_value.__enter__.return_value
            cargo.stdout = rows()
            cargo.wait.return_value = code
            result = native.main(baseline)
            args = popen.call_args.args[0]
            self.assertTrue({"--locked", "--release", "--timings", native.TARGET, *native.PROGRAMS} <= set(args))
            return result

    def test_build_reports_private_path_free_timings_and_restores_manifest(self):
        self.assertEqual(self.run_driver(), 0)
        self.assertEqual(native.MANIFEST.read_bytes(), ORIGINAL)
        output = self.output.getvalue()
        self.assertNotIn(str(self.target), output)
        artifacts = json.loads(output.split(": ", 1)[1])["artifacts"]
        self.assertEqual(set(artifacts), {*native.PROGRAMS, "ersatzrs_web"})
        self.assertTrue(artifacts["ersatzrs_web"]["fresh"])
        self.assertFalse(artifacts["ersatzrs-web"]["fresh"])

    def test_baseline_preserves_both_library_formats(self):
        self.assertEqual(self.run_driver(baseline=True), 0)
        self.assertIn("ersatzrs_web.dll", self.output.getvalue())

    def test_restore_on_compiler_or_validation_failure(self):
        self.assertEqual(self.run_driver(code=101), 101)
        (self.release / "ersatzrs-launcher.exe").unlink()
        with self.assertRaisesRegex(ValueError, "Missing release executable"):
            self.run_driver(missing="ersatzrs-launcher")
        (self.release / "ersatzrs_web.dll").touch()
        with self.assertRaisesRegex(ValueError, "Unexpected native"):
            self.run_driver()
        self.assertEqual(native.MANIFEST.read_bytes(), ORIGINAL)

    def test_refuse_main_checkout_or_changed_manifest_shape(self):
        with self.assertRaisesRegex(ValueError, "isolated native"):
            native.main(False)
        native.MANIFEST.write_bytes(ORIGINAL * 2)
        with self.assertRaisesRegex(ValueError, "exactly once"):
            self.run_driver()
        self.assertEqual(native.MANIFEST.read_bytes(), ORIGINAL * 2)

    def test_refuse_attached_head_wrong_revision_or_dirty_manifest(self):
        Path(".git").touch()
        for attached, commit, dirty in [(True, "a", ""), (False, "b", ""), (False, "a", " M Cargo.toml")]:
            with self.subTest(attached=attached, commit=commit, dirty=dirty), \
                    patch.dict(os.environ, GITHUB_SHA="a"), \
                    patch.object(subprocess, "check_output", side_effect=[commit, dirty]), \
                    patch.object(subprocess, "run") as git:
                git.return_value.returncode = 0 if attached else 1
                with self.assertRaisesRegex(ValueError, "detached release"):
                    native.main(False)
                self.assertEqual(native.MANIFEST.read_bytes(), ORIGINAL)


if __name__ == "__main__":
    unittest.main()
