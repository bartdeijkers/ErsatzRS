#!/usr/bin/env python3
"""Fast fixture and isolation checks for the packaged-host gate (no host or network required)."""

import argparse
import contextlib
import hashlib
import os
from pathlib import Path
import runpy
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

q = runpy.run_path(str(Path(__file__).with_name("qualify-official-addon-host.py")))


class QualificationFixtures(unittest.TestCase):
    @unittest.skipUnless(os.name == "nt", "Windows console control events")
    def test_windows_host_receives_ctrl_c_when_shell_ignores_it(self):
        import ctypes

        handler = ctypes.windll.kernel32.SetConsoleCtrlHandler
        probe = """
import signal, sys, time
from pathlib import Path
signal.signal(signal.SIGINT, signal.default_int_handler)
try:
    Path(sys.argv[1]).touch()
    time.sleep(20)
except KeyboardInterrupt:
    sys.exit(0)
sys.exit(1)
"""
        with tempfile.TemporaryDirectory() as temp:
            ready = Path(temp, "ready")
            self.assertTrue(handler(None, True))
            try:
                child = subprocess.Popen([sys.executable, "-c", probe, str(ready)],
                                         **q["windows_host_options"]())
            finally:
                handler(None, False)
            with child:
                try:
                    q["wait"](ready.exists, 10, "private console")
                    q["graceful_windows"](child.pid)
                    self.assertEqual(child.wait(timeout=10), 0)
                finally:
                    if child.poll() is None:
                        child.kill()

    @unittest.skipUnless(os.name == "nt", "Windows inherited NTFS permissions")
    def test_read_only_windows_package_runs_without_allowing_mutation(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp, "package")
            nested = root / "assets"
            nested.mkdir(parents=True)
            program = root / "probe.exe"
            shutil.copyfile(Path(os.environ["SystemRoot"], "System32", "whoami.exe"), program)
            data = nested / "data"
            data.write_bytes(b"fixture")
            with q["read_only"](root):
                subprocess.run([program], check=True, capture_output=True, timeout=10)
                self.assertEqual(data.read_bytes(), b"fixture")
                with self.assertRaises(PermissionError):
                    (nested / "new").write_bytes(b"new")
                with self.assertRaises(PermissionError):
                    data.write_bytes(b"changed")
                with self.assertRaises(PermissionError):
                    data.unlink()
            data.write_bytes(b"writable again")
            data.unlink()

    def test_failure_diagnostics_expose_only_known_markers_from_the_tail(self):
        with tempfile.TemporaryDirectory() as temp:
            host = q["Host"](argparse.Namespace(image=None, runtime_image=None), None, Path(temp), False)
            host.log = Path(temp, "host.log")
            host.log.write_bytes(b"received Ctrl+C\n" + 79 * b"line\n" +
                                 b"Next runtime ready private-path https://private.invalid/?key=secret\n")
            error = RuntimeError("failed")
            host.note_failure(error)
            self.assertEqual(error.__notes__, ["Packaged host markers in last 80 lines: Next runtime ready"])
            host.container = "probe"
            with patch("subprocess.run", return_value=subprocess.CompletedProcess(
                    [], 0, b"private-path: version GLIBC_2.39 not found\n::error::secret")) as logs:
                host.note_failure(error)
                self.assertEqual(logs.call_args.args[0], ["docker", "logs", "--tail", "80", "probe"])
                self.assertEqual(error.__notes__[-1], "Packaged host markers in last 80 lines: GLIBC_2.39")

    def test_missing_docker_logs_cannot_prevent_cleanup(self):
        host = q["Host"](argparse.Namespace(image="image"), None, None, False)
        host.container = "probe"
        with patch("subprocess.run", side_effect=[None, OSError("stop failed"),
                                                 subprocess.TimeoutExpired("docker", 10), None]) as run:
            with self.assertRaisesRegex(OSError, "stop failed"):
                host.stop()
            self.assertEqual(run.call_args.args[0], ["docker", "rm", "-f", "-v", "probe"])

    def test_historical_database_is_migratable_and_never_implicitly_adopts(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp, "profile.db")
            previous, count = q["historical_profile"](path)
            migration = q["FIRST_OFFICIAL_MIGRATION"]
            directory = q["ROOT"] / "migrations"
            expected = sorted(f for f in directory.glob("*.sql") if int(f.stem.split("_")[0]) < migration)
            self.assertEqual(len(expected), count)
            self.assertEqual(previous, int(expected[-1].stem.split("_")[0]))
            with contextlib.closing(sqlite3.connect(path)) as conn:
                checksums = dict(conn.execute("SELECT version,checksum FROM _sqlx_migrations"))
                for file in expected:
                    self.assertEqual(checksums[int(file.stem.split("_")[0])],
                                     hashlib.sha384(file.read_bytes()).digest())
                for file in sorted(directory.glob("*.sql")):
                    if int(file.stem.split("_")[0]) >= migration:
                        conn.executescript(file.read_text())
                self.assertEqual(conn.execute("SELECT State,Enabled,AutomaticUpdates FROM OfficialAddonSource")
                                 .fetchone(), ("existing", 0, 0))
                self.assertEqual(conn.execute("SELECT Value FROM ConfigElement WHERE Key='oad.qualification.marker'")
                                 .fetchone(), ("preserve",))

    def test_known_local_bundle_contains_distinct_identified_offers_and_matches_pin(self):
        offers = q["bundled_offers"]()
        self.assertTrue(offers)
        self.assertEqual(len(offers), len({item["AddonId"] for item in offers}))
        self.assertTrue(all(item["Version"] for item in offers))
        self.assertEqual(q["sha"](q["PIN_DIR"] / "ErsatzRS-addons.zip"), q["PIN"]["sha256"])

    def test_sources_token_parser_ignores_other_form_tokens(self):
        form = q["SourceToken"]()
        form.feed('<form action="/other"><input name="expected_owner" value="stale"></form>'
                  '<form method="post" action="/admin-api/addons/official-source">'
                  '<input name="expected_owner" value="current"></form>')
        self.assertEqual(form.tokens, {"current"})

    def test_managed_copy_only_contains_runtime_and_not_unrelated_state(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            cache = root / "managed"
            current = cache / "current"
            current.mkdir(parents=True)
            (cache / "current-tag").write_text(q["ffmpeg_tag"]())
            for name in ("ffmpeg", "ffprobe", "ffmpeg.real"):
                (current / name).write_bytes(name.encode())
            (cache / "staging").write_bytes(b"partial")
            profile = q["new_profile"](root, "candidate", cache)
            copied = profile / "state/ffmpeg"
            self.assertFalse((copied / "staging").exists())
            self.assertEqual(q["managed_identity"](cache, "linux-x64"),
                             q["managed_identity"](copied, "linux-x64"))
            (copied / "current/ffmpeg.real").write_bytes(b"changed")
            self.assertNotEqual((current / "ffmpeg.real").read_bytes(), b"changed")


if __name__ == "__main__":
    unittest.main()
