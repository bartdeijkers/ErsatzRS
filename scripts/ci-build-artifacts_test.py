#!/usr/bin/env python3
"""CI artifact handoff regressions; fixtures are never executed."""

import importlib.util
import hashlib
from contextlib import redirect_stdout
from copy import deepcopy
import io
import json
import os
import re
from types import SimpleNamespace
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import textwrap
import tomllib
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location(
    "artifacts", Path(__file__).with_name("ci-build-artifacts.py")
)
artifacts = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(artifacts)
SHA = "a" * 40


class BuildArtifacts(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = Path(self.temp.name)
        # Fixtures own their synthetic manifests and publish/verify scenarios;
        # a real recovery dispatch must not replace them with its producer.
        environment = patch.dict(os.environ, CI_REUSE_ARTIFACTS="")
        environment.start()
        self.addCleanup(environment.stop)
        self.commands = patch.object(artifacts.subprocess, "check_output", side_effect=(
            lambda command, **_: SHA + "\n" if command[0] == "git" else "rustc fixture\n"
        ))
        self.commands.start()
        self.addCleanup(self.commands.stop)

    def fixture(self, kind="rust", capabilities=None):
        root = self.base / f"input-{kind}"
        root.mkdir()
        names = {name for cap in (capabilities or artifacts.CAPABILITIES[kind])
                 for name in artifacts.CAPABILITIES[kind][cap]}
        for name in names:
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b"synthetic CI handoff fixture; never executed")
            if name.startswith("bin/"):
                path.chmod(0o755)
        archive = self.base / f"{kind}.tar.gz"
        artifacts.pack(root, archive, SHA, kind, capabilities)
        return root, archive

    def test_test_only_artifact_omits_smoke_and_refuses_runtime_consumer(self):
        root, archive = self.fixture(capabilities=["rust-tests"])
        self.assertFalse((root / "bin/ersatzrs-web-smoke").exists())
        output, env = self.base / "tests", self.base / "tests.env"
        artifacts.restore(archive, output, SHA, env, "rust", required_capabilities=["rust-tests"])
        values = dict(line.split("=", 1) for line in env.read_text().splitlines())
        self.assertIn("CI_NEXTEST", values)
        self.assertNotIn("CI_SMOKE_SERVER", values)
        before = env.read_bytes()
        refused = self.base / "runtime"
        with self.assertRaisesRegex(ValueError, "consumer capabilities"):
            artifacts.restore(archive, refused, SHA, env, "rust", required_capabilities=["smoke-server"])
        self.assertFalse(refused.exists())
        self.assertEqual(env.read_bytes(), before)

    def test_capabilities_require_payloads_and_cannot_hide_or_invent_products(self):
        root, _ = self.fixture()
        manifest_path = root / "build.json"
        original = json.loads(manifest_path.read_text())
        for capabilities in ([], None, "rust-tests", ["unknown"], ["smoke-server"],
                             ["matched-web"], ["rust-tests", "rust-tests"], [True]):
            manifest_path.write_text(json.dumps(dict(original, capabilities=capabilities)))
            with self.subTest(capabilities=capabilities), self.assertRaisesRegex(ValueError, "capabilities"):
                artifacts.verify(root, SHA, "rust")
        manifest_path.write_text(json.dumps(dict(original, capabilities=["rust-tests"])))
        with self.assertRaisesRegex(ValueError, "undeclared"):
            artifacts.verify(root, SHA, "rust")
        # Even a manifest with internally consistent hashes cannot claim a
        # capability whose payload is missing.
        (root / "bin/ersatzrs-web-smoke").unlink()
        del original["files"]["bin/ersatzrs-web-smoke"]
        manifest_path.write_text(json.dumps(original))
        with self.assertRaisesRegex(ValueError, "missing or empty"):
            artifacts.verify(root, SHA, "rust", required_capabilities=["smoke-server"])

    def test_legacy_manifest_keeps_the_entire_original_contract(self):
        root, _ = self.fixture()
        path = root / "build.json"
        manifest = json.loads(path.read_text())
        manifest["schema_version"] = 1
        path.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError, "legacy"):
            artifacts.verify(root, SHA, "rust")
        del manifest["capabilities"]
        path.write_text(json.dumps(manifest))
        self.assertIn("smoke-server", artifacts.verify(root, SHA, "rust", required_capabilities=["smoke-server"]))
        (root / "bin/ersatzrs-web-smoke").unlink()
        del manifest["files"]["bin/ersatzrs-web-smoke"]
        path.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError, "missing or empty"):
            artifacts.verify(root, SHA, "rust")

    def test_full_artifact_exports_smoke_only_after_validating_capability(self):
        _, archive = self.fixture()
        env = self.base / "full.env"
        artifacts.restore(archive, self.base / "full", SHA, env, "rust",
                          required_capabilities=["rust-tests", "smoke-server"])
        self.assertIn("CI_SMOKE_SERVER=", env.read_text())
        with self.assertRaisesRegex(ValueError, "consumer capabilities"):
            artifacts.restore(archive, self.base / "wrong-kind", SHA, None, "rust",
                              required_capabilities=["matched-web"])

    def test_both_products_roundtrip_with_independent_environment_and_modes(self):
        for kind in ("rust", "web"):
            with self.subTest(kind=kind):
                root, archive = self.fixture(kind)
                output = self.base / f"restored-{kind}"
                env = self.base / f"{kind}.env"
                artifacts.restore(archive, output, SHA, env, kind)
                artifacts.verify(output, SHA, kind)
                self.assertEqual((output / "bin/xtask").read_bytes(), (root / "bin/xtask").read_bytes())
                values = dict(line.split("=", 1) for line in env.read_text().splitlines())
                self.assertEqual("CI_NEXTEST" in values, kind == "rust")
                self.assertEqual("ERSATZRS_E2E_PREBUILT_DIR" in values, kind == "web")

    def test_wrong_source_or_product_refuses_before_exporting_paths(self):
        _, archive = self.fixture()
        for sha, kind in [("b" * 40, "rust"), (SHA, "web")]:
            output = self.base / "refused"
            env = self.base / "refused.env"
            with self.assertRaisesRegex(ValueError, "schema or source SHA"):
                artifacts.restore(archive, output, sha, env, kind)
            self.assertFalse(output.exists())
            self.assertFalse(env.exists())

    def test_corrupt_missing_extra_and_non_executable_products_are_refused(self):
        root, _ = self.fixture()
        product = root / "bin/xtask"
        original = product.read_bytes()
        product.write_bytes(b"corrupt")
        with self.assertRaisesRegex(ValueError, "hash/size"):
            artifacts.verify(root, SHA, "rust")
        product.write_bytes(original)
        product.chmod(0o644)
        with self.assertRaisesRegex(ValueError, "permission"):
            artifacts.verify(root, SHA, "rust")
        product.chmod(0o755)
        extra = root / "unexpected"
        extra.write_text("extra")
        with self.assertRaisesRegex(ValueError, "inventory"):
            artifacts.verify(root, SHA, "rust")
        extra.unlink()
        product.unlink()
        with self.assertRaisesRegex(ValueError, "inventory"):
            artifacts.verify(root, SHA, "rust")

    def test_platform_mismatch_is_not_treated_as_a_cache_miss(self):
        root, _ = self.fixture()
        path = root / "build.json"
        manifest = json.loads(path.read_text())
        manifest["host"]["machine"] = "different-architecture"
        path.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError, "platform/libc"):
            artifacts.verify(root, SHA, "rust")

    def test_existing_destination_is_preserved(self):
        _, archive = self.fixture()
        output = self.base / "existing"
        output.mkdir()
        marker = output / "keep"
        marker.write_text("keep")
        with self.assertRaisesRegex(ValueError, "already exists"):
            artifacts.restore(archive, output, SHA, None, "rust")
        self.assertEqual(marker.read_text(), "keep")

    def reference(self, root, archive, kind):
        manifest = json.loads((root / "build.json").read_text())
        return {"source_sha": SHA, "cache_key": f"original-producer-{kind}",
                "sha256": artifacts.digest(archive), "toolchain": manifest["toolchain"],
                "build_flags": manifest["build_flags"]}

    def test_reuse_keeps_original_source_and_refuses_corrupt_or_missing_cache(self):
        with patch.dict(os.environ, {key: "0" if key == "CARGO_PROFILE_TEST_DEBUG" else ""
                                     for key in artifacts.BUILD_FLAG_KEYS}):
            root, archive = self.fixture()
        reference = self.reference(root, archive, "rust")
        cache = self.base / "cache"
        artifacts.publish_local(archive, SHA, "rust", reference["cache_key"], cache)
        output = self.base / "copied.tar.gz"
        with patch.object(artifacts, "verify_source_equivalence", return_value=["BUILD.md"]):
            result = artifacts.reuse_local(output, "b" * 40, "rust", reference, cache)
            self.assertEqual(result["rust_source_sha"], SHA)
            self.assertEqual(result["rust_equivalent_execution_sha"], "b" * 40)
            restored = self.base / "reused"
            artifacts.restore(output, restored, "b" * 40, None, "rust", reference)
            self.assertEqual(json.loads((restored / "build.json").read_text())["source_sha"], SHA)
            output.write_bytes(b"corrupt")
            with self.assertRaisesRegex(ValueError, "archive SHA256"):
                artifacts.restore(output, self.base / "refused", "b" * 40, None, "rust", reference)
            self.assertFalse((self.base / "refused").exists())
            entry = artifacts.local_entry(cache, reference["cache_key"])[1]
            entry.write_bytes(b"corrupt")
            with self.assertRaisesRegex(ValueError, "cache hash mismatch"):
                artifacts.reuse_local(output, "b" * 40, "rust", reference, cache)
            entry.unlink()
            with self.assertRaisesRegex(ValueError, "unavailable; no rebuild"):
                artifacts.reuse_local(output, "b" * 40, "rust", reference, cache)

    def test_full_reuse_requires_scope_proof_before_returning_artifacts(self):
        with patch.dict(os.environ, {key: "0" if key == "CARGO_PROFILE_TEST_DEBUG" else ""
                                     for key in artifacts.BUILD_FLAG_KEYS}):
            root, archive = self.fixture()
        reference = self.reference(root, archive, "rust")
        cache = self.base / "cache"
        artifacts.publish_local(archive, SHA, "rust", reference["cache_key"], cache)
        with patch.object(artifacts, "verify_source_equivalence", return_value=[]), \
             patch.object(artifacts, "verify_full_workspace_archive", return_value=4) as coverage:
            result = artifacts.reuse_local(self.base / "reused.tar.gz", "b" * 40,
                                           "rust", reference, cache, full_workspace=True)
            coverage.assert_called_once()
            self.assertEqual(result["rust_source_sha"], SHA)
        with patch.object(artifacts, "verify_source_equivalence", return_value=[]), \
             patch.object(artifacts, "verify_full_workspace_archive",
                          side_effect=ValueError("omits workspace test targets")):
            with self.assertRaisesRegex(ValueError, "omits workspace"):
                artifacts.reuse_local(self.base / "refused.tar.gz", "b" * 40,
                                      "rust", reference, cache, full_workspace=True)

    def test_full_reuse_also_requires_the_runtime_smoke_server(self):
        with patch.dict(os.environ, {key: "0" if key == "CARGO_PROFILE_TEST_DEBUG" else ""
                                     for key in artifacts.BUILD_FLAG_KEYS}):
            root, archive = self.fixture(capabilities=["rust-tests"])
        reference = self.reference(root, archive, "rust")
        cache = self.base / "cache"
        artifacts.publish_local(archive, SHA, "rust", reference["cache_key"], cache)
        with patch.object(artifacts, "verify_source_equivalence", return_value=[]), \
             patch.object(artifacts, "verify_full_workspace_archive") as coverage:
            with self.assertRaisesRegex(ValueError, "capabilities"):
                artifacts.reuse_local(self.base / "refused.tar.gz", "b" * 40,
                                      "rust", reference, cache, full_workspace=True)
            coverage.assert_not_called()

    def test_reuse_requires_pinned_toolchain_flags_and_truthful_web_defaults(self):
        with patch.dict(os.environ, {key: "" for key in artifacts.BUILD_FLAG_KEYS}):
            root, archive = self.fixture("web")
        reference = self.reference(root, archive, "web")
        manifest = json.loads((root / "build.json").read_text())
        cargo = '[package.metadata.leptos]\noutput-name="ersatzrs-web"\nhash-files=false\n'
        with patch.object(artifacts.subprocess, "check_output", side_effect=lambda cmd, **_: cargo if cmd[0] == "git" else "rustc fixture\n"):
            artifacts.verify(root, "b" * 40, "web", reference)
            self.assertTrue(all(value == "" for value in reference["build_flags"].values()))
            for key, value in (("toolchain", "rustc different"), ("build_flags", dict(reference["build_flags"], RUSTFLAGS="unsafe-change"))):
                changed = dict(reference, **{key: value})
                with self.assertRaisesRegex(ValueError, "compiler/build flags"):
                    artifacts.verify(root, "b" * 40, "web", changed)
            with patch.object(artifacts.subprocess, "check_output", return_value="rustc another\n"), \
                 self.assertRaisesRegex(ValueError, "execution toolchain"):
                artifacts.verify(root, "b" * 40, "web", reference)
            with patch.object(artifacts.subprocess, "check_output", side_effect=lambda cmd, **_: cargo.replace("false", "true") if cmd[0] == "git" else "rustc fixture\n"), \
                 self.assertRaisesRegex(ValueError, "Leptos output"):
                artifacts.verify(root, "b" * 40, "web", reference)
            with self.assertRaisesRegex(ValueError, "native/test flags"):
                artifacts.verify_reuse_options(manifest, reference, "rust")

    def test_reuse_reference_rejects_incomplete_wrong_kind_and_unsafe_values(self):
        root, archive = self.fixture()
        reference = self.reference(root, archive, "rust")
        self.assertEqual(artifacts.reuse_reference(json.dumps({"rust": reference}), "rust"), reference)
        bad = [dict(reference, source_sha="main"), dict(reference, sha256="short"),
               dict(reference, cache_key="../escape-rust"), dict(reference, cache_key="wrong-web"),
               dict(reference, toolchain="rustc fixture\nINJECT=1"), dict(reference, build_flags={})]
        for item in bad:
            with self.subTest(reference=item), self.assertRaises(ValueError):
                artifacts.reuse_reference(json.dumps({"rust": item}), "rust")
        with self.assertRaisesRegex(ValueError, "missing required"):
            artifacts.reuse_reference(json.dumps({"rust": reference}), "web")

    def test_source_reuse_allows_only_explicit_ci_docs_and_fetches_only_missing_commit(self):
        for changed in ("crates/ersatzrs-infra/src/lib.rs", "Cargo.lock", ".cargo/config.toml",
                        "tests/e2e/channels.spec.ts", "scripts/release/next-patches/manifest.json",
                        "docs/arbitrary.md"):
            with self.subTest(path=changed), \
                 patch.object(artifacts.subprocess, "run", return_value=SimpleNamespace(returncode=0)), \
                 patch.object(artifacts.subprocess, "check_output", side_effect=[(changed + "\0").encode(), b""]):
                with self.assertRaisesRegex(ValueError, "source inputs changed"):
                    artifacts.verify_source_equivalence(SHA, "b" * 40)
        with patch.object(artifacts.subprocess, "run", return_value=SimpleNamespace(returncode=0)) as command, \
             patch.object(artifacts.subprocess, "check_output", side_effect=[b"BUILD.md\0", b".github/workflows/ci.yml\0"]):
            self.assertEqual(artifacts.verify_source_equivalence(SHA, "b" * 40), [".github/workflows/ci.yml", "BUILD.md"])
            self.assertEqual(command.call_count, 1)
        with patch.object(artifacts.subprocess, "run", side_effect=[SimpleNamespace(returncode=1), SimpleNamespace(returncode=0)]) as command, \
             patch.object(artifacts.subprocess, "check_output", return_value=b""):
            artifacts.verify_source_equivalence(SHA, "b" * 40)
            self.assertEqual(command.call_args_list[1].args[0], ["git", "fetch", "--no-tags", "--depth=1", "origin", SHA])
        with patch.object(artifacts.subprocess, "run", return_value=SimpleNamespace(returncode=0)), \
             patch.object(artifacts.subprocess, "check_output", side_effect=[b"", b"Cargo.toml\0"]), \
             self.assertRaisesRegex(ValueError, "source inputs changed"):
            artifacts.verify_source_equivalence(SHA, SHA)

    def test_source_reuse_rejects_compiled_changelog_even_when_documentation(self):
        # Release notes embed CHANGELOG.md at compile time; documentation is
        # not automatically independent of the server executable.
        for changes in ([b"CHANGELOG.md\0", b""], [b"", b"CHANGELOG.md\0"]):
            with self.subTest(changes=changes), \
                 patch.object(artifacts.subprocess, "run", return_value=SimpleNamespace(returncode=0)), \
                 patch.object(artifacts.subprocess, "check_output", side_effect=changes), \
                 self.assertRaisesRegex(ValueError, "source inputs changed: CHANGELOG.md"):
                artifacts.verify_source_equivalence(SHA, "b" * 40)

    def test_qualified_browser_spec_does_not_require_recompiling_native_products(self):
        for path in ('tests/e2e/ffmpeg-profiles.spec.ts', 'tests/e2e/local-library-scan-lifecycle.spec.ts'):
            with self.subTest(path=path), \
                 patch.object(artifacts.subprocess, 'run', return_value=SimpleNamespace(returncode=0)), \
                 patch.object(artifacts.subprocess, 'check_output', side_effect=[(path + '\0').encode(), b'']):
                self.assertEqual(artifacts.verify_source_equivalence(SHA, 'b' * 40), [path])

    def test_browser_wrapper_uses_verified_bundle_without_any_build_tools(self):
        root, _ = self.fixture("web")
        server = root / "bin/ersatzrs-web"
        server.write_text('''#!/usr/bin/env python3
import json, os, time
from pathlib import Path
proof = Path(os.environ['HANDOFF_PROOF'])
# Simulate a first startup in the disposable state directory.
runtime = Path(os.environ['ERSATZRS_APP_STATE_DIR']) / 'ffmpeg'
tools = runtime / 'current/bin'
tools.mkdir(parents=True)
(runtime / 'current-tag').write_text(os.environ['ERSATZRS_FFMPEG_RELEASE_TAG'])
for name in ('ffmpeg', 'ffprobe'):
    tool = tools / name
    tool.write_text(f'#!/bin/sh\\necho "{name} version n9.1-fixture"\\n')
    tool.chmod(0o755)
ready = proof.with_suffix('.tmp')
ready.write_text(json.dumps({
    'manifest': os.environ['CARGO_MANIFEST_DIR'],
    'site': os.environ['LEPTOS_SITE_ROOT'],
    'tools': str(tools),
}))
ready.replace(proof)
time.sleep(20)
''')
        (root / "build.json").unlink()
        artifacts.pack(root, self.base / "wrapper.tar.gz", SHA, "web")
        commands = self.base / "commands"
        commands.mkdir()
        for name in ("cargo", "cargo-leptos", "stylance"):
            path = commands / name
            path.write_text("#!/bin/sh\nexit 99\n")
            path.chmod(0o755)
        for name, content in {
            "git": f"#!/bin/sh\nprintf '%s\\n' '{SHA}'\n",
            "sqlite3": "#!/bin/sh\nexit 0\n",
            "curl": '#!/bin/sh\ntest -f "$HANDOFF_PROOF"\n',
            "npx": """#!/usr/bin/env python3
import json, os
from pathlib import Path
tools = Path(json.loads(Path(os.environ["HANDOFF_PROOF"]).read_text())["tools"])
for name in ("ffmpeg", "ffprobe"):
    assert Path(os.environ[name.upper() + "_PATH"]) == tools / name
Path(os.environ["PLAYWRIGHT_JSON_OUTPUT_NAME"]).write_text("{}")
""",
        }.items():
            path = commands / name
            path.write_text(content)
            path.chmod(0o755)
        # The shell protocol is mocked; this test never binds a network port.
        port = 18489
        proof = self.base / "host-environment.json"
        repo = Path(__file__).resolve().parent.parent
        env = dict(os.environ, PATH=f"{commands}{os.pathsep}{os.environ['PATH']}",
                   ERSATZRS_E2E_PREBUILT_DIR=str(root), ERSATZRS_E2E_PORT=str(port),
                   ERSATZRS_E2E_RESULT_DIR=str(self.base / "results"),
                   ERSATZRS_APP_STATE_DIR=str(self.base / "no-runtime"),
                   ERSATZRS_SKIP_PW_INSTALL="1", HANDOFF_PROOF=str(proof))
        for name in ("ERSATZRS_FFMPEG_DIR", "ERSATZRS_FFMPEG_RELEASE_TAG", "ERSATZRS_FFPROBE",
                     "FFMPEG_PATH", "FFPROBE_PATH", "ErsatzRS_FFMPEG__PATH", "ErsatzRS_FFPROBE__PATH",
                     "ERSATZRS_FFMPEG__PATH", "ERSATZRS_FFPROBE__PATH"):
            env.pop(name, None)
        result = subprocess.run(["bash", "scripts/e2e/playwright-e2e.sh", "--project=chromium"],
                                cwd=repo, env=env, capture_output=True, text=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        recorded = json.loads(proof.read_text())
        self.assertEqual(recorded["manifest"], str(repo / "crates/ersatzrs-web"))
        self.assertNotEqual(recorded["site"], str(root / "site"))
        artifacts.verify(root, SHA, "web")
        # Corruption must stop before starting another host or invoking tools.
        proof.unlink()
        (root / "site/bundle.css").write_text("corrupt")
        refused = subprocess.run(["bash", "scripts/e2e/playwright-e2e.sh"], cwd=repo,
                                 env=env, capture_output=True, text=True, timeout=15)
        self.assertNotEqual(refused.returncode, 0)
        self.assertFalse(proof.exists())

    def test_unsafe_or_duplicate_tar_entries_never_escape_destination(self):
        for kind in ("parent", "symlink", "duplicate"):
            archive = self.base / "unsafe.tar.gz"
            with tarfile.open(archive, "w:gz") as handle:
                entry = tarfile.TarInfo("../escape" if kind == "parent" else "entry")
                if kind == "symlink":
                    entry.type = tarfile.SYMTYPE
                    entry.linkname = "../escape"
                    handle.addfile(entry)
                else:
                    entry.size = 1
                    handle.addfile(entry, io.BytesIO(b"x"))
                    if kind == "duplicate":
                        entry.name = "./entry"
                        handle.addfile(entry, io.BytesIO(b"y"))
            output = self.base / "unsafe-output"
            with self.assertRaises(ValueError):
                artifacts.restore(archive, output, SHA, None, "rust")
            self.assertFalse(output.exists())
            self.assertFalse((self.base / "escape").exists())

    def test_local_cache_both_products_fetch_restore_and_verify(self):
        cache = self.base / "cache"
        for kind in ("rust", "web"):
            with self.subTest(kind=kind):
                root, archive = self.fixture(kind)
                expected = hashlib.sha256(archive.read_bytes()).hexdigest()
                key = f"run100-1-{kind}"
                self.assertEqual(artifacts.publish_local(archive, SHA, kind, key, cache), expected)
                fetched = self.base / f"fetched-{kind}.tar.gz"
                self.assertTrue(artifacts.fetch_local(fetched, expected, key, cache))
                self.assertEqual(fetched.read_bytes(), archive.read_bytes())
                output = self.base / f"cached-{kind}"
                env = self.base / f"cached-{kind}.env"
                artifacts.restore(fetched, output, SHA, env, kind)
                artifacts.verify(output, SHA, kind)
                self.assertEqual((output / "bin/xtask").read_bytes(), (root / "bin/xtask").read_bytes())
                values = dict(line.split("=", 1) for line in env.read_text().splitlines())
                self.assertEqual("CI_NEXTEST" in values, kind == "rust")
                self.assertEqual("ERSATZRS_E2E_PREBUILT_DIR" in values, kind == "web")
        self.assertEqual({path.name for path in cache.iterdir()}, {"run100-1"})

    def test_local_cache_miss_preserves_download_fallback_and_destination(self):
        destination = self.base / "download.tar.gz"
        destination.write_bytes(b"existing download; preserve on miss")
        self.assertFalse(artifacts.fetch_local(destination, "c" * 64, "missing-rust", self.base / "cache"))
        self.assertEqual(destination.read_bytes(), b"existing download; preserve on miss")

    def test_local_cache_cli_emits_explicit_hit_or_miss_for_fallback(self):
        _, archive = self.fixture()
        cache = self.base / "cache"
        output = self.base / "step-output"

        def invoke(mode, path, key, expected=None):
            arguments = ["ci-build-artifacts.py", mode, "--archive", str(path),
                         "--sha", SHA, "--kind", "rust", "--cache-key", key,
                         "--output-file", str(output)]
            if expected:
                arguments.extend(["--expected-digest", expected])
            printed = io.StringIO()
            with patch("sys.argv", arguments), patch.dict(os.environ, CI_LOCAL_ARTIFACT_CACHE=str(cache)), redirect_stdout(printed):
                artifacts.main()
            return printed.getvalue()

        expected = hashlib.sha256(archive.read_bytes()).hexdigest()
        self.assertEqual(invoke("publish-local", archive, "run100-rust"), f"digest={expected}\n")
        fetched = self.base / "download.tar.gz"
        self.assertEqual(invoke("fetch-local", fetched, "run100-rust", expected), "hit=true\n")
        self.assertEqual(fetched.read_bytes(), archive.read_bytes())
        missing = self.base / "missing-download.tar.gz"
        self.assertEqual(invoke("fetch-local", missing, "missing-rust", expected), "hit=false\n")
        self.assertFalse(missing.exists())
        self.assertEqual(output.read_text().splitlines(), [f"digest={expected}", "hit=true", "hit=false"])

    def test_local_cache_wrong_hash_key_and_corruption_preserve_destination(self):
        _, archive = self.fixture()
        cache = self.base / "cache"
        expected = artifacts.publish_local(archive, SHA, "rust", "run100-rust", cache)
        destination = self.base / "download.tar.gz"
        destination.write_bytes(b"keep")
        with self.assertRaises(ValueError):
            artifacts.fetch_local(destination, "0" * 64, "run100-rust", cache)
        self.assertFalse(artifacts.fetch_local(destination, expected, "other-rust", cache))
        entry = cache / "run100/rust.tar.gz"
        entry.write_bytes(b"corrupt cached archive")
        with self.assertRaises(ValueError):
            artifacts.fetch_local(destination, expected, "run100-rust", cache)
        self.assertEqual(destination.read_bytes(), b"keep")

    def test_local_cache_cannot_bypass_requested_source_validation(self):
        _, archive = self.fixture()
        cache = self.base / "cache"
        expected = artifacts.publish_local(archive, SHA, "rust", "run100-rust", cache)
        fetched = self.base / "fetched.tar.gz"
        self.assertTrue(artifacts.fetch_local(fetched, expected, "run100-rust", cache))
        output, env = self.base / "refused-source", self.base / "refused-source.env"
        with self.assertRaisesRegex(ValueError, "schema or source SHA"):
            artifacts.restore(fetched, output, "b" * 40, env, "rust")
        self.assertFalse(output.exists())
        self.assertFalse(env.exists())

    def test_local_cache_rejects_unsafe_keys_and_invalid_digests(self):
        _, archive = self.fixture()
        cache = self.base / "cache"
        for key in ("../escape-rust", "/escape-rust", "group/path-rust", "-group-rust",
                    "a" * 200 + "-rust", "gr\u00f6up-rust", "group-other"):
            with self.subTest(key=key), self.assertRaises(ValueError):
                artifacts.publish_local(archive, SHA, "rust", key, cache)
            with self.subTest(key=key), self.assertRaises(ValueError):
                artifacts.fetch_local(self.base / "download", "c" * 64, key, cache)
        for bad in ("", "z" * 64, "a" * 63, "A" * 64):
            with self.subTest(digest=bad), self.assertRaises(ValueError):
                artifacts.fetch_local(self.base / "download", bad, "group-rust", cache)
        with self.assertRaises(ValueError):
            artifacts.publish_local(archive, SHA, "web", "group-rust", cache)
        with self.assertRaises(ValueError):
            artifacts.publish_local(archive, "not-a-source-sha", "rust", "group-rust", cache)
        self.assertFalse((self.base / "escape").exists())

    def test_local_cache_reuses_identical_immutable_entry_and_refuses_different_bytes(self):
        _, archive = self.fixture()
        cache = self.base / "cache"
        expected = artifacts.publish_local(archive, SHA, "rust", "run100-rust", cache)
        entry = cache / "run100/rust.tar.gz"
        original, modified = entry.read_bytes(), entry.stat().st_mtime_ns
        self.assertEqual(artifacts.publish_local(archive, SHA, "rust", "run100-rust", cache), expected)
        self.assertEqual(entry.stat().st_mtime_ns, modified)
        archive.write_bytes(b"different producer bytes")
        with self.assertRaises(ValueError):
            artifacts.publish_local(archive, SHA, "rust", "run100-rust", cache)
        self.assertEqual(entry.read_bytes(), original)

    def test_local_cache_symlink_entries_groups_and_roots_are_refused(self):
        _, archive = self.fixture()
        expected = hashlib.sha256(archive.read_bytes()).hexdigest()
        for part in ("entry", "group", "root"):
            with self.subTest(part=part):
                cache = self.base / f"cache-{part}"
                artifacts.publish_local(archive, SHA, "rust", "run100-rust", cache)
                selected = {"entry": cache / "run100/rust.tar.gz", "group": cache / "run100", "root": cache}[part]
                outside = self.base / f"outside-{part}"
                selected.rename(outside)
                selected.symlink_to(outside, target_is_directory=part != "entry")
                destination = self.base / f"download-{part}"
                destination.write_bytes(b"keep")
                with self.assertRaises(ValueError):
                    artifacts.fetch_local(destination, expected, "run100-rust", cache)
                with self.assertRaises(ValueError):
                    artifacts.publish_local(archive, SHA, "rust", "run100-rust", cache)
                self.assertEqual(destination.read_bytes(), b"keep")
        cache = self.base / "cache-destination"
        artifacts.publish_local(archive, SHA, "rust", "run100-rust", cache)
        target = self.base / "destination-target"
        target.write_bytes(b"keep")
        destination = self.base / "destination-symlink"
        destination.symlink_to(target)
        with self.assertRaises(ValueError):
            artifacts.fetch_local(destination, expected, "run100-rust", cache)
        self.assertEqual(target.read_bytes(), b"keep")

    def test_local_cache_interrupted_copy_never_publishes_partial_bytes(self):
        _, archive = self.fixture()
        cache = self.base / "cache"
        expected = hashlib.sha256(archive.read_bytes()).hexdigest()

        def interrupt(_source, destination, *args, **kwargs):
            Path(destination).write_bytes(b"partial")
            if Path(destination).parent == cache / "run100":
                self.assertFalse((cache / "run100/rust.tar.gz").exists())
            else:
                self.assertEqual((self.base / "download.tar.gz").read_bytes(), b"keep")
            raise OSError("synthetic interrupted local cache copy")

        with patch.object(artifacts.shutil, "copyfile", side_effect=interrupt):
            self.assertEqual(artifacts.publish_local(archive, SHA, "rust", "run100-rust", cache), expected)
        self.assertFalse((cache / "run100/rust.tar.gz").exists())
        files = {path.relative_to(cache).as_posix(): path.read_bytes()
                 for path in cache.rglob("*") if path.is_file()}
        self.assertEqual(files, {f"run100/{artifacts.LOCAL_GROUP_MARKER}": artifacts.LOCAL_GROUP_OWNER})
        self.assertFalse(artifacts.fetch_local(self.base / "miss", expected, "run100-rust", cache))
        artifacts.publish_local(archive, SHA, "rust", "run100-rust", cache)
        destination = self.base / "download.tar.gz"
        destination.write_bytes(b"keep")
        before = set(self.base.iterdir())
        with patch.object(artifacts.shutil, "copyfile", side_effect=interrupt):
            self.assertFalse(artifacts.fetch_local(destination, expected, "run100-rust", cache))
        self.assertEqual(destination.read_bytes(), b"keep")
        self.assertEqual(set(self.base.iterdir()), before, "interrupted fetch must remove its temporary file")

    def test_local_cache_retention_keeps_four_producer_groups_and_current_products(self):
        _, rust = self.fixture("rust")
        _, web = self.fixture("web")
        cache = self.base / "cache"
        first = None
        for index in range(5):
            expected = artifacts.publish_local(rust, SHA, "rust", f"run{index}-rust", cache)
            if first is None:
                first = expected
            os.utime(cache / f"run{index}", (1000 + index, 1000 + index))
        web_digest = artifacts.publish_local(web, SHA, "web", "run4-web", cache)
        self.assertEqual(len(list(cache.iterdir())), 4)
        self.assertTrue((cache / "run4/rust.tar.gz").is_file())
        self.assertTrue(artifacts.fetch_local(self.base / "current-web", web_digest, "run4-web", cache))
        destination = self.base / "old-download"
        destination.write_bytes(b"keep")
        self.assertFalse(artifacts.fetch_local(destination, first, "run0-rust", cache))
        self.assertEqual(destination.read_bytes(), b"keep")

    def test_local_cache_retention_and_collision_preserve_foreign_folders(self):
        _, archive = self.fixture()
        cache = self.base / "shared-cache"
        cache.mkdir()
        for name in ("foreign", "foreign-marked", "occupied"):
            group = cache / name
            group.mkdir()
            (group / "keep").write_bytes(f"unrelated {name}".encode())
            if name == "foreign-marked":
                (group / artifacts.LOCAL_GROUP_MARKER).write_bytes(b"another owner's marker\n")
            if name == "occupied":
                # Even byte-identical content does not grant ownership of a
                # pre-existing nonempty directory to this helper.
                (group / "rust.tar.gz").write_bytes(archive.read_bytes())
            os.utime(group, (1, 1))
        before = {path.relative_to(cache): path.read_bytes()
                  for path in cache.rglob("*") if path.is_file()}
        for index in range(5):
            artifacts.publish_local(archive, SHA, "rust", f"run{index}-rust", cache)
            os.utime(cache / f"run{index}", (1000 + index, 1000 + index))
        self.assertEqual({path.name for path in cache.iterdir()},
                         {"foreign", "foreign-marked", "occupied", "run1", "run2", "run3", "run4"})
        for relative, content in before.items():
            self.assertEqual((cache / relative).read_bytes(), content)
        occupied_before = {path.name: path.read_bytes() for path in (cache / "occupied").iterdir()}
        with self.assertRaises(ValueError):
            artifacts.publish_local(archive, SHA, "rust", "occupied-rust", cache)
        self.assertEqual({path.name: path.read_bytes() for path in (cache / "occupied").iterdir()}, occupied_before)


class FullWorkspaceCoverage(unittest.TestCase):
    def setUp(self):
        self.metadata = {
            "workspace_members": ["a", "b"],
            "resolve": {"nodes": [{"id": "a", "features": []}, {"id": "b", "features": ["ssr"]}]},
            "packages": [
                {"id": "a", "name": "a", "targets": [
                    {"name": "a", "kind": ["lib"], "test": True},
                    {"name": "a-cli", "kind": ["bin"], "test": True}]},
                {"id": "b", "name": "b", "targets": [
                    {"name": "b", "kind": ["cdylib", "rlib"], "test": True},
                    {"name": "live", "kind": ["test"], "test": True, "required-features": ["ssr"]},
                    {"name": "gpu", "kind": ["test"], "test": True, "required-features": ["gpu"]},
                    {"name": "server", "kind": ["bin"], "test": False}]},
            ],
        }
        self.binaries = {"rust-binaries": {
            "a-lib": {"package-id": "a", "binary-name": "a", "kind": "lib"},
            "a-bin": {"package-id": "a", "binary-name": "a-cli", "kind": "bin"},
            "b-lib": {"package-id": "b", "binary-name": "b", "kind": "lib"},
            "b-test": {"package-id": "b", "binary-name": "live", "kind": "test"},
        }}

    def test_full_selection_includes_libraries_binaries_and_integration_tests(self):
        self.assertEqual(artifacts.verify_workspace_test_coverage(
            self.metadata, self.metadata, self.binaries), 4)

    def test_subset_cannot_claim_full_coverage(self):
        for missing in self.binaries["rust-binaries"]:
            with self.subTest(missing=missing):
                partial = deepcopy(self.binaries)
                del partial["rust-binaries"][missing]
                with self.assertRaisesRegex(ValueError, "omits workspace test targets"):
                    artifacts.verify_workspace_test_coverage(self.metadata, self.metadata, partial)

    def test_changed_membership_and_feature_graph_are_refused(self):
        for field in ("membership", "features"):
            with self.subTest(field=field):
                archived = deepcopy(self.metadata)
                if field == "membership":
                    archived["workspace_members"].pop()
                else:
                    archived["resolve"]["nodes"][1]["features"] = []
                with self.assertRaisesRegex(ValueError, "different workspace"):
                    artifacts.verify_workspace_test_coverage(self.metadata, archived, self.binaries)

    def test_binary_kind_does_not_substitute_for_a_missing_target(self):
        changed = deepcopy(self.binaries)
        changed["rust-binaries"]["b-test"]["kind"] = "bin"
        with self.assertRaisesRegex(ValueError, "omits workspace"):
            artifacts.verify_workspace_test_coverage(self.metadata, self.metadata, changed)

    def test_enabled_required_feature_needs_its_actual_test_binary(self):
        enabled = deepcopy(self.metadata)
        enabled["resolve"]["nodes"][1]["features"].append("gpu")
        with self.assertRaisesRegex(ValueError, "b::test/gpu"):
            artifacts.verify_workspace_test_coverage(enabled, enabled, self.binaries)

    def test_nextest_catalog_does_not_enable_optional_test_targets(self):
        catalog = deepcopy(self.metadata)
        catalog["resolve"]["nodes"][1]["features"].append("gpu")
        self.assertEqual(artifacts.verify_workspace_test_coverage(
            self.metadata, catalog, self.binaries, catalog), 4)
        altered = deepcopy(catalog)
        altered["resolve"]["nodes"][0]["features"].append("unexpected")
        with self.assertRaisesRegex(ValueError, "different workspace feature graph"):
            artifacts.verify_workspace_test_coverage(self.metadata, altered, self.binaries, catalog)


class RequiredPrProof(unittest.TestCase):
    def setUp(self):
        self.workflow = (Path(__file__).resolve().parents[1] / '.github/workflows/ci.yml').read_text()
        self.helper = 'def restore():\n    return True\n'
        self.run = dict(id=123, status='completed', conclusion='success', display_title='CI',
                        path='.github/workflows/ci.yml', event='workflow_dispatch',
                        head_sha=SHA, head_repository={'full_name': 'fixture/repo'})
        self.artifact = dict(id=456, name='ci-full-' + 'c' * 40, expired=False,
                             workflow_run={'id':123})

    def plan(self, **changes):
        options = dict(run=self.run, artifact=self.artifact, repository='fixture/repo',
                       producer=SHA, tree='c' * 40, execution='b' * 40,
                       changes=['.github/workflows/ci.yml'], old_helper=self.helper,
                       new_helper=self.helper, old_workflow=self.workflow, new_workflow=self.workflow)
        options.update(changes)
        return artifacts.resume_pr_plan(**options)

    def test_candidate_requires_the_qualified_source_tree_marker(self):
        with self.assertRaises(ValueError):
            self.plan(candidate=True)
        marker = dict(self.artifact, name="ci-next-qualified-" + "c" * 40)
        self.assertEqual(self.plan(candidate=True, artifact=marker)["run_id"], self.run["id"])

    def test_full_manual_proof_is_bound_to_source_tree_and_execution(self):
        self.assertEqual(self.plan(), dict(run_id=123, source_sha=SHA, execution_sha='b' * 40,
                                          source_tree='c' * 40, artifact_id=456))
        for event in ['push', 'schedule']:
            self.assertEqual(self.plan(run=dict(self.run, event=event))['run_id'], 123)

    def test_failed_partial_foreign_live_or_different_source_runs_cannot_qualify(self):
        for field, value in [('conclusion','failure'), ('status','in_progress'),
                             ('display_title','CI (Next engine only)'), ('event','pull_request'),
                             ('head_sha','d' * 40), ('head_repository',{'full_name':'other/repo'}),
                             ('path','.github/workflows/release.yml'), ('id',True)]:
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.plan(run=dict(self.run, **{field:value}))

    def test_marker_must_be_full_current_nonexpired_and_owned_by_the_run(self):
        for field, value in [('name','ci-tree-' + 'c' * 40), ('name','ci-full-' + 'd' * 40),
                             ('expired',True), ('expired',None), ('id',0),
                             ('workflow_run',{'id':999})]:
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                self.plan(artifact=dict(self.artifact, **{field:value}))

    def test_compiled_runtime_browser_and_selector_changes_keep_the_full_gate(self):
        for path in ['crates/ersatzrs-web/src/main.rs', 'Cargo.lock', 'CHANGELOG.md',
                     'scripts/release/next-packages.json', 'tests/e2e/ffmpeg-profiles.spec.ts',
                     'tests/e2e/local-library-scan-lifecycle.spec.ts', 'scripts/ci-teletext-selection.py']:
            with self.subTest(path=path), self.assertRaises(ValueError):
                self.plan(changes=[path])

    def test_every_consumer_and_aggregate_definition_and_global_setting_is_bound(self):
        for before, after in [('Next components, real-engine decoding and HTTP EOF','different checks'),
                              ('Require every gate job to pass','different aggregate'),
                              ('  next_engine:\n','  omitted_engine:\n'),
                              ('concurrency:\n','concurrency:\n  changed: true\n')]:
            self.assertIn(before, self.workflow)
            with self.subTest(before=before), self.assertRaises(ValueError):
                self.plan(new_workflow=self.workflow.replace(before, after, 1))
        with self.assertRaisesRegex(ValueError, 'consumer implementation'):
            self.plan(new_helper=self.helper.replace('True','False'))

    def test_only_qualification_and_status_changes_can_bridge_the_complete_proof(self):
        proof = self.plan(new_helper=self.helper + '\ndef resume_additional_policy():\n    return False\n',
                          new_workflow=self.workflow.replace('  preflight:\n',
                              '  preflight:\n    # qualified preflight-only change\n', 1),
                          changes=['.github/workflows/ci.yml', 'scripts/ci-build-artifacts.py',
                                   'scripts/ci-build-artifacts_test.py', 'BUILD.md',
                                   'docs/progress/milestones.toml'])
        self.assertEqual(proof['run_id'], 123)

    def test_eligible_pr_preflight_validates_policy_before_publishing_skip(self):
        self.assertIn('steps.pr_proof.outputs.lane ||', self.workflow)
        self.assertIn('steps.pr_proof.outputs.skip ||', self.workflow)
        proof = self.workflow.split('      - id: pr_proof\n',1)[1].split('      - id: select\n',1)[0]
        self.assertIn("steps.duplicate.outputs.lane == 'pr'", proof)
        self.assertLess(proof.index('ci-build-artifacts_test.py'), proof.index('resume_pr_checks'))
        self.assertLess(proof.index('if proof:'), proof.index("print('skip=true')"))
        self.assertIn("steps.pr_proof.outputs.skip != 'true'", self.workflow)
        self.assertIn('fetch-depth: 3', self.workflow)

    def test_missing_optional_api_access_keeps_ordinary_pr_checks(self):
        def output(command, **_):
            if command[:3] == ['git', 'rev-parse', 'HEAD']:
                return 'b' * 40 + '\n'
            if command[:2] == ['git', 'show']:
                return SHA + '\n'
            if command[:2] == ['git', 'rev-parse']:
                return 'c' * 40 + '\n'
            raise subprocess.CalledProcessError(1, command)
        with patch.object(artifacts.subprocess, 'check_output', side_effect=output), \
                patch.object(artifacts.subprocess, 'run', return_value=SimpleNamespace(returncode=0)), \
                redirect_stdout(io.StringIO()):
            self.assertIsNone(artifacts.resume_pr_checks('fixture/repo', 'b' * 40, 'b' * 40))

    def test_wrong_or_dirty_pr_checkout_cannot_qualify(self):
        with patch.object(artifacts.subprocess, 'check_output', return_value=SHA + '\n'):
            with self.assertRaisesRegex(ValueError, 'checkout differs'):
                artifacts.resume_pr_checks('fixture/repo', 'b' * 40, 'b' * 40)
        with patch.object(artifacts.subprocess, 'check_output', return_value='b' * 40 + '\n'), \
                patch.object(artifacts.subprocess, 'run', return_value=SimpleNamespace(returncode=1)):
            with self.assertRaisesRegex(ValueError, 'clean tracked checkout'):
                artifacts.resume_pr_checks('fixture/repo', 'b' * 40, 'b' * 40)


class CompletedCheckReuse(unittest.TestCase):
    def setUp(self):
        self.workflow = (Path(__file__).resolve().parents[1] / '.github/workflows/ci.yml').read_text()
        self.helper = 'def restore():\n    return True\n'
        self.run = dict(id=123, status='completed', conclusion='failure',
                        path='.github/workflows/ci.yml', event='workflow_dispatch',
                        head_sha=SHA, head_repository={'full_name': 'fixture/repo'})
        names = ['Preflight', 'Format', 'Documentation links', 'Clippy', 'Commit lint',
                 'Cargo deny', 'Test', 'Next engine', 'Teletext 1.5', 'CI ok',
                 'Verify reused CI artifacts']
        names += [f'Playwright E2E ({suite}, {project})' for suite in ('general', '1.5')
                  for project in ('chromium', 'firefox')]
        self.jobs = {'total_count': len(names), 'jobs': [
            dict(id=1000 + index, run_id=123, name=name, status='completed',
                 conclusion='failure' if name in ('Documentation links', 'Next engine',
                                                   'Teletext 1.5', 'CI ok') else 'success')
            for index, name in enumerate(names)]}
        references, records = {}, []
        for kind in ('rust', 'web'):
            references[kind] = dict(source_sha='d' * 40, cache_key=f'producer-{kind}', sha256='e' * 64,
                                    toolchain='rustc fixture', build_flags={k: '' for k in artifacts.BUILD_FLAG_KEYS})
            records.append(json.dumps({f'{kind}_cache_key': f'producer-{kind}', f'{kind}_digest': 'e' * 64,
                                       f'{kind}_source_sha': 'd' * 40, f'{kind}_equivalent_execution_sha': SHA}))
        self.references, self.producer_log = json.dumps(references), '\n'.join(records)

    def plan(self, **changes):
        options = dict(run=self.run, jobs=self.jobs, repository='fixture/repo', sha='b' * 40,
                       old_workflow=self.workflow, new_workflow=self.workflow,
                       old_helper=self.helper, new_helper=self.helper,
                       changes=['scripts/ci-build-artifacts_test.py'],
                       references=self.references, producer_log=self.producer_log)
        options.update(changes)
        return artifacts.resume_plan(**options)

    def test_ordinary_resume_accepts_only_skipped_candidate_packages(self):
        candidate = dict(id=9999, run_id=123, name="Qualify Next candidate / Candidate linux-x64",
                         status="completed", conclusion="skipped")
        self.jobs["jobs"].append(candidate)
        self.jobs["total_count"] += 1
        for nested in ("Candidate linux-x64", "Audit worker lockfile", "audit"):
            candidate.update(name=f"Qualify Next candidate / {nested}", conclusion="skipped")
            self.plan()
            candidate["conclusion"] = "success"
            with self.assertRaisesRegex(ValueError, "ordinary full CI job inventory"):
                self.plan()

    def test_only_actual_successes_are_reused_and_failed_checks_remain_required(self):
        proof = self.plan()
        self.assertEqual(set(proof['jobs']), {'clippy', 'test', 'hydration'})
        self.assertEqual(proof['source_sha'], SHA)
        self.assertEqual(proof['execution_sha'], 'b' * 40)
        self.assertEqual(proof['browser_pending'], [])
        self.assertEqual(len(proof['jobs']['hydration']), 4)

    def ordinary_publisher(self):
        run = dict(self.run, repository={'id': 456}, run_attempt=1)
        jobs = deepcopy(self.jobs)
        producer = next(row for row in jobs['jobs'] if row['name'] == 'Verify reused CI artifacts')
        producer.update(name='Build CI artifacts', labels=['self-hosted', 'Linux', 'X64'],
                        steps=[])
        references = json.loads(self.references)
        logs = []
        for kind, label in (('rust', 'Rust'), ('web', 'web')):
            key = f'456-{SHA}-123-1-{kind}'
            references[kind].update(source_sha=SHA, cache_key=key)
            producer['steps'].append(dict(name=f'Publish local {label} artifact',
                                          status='completed', conclusion='success'))
            logs.extend([f'##[group]Run python3 scripts/ci-build-artifacts.py publish-local --kind {kind} '
                         f'--archive ci-artifacts/{kind}.tar.gz \\',
                         f'  CI_ARTIFACT_KEY: {key}', '##[endgroup]', 'digest=' + 'e' * 64])
        return run, jobs, producer, references, '\n'.join(logs)

    def test_ordinary_self_hosted_full_build_can_prove_unchanged_checks(self):
        run, jobs, _, references, log = self.ordinary_publisher()
        proof = self.plan(run=run, jobs=jobs, references=json.dumps(references), producer_log=log)
        self.assertEqual(set(proof['jobs']), {'clippy', 'test', 'hydration'})

    def ready_pr(self):
        run, jobs, _, references, log = self.ordinary_publisher()
        run.update(event="pull_request", conclusion="success", head_sha="f" * 40)
        jobs["jobs"] = [row for row in jobs["jobs"] if not row["name"].endswith("firefox)")]
        jobs["total_count"] = len(jobs["jobs"])
        for row in jobs["jobs"]:
            row.update(conclusion="success", labels=["self-hosted", "Linux", "X64"], run_attempt=1)
        logs = {
            "Test": "  NEXTEST_FILTER: all()",
            "Next engine": "  NEXT_CASE_SET: all",
            "Playwright E2E (general, chromium)": (
                "  PR_GENERAL_FILTER: channels.spec.ts$\n"
                "  COMBINED_CANDIDATE: false\n  BROWSER_ONLY: none"
            ),
            "Playwright E2E (1.5, chromium)": (
                "  PR_TELETEXT_FILTER: \n  COMBINED_CANDIDATE: false\n  BROWSER_ONLY: none"
            ),
        }
        return dict(run=run, jobs=jobs, references=json.dumps(references), producer_log=log,
                    pr_source=SHA, job_logs=logs, changes=[])

    def test_same_tree_pr_reuses_only_actual_full_scope_jobs(self):
        proof = self.plan(**self.ready_pr())
        self.assertEqual(proof["source_sha"], SHA)
        self.assertEqual(set(proof["jobs"]), {"clippy", "test", "next_engine", "teletext"})
        pending = {(row["suite"], row["project"]) for row in proof["browser_pending"]}
        self.assertEqual(pending, {("general", "chromium"), ("general", "firefox"), ("1.5", "firefox")})
        self.assertEqual(len(proof["browser_passed"]), 1)

    def test_pr_smoke_leaves_all_full_browser_suites_pending(self):
        evidence = self.ready_pr()
        jobs = evidence["jobs"]
        jobs["jobs"] = [row for row in jobs["jobs"] if row["name"] != "Playwright E2E (1.5, chromium)"]
        row = next(row for row in jobs["jobs"] if row["name"] == "Playwright E2E (general, chromium)")
        row["name"] = "Playwright E2E (smoke, chromium)"
        jobs["total_count"] = len(jobs["jobs"])
        proof = self.plan(**evidence)
        self.assertEqual(proof["browser_passed"], [])
        self.assertEqual(len(proof["browser_pending"]), 4)
        self.assertNotIn("hydration", proof["jobs"])

    def release_pr(self):
        # PR #334 ran only the Chromium smoke suite and skipped the matrix.
        evidence = self.ready_pr()
        jobs = evidence["jobs"]
        rows = jobs["jobs"]
        rows[:] = [row for row in rows if row["name"] != "Playwright E2E (1.5, chromium)"]
        for row in rows:
            if row["name"] == "Playwright E2E (general, chromium)":
                row["name"] = "Playwright E2E (smoke, chromium)"
            if row["name"] == "Teletext 1.5":
                row.update(name="Teletext ${{ matrix.level }}", conclusion="skipped")
        rows.append(dict(id=9999, run_id=123, run_attempt=1, name="Qualify Next candidate",
                         status="completed", conclusion="skipped"))
        jobs["total_count"] = len(rows)
        return evidence

    def test_pr_334_skipped_matrix_is_inventory_only(self):
        proof = self.plan(**self.release_pr())
        self.assertEqual(set(proof["jobs"]), {"clippy", "test", "next_engine"})
        self.assertEqual(proof["browser_passed"], [])
        self.assertEqual(len(proof["browser_pending"]), 4)

    def test_skipped_matrix_exception_is_exact_and_pr_only(self):
        for change in (dict(conclusion="success"), dict(conclusion="failure"),
                       dict(name="Teletext unknown"), dict(run_attempt=2), dict(status="queued")):
            evidence = self.release_pr()
            row = next(r for r in evidence["jobs"]["jobs"] if r["name"].startswith("Teletext"))
            row.update(change)
            with self.subTest(change=change), self.assertRaisesRegex(ValueError, "job inventory"):
                self.plan(**evidence)
        row = next(r for r in self.jobs["jobs"] if r["name"] == "Teletext 1.5")
        row.update(name="Teletext ${{ matrix.level }}", conclusion="skipped")
        with self.assertRaisesRegex(ValueError, "job inventory"):
            self.plan()

    def select_release(self, evidence, *, changed=(), cache_error=False):
        head, execution = "f" * 40, "b" * 40
        rows = evidence["jobs"]["jobs"]

        def api(repo, path, *, log=False):
            self.assertEqual(repo, "fixture/repo")
            if path.startswith("workflows/ci.yml/runs?"):
                self.assertIn(f"head_sha={head}", path)
                return {"workflow_runs": [evidence["run"]]}
            if path.startswith("runs/123/jobs?"):
                return evidence["jobs"]
            self.assertTrue(log)
            row, = [r for r in rows if path == f"jobs/{r['id']}/logs"]
            if row["name"] == "Build CI artifacts":
                return evidence["producer_log"]
            return evidence["job_logs"].get(row["name"], "")

        def command(args, **_):
            if args == ["rustc", "--version"]:
                return "rustc fixture\n"
            if args == ["git", "show", "-s", "--format=%P", execution]:
                return f"{'d' * 40} {head}\n"
            if args == ["git", "rev-parse", "HEAD"]:
                return execution
            if args == ["git", "cat-file", "commit", SHA]:
                return f"tree {'c' * 40}\nparent {'d' * 40}\nparent {head}\n\nMerge"
            if args[:2] == ["git", "show"]:
                return self.workflow if args[2].endswith("ci.yml") else self.helper
            self.fail(f"unexpected command {args!r}")

        checked = []
        def verify(path, sha, kind, reference, cache, full_workspace):
            self.assertEqual((sha, full_workspace), (execution, kind == "rust"))
            self.assertEqual(reference["source_sha"], SHA)
            self.assertEqual(reference["cache_key"], f"456-{SHA}-123-1-{kind}")
            self.assertEqual(reference["sha256"], "e" * 64)
            self.assertEqual(reference["build_flags"]["CARGO_PROFILE_TEST_DEBUG"], "0")
            checked.append(kind)
            if cache_error and kind == "rust":
                raise ValueError("partial Rust workspace")

        with (patch.object(artifacts, "resume_api", side_effect=api),
              patch.object(artifacts.subprocess, "check_output", side_effect=command),
              patch.object(artifacts.subprocess, "run", return_value=SimpleNamespace(returncode=0)),
              patch.object(artifacts, "verify_source_equivalence", return_value=list(changed)),
              patch.object(artifacts, "resume_browser_inventory", return_value={}),
              patch.object(artifacts, "reuse_local", side_effect=verify)):
            return artifacts.resume_release("fixture/repo", execution, Path("cache")), checked

    def test_release_discovers_pr_334_and_verifies_both_products_before_skips(self):
        (proof, references), checked = self.select_release(self.release_pr())
        self.assertEqual(checked, ["web", "rust"])
        self.assertEqual(set(json.loads(references)), {"rust", "web"})
        self.assertEqual(proof["run_id"], 123)
        self.assertEqual(set(proof["jobs"]), {"clippy", "test", "next_engine"})
        evidence = self.release_pr()
        evidence["job_logs"]["Test"] = "  NEXTEST_FILTER: package(=ersatzrs-web)"
        (proof, _), _ = self.select_release(evidence)
        self.assertNotIn("test", proof["jobs"])

    def test_release_falls_back_before_any_skip_for_ineligible_pr_or_products(self):
        for fault in (dict(head_sha="1" * 40), dict(head_repository={"full_name": "fork/repo"}),
                      dict(event="push"), dict(conclusion="failure"), dict(status="in_progress")):
            evidence = self.release_pr()
            evidence["run"].update(fault)
            with self.subTest(fault=fault):
                self.assertEqual(self.select_release(evidence), (None, []))
        evidence = self.release_pr()
        self.assertEqual(self.select_release(evidence, changed=["BUILD.md"]), (None, []))
        self.assertEqual(self.select_release(evidence, cache_error=True), (None, ["web", "rust"]))
        evidence["producer_log"] = evidence["producer_log"].replace(SHA, "2" * 40, 1)
        self.assertEqual(self.select_release(evidence), (None, []))

    def test_different_browser_filter_syntax_can_cover_the_same_specs(self):
        evidence = self.ready_pr()
        evidence["browser_specs"] = {"1.5": {"teletext-flow", "teletext-health"}}
        evidence["job_logs"]["Playwright E2E (1.5, chromium)"] = (
            r"  PR_TELETEXT_FILTER: (^|/)(teletext-health|teletext-flow)\.spec\.ts$"
            "\n  COMBINED_CANDIDATE: \n  BROWSER_ONLY: \n"
            '  echo "::notice title=Capacity proofs skipped::"'
        )
        self.assertEqual(len(self.plan(**evidence)["browser_passed"]), 1)
        evidence["browser_specs"]["1.5"].add("teletext-other")
        self.assertEqual(self.plan(**evidence)["browser_passed"], [])

    def test_pr_workflow_binds_the_archive_merge_commit_to_the_run_head(self):
        options = self.ready_pr()
        execution = "b" * 40
        head = options["run"]["head_sha"]

        def git(command, **_):
            match command[1:]:
                case ["rev-parse", "HEAD"]:
                    return execution + "\n"
                case ["cat-file", "commit", source]:
                    self.assertEqual(source, SHA)
                    return f"tree {'c' * 40}\nparent {'d' * 40}\nparent {head}\n\nMerge"
                case ["show", path] if path.endswith("ci.yml"):
                    return self.workflow
                case ["show", path] if path.endswith("ci-build-artifacts.py"):
                    return self.helper
                case _:
                    self.fail(f"Unexpected command {command!r}")

        def check():
            return artifacts.resume_checks(
                options["run"], options["jobs"], "fixture/repo", execution,
                options["references"], options["producer_log"], job_logs=options["job_logs"]
            )

        with (patch.object(artifacts.subprocess, "check_output", side_effect=git),
              patch.object(artifacts.subprocess, "run", return_value=SimpleNamespace(returncode=0)),
              patch.object(artifacts, "verify_source_equivalence", return_value=[]),
              patch.object(artifacts, "resume_browser_inventory", return_value={})):
            self.assertEqual(check()["source_sha"], SHA)
            options["run"]["head_sha"] = "e" * 40
            with self.assertRaisesRegex(ValueError, "tested merge of the PR head"):
                check()

    def test_same_tree_pr_uses_no_ambiguous_or_scoped_results(self):
        evidence = self.ready_pr()
        logs = evidence["job_logs"]
        logs["Test"] = "  NEXTEST_FILTER: package(=ersatzrs-web)"
        logs["Next engine"] = ""
        logs["Playwright E2E (1.5, chromium)"] += "\n##[notice]Capacity proofs skipped"
        clippy = next(row for row in evidence["jobs"]["jobs"] if row["name"] == "Clippy")
        clippy["run_attempt"] = 2
        proof = self.plan(**evidence)
        self.assertEqual(set(proof["jobs"]), {"teletext"})
        self.assertEqual(len(proof["browser_pending"]), 4)
        evidence["changes"] = ["BUILD.md"]
        with self.assertRaisesRegex(ValueError, "unchanged merge tree"):
            self.plan(**evidence)

    def test_ordinary_build_reuse_requires_both_exact_successful_publications(self):
        for fault in ('hosted', 'failed step', 'wrong source', 'wrong key', 'wrong digest', 'missing digest'):
            run, jobs, producer, references, log = self.ordinary_publisher()
            if fault == 'hosted':
                producer['labels'] = ['ubuntu-24.04']
            if fault == 'failed step':
                producer['steps'][0]['conclusion'] = 'failure'
            if fault == 'wrong source':
                references['rust']['source_sha'] = 'd' * 40
            if fault == 'wrong key':
                references['rust']['cache_key'] = f'456-{SHA}-124-1-rust'
            if fault == 'wrong digest':
                references['web']['sha256'] = 'f' * 64
            if fault == 'missing digest':
                log = log.rsplit('\ndigest=', 1)[0]
            with self.subTest(fault=fault), self.assertRaisesRegex(ValueError, 'artifact publish'):
                self.plan(run=run, jobs=jobs, references=json.dumps(references), producer_log=log)

    def test_foreign_live_cancelled_focused_and_wrong_workflow_runs_are_refused(self):
        for field, value in [('head_repository', {'full_name': 'foreign/repo'}),
                             ('status', 'in_progress'), ('conclusion', 'cancelled'),
                             ('event', 'pull_request'), ('path', '.github/workflows/other.yml'),
                             ('head_sha', 'short'), ('id', 0)]:
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.plan(run=dict(self.run, **{field: value}))

    def test_incomplete_duplicate_or_mixed_run_job_inventory_is_refused(self):
        for field in ('missing', 'duplicate', 'count', 'run', 'live', 'id'):
            jobs = deepcopy(self.jobs)
            if field == 'missing': jobs['jobs'].pop()
            if field == 'duplicate': jobs['jobs'].append(jobs['jobs'][0])
            if field == 'count': jobs['total_count'] += 1
            if field == 'run': jobs['jobs'][0]['run_id'] = 999
            if field == 'live': jobs['jobs'][0]['status'] = 'in_progress'
            if field == 'id': jobs['jobs'][0]['id'] = jobs['jobs'][1]['id']
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.plan(jobs=jobs)

    def test_runtime_tests_selectors_and_embedded_release_notes_cannot_drift(self):
        for path in ('Cargo.lock', 'CHANGELOG.md', 'tests/e2e/channels.spec.ts',
                     'scripts/ci-teletext-selection.py', 'crates/ersatzrs-web/src/lib.rs'):
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, 'inputs changed'):
                self.plan(changes=[path])

    def test_artifact_consumer_changes_fail_but_new_resume_functions_are_independent(self):
        with self.assertRaisesRegex(ValueError, 'consumer implementation changed'):
            self.plan(new_helper=self.helper.replace('True', 'False'))
        proof = self.plan(new_helper=self.helper + '\ndef resume_fixture():\n    return False\n')
        self.assertIn('test', proof['jobs'])

    def test_global_environment_changes_fail_closed(self):
        with self.assertRaisesRegex(ValueError, 'global CI execution settings changed'):
            self.plan(new_workflow=self.workflow.replace('  INSTA_WORKSPACE_ROOT:', '  DIFFERENT_ROOT:'))

    def test_other_artifacts_duplicate_records_or_wrong_execution_are_refused(self):
        for log in (self.producer_log.replace('e' * 64, 'f' * 64),
                    self.producer_log.replace(SHA, 'c' * 40), '',
                    self.producer_log + '\n' + self.producer_log):
            with self.subTest(log=log), self.assertRaisesRegex(ValueError, 'artifact provenance differs'):
                self.plan(producer_log=log)

    def test_changed_job_execution_is_rerun_while_unchanged_successes_are_retained(self):
        changed = self.workflow.replace('run: cargo clippy --workspace', 'run: cargo clippy -p changed')
        proof = self.plan(new_workflow=changed)
        self.assertNotIn('clippy', proof['jobs'])
        self.assertIn('test', proof['jobs'])

    def test_only_the_failed_browser_matrix_entry_is_retried(self):
        jobs = deepcopy(self.jobs)
        for row in jobs['jobs']:
            if row['name'] == 'Playwright E2E (general, firefox)': row['conclusion'] = 'failure'
        proof = self.plan(jobs=jobs)
        self.assertNotIn('hydration', proof['jobs'])
        self.assertEqual(len(proof['browser_passed']), 3)
        self.assertEqual(proof['browser_pending'],
                         [{'suite': 'general', 'project': 'firefox', 'port': '18410'}])

    def test_profile_spec_changes_invalidate_both_general_browsers_but_not_level15(self):
        for path in ('tests/e2e/ffmpeg-profiles.spec.ts', 'tests/e2e/local-library-scan-lifecycle.spec.ts'):
            with self.subTest(path=path):
                proof = self.plan(changes=[path])
                self.assertEqual(proof['browser_pending'], [
                    {'suite':'general', 'project':'chromium', 'port':'18409'},
                    {'suite':'general', 'project':'firefox', 'port':'18410'}])
                self.assertEqual(len(proof['browser_passed']), 2)
                self.assertNotIn('hydration', proof['jobs'])
                self.assertIn('test', proof['jobs'])
                self.assertIn('clippy', proof['jobs'])

    @staticmethod
    def browser_log(project, failed=0):
        text = f'Running 3 tests using 1 worker\n[1/3] [{project}] › tests/e2e/ffmpeg-profiles.spec.ts:1:1 › example\n'
        if failed:
            text += f'  1) [{project}] › tests/e2e/ffmpeg-profiles.spec.ts:1:1 › example\n  1 failed\n'
        return text + f'  {3 - failed} passed (1s)\n'

    def test_completed_logs_narrow_replay_to_changed_and_failed_specs(self):
        for row in self.jobs['jobs']:
            if row['name'] == 'Playwright E2E (general, chromium)': row['conclusion'] = 'failure'
        logs = {f'Playwright E2E (general, {project})': self.browser_log(project, project == 'chromium')
                for project in ('chromium', 'firefox')}
        proof = self.plan(changes=['tests/e2e/ffmpeg-profiles.spec.ts'], browser_logs=logs)
        self.assertEqual(proof['general_filter'], r'(?:tests/e2e/ffmpeg\-profiles\.spec\.ts)$')
        self.assertEqual({case['project'] for case in proof['browser_case_proof']}, {'chromium', 'firefox'})
        self.assertEqual(sum(case['failed'] for case in proof['browser_case_proof']), 1)
        self.assertEqual(len(proof['browser_pending']), 2)

    def test_incomplete_wrong_project_or_global_failure_logs_keep_full_browser_scope(self):
        logs = {f'Playwright E2E (general, {project})': self.browser_log(project)
                for project in ('chromium', 'firefox')}
        key = 'Playwright E2E (general, chromium)'
        for log in ('', logs[key].replace('3 passed', '2 passed'),
                    logs[key].replace('[chromium]', '[foreign]'),
                    logs[key].replace('Running 3 tests using', 'Interrupted 3 tests using')):
            with self.subTest(log=log):
                proof = self.plan(changes=['tests/e2e/ffmpeg-profiles.spec.ts'],
                                  browser_logs=dict(logs, **{key:log}))
                self.assertEqual(proof['general_filter'], '')
        for row in self.jobs['jobs']:
            if row['name'] == key: row['conclusion'] = 'failure'
        self.assertEqual(self.plan(browser_logs=logs)['general_filter'], '')

    def test_qualification_allowlist_change_cannot_import_changed_native_inputs(self):
        with self.assertRaisesRegex(ValueError, 'inputs changed'):
            self.plan(changes=['Cargo.lock'], new_helper=self.helper +
                      '\nREUSE_SOURCE_EXCEPTIONS = {"Cargo.lock"}\n')

    def test_browser_runtime_pin_change_invalidates_every_browser_result(self):
        before, body = self.workflow.split('  hydration:\n', 1)
        mutated, count = re.subn(r'ERSATZRS_FFMPEG_RELEASE_TAG: \S+',
                                 'ERSATZRS_FFMPEG_RELEASE_TAG: unqualified', body)
        self.assertEqual(count, 1)
        changed = before + '  hydration:\n' + mutated
        proof = self.plan(new_workflow=changed)
        self.assertEqual(len(proof['browser_pending']), 4)
        self.assertNotIn('hydration', proof['jobs'])
        self.assertIn('test', proof['jobs'])

    def test_dirty_or_wrong_checkout_cannot_export_reuse(self):
        with patch.object(artifacts.subprocess, 'check_output', return_value='c' * 40), \
             self.assertRaisesRegex(ValueError, 'checkout differs'):
            artifacts.resume_checks(self.run, self.jobs, 'fixture/repo', 'b' * 40,
                                    self.references, self.producer_log)
        with patch.object(artifacts.subprocess, 'check_output', return_value='b' * 40), \
             patch.object(artifacts.subprocess, 'run', return_value=SimpleNamespace(returncode=1)), \
             self.assertRaisesRegex(ValueError, 'clean tracked'):
            artifacts.resume_checks(self.run, self.jobs, 'fixture/repo', 'b' * 40,
                                    self.references, self.producer_log)


class Outputs(SimpleNamespace):
    """Job outputs: an output a job did not set reads as '' on GitHub."""

    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        return ""


def preflight(**outputs):
    return SimpleNamespace(preflight=SimpleNamespace(outputs=Outputs(**outputs)))


class WorkflowConcurrency(unittest.TestCase):
    """Evaluate the actual top-level cancellation keys, including reusable callers."""

    def group(self, file="ci", *, workflow="PR checks", event="workflow_dispatch", ref="refs/heads/topic",
              number="", run=1, label="", **inputs):
        source = (Path(__file__).resolve().parents[1] / f".github/workflows/{file}.yml").read_text()
        body = source.split("\nconcurrency:\n", 1)[1].split("\njobs:\n", 1)[0]
        self.assertIn("  cancel-in-progress: true", body.splitlines())
        template = body.split("  group: ", 1)[1].split("\n  cancel-in-progress:", 1)[0]
        if template.startswith(">-"):
            template = " ".join(line.strip() for line in template.splitlines()[1:])
        payload = Outputs(pull_request=Outputs(number=number), action="labeled" if label else "",
                          label=Outputs(name=label))
        github = Outputs(event_name=event, event=payload, workflow=workflow, ref=ref, run_id=run,
                         head_ref="topic" if number else "", ref_name=ref.removeprefix("refs/heads/"))

        def render(match):
            expression = match[1].strip().replace("&&", " and ").replace("||", " or ")
            return str(eval(expression, {"__builtins__": {}}, {
                "inputs": Outputs(**inputs), "github": github, "format": str.format,
            }))

        return re.sub(r"\$\{\{(.*?)\}\}", render, template).casefold()

    def test_pr_number_separates_same_branch_names_and_replaces_superseded_runs(self):
        for file, workflow, label in (("ci", "PR checks", ""), ("heavy-checks", "Heavy checks", "heavy-checks"),
                                       ("ci", "Heavy checks", "heavy-checks")):
            with self.subTest(file=file, workflow=workflow):
                args = dict(file=file, workflow=workflow, event="pull_request", label=label)
                first = self.group(**args, number=12, ref="refs/pull/12/merge")
                self.assertEqual(first, self.group(**args, number=12, ref="refs/pull/12/merge", run=2))
                self.assertNotEqual(first, self.group(**args, number=13, ref="refs/pull/13/merge"))
                self.assertNotEqual(first, self.group(file=file, workflow=workflow))

    def test_full_verification_is_independent_of_other_callers_and_events(self):
        keys = []
        for event in ("schedule", "workflow_dispatch"):
            for file in ("full-verification", "ci"):
                keys.append(self.group(file, workflow="Full verification", event=event))
        keys.extend([self.group("ci-fast", workflow="CI", event="push"),
                     self.group(workflow="CI", event="push", quick_only=True),
                     self.group(event="push"), self.group(), self.group(workflow="Heavy checks", full_lane=True),
                     self.group("heavy-checks"), self.group("heavy-checks", qualify_packages=True)])
        self.assertEqual(len(keys), len(set(keys)), keys)

    def test_manual_recoveries_and_candidate_qualifications_do_not_replace_full_checks(self):
        modes = [{}, dict(test_only=True), dict(audit_only=True), dict(next_engine_only=True),
                 dict(next_engine_only=True, next_case_set="subtitle-nul"),
                 dict(teletext_only="1.5"), dict(teletext_only="1.5-rust"), dict(teletext_only="2.5"),
                 dict(browser_only="both"), dict(browser_only="chromium"),
                 dict(browser_only="both", browser_case_set="general"), dict(qualify_next_candidate=True),
                 dict(release_candidate=True), dict(reuse_artifacts="manifest"),
                 dict(reuse_artifacts="manifest", resume_run="123")]
        keys = [self.group(**mode) for mode in modes]
        self.assertEqual(len(keys), len(set(keys)), keys)
        for mode, key in zip(modes, keys):
            self.assertEqual(key, self.group(**mode, run=2, runner="self-hosted"))
            self.assertNotEqual(key, self.group(**mode, runner="github-hosted"))
            self.assertNotEqual(key, self.group(**mode, ref="refs/heads/another"))


class HeavyChecks(unittest.TestCase):
    """The on-demand heavy run reuses the full lane without becoming `CI ok`."""

    def setUp(self):
        root = Path(__file__).resolve().parents[1] / ".github/workflows"
        self.ci = (root / "ci.yml").read_text()
        self.heavy = (root / "heavy-checks.yml").read_text()

    def test_heavy_run_calls_the_full_lane(self):
        self.assertIn("uses: ./.github/workflows/ci.yml", self.heavy)
        self.assertIn("full_lane: true", self.heavy)
        self.assertIn("secrets: inherit", self.heavy)
        self.assertIn("      full_lane:\n        type: boolean\n        default: false", self.ci)
        duplicate = self.ci.split("      - id: duplicate\n", 1)[1].split("\n      - ", 1)[0]
        self.assertIn("CI_FULL_LANE: ${{ inputs.full_lane }}", duplicate)
        # The full lane is chosen before the pull-request lane can select domains.
        self.assertLess(duplicate.index("process.env.CI_FULL_LANE === 'true'"),
                        duplicate.index("context.eventName === 'pull_request'"))

    def test_labels_cannot_cancel_or_start_unrelated_runs(self):
        self.assertIn("context.payload.label?.name === label", self.heavy)
        self.assertIn("github.event.label.name != 'heavy-checks'", self.heavy)
        self.assertIn("format('label-{0}', github.run_id)", self.heavy)
        # Ordinary PR checks still never trigger on labels.
        self.assertNotRegex(self.ci, r"(?m)^    types:.*\blabeled\b")


class FocusedAuditSelection(unittest.TestCase):
    """Evaluate actual job conditions, including implicit successful-needs gates."""

    def setUp(self):
        self.workflow = (Path(__file__).resolve().parents[1] / ".github/workflows/ci.yml").read_text()
        jobs = self.workflow.split("\njobs:\n", 1)[1]
        parts = re.split(r"^  ([a-z_]+):\n", jobs, flags=re.M)
        self.jobs = dict(zip(parts[1::2], parts[2::2]))

    @staticmethod
    def evaluate(expression, inputs, needs, env=None, github=None):
        expression = expression.removeprefix("${{").removesuffix("}}").strip()
        expression = re.sub(r"!(?!=)", " not ", expression)
        expression = expression.replace("&&", " and ").replace("||", " or ")
        return bool(eval(expression.strip(), {"__builtins__": {}}, {
            "inputs": SimpleNamespace(**inputs), "needs": needs,
            "github": github or SimpleNamespace(event_name="workflow_dispatch"),
            "always": lambda: True, "cancelled": lambda: False, "failure": lambda: False, "true": True, "false": False,
            "env": env or SimpleNamespace(),
        }))

    def scheduled(self, lane="full", selection=None, **selected):
        inputs = dict(release_candidate=False, qualify_next_candidate=False, audit_only=False, test_only=False, next_engine_only=False,
                      teletext_only="none", browser_only="none", browser_case_set="fixtures", reuse_artifacts="", next_case_set="all")
        inputs.update(selected)
        scheduled = set()
        for name, body in self.jobs.items():
            condition = re.search(r"^    if: (.+)$", body, re.M)
            condition = condition[1] if condition else "true"
            dependencies = re.search(r"^    needs: (.+)$", body, re.M)
            dependencies = [x.strip() for x in dependencies[1].strip("[]").split(",")] if dependencies else []
            if "always()" not in condition and any(x not in scheduled for x in dependencies):
                continue
            # A skipped Preflight (focused modes) has empty outputs on GitHub.
            selected_lane = lane if "preflight" in scheduled else ""
            needs = SimpleNamespace(**{
                key: SimpleNamespace(result="success" if key in scheduled else "skipped",
                                     outputs=Outputs(skip="false", lane=selected_lane, tree="",
                                                     **(selection if selected_lane and selection else {})))
                for key in self.jobs
            })
            if self.evaluate(condition, inputs, needs):
                scheduled.add(name)
        return scheduled

    def test_default_manual_run_keeps_every_job(self):
        self.assertEqual(self.scheduled(), set(self.jobs) - {"next_candidate_packages"})

    def test_candidate_packages_are_required_on_selected_full_and_pr_runs(self):
        for lane in ("full", "pr"):
            outputs = {"next_candidate": "true"}
            self.assertEqual(self.scheduled(lane=lane, selection=outputs),
                             set(self.jobs) - ({"hydration"} if lane == "pr" else set()))
            self.assertEqual(self.ci_ok_exit(lane, {}, outputs=outputs), 0)
            self.assertNotEqual(self.ci_ok_exit(lane, {"next_candidate_packages": "skipped"}, outputs=outputs), 0)
        result = self.preflight_diff([{"filename": "scripts/release/next-patches/row305/manifest.json",
                                       "status": "added"}])
        self.assertEqual(json.loads(result.stdout)["output"]["next_candidate"], "true")

    def test_full_reuse_keeps_every_gate_and_requires_complete_scope(self):
        self.assertEqual(self.scheduled(reuse_artifacts='{"rust":{},"web":{}}'), set(self.jobs) - {'next_candidate_packages'})
        provider = self.jobs["build"].split("name: Reuse verified CI artifacts", 1)[1].split("      - uses:", 1)[0]
        self.assertIn("REQUIRE_FULL_WORKSPACE:", provider)
        self.assertIn('"$kind" == \'rust\' && "$REQUIRE_FULL_WORKSPACE" == \'true\'', provider)
        self.assertIn("coverage+=(--require-full-workspace)", provider)
        self.assertIn('"${coverage[@]}"', provider)

    def test_runtime_jobs_match_the_managed_ffmpeg_default(self):
        runtime = (Path(__file__).resolve().parents[1]
                   / "crates/ersatzrs-ffmpeg/src/runtime.rs").read_text()
        default = re.search(r'DEFAULT_MANAGED_FFMPEG_TAG: &str = "([^"]+)"', runtime)
        self.assertIsNotNone(default, "the managed runtime default must be explicit")
        for job in ("test", "next_engine", "teletext", "hydration"):
            with self.subTest(job=job):
                pins = re.findall(r"^      ERSATZRS_FFMPEG_RELEASE_TAG: (\S+)$",
                                  self.jobs[job], re.M)
                self.assertEqual(pins, [default[1]],
                                 "runtime CI must exercise the accepted application default")
                calls = re.findall(r'^          "\$CI_PROVISION_RUNTIME" "\S+" "(\S+)"',
                                   self.jobs[job], re.M)
                # The general suite must only inherit GITHUB_PATH, so mocked
                # acquisition still runs without FFmpeg environment overrides.
                expected = "$runtime_tmp/tools.env" if job == "test" else "$GITHUB_ENV"
                self.assertEqual(calls, [expected])

    def test_browser_health_declares_independently_qualified_runtime(self):
        # Health must be checked against the published payload qualification,
        # not used to derive its own expected capability or executable identity.
        environment = self.jobs["hydration"].split("    steps:\n", 1)[0]
        self.assertRegex(environment,
                         r'(?m)^      ERSATZRS_TELETEXT_E2E_ORIGINAL_PTS: "true"$')
        for binary in ("FFMPEG", "FFPROBE"):
            self.assertRegex(environment,
                             rf'(?m)^      ERSATZRS_TELETEXT_E2E_{binary}_SHA256: [a-f0-9]{{64}}$')
            self.assertIn(f'"$ERSATZRS_TELETEXT_E2E_{binary}_SHA256" "${binary}_PATH"',
                          self.jobs["hydration"])

    def test_required_ci_ok_check_aggregates_every_gate_job(self):
        # `CI ok` is the single required check on main. A gate job missing
        # from its needs could fail without blocking a merge.
        body = self.jobs["ci_ok"]
        self.assertIn("    name: CI ok\n", body)
        needs = re.search(r"^    needs: \[(.+)\]$", body, re.M)[1]
        self.assertEqual({x.strip() for x in needs.split(",")}, set(self.jobs) - {"ci_ok"})
        self.assertRegex(body, r"(?m)^    if: \$\{\{ always\(\) && ")

    def test_pull_requests_always_start_the_workflow(self):
        # A path-filtered pull_request never reports the required check.
        trigger = self.workflow.split("\n  pull_request:\n", 1)[1].split("\n  push:\n", 1)[0]
        self.assertNotRegex(trigger, r"(?m)^    paths(-ignore)?:")

    def preflight_diff(self, files, **overrides):
        """Execute the actual github-script with controlled API responses."""
        code = re.search(r"      - id: duplicate\n.*?          script: \|\n(.*?)^      - uses:",
                         self.jobs["preflight"], re.S | re.M)[1]
        code = "\n".join(line[12:] for line in code.splitlines())
        harness = r"""
        const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
        const expected = { number: 42, draft: false, head: {sha: 'head'}, base: {sha: 'base'},
                           changed_files: input.files.length, ...input.expected };
        const output = {}, written = {};
        let reads = 0;
        const github = {rest: {
          pulls: {listFiles: 'listFiles', get: async () => ({data: {
            ...expected, ...(input.revisions?.[reads++] || {})
          }})}, git: {getCommit: async () => ({data: {tree: {sha: 'merge-tree'}}})}
        }, paginate: async (method, args) => {
          if (method !== 'listFiles' || args.per_page !== 100) throw new Error('Expected paginated PR files');
          return input.files;
        }};
        const core = {setOutput: (key, value) => output[key] = value, info: () => {}, notice: () => {}};
        const context = {eventName: 'pull_request', repo: {owner: 'fixture', repo: 'fixture'},
                         payload: {pull_request: expected}, sha: 'merge-result'};
        const fakeRequire = name => {
          if (name !== 'fs') throw new Error('Unexpected module');
          return {writeFileSync: (path, data) => written[path.split('/').pop()] = data};
        };
        const AsyncFunction = Object.getPrototypeOf(async function(){}).constructor;
        new AsyncFunction('github', 'context', 'core', 'require', 'process', input.code)(
          github, context, core, fakeRequire, {env: {RUNNER_TEMP: '/fixture'}}
        ).then(() => console.log(JSON.stringify({output, written})))
         .catch(error => {console.error(error.message); process.exitCode = 1;});
        """
        return subprocess.run(["node", "-e", harness], input=json.dumps(dict(code=code, files=files, **overrides)),
                              text=True, capture_output=True)

    def test_heavy_pr_owns_the_full_matrix_and_candidate(self):
        files = [{"filename": "scripts/release/next-patches/row305/manifest.json", "status": "modified"}]
        for extra, labels in [([], [{"name": "heavy-checks"}]),
                              ([{"filename": "crates/ersatzrs-hwprobe/src/lib.rs", "status": "modified"}], [])]:
            result = self.preflight_diff(files + extra, expected={"labels": labels})
            self.assertEqual(result.returncode, 0, result.stderr)
            output = json.loads(result.stdout)["output"]
            self.assertEqual((output["lane"], output["next_candidate"]), ("full", "true"))
        heavy = (Path(__file__).resolve().parents[1] / ".github/workflows/heavy-checks.yml").read_text()
        self.assertIn("types: [labeled]", heavy)

    def test_changelog_uses_small_checks_and_preserves_progress_validation(self):
        changelog = {"filename": "CHANGELOG.md", "status": "modified"}
        progress = {"filename": "docs/progress/phase.toml", "status": "modified"}
        for files in ([changelog], [changelog, progress]):
            result = self.preflight_diff(files)
            self.assertEqual(result.returncode, 0, result.stderr)
            data = json.loads(result.stdout)
            self.assertEqual(data["output"]["lane"], "light")
            self.assertEqual(data["output"].get("progress_changed") == "true", progress in files)
            self.assertFalse(data["written"])
        source = {"filename": "crates/ersatzrs-web/src/admin/release_notes.rs", "status": "modified"}
        result = self.preflight_diff([changelog, source])
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["output"]["lane"], "pr")

    def test_complete_diff_preserves_added_and_old_paths_and_runtime_assets(self):
        for path in ("crates/ersatzrs-web/public/channel-icon.png", "nested/runtime.md"):
            result = self.preflight_diff([{"filename": path, "status": "modified"}])
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(json.loads(result.stdout)["output"]["lane"], "pr")
        result = self.preflight_diff([
            {"filename": "docs/moved.md", "previous_filename": "crates/old.rs", "status": "renamed"},
            {"filename": "crates/new.rs", "status": "added"},
        ])
        self.assertEqual(result.returncode, 0, result.stderr)
        data = json.loads(result.stdout)
        self.assertEqual(data["output"], {"lane": "pr", "skip": "false", "tree": "merge-tree"})
        self.assertEqual(set(data["written"]["changed-files.txt"].splitlines()),
                         {"docs/moved.md", "crates/old.rs", "crates/new.rs"})
        self.assertEqual(data["written"]["added-files.txt"], "crates/new.rs")
        result = self.preflight_diff([{"filename": "plans/INDEX.md", "status": "modified"}])
        self.assertEqual(json.loads(result.stdout)["output"]["lane"], "light")

    def test_incomplete_malformed_or_changed_diff_cannot_skip_checks(self):
        normal = [{"filename": "plans/INDEX.md", "status": "modified"}]
        cases = [(normal, {"expected": {"changed_files": 2}}), ([], {}),
                 (normal * 2, {}),
                 ([{"filename": "docs/../production.rs", "status": "modified"}], {}),
                 ([{"filename": "docs/new.md", "status": "renamed"}], {}),
                 ([{"filename": "docs/new.md", "status": "invented"}], {}),
                 ([{"filename": "docs/new\nfile.md", "status": "modified"}], {}),
                 (normal, {"revisions": [{"head": {"sha": "new-head"}}]}),
                 (normal, {"revisions": [{}, {"base": {"sha": "new-base"}}]})]
        for files, options in cases:
            with self.subTest(files=files, options=options):
                self.assertNotEqual(self.preflight_diff(files, **options).returncode, 0)

    def test_actual_selection_outputs_match_gate_and_matrix(self):
        code = re.search(r"          python3 - .*? <<'PY'\n(.*?)^          PY$",
                         self.jobs["preflight"].split("name: Select touched domains", 1)[1], re.S | re.M)[1]
        code = "\n".join(line[10:] for line in code.splitlines())
        root = Path(__file__).resolve().parents[1]
        paths = ("skills/changelog-entry.md", "crates/ersatzrs-web/src/admin/pages/libraries/libraries.module.css",
                 "xtask/src/affected_checks.rs", ".github/workflows/next-candidate-packages.yml",
                 "crates/ersatzrs-web/src/admin/pages/channels/teletext_drafts.rs")
        with tempfile.TemporaryDirectory() as tmp:
            changed, selection = Path(tmp, "changed"), Path(tmp, "selection.json")
            for path in paths:
                changed.write_text(path + "\n")
                result = subprocess.run([sys.executable, str(root / "scripts/ci-domains.py"), "select", str(changed)],
                                        text=True, capture_output=True, check=True)
                selection.write_text(result.stdout)
                candidate = "true" if path == ".github/workflows/next-candidate-packages.yml" else "false"
                result = subprocess.run([sys.executable, "-c", code, str(selection)], text=True, capture_output=True,
                                        env=dict(os.environ, NEXT_CANDIDATE=candidate))
                self.assertEqual(result.returncode, 0, result.stderr)
                outputs = dict(line.split("=", 1) for line in result.stdout.splitlines())
                # The workflow exposes this flag from the preceding Preflight step.
                outputs["next_candidate"] = candidate
                omitted = json.loads(outputs["deselected"])
                self.assertEqual("next_candidate_packages" in omitted, candidate == "false")
                docs_only = "true" if path.startswith("skills/") else "false"
                self.assertEqual("clippy" in omitted, docs_only == "true")
                self.assertEqual(self.ci_ok_exit("pr", {job: "skipped" for job in omitted}, outputs=outputs,
                                                 docs_only=docs_only), 0)
                self.assertEqual(set(json.loads(outputs["required_jobs"])), set(self.jobs) - {"ci_ok", *omitted})
                smoke = path.startswith("crates/ersatzrs-web/src/admin/")
                self.assertEqual(outputs["run_browser"], str(smoke).lower())
                self.assertEqual("hydration" in omitted, not smoke)
                self.assertNotIn("pr_matrix", outputs)
                self.assertEqual(outputs["build_web"], outputs["run_browser"])
            data = json.loads(selection.read_text())
            data["products"]["web"] = False
            selection.write_text(json.dumps(data))
            result = subprocess.run([sys.executable, "-c", code, str(selection)], capture_output=True)
            self.assertNotEqual(result.returncode, 0)

    def test_audit_recovery_runs_only_preflight_format_and_audit(self):
        self.assertEqual(self.scheduled(audit_only=True), {"preflight", "fmt", "deny"})

    def test_existing_focused_modes_keep_their_job_ownership(self):
        self.assertEqual(self.scheduled(test_only=True), {"build", "test"})
        self.assertEqual(self.scheduled(next_engine_only=True), {"build", "next_engine"})
        self.assertEqual(self.scheduled(browser_only="both"), {"build", "hydration"})
        for browser in ("chromium", "firefox", "both"):
            self.assertEqual(self.scheduled(browser_only=browser, browser_case_set="general"), {"build", "hydration"})
            self.assertEqual(self.scheduled(browser_only=browser, browser_case_set="channel-preview"),
                             {"build", "hydration"})
        self.assertEqual(self.scheduled(browser_only="firefox", browser_case_set="teletext-1.5"),
                         {"build", "hydration"})
        for browser in ("chromium", "firefox", "both"):
            self.assertEqual(self.scheduled(browser_only=browser, browser_case_set="teletext-runtime"),
                             {"build", "hydration"})
        for level in ("1.5", "2.5", "all"):
            self.assertEqual(self.scheduled(teletext_only=level), {"build", "teletext", "hydration"})

    def test_rust_level15_recovery_excludes_web_build_and_browsers(self):
        self.assertEqual(self.scheduled(teletext_only="1.5-rust"), {"build", "teletext"})
        inputs = dict(test_only=False, next_engine_only=False, browser_only="none", teletext_only="1.5-rust", reuse_artifacts="")
        unfocused = preflight(lane="")
        for key, expected in (("BUILD_RUST", True), ("BUILD_WEB", False)):
            expression = re.search(rf"^      {key}: (.+)$", self.jobs["build"], re.M)[1]
            self.assertEqual(self.evaluate(expression, inputs, unfocused), expected)
        expression = re.search(r"^        level: (.+)$", self.jobs["teletext"], re.M)[1]
        expression = expression.removeprefix("${{").removesuffix("}}").strip()
        expression = expression.replace("&&", " and ").replace("||", " or ")
        for mode, expected in (("1.5-rust", ["1.5"]), ("1.5", ["1.5"]),
                               ("2.5", ["2.5"]), ("all", ["1.5", "2.5"]), ("none", ["1.5"]),
                               ("", ["1.5"]), (None, ["1.5"])):
            actual = eval(expression, {"__builtins__": {}}, {
                "inputs": SimpleNamespace(teletext_only=mode), "fromJSON": json.loads,
            })
            self.assertEqual(actual, expected)
        self.assertIn('TELETEXT_LEVEL: ${{ matrix.level }}', self.jobs["teletext"])
        self.assertIn('scripts/ci-teletext-selection.py rust "$TELETEXT_LEVEL")', self.jobs["teletext"])
        self.assertIn('scripts/ci-teletext-selection.py rust "$TELETEXT_LEVEL" --next-runtime)', self.jobs["teletext"])
        self.assertIn("format('-teletext-{0}', inputs.teletext_only)", self.workflow)

    def test_experimental_browser_level25_requires_explicit_dispatch(self):
        expression = re.search(r"^      matrix: (.+)$", self.jobs["hydration"], re.M)[1]
        expression = expression.removeprefix("${{").removesuffix("}}").strip()
        expression = expression.replace("&&", " and ").replace("||", " or ")
        for mode, expected in ((None, {"general", "1.5"}), ("", {"general", "1.5"}),
                               ("none", {"general", "1.5"}), ("1.5", {"1.5"}),
                               ("2.5", {"2.5"}), ("all", {"1.5", "2.5"})):
            with self.subTest(teletext_only=mode):
                matrix = self.browser_matrix(expression, teletext_only=mode)
                self.assertEqual({row["suite"] for row in matrix}, expected)
                self.assertEqual(len(matrix), 2 * len(expected))
                self.assertEqual(len({row["port"] for row in matrix}), len(matrix))
                for suite in expected:
                    self.assertEqual({row["project"] for row in matrix if row["suite"] == suite},
                                     {"chromium", "firefox"})

    @staticmethod
    def browser_matrix(expression, lane="full", resume_matrix="", **inputs):
        inputs = dict(dict(teletext_only="none", browser_only="none"), **inputs)
        return eval(expression, {"__builtins__": {}}, {
            "inputs": SimpleNamespace(**inputs), "fromJSON": json.loads,
            "needs": preflight(lane=lane, resume_matrix=resume_matrix),
        })["include"]

    def test_lanes_schedule_only_their_jobs(self):
        everything = set(self.jobs) - {"next_candidate_packages"}
        self.assertEqual(self.scheduled(lane="pr"), everything - {"hydration"})
        self.assertEqual(self.scheduled(lane="light"),
                         everything - {"build", "test", "next_engine", "teletext", "hydration"})
        # A pull request that touches no Teletext, Next or browser domain.
        narrow = dict(run_next="false", run_teletext="false", run_browser="false")
        self.assertEqual(self.scheduled(lane="pr", selection=narrow),
                         everything - {"next_engine", "teletext", "hydration"})
        self.assertEqual(self.scheduled(lane="pr", selection=dict(run_next="false")),
                         everything - {"next_engine", "hydration"})
        # Focused manual modes never see a selection.
        self.assertEqual(self.scheduled(lane="pr", selection=narrow, teletext_only="all"),
                         {"build", "teletext", "hydration"})

    def test_build_flags_follow_pr_consumers_and_full_manual_keeps_every_product(self):
        inputs = dict(test_only=False, next_engine_only=False, browser_only="none",
                      teletext_only="none", reuse_artifacts="")
        cases = [("pr", (False, True, False)), ("pr", (True, False, False)),
                 ("pr", (True, True, False)), ("pr", (True, True, True)),
                 ("full", (True, True, True))]
        for lane, flags in cases:
            outputs = dict(zip(("build_rust", "build_web", "build_smoke"), map(lambda x: str(x).lower(), flags)))
            for key, expected in zip(("BUILD_RUST", "BUILD_WEB", "BUILD_SMOKE"), flags):
                with self.subTest(lane=lane, flags=flags, key=key):
                    expression = re.search(rf"^      {key}: (.+)$", self.jobs["build"], re.M)[1]
                    self.assertEqual(self.evaluate(expression, inputs, preflight(lane=lane, **outputs)), expected)
        selected = dict(run_test="false", run_next="false", run_teletext="false", run_browser="true")
        self.assertEqual(self.scheduled(lane="pr", selection=selected),
                         set(self.jobs) - {"test", "next_engine", "teletext", "next_candidate_packages"})

    def test_artifact_consumers_require_their_executable_capabilities(self):
        for job, capability in (("test", "rust-tests"), ("next_engine", "smoke-server"),
                                ("teletext", "rust-tests"), ("hydration", "matched-web")):
            self.assertIn(f"--require-capability {capability}", self.jobs[job])

    def test_matched_server_covers_the_default_smoke_features(self):
        manifest = tomllib.loads(Path("crates/ersatzrs-web/Cargo.toml").read_text())
        leptos = manifest["package"]["metadata"]["leptos"]
        self.assertFalse(leptos["bin-default-features"])
        self.assertEqual(leptos["bin-features"], manifest["features"]["default"])
        self.assertEqual(leptos["bin-features"], ["ssr"])

    def test_smoke_server_source_and_capability(self):
        build = self.jobs["build"]
        pack = "      - name: Pack Rust tests and required smoke server"
        lock = build.index("git diff --exit-code -- Cargo.lock")
        self.assertLess(build.index("cargo leptos build"), lock)
        self.assertLess(lock, build.index(pack))
        step = build.split(pack, 1)[1].split("run: |\n", 1)[1].split("\n      - name:", 1)[0]
        # Execute the actual selection and copy against a stale test executable.
        stub = """
        cargo() {
          [[ "$*" == "build --locked --bin ersatzrs-web" ]]
          echo native > "$CARGO_TARGET_DIR/debug/ersatzrs-web"
        }
        python3() { echo "$*"; }
        """
        for smoke, web, flags, expected in [
            ("true", "true", "", "matched"),
            ("true", "false", "", "native"),
            ("true", "true", "-C link-arg=-fuse-ld=lld", "native"),
            ("false", "true", "", None),
            ("true", "true", "", "missing"),
        ]:
            with self.subTest(expected=expected, flags=flags), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                stale = root / "debug/ersatzrs-web"
                matched = root / "ci-artifacts/build-web/bin/ersatzrs-web"
                output = root / "ci-artifacts/build-rust/bin/ersatzrs-web-smoke"
                output.parent.mkdir(parents=True)
                for binary, content in ((stale, "stale"), (matched, "matched")):
                    if binary == matched and expected == "missing":
                        continue
                    binary.parent.mkdir(parents=True)
                    binary.write_text(content)
                    binary.chmod(0o755)
                env = dict(os.environ, BUILD_SMOKE=smoke, BUILD_WEB=web, RUSTFLAGS=flags,
                           GITHUB_SHA=SHA, CARGO_TARGET_DIR=tmp)
                result = subprocess.run(["bash", "-euc", stub + step], cwd=tmp, env=env,
                                        capture_output=True, text=True)
                if expected == "missing":
                    self.assertNotEqual(result.returncode, 0)
                    self.assertFalse(output.exists())
                    continue
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(output.read_text().strip() if output.exists() else None, expected)
                self.assertEqual("--capability smoke-server" in result.stdout, bool(expected))
                self.assertIn("--capability rust-tests", result.stdout)

    def test_pr_smoke_and_qualification_browser_matrices(self):
        expression = re.search(r"^      matrix: (.+)$", self.jobs["hydration"], re.M)[1]
        expression = expression.removeprefix("${{").removesuffix("}}").strip()
        expression = expression.replace("&&", " and ").replace("||", " or ")
        self.assertNotIn("pr_matrix", expression)
        self.assertIn("hydration", self.scheduled("pr", selection={"run_browser": "true"}))
        self.assertEqual(self.browser_matrix(expression, lane="pr"),
                         [{"suite": "smoke", "project": "chromium", "port": "18409"}])
        self.assertIn("hydration-lint -p ersatzrs-web", self.jobs["build"])
        full = {(row["suite"], row["project"]) for row in self.browser_matrix(expression)}
        self.assertEqual(full, {(suite, project) for suite in ("general", "1.5")
                                for project in ("chromium", "firefox")})
        # Focused dispatches keep their own matrix whatever the lane.
        self.assertEqual({row["project"] for row in self.browser_matrix(
            expression, browser_only="firefox")}, {"firefox"})

    def test_browser_suites_wait_for_a_passing_test_job(self):
        body = self.jobs["hydration"]
        needs = re.search(r"^    needs: \[(.+)\]$", body, re.M)[1]
        self.assertIn("test", {x.strip() for x in needs.split(",")})
        condition = re.search(r"^    if: (.+)$", body, re.M)[1]
        inputs = dict(test_only=False, next_engine_only=False, teletext_only="none", browser_only="none")
        for test_result, expected in (("success", True), ("skipped", False),
                                      ("failure", False), ("cancelled", False)):
            needs = preflight(lane="full")
            needs.build = SimpleNamespace(result="success")
            needs.test = SimpleNamespace(result=test_result)
            self.assertEqual(self.evaluate(condition, inputs, needs), expected)
        needs = preflight(lane="full", run_test="false")
        needs.build = SimpleNamespace(result="success")
        needs.test = SimpleNamespace(result="skipped")
        self.assertTrue(self.evaluate(condition, inputs, needs))

    def ci_ok_exit(self, lane, results, event="pull_request", skip="false", deselected="[]", outputs=None,
                   resume="", draft="true", docs_only=""):
        code = re.search(r"python3 - <<'PY'\n(.*?)^          PY$", self.jobs["ci_ok"], re.S | re.M)[1]
        code = "\n".join(line[10:] for line in code.splitlines())
        needs = {job: {"result": results.get(job, "success"), "outputs": {}}
                 for job in self.jobs if job != "ci_ok"}
        needs["preflight"]["outputs"] = {"skip": skip, "lane": lane, "tree": "", "deselected": deselected}
        needs["fmt"]["outputs"]["docs_only"] = docs_only
        if lane == "pr":
            omitted = set(json.loads(deselected))
            if (outputs or {}).get("run_browser") != "true":
                omitted.add("hydration")
            if (outputs or {}).get("next_candidate") != "true":
                omitted.add("next_candidate_packages")
            needs["preflight"]["outputs"]["deselected"] = json.dumps(sorted(omitted))
            flags = {key: job not in omitted for job, key in (("test", "run_test"), ("next_engine", "run_next"),
                     ("teletext", "run_teletext"), ("hydration", "run_browser"))}
            flags.update(build_rust=any(flags[key] for key in ("run_test", "run_next", "run_teletext")),
                         build_web=flags["run_browser"], build_smoke=flags["run_next"])
            needs["preflight"]["outputs"].update({key: str(value).lower() for key, value in flags.items()})
            needs["preflight"]["outputs"]["required_jobs"] = json.dumps(sorted(set(needs) - omitted))
        needs["preflight"]["outputs"].update(outputs or {})
        result = subprocess.run([sys.executable, "-c", code], text=True, capture_output=True,
                                env=dict(os.environ, NEEDS=json.dumps(needs), EVENT_NAME=event,
                                         RESUME_RUN_ID=resume, DRAFT_PR=draft, GITHUB_SHA='b' * 40))
        return result.returncode

    def test_release_dispatch_runs_missing_checks_or_the_entire_full_lane(self):
        self.assertEqual(self.scheduled(release_candidate=True), self.scheduled())
        flags = dict(run_test="false", run_next="false", run_teletext="true", run_browser="true",
                     reuse_clippy="true", release_artifacts="references", release_run="123")
        self.assertEqual(self.scheduled(release_candidate=True, selection=flags),
                         set(self.jobs) - {"clippy", "test", "next_engine", "next_candidate_packages"})
        for job in ("build", "ci_ok"):
            self.assertIn("RESUME_RUN_ID: ${{ inputs.resume_run || needs.preflight.outputs.release_run }}",
                          self.jobs[job])
        guard = self.jobs["preflight"].split("name: Reject mixed release candidate mode", 1)[1]
        condition = re.search(r"^        if: (.+)$", guard, re.M)[1]
        base = dict(release_candidate=True, runner="self-hosted", reset_target_dir=False,
                    qualify_next_candidate=False, audit_only=False, test_only=False, next_engine_only=False,
                    teletext_only="none", browser_only="none", reuse_artifacts="", resume_run="")
        self.assertFalse(self.evaluate(condition, base, preflight()))
        for mode in (dict(runner="github-hosted"), dict(test_only=True), dict(teletext_only="1.5"),
                     dict(reset_target_dir=True), dict(reuse_artifacts="{}"), dict(resume_run="123"),
                     dict(qualify_next_candidate=True), dict(browser_only="both"), dict(audit_only=True)):
            with self.subTest(mode=mode):
                self.assertTrue(self.evaluate(condition, dict(base, **mode), preflight()))

    def test_resumption_schedules_only_failed_consumers_and_keeps_current_guards(self):
        flags = dict(run_test='false', run_next='true', run_teletext='true',
                     run_browser='false', reuse_clippy='true')
        self.assertEqual(self.scheduled(selection=flags, reuse_artifacts='{"rust":{},"web":{}}'),
                         set(self.jobs) - {'test', 'hydration', 'clippy', 'next_candidate_packages'})
        expression = re.search(r"^      matrix: (.+)$", self.jobs["hydration"], re.M)[1]
        expression = expression.removeprefix("${{").removesuffix("}}").strip()
        expression = expression.replace("&&", " and ").replace("||", " or ")
        rows = [{'suite':'general', 'project':'firefox', 'port':'18410'}]
        self.assertEqual(self.browser_matrix(expression, resume_matrix=json.dumps({'include':rows})), rows)

    def test_ci_ok_resumption_requires_bound_successful_proof_and_all_remaining_checks(self):
        fixture = CompletedCheckReuse()
        fixture.setUp()
        proof = fixture.plan()
        skipped = {job:'skipped' for job in proof['jobs']}
        def result(value, changes=None, resume='123'):
            return self.ci_ok_exit('full', dict(skipped, **(changes or {})), event='workflow_dispatch',
                                   outputs={'resumed_checks':json.dumps(value), 'resume_matrix': json.dumps({
                                       'include': value['browser_pending'] or [
                                           {'suite':'general','project':'chromium','port':'18409'}]})}, resume=resume)
        self.assertEqual(result(proof), 0)
        self.assertNotEqual(result(proof, {'docs':'skipped'}), 0)
        self.assertNotEqual(result(proof, {'next_engine':'failure'}), 0)
        self.assertNotEqual(result(proof, resume=''), 0)
        for field, value in [('execution_sha','c' * 40), ('source_sha','short'),
                             ('run_id',999), ('browser_pending',[]), ('browser_passed',[])]:
            changed = deepcopy(proof)
            changed[field] = value
            if changed == proof: continue
            with self.subTest(field=field): self.assertNotEqual(result(changed), 0)
        for job, ids in [('docs',[999]), ('test',[]), ('hydration',[1,2,3])]:
            changed = deepcopy(proof)
            changed['jobs'][job] = ids
            with self.subTest(job=job): self.assertNotEqual(result(changed), 0)

    def test_ci_ok_partial_browser_recovery_requires_the_failed_matrix_entry(self):
        fixture = CompletedCheckReuse()
        fixture.setUp()
        for row in fixture.jobs['jobs']:
            if row['name'] == 'Playwright E2E (general, firefox)': row['conclusion'] = 'failure'
        proof = fixture.plan()
        outputs = {'resumed_checks':json.dumps(proof),
                   'resume_matrix':json.dumps({'include':proof['browser_pending']})}
        results = {job:'skipped' for job in proof['jobs']}
        self.assertEqual(self.ci_ok_exit('full', results, event='workflow_dispatch',
                                         outputs=outputs, resume='123'), 0)
        for result in ('skipped', 'failure', 'cancelled'):
            self.assertNotEqual(self.ci_ok_exit('full', dict(results, hydration=result),
                event='workflow_dispatch', outputs=outputs, resume='123'), 0)
        self.assertNotEqual(self.ci_ok_exit('full', results, event='workflow_dispatch',
            outputs=dict(outputs, resume_matrix='{"include":[]}'), resume='123'), 0)

    def test_ci_ok_case_replay_requires_complete_logs_and_the_verified_filter(self):
        fixture = CompletedCheckReuse()
        fixture.setUp()
        logs = {f'Playwright E2E (general, {p})': fixture.browser_log(p) for p in ('chromium', 'firefox')}
        proof = fixture.plan(changes=['tests/e2e/ffmpeg-profiles.spec.ts'], browser_logs=logs)
        results = {job:'skipped' for job in proof['jobs']}
        def gate(value, filter_override=None):
            outputs = dict(resumed_checks=json.dumps(value), resume_matrix=json.dumps({
                'include':value['browser_pending']}), general_filter=value['general_filter'])
            if filter_override is not None: outputs['general_filter'] = filter_override
            return self.ci_ok_exit('full', results, event='workflow_dispatch', outputs=outputs, resume='123')
        self.assertEqual(gate(proof), 0)
        self.assertNotEqual(gate(proof, 'unproven.spec.ts'), 0)
        for field, value in [('log_sha256','short'), ('listed',999), ('project','wrong')]:
            changed = deepcopy(proof)
            changed['browser_case_proof'][0][field] = value
            with self.subTest(field=field): self.assertNotEqual(gate(changed), 0)

    def test_ci_ok_accepts_only_the_jobs_a_lane_leaves_out(self):
        light = {"next_engine": "skipped", "teletext": "skipped", "hydration": "skipped"}
        self.assertEqual(self.ci_ok_exit("pr", {}), 0)
        self.assertEqual(self.ci_ok_exit("pr", {"hydration": "skipped"}), 0)
        self.assertNotEqual(self.ci_ok_exit("pr", {"hydration": "skipped"}, outputs={"run_browser": "true"}), 0)
        self.assertNotEqual(self.ci_ok_exit("full", {"hydration": "skipped"}), 0)
        self.assertNotEqual(self.ci_ok_exit("pr", {"test": "failure"}), 0)
        # Domain selection: exactly the deselected jobs may be skipped.
        self.assertEqual(self.ci_ok_exit("pr", {"next_engine": "skipped"},
                                         deselected='["next_engine"]'), 0)
        self.assertNotEqual(self.ci_ok_exit("pr", {"next_engine": "skipped", "teletext": "skipped"},
                                            deselected='["next_engine"]'), 0)
        self.assertNotEqual(self.ci_ok_exit("pr", {"next_engine": "failure"},
                                            deselected='["next_engine"]'), 0)
        self.assertNotEqual(self.ci_ok_exit("full", {"next_engine": "skipped"},
                                            event="push", deselected='["next_engine"]'), 0)
        self.assertNotEqual(self.ci_ok_exit("full", {"commitlint": "skipped"}, event="push"), 0)
        self.assertEqual(self.ci_ok_exit("full", {"commitlint": "skipped"}, event="schedule"), 0)
        # A draft never reports a passing required check, even when green.
        self.assertNotEqual(self.ci_ok_exit("light", light), 0)
        self.assertEqual(self.ci_ok_exit("skip", {job: "skipped" for job in self.jobs
                                                  if job != "preflight"}, skip="true"), 0)

    def test_ci_ok_refuses_absent_contradictory_or_overbroad_selection(self):
        for lane in ("", "unknown"):
            self.assertNotEqual(self.ci_ok_exit(lane, {}), 0)
        for outputs in ({"run_test": None}, {"run_browser": ""}, {"run_browser": "true", "build_web": "false"},
                        {"run_browser": "false", "build_web": "true"}, {"build_smoke": "false"},
                        {"required_jobs": "[]"}, {"required_jobs": None}, {"deselected": "null"},
                        {"skip": "true"}):
            with self.subTest(outputs=outputs):
                self.assertNotEqual(self.ci_ok_exit("pr", {}, outputs=outputs), 0)
        self.assertNotEqual(self.ci_ok_exit("pr", {"fmt": "skipped"}, deselected='["fmt"]'), 0)
        # A browser-only PR still needs the site. No products at all belongs to light.
        omitted = ["next_engine", "teletext", "test"]
        self.assertNotEqual(self.ci_ok_exit("pr", {}, deselected=json.dumps(omitted)), 0)
        for result, expected in (("skipped", 0), ("failure", 1), ("cancelled", 1)):
            self.assertEqual(bool(self.ci_ok_exit("pr", {job: result for job in omitted},
                                                 outputs={"run_browser": "true"},
                                                 deselected=json.dumps(omitted))), bool(expected))

    def test_advisory_specs_keep_source_checks_without_a_web_bundle(self):
        for job, lane in (("docs", "light"), ("build", "pr")):
            body = self.jobs[job]
            self.assertIn(f"needs.preflight.outputs.lane == '{lane}' && needs.preflight.outputs.lint_hydration == 'true'", body)
            for check in ("progress check", "architecture-lint", "hydration-lint -p ersatzrs-web"):
                self.assertIn(check, body)
        self.assertIn("lint_hydration: ${{ steps.select.outputs.lint_hydration }}", self.jobs["preflight"])
        self.assertNotEqual(self.ci_ok_exit("light", {"docs": "skipped"}), 0)

    def test_green_runs_record_the_tree_they_proved(self):
        body = self.jobs["ci_ok"]
        self.assertIn("name: ci-tree-${{ needs.preflight.outputs.tree }}", body)
        self.assertIn("name: ci-full-${{ needs.preflight.outputs.tree }}", body)
        self.assertEqual(body.count("if: ${{ github.event_name == 'pull_request' && needs.preflight.outputs.lane != 'light' && needs.preflight.outputs.tree != '' }}"), 2)
        self.assertEqual(body.count("if: ${{ needs.preflight.outputs.lane == 'full' && needs.preflight.outputs.tree != '' }}"), 2)
        self.assertIn("provenBy('ci-tree', tree, ['pull_request'])", self.workflow)
        self.assertIn("provenBy('ci-full', tree, ['push', 'schedule', 'workflow_dispatch'])", self.workflow)

    def test_push_deduplication_requires_an_open_pr_at_the_pushed_source(self):
        workflow = (Path(__file__).resolve().parents[1] / ".github/workflows/ci-fast.yml").read_text()
        code = workflow.split("          script: |\n", 1)[1].split("  checks:", 1)[0]
        code = "\n".join(line[12:] for line in code.splitlines())
        harness = r"""
        const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
        let output;
        const core = {setOutput:(key,value)=>{output=value;}};
        const context = {repo:{owner:'fixture',repo:'repo'},ref:'refs/heads/topic',sha:'pushed'};
        const github = {rest:{pulls:{list:'pulls'}},paginate:async(method,args)=>{
          if (args.state !== 'open' || args.head !== 'fixture:topic' || args.per_page !== 100)
            throw Error('Incomplete PR selection');
          return input.pulls;
        }};
        const AsyncFunction = Object.getPrototypeOf(async function(){}).constructor;
        new AsyncFunction('github','context','core',input.code)(github,context,core)
          .then(()=>console.log(JSON.stringify(output)))
          .catch(error=>{console.error(error.message);process.exitCode=1});
        """
        current = {"head": {"sha": "pushed", "repo": {"full_name": "fixture/repo"}}}
        for pulls, expected in (([], True), ([current], False),
                                ([{**current, "draft": True}], False),
                                ([{"head": {"sha": "old", "repo": {"full_name": "fixture/repo"}}}], True),
                                ([{"head": {"sha": "pushed", "repo": {"full_name": "foreign/repo"}}}], True)):
            with self.subTest(pulls=pulls):
                result = subprocess.run(["node", "-e", harness],
                    input=json.dumps({"code": code, "pulls": pulls}), text=True, capture_output=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(json.loads(result.stdout), expected)

    def test_documentation_only_changes_may_skip_clippy_outside_full_verification(self):
        self.assertNotIn("clippy", self.scheduled("light", selection={"docs_only": "true"}))
        for event in ("pull_request", "push"):
            self.assertEqual(self.ci_ok_exit("light", {"clippy": "skipped"}, event=event,
                                             docs_only="true", draft="false"), 0)
            for value in ("false", ""):
                self.assertNotEqual(self.ci_ok_exit("light", {"clippy": "skipped"}, event=event,
                                                    docs_only=value, draft="false"), 0)
        self.assertNotEqual(self.ci_ok_exit("light", {"clippy": "failure"}, docs_only="true", draft="false"), 0)
        self.assertNotIn("clippy", self.scheduled("pr", selection={"docs_only": "true"}))
        self.assertNotEqual(self.ci_ok_exit("pr", {"clippy": "skipped"}, docs_only="true"), 0)
        self.assertIn("clippy", self.scheduled("full", selection={"docs_only": "true"}))
        self.assertNotEqual(self.ci_ok_exit("full", {"clippy": "skipped"}, docs_only="true"), 0)

    def test_candidate_audit_stops_expensive_jobs_and_next_has_no_browser_dependency(self):
        def needs(job):
            return set(re.search(r"^    needs: \[(.+)\]$", self.jobs[job], re.M)[1].split(", "))

        self.assertEqual(needs("next_candidate_packages"), {"preflight", "fmt"})
        self.assertIn("fmt", needs("build"))
        self.assertEqual(needs("next_engine"), {"preflight", "build", "next_candidate_packages"})
        self.assertIn("uses: ./.github/actions/audit-next-worker", self.jobs["fmt"])
        self.assertIn("audited_sha: ${{ needs.fmt.outputs.audited_sha }}", self.jobs["next_candidate_packages"])
        condition = re.search(r"^    if: (.+)$", self.jobs["next_engine"], re.M)[1]
        inputs = dict(test_only=False, teletext_only="none", browser_only="none")
        for selected, package, expected in (("", "skipped", True), ("true", "success", True),
                                            ("true", "skipped", False), ("true", "failure", False)):
            dependencies = preflight(lane="pr", next_candidate=selected)
            dependencies.build = SimpleNamespace(result="success")
            dependencies.next_candidate_packages = SimpleNamespace(result=package)
            self.assertEqual(self.evaluate(condition, inputs, dependencies), expected)
        workflow = (Path(__file__).resolve().parents[1] / ".github/workflows/next-candidate-packages.yml").read_text()
        self.assertNotIn("audited_sha:", workflow.split("  workflow_call:")[0])
        self.assertIn("needs: audit", workflow)
        audit, package = workflow.split("jobs:\n  audit:\n")[1].split("\n  package:\n")
        audit_if = re.search(r"^    if: (.+)$", audit, re.M)[1]
        package_if = re.search(r"^    if: (.+)$", package, re.M)[1]
        revision = SimpleNamespace(sha=SHA)
        for candidate, receipt, repeat in (("row305", "", True), ("row305", "other", True),
                                           ("row305", SHA, False), ("jukebox", SHA, True)):
            inputs = dict(candidate=candidate, audited_sha=receipt)
            self.assertEqual(self.evaluate(audit_if, inputs, None, github=revision), repeat)
            for result in ("success", "skipped", "failure", "cancelled"):
                dependencies = SimpleNamespace(audit=SimpleNamespace(result=result))
                expected = result == "success" or (result == "skipped" and not repeat)
                self.assertEqual(self.evaluate(package_if, inputs, dependencies, github=revision), expected)
        for path in (".github/actions/audit-next-worker/action.yml", "scripts/release/audit-next-worker.sh",
                     "scripts/release/prepare-next-source.py"):
            result = self.preflight_diff([{"status": "modified", "filename": path}])
            self.assertEqual(json.loads(result.stdout)["output"]["next_candidate"], "true")

    def test_external_actions_are_pinned_to_full_git_revisions(self):
        github = Path(__file__).resolve().parents[1] / ".github"
        files = []
        for extension in ("yml", "yaml"):
            files.extend((github / "workflows").glob(f"*.{extension}"))
            files.extend((github / "actions").rglob(f"action.{extension}"))
        for path in files:
            for action in re.findall(r"""^\s*(?:-\s+)?uses:[ \t]+["']?([^\s"'#]+)""", path.read_text(), re.M):
                if not action.startswith("./"):
                    self.assertRegex(action, r"^[^@]+@[a-f0-9]{40}$", str(path))

    def test_small_checks_cannot_be_mistaken_for_pr_behavioral_proof(self):
        omitted = {job: "skipped" for job in ("build", "test", "next_engine", "teletext", "hydration")}
        self.assertEqual(self.ci_ok_exit("light", omitted, event="push", draft="false"), 0)
        self.assertEqual(self.ci_ok_exit("light", omitted, draft="false"), 0)
        self.assertNotEqual(self.ci_ok_exit("light", omitted), 0)
        for job in ("fmt", "clippy", "docs", "deny", "commitlint"):
            self.assertNotEqual(self.ci_ok_exit("light", {**omitted, job: "failure"}, draft="false"), 0)
            self.assertNotEqual(self.ci_ok_exit("light", {**omitted, job: "skipped"}, draft="false"), 0)

    def test_main_push_reuses_only_a_successful_exact_full_tree(self):
        code = re.search(r"      - id: duplicate\n.*?          script: \|\n(.*?)^      - uses:",
                         self.jobs["preflight"], re.S | re.M)[1]
        code = "\n".join(line[12:] for line in code.splitlines())
        harness = r"""
        const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
        const output = {};
        const github = {rest: {git: {getCommit: async () => ({data:{tree:{sha:'current-tree'}}})},
          actions: {listWorkflowRuns:'runs', listArtifactsForRepo:'artifacts',
            getWorkflowRun:async () => ({data:{path:'.github/workflows/ci.yml',
              event:'workflow_dispatch', head_repository:{full_name:'fixture/fixture'},
              status:'completed', conclusion:'success', html_url:'fixture', ...input.run}})}},
          paginate:async (method, args) => method === 'artifacts' && args.name === 'ci-full-current-tree'
            && input.match !== false ? [{expired:false,workflow_run:{id:1},...input.artifact}] : []};
        const core = {setOutput:(key,value)=>output[key]=value,info:()=>{},notice:()=>{}};
        const context = {eventName:'push',sha:'new-merge',runId:2,
                         repo:{owner:'fixture',repo:'fixture'}};
        const AsyncFunction = Object.getPrototypeOf(async function(){}).constructor;
        new AsyncFunction('github','context','core',input.code)(github,context,core)
          .then(()=>console.log(JSON.stringify(output)))
          .catch(error=>{console.error(error.message);process.exitCode=1});
        """
        cases = [({}, "light"), ({"match": False}, "light"),
                 ({"artifact": {"expired": True}}, "light"),
                 ({"run": {"conclusion": "failure"}}, "light"),
                 ({"run": {"status": "in_progress", "conclusion": None}}, "light"),
                 ({"run": {"event": "pull_request"}}, "light"),
                 ({"run": {"path": "other.yml"}}, "light"),
                 ({"run": {"head_repository": {"full_name": "foreign/repo"}}}, "light")]
        for case, lane in cases:
            with self.subTest(case=case):
                result = subprocess.run(["node", "-e", harness],
                                        input=json.dumps({"code": code, **case}),
                                        text=True, capture_output=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                outputs = json.loads(result.stdout)
                self.assertEqual(outputs["lane"], lane)
                self.assertEqual(outputs["integration_proven"], "true" if not case else "false")

    def test_test_job_narrows_to_the_selected_crates(self):
        body = self.jobs["test"]
        self.assertIn("NEXTEST_FILTER: ${{ needs.preflight.outputs.nextest_filter }}", body)
        self.assertIn('& (${NEXTEST_FILTER:-all()})', body)
        self.assertIn("--no-tests fail", body)

    def test_audit_run_cannot_cancel_or_prove_a_full_run(self):
        self.assertIn("inputs.audit_only && '-audit-only'", self.workflow)
        self.assertIn("Only a completed", self.workflow)
        self.assertIn("run.status !== 'completed'", self.workflow)

    def test_mixed_audit_modes_are_explicitly_rejected(self):
        step = self.workflow.split("- name: Reject mixed audit mode\n", 1)[1]
        expression = step.splitlines()[0].strip().removeprefix("if: ")
        base = dict(audit_only=True, test_only=False, next_engine_only=False,
                    teletext_only="none", browser_only="none", browser_case_set="fixtures", reuse_artifacts="", next_case_set="all")
        self.assertFalse(self.evaluate(expression, base, SimpleNamespace()))
        for key, value in (("test_only", True), ("next_engine_only", True),
                           ("teletext_only", "all"), ("browser_only", "both"),
                           ("browser_case_set", "general"), ("browser_case_set", "channel-preview"), ("browser_case_set", "teletext-1.5"),
                           ("browser_case_set", "teletext-runtime"), ("teletext_only", "1.5-rust"), ("reuse_artifacts", "{}"), ("next_case_set", "subtitle-nul")):
            with self.subTest(mode=key):
                self.assertTrue(self.evaluate(expression, dict(base, **{key: value}), SimpleNamespace()))

    def test_browser_case_sets_are_bounded_and_cannot_mix_focused_modes(self):
        step = self.jobs["build"].split("      - name: Validate dispatch mode\n", 1)[1]
        code = re.search(r"python3 - <<'PYCODE'\n(.*?)^          PYCODE$", step, re.S | re.M)[1]
        code = "\n".join(line[10:] for line in code.splitlines())
        base = dict(os.environ, TEST_ONLY="false", NEXT_ONLY="false", TELETEXT_ONLY="none",
                    BROWSER_ONLY="none", BROWSER_CASE_SET="fixtures", REUSE_ARTIFACTS="",
                    RUNNER_POOL="self-hosted", RESET_TARGET_DIR="false")
        cases = [({"NEXT_ONLY": "true", "NEXT_CASE_SET": "subtitle-nul"}, True),
                 ({"NEXT_CASE_SET": "subtitle-nul"}, False),
                 ({"NEXT_ONLY": "true", "NEXT_CASE_SET": "unknown"}, False),
                 ({"NEXT_ONLY": "true", "NEXT_CASE_SET": "all"}, True), ({}, True), ({"BROWSER_ONLY": "chromium", "BROWSER_CASE_SET": "channel-preview"}, True),
                 ({"BROWSER_ONLY": "firefox", "BROWSER_CASE_SET": "teletext-1.5"}, True),
                 ({"BROWSER_ONLY": "both", "BROWSER_CASE_SET": "teletext-runtime"}, True),
                 ({"TELETEXT_ONLY": "1.5-rust"}, True),
                 ({"TELETEXT_ONLY": "1.5-rust", "BROWSER_ONLY": "chromium"}, False),
                 ({"TELETEXT_ONLY": "1.5-rust", "NEXT_ONLY": "true"}, False),
                 ({"TELETEXT_ONLY": "1.5-rust", "TEST_ONLY": "true"}, False),
                 ({"BROWSER_CASE_SET": "teletext-runtime"}, False),
                 ({"BROWSER_ONLY": "firefox", "BROWSER_CASE_SET": "teletext-runtime", "NEXT_ONLY": "true"}, False),
                 ({"BROWSER_ONLY": "chromium", "BROWSER_CASE_SET": "teletext-runtime", "TELETEXT_ONLY": "1.5-rust"}, False),
                 ({"BROWSER_CASE_SET": "channel-preview"}, False),
                 ({"BROWSER_CASE_SET": "teletext-1.5"}, False),
                 ({"BROWSER_ONLY": "firefox", "BROWSER_CASE_SET": "teletext-1.5", "NEXT_ONLY": "true"}, False),
                 ({"BROWSER_ONLY": "firefox", "BROWSER_CASE_SET": "teletext-1.5", "TEST_ONLY": "true"}, False),
                 ({"BROWSER_ONLY": "firefox", "BROWSER_CASE_SET": "teletext-1.5", "TELETEXT_ONLY": "1.5"}, False),
                 ({"BROWSER_ONLY": "chromium", "BROWSER_CASE_SET": "unknown"}, False),
                 ({"BROWSER_ONLY": "chromium", "BROWSER_CASE_SET": "channel-preview", "NEXT_ONLY": "true"}, False),
                 ({"BROWSER_ONLY": "firefox", "BROWSER_CASE_SET": "channel-preview", "TEST_ONLY": "true"}, False),
                 ({"BROWSER_ONLY": "both", "BROWSER_CASE_SET": "channel-preview", "TELETEXT_ONLY": "all"}, False)]
        for changes, valid in cases:
            with self.subTest(changes=changes):
                result = subprocess.run([sys.executable, "-c", code], env=dict(base, **changes),
                                        text=True, capture_output=True)
                self.assertEqual(result.returncode == 0, valid, result.stderr)

        for changes, valid in (
            ({"REUSE_ARTIFACTS": "{}", "TELETEXT_ONLY": "1.5-rust"}, True),
            ({"REUSE_ARTIFACTS": "{}", "BROWSER_ONLY": "both", "BROWSER_CASE_SET": "teletext-runtime"}, True),
            ({"REUSE_ARTIFACTS": "{}"}, False),
            ({"REUSE_ARTIFACTS": '{"rust":{},"web":{}}'}, True),
            ({"REUSE_ARTIFACTS": '{"rust":{}}'}, False),
            ({"REUSE_ARTIFACTS": '{"rust":{},"web":{}}', "RUNNER_POOL": "github-hosted"}, False),
            ({"REUSE_ARTIFACTS": '{"rust":{},"web":{}}', "RESET_TARGET_DIR": "true"}, False),
            ({"REUSE_ARTIFACTS": "{}", "TELETEXT_ONLY": "1.5-rust", "RUNNER_POOL": "github-hosted"}, False),
            ({"REUSE_ARTIFACTS": "{}", "TELETEXT_ONLY": "1.5-rust", "RESET_TARGET_DIR": "true"}, False),
            ({"REUSE_ARTIFACTS": "not-json", "TELETEXT_ONLY": "1.5-rust"}, False),
            ({"REUSE_ARTIFACTS": "[]", "TELETEXT_ONLY": "1.5-rust"}, False),
        ):
            with self.subTest(reuse=changes):
                result = subprocess.run([sys.executable, "-c", code], env=dict(base, **changes),
                                        text=True, capture_output=True)
                self.assertEqual(result.returncode == 0, valid, result.stderr)

    def test_reuse_provider_never_builds_installs_resets_uploads_or_prunes(self):
        for mode in ({}, {"release_candidate": True}, {"teletext_only": "1.5-rust"},
                     {"browser_only": "both", "browser_case_set": "teletext-runtime"}):
            inputs = dict(test_only=False, next_engine_only=False, browser_only="none", teletext_only="none",
                          runner="self-hosted", reset_target_dir=False, reuse_artifacts='{"explicit":"reference"}')
            inputs.update(mode)
            selected = inputs.pop("reuse_artifacts") if mode.get("release_candidate") else ""
            inputs.setdefault("reuse_artifacts", "")
            needs = preflight(release_artifacts=selected)
            build_env = {}
            for key in ("BUILD_RUST", "BUILD_WEB", "BUILD_SMOKE"):
                expression = re.search(rf"^      {key}: (.+)$", self.jobs["build"], re.M)[1]
                build_env[key] = str(self.evaluate(expression, inputs, needs)).lower()
            self.assertEqual(build_env, {"BUILD_RUST": "false", "BUILD_WEB": "false", "BUILD_SMOKE": "false"})
            build_env["CI_REUSE_ARTIFACTS"] = inputs["reuse_artifacts"] or selected
            steps = re.split(r"^      - ", self.jobs["build"], flags=re.M)[1:]
            active = []
            for step in steps:
                condition = re.search(r"^        if: (.+)$", step, re.M)
                if not condition or self.evaluate(condition[1], inputs, needs, SimpleNamespace(**build_env)):
                    active.append(step.splitlines()[0].split("@")[0])
            self.assertEqual(active, ["name: Validate dispatch mode", "uses: actions/checkout", "name: Reuse verified CI artifacts"])
        for name in ("build", "test", "next_engine", "teletext", "hydration"):
            self.assertIn("CI_REUSE_ARTIFACTS: ${{ inputs.reuse_artifacts || needs.preflight.outputs.release_artifacts }}",
                          self.jobs[name])
        self.assertIn("REUSE_ARTIFACTS: ${{ env.CI_REUSE_ARTIFACTS }}", self.jobs["build"])

    def test_shared_build_queue_preserves_waiters_and_isolates_reuse_and_hosted_jobs(self):
        def key(run, attempt, runner="", pool="", reuse="", job="build"):
            header = self.jobs[job].split("    steps:", 1)[0]
            self.assertRegex(header, r"(?m)^    concurrency:$")
            self.assertRegex(header, r"(?m)^      queue: max$")
            self.assertRegex(header, r"(?m)^      cancel-in-progress: false$")
            group = re.search(r"^      group: (.+)$", header, re.M)[1]
            prefix, expression = group.split("${{", 1)
            self.assertEqual(prefix, "ersatzrs-build-")
            expression = expression.removesuffix("}}").strip().replace("&&", " and ").replace("||", " or ")
            return prefix + str(eval(expression, {"__builtins__": {}}, {
                "inputs": Outputs(runner=runner, reuse_artifacts=reuse),
                "needs": preflight(pool=pool),
                "github": Outputs(run_id=run, run_attempt=attempt, ref=f"ref-{run}", workflow=f"workflow-{run}"),
                "format": lambda text, *args: text.format(*args),
            }))

        shared = key(1, 1)
        self.assertEqual(shared, key(2, 1, runner="self-hosted"))
        self.assertEqual(shared, key(3, 2, pool="self-hosted"))
        # Reusing artifacts does not stop a separately selected Clippy
        # job from compiling the entire workspace.
        self.assertEqual(shared, key(4, 1, job="clippy"))
        self.assertEqual(shared, key(5, 2, job="clippy", runner="self-hosted", reuse="manifest"))
        self.assertNotEqual(shared, key(5, 2, reuse="manifest"))
        for inputs in (dict(runner="github-hosted"), dict(pool="github-hosted")):
            keys = {key(run, attempt, job=job, **inputs)
                    for run in (1, 2) for attempt in (1, 2) for job in ("build", "clippy")}
            self.assertEqual(len(keys), 8)
            self.assertNotIn(shared, keys)
        reuse_keys = {key(run, attempt, reuse="manifest") for run in (1, 2) for attempt in (1, 2)}
        self.assertEqual(len(reuse_keys), 4)
        self.assertNotIn(shared, reuse_keys)

    def test_runner_pool_falls_back_to_github_hosted(self):
        runs_on = {name: re.search(r"^    runs-on: (.+)$", body, re.M)[1]
                   for name, body in self.jobs.items() if name != "preflight"
                   and re.search(r"^    runs-on: .*self-hosted", body, re.M)}
        self.assertGreater(len(runs_on), 5)
        for name, expression in runs_on.items():
            with self.subTest(job=name):
                self.assertIn("needs.preflight.outputs.pool == 'github-hosted'", expression)
                needs = re.search(r"^    needs: (.+)$", self.jobs[name], re.M)
                self.assertTrue(needs and "preflight" in needs[1], f"{name} must need preflight")
                pick = re.search(r"fromJSON\((.+?) && '\"", expression)[1]
                for runner, pool, hosted in (("", "", False), ("", "github-hosted", True),
                                             ("self-hosted", "", False), ("github-hosted", "", True)):
                    self.assertEqual(self.evaluate(pick, dict(runner=runner), preflight(pool=pool)), hosted)
        step = self.jobs["preflight"].split("name: Choose the runner pool", 1)[1]
        self.assertIn("!inputs.runner && steps.hosted_delivery.outcome == 'skipped'", step)
        self.assertIn("secrets.CI_RUNNER_STATUS_TOKEN", step)
        self.assertIn("continue-on-error: true", step.split("script:", 1)[0])
        self.assertIn("github-authentication-token-expiration", step)
        # Pull requests never fall back to hosted runners; the check precedes
        # the runner status call.
        guard = step.index("context.eventName === 'pull_request'")
        self.assertLess(guard, step.index("core.setOutput('pool', 'github-hosted')"))
        self.assertLess(guard, step.index("GET /repos/{owner}/{repo}/actions/runners"))
        self.assertIn("steps.hosted_delivery.outcome == 'success' && 'github-hosted' || steps.pool.outputs.pool", self.jobs["preflight"])

    def test_hosted_delivery_marker_is_scoped_to_the_requested_pr_or_push(self):
        step = self.jobs["preflight"].split("name: Use GitHub-hosted runners for this delivery", 1)[1]
        condition = re.search(r"^        if: (.+)$", step, re.M)[1]
        for event, same_repo, title, message, runner, expected in [
            ("pull_request", True, "[github-hosted]", "", "", True),
            ("pull_request", False, "[github-hosted]", "", "", False),
            ("pull_request", True, "regular", "", "", False),
            ("push", True, "", "merge PR [github-hosted]", "", True),
            ("push", True, "", "regular", "", False),
            ("workflow_dispatch", True, "", "[github-hosted]", "self-hosted", False),
        ]:
            expr = condition.replace("github.event_name", repr(event)).replace(
                "github.event.pull_request.head.repo.full_name == github.repository", str(same_repo)).replace(
                "contains(github.event.pull_request.title, '[github-hosted]')", str("[github-hosted]" in title)).replace(
                "contains(github.event.head_commit.message, '[github-hosted]')", str("[github-hosted]" in message))
            self.assertEqual(self.evaluate(expr, dict(runner=runner), SimpleNamespace()), expected)

    def test_reuse_has_no_download_fallback_and_has_an_honest_job_name(self):
        self.assertIn("name: ${{ (inputs.reuse_artifacts || needs.preflight.outputs.release_artifacts) && 'Verify reused CI artifacts' || 'Build CI artifacts' }}",
                      self.jobs["build"])
        for job in ("test", "next_engine", "teletext", "hydration"):
            download = self.jobs[job].split("uses: actions/download-artifact@", 1)[1]
            condition = re.search(r"^        if: (.+)$", download, re.M)[1]
            for reference in ("", '{"explicit":"reference"}'):
                for hit in ("true", "false", ""):
                    expression = condition.replace("steps.local_artifact.outputs.hit", repr(hit))
                    enabled = self.evaluate(expression, {}, preflight(), Outputs(CI_REUSE_ARTIFACTS=reference))
                    self.assertEqual(enabled, not reference and hit != "true", (job, reference, hit))

    def test_browser_case_set_keeps_distinct_recovery_concurrency(self):
        self.assertIn("inputs.browser_case_set && inputs.browser_case_set != 'fixtures' && format('-{0}', inputs.browser_case_set) || ''", self.workflow)
        self.assertIn('recovery_args="$(python3 scripts/ci-teletext-selection.py browser-recovery "$BROWSER_CASE_SET")"',
                      self.jobs["hydration"])
        self.assertIn('playwright_args+=("${selected_cases[@]}")', self.jobs["hydration"])

    def next_step_run(self, name):
        step = self.jobs["next_engine"].split(f"      - name: {name}\n", 1)[1]
        step = step.split("\n      - ", 1)[0]
        return "\n".join(line[10:] for line in step.split("        run: |\n", 1)[1].splitlines())

    def test_next_runtime_preparation_exports_existing_contained_app_data(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            tools = root / "tools"
            tools.mkdir()
            git = tools / "git"
            git.write_text("#!/bin/sh\nprintf 'synthetic-ci-sha\\n'\n")
            git.chmod(0o755)
            env_file = root / "github.env"
            env = dict(os.environ, RUNNER_TEMP=str(root / "runtime"), GITHUB_RUN_ID="fixture",
                       GITHUB_RUN_ATTEMPT="1", GITHUB_ENV=str(env_file),
                       CARGO_TARGET_DIR=str(root / "synthetic-target"), PATH=f"{tools}:{os.environ['PATH']}")
            subprocess.run(["bash", "-eu", "-c", self.next_step_run("Prepare isolated runtime and diagnostics")],
                           cwd=root, env=env, check=True)
            values = dict(line.split("=", 1) for line in env_file.read_text().splitlines())
            data = Path(values["ERSATZRS_APP_DATA_DIR"])
            self.assertTrue(data.is_dir())
            self.assertTrue(data.is_relative_to(root / "runtime"))
            self.assertEqual(data.parent, Path(values["TMPDIR"]))

    def test_next_inventory_verifies_every_declared_package_before_export(self):
        run = self.next_step_run("Stage Next and validated FFmpeg runtime")
        code = re.search(r"python3 - <<'PYCODE'[^\n]*\n(.*?)^PYCODE$", run, re.S | re.M)[1]
        rids = ("linux-x64", "linux-arm64", "linux-arm", "win-x64", "osx-x64", "osx-arm64")
        manifest = {"runtime_packages": {rid: {"asset": f"reviewed-{rid}.archive"} for rid in rids}}
        for refused in (None, "osx-arm64"):
            with self.subTest(refused=refused), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                manifest_path = root / "recipe/next-patches/manifest.json"
                manifest_path.parent.mkdir(parents=True)
                manifest_path.write_text(json.dumps(manifest))
                fetched, verified, urls = [], [], []

                def fetch(url, limit):
                    urls.append(url)
                    fetched.append(url.rsplit("/", 1)[1])
                    return fetched[-1].encode()

                def verify(rid, output, archive):
                    if rid == refused:
                        raise ValueError("synthetic reviewed-package verification refusal")
                    self.assertEqual(archive.read_bytes(), manifest["runtime_packages"][rid]["asset"].encode())
                    verified.append(rid)
                    output.mkdir()

                stage = SimpleNamespace(__file__=str(root / "recipe/stage-next.py"), MANIFEST=manifest,
                                        package_url=lambda rid: f"https://example.invalid/{'retained' if rid.startswith('osx-') else 'current'}/{manifest['runtime_packages'][rid]['asset']}", MAX_ARCHIVE=1024,
                                        download=fetch, stage_patched_snapshot=verify)
                spec = SimpleNamespace(loader=SimpleNamespace(exec_module=lambda _: None))
                env_file = root / "github.env"
                # Exercise the candidate inventory independently of the archived
                # worker used by the full Next gate.
                with patch.dict(os.environ, TMPDIR=str(root), GITHUB_ENV=str(env_file),
                                NEXT_CASE_SET="subtitle-nul"), \
                     patch("importlib.util.spec_from_file_location", return_value=spec), \
                     patch("importlib.util.module_from_spec", return_value=stage):
                    if refused:
                        with self.assertRaisesRegex(ValueError, "verification refusal"):
                            exec(code, {})
                        self.assertFalse(env_file.exists(), "refused inventory must not be published")
                        continue
                    exec(code, {})
                self.assertEqual(set(verified), set(rids))
                self.assertEqual(len(fetched), len(rids))
                for rid in rids:
                    release = "retained" if rid.startswith("osx-") else "current"
                    self.assertIn(f"https://example.invalid/{release}/{manifest['runtime_packages'][rid]['asset']}", urls)
                values = dict(line.split("=", 1) for line in env_file.read_text().splitlines())
                self.assertNotIn("ERSATZRS_NEXT_TEST_LEGACY_BIN", values)
                packages = Path(values["NEXT_CANDIDATE_PACKAGES"])
                self.assertEqual((packages / "manifest.json").read_bytes(), manifest_path.read_bytes())
                self.assertEqual({p.name for p in packages.iterdir()},
                                 {"manifest.json", *(p["asset"] for p in manifest["runtime_packages"].values())})
                self.assertEqual(Path(values["ERSATZRS_NEXT_TEST_PACKAGE_ARCHIVE"]),
                                 packages / manifest["runtime_packages"]["linux-x64"]["asset"])
                self.assertEqual(Path(values["ERSATZRS_NEXT_TEST_PACKAGE_MANIFEST"]), manifest_path)


class HostPackageQualification(unittest.TestCase):
    """The manual candidate reuses production recipes without release authority."""

    root = Path(__file__).resolve().parents[1]
    flows = root / ".github/workflows"
    candidate = (flows / "qualify-host-packages.yml").read_text()
    release = (flows / "release.yml").read_text()
    heavy = (flows / "heavy-checks.yml").read_text()

    def test_candidate_reuses_one_pinned_next_download_per_linux_target(self):
        action = (self.root / ".github/actions/release-docker-inputs/action.yml").read_text()
        script = textwrap.dedent(action.split("      run: |\n", 1)[1])
        manifest = json.loads((self.root / "scripts/release/next-patches/manifest.json").read_text())
        self.assertIn("if: ${{ inputs.candidate-rid == '' }}", action)
        self.assertNotIn("candidate-rid:", self.release)
        self.assertLess(self.candidate.index("uses: ./.github/actions/release-host-build"),
                        self.candidate.index("uses: ./.github/actions/release-docker-inputs"))
        self.assertLess(self.candidate.index("uses: ./.github/actions/release-docker-inputs"),
                        self.candidate.index("uses: ./.github/actions/release-host-archive"))
        self.assertIn("next-snapshot-dir: ${{ matrix.platform != '' && '.next-snapshot' || '' }}", self.candidate)
        with tempfile.TemporaryDirectory() as temp:
            gh = Path(temp) / "gh"
            gh.write_text("#!/bin/sh\nprintf '%s\\n' \"$@\"\n")
            gh.chmod(0o755)
            for rid in ("linux-x64", "linux-arm64", "linux-arm", ""):
                with self.subTest(rid=rid):
                    package = manifest["runtime_packages"].get(rid, {})
                    tag = package.get("distribution_tag", manifest["distribution_tag"])
                    expected = ["release", "download", tag, "--repo", manifest["distribution_repository"],
                                "--dir", ".next-snapshot"]
                    if rid:
                        expected.extend(["--pattern", package["asset"]])
                    result = subprocess.run(["bash", "-c", script], cwd=self.root, text=True, capture_output=True,
                                            env=dict(os.environ, PATH=f"{temp}:{os.environ['PATH']}", CANDIDATE_RID=rid))
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertEqual(result.stdout.splitlines(), expected)

    def test_release_build_actions_do_not_prune_the_shared_cargo_home(self):
        for name in ("release-web-assets", "release-host-build"):
            with self.subTest(action=name):
                action = (self.root / ".github/actions" / name / "action.yml").read_text()
                self.assertNotRegex(action.lower(), r"uses:\s*swatinem/rust-cache@")

    def test_cross_build_stops_only_its_runner_compilers_on_cancel_and_restart(self):
        action = self.root / ".github/actions/release-host-build"
        self.assertIn('exec bash "$GITHUB_ACTION_PATH/cross-build.sh" "$TARGET"', (action / "action.yml").read_text())
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            owner = hashlib.sha256(f"99\0shared runner 2\0{temp}\0".encode()).hexdigest()
            label = f"org.ersatzrs.release-cross-runner={owner}"
            docker = root / "docker"
            docker.write_text("""#!/bin/bash
set -eu
case "$1" in
    ps) [[ "$*" == "ps --quiet --filter label=$EXPECTED_LABEL" ]]; cat owned ;;
    stop) [[ "$*" == "stop --timeout 2 $(cat owned)" ]]; cat owned >> stopped; : > owned ;;
    *) exit 88 ;;
esac
""")
            cross = root / "cross"
            cross.write_text("""#!/bin/bash
set -eu
[[ "$CROSS_CONTAINER_OPTS" == "--label=$EXPECTED_LABEL --label=org.ersatzrs.release-run=42" ]]
[[ "$*" == "build --release --bin ersatzrs-web --bin ersatzrs-scanner --bin ersatzrs-healthcheck --target arm-target" ]]
if [[ "$OUTCOME" == INT || "$OUTCOME" == TERM ]]; then
    echo active > owned
    kill -s "$OUTCOME" "$PPID"
    exec sleep 3
fi
exit "$OUTCOME"
""")
            for path in (docker, cross):
                path.chmod(0o755)
            for outcome, code in (("0", 0), ("17", 17), ("INT", 130), ("TERM", 143)):
                with self.subTest(outcome=outcome):
                    (root / "owned").write_text("stale\n")
                    (root / "stopped").write_text("")
                    env = dict(os.environ, PATH=f"{temp}:{os.environ['PATH']}", GITHUB_REPOSITORY_ID="99",
                               RUNNER_NAME="shared runner 2", RUNNER_TEMP=temp, GITHUB_RUN_ID="42",
                               EXPECTED_LABEL=label, OUTCOME=outcome, CROSS_CONTAINER_OPTS="")
                    result = subprocess.run(["bash", str(action / "cross-build.sh"), "arm-target"],
                                            cwd=root, env=env, timeout=5, capture_output=True)
                    self.assertEqual(result.returncode, code, result.stderr)
                    self.assertEqual((root / "stopped").read_text().splitlines(),
                                     ["stale", "active"] if outcome in ("INT", "TERM") else ["stale"])

    def test_candidate_requires_manual_dispatch_exact_branch_sha_and_self_hosted_pool(self):
        packages = self.heavy.split("  packages:\n", 1)[1]
        self.assertIn("github.event_name == 'workflow_dispatch' && inputs.qualify_packages", packages)
        self.assertNotIn("secrets:", packages)
        self.assertIn("type: boolean\n        default: false", self.heavy)
        start = self.candidate.index("          set -euo pipefail")
        end = self.candidate.index("      - uses: actions/checkout", start)
        guard = self.candidate[start:end]
        sha = "a" * 40
        env = dict(os.environ, GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_REF_TYPE="branch",
                   GITHUB_SHA=sha, EXPECTED=sha, RUNNER_POOL="self-hosted")
        for overrides in ({}, {"EXPECTED": ""}, {"EXPECTED": "b" * 40}, {"EXPECTED": "a" * 7},
                          {"RUNNER_POOL": "github-hosted"}, {"GITHUB_REF_TYPE": "tag"},
                          {"GITHUB_EVENT_NAME": "pull_request"}):
            with self.subTest(overrides=overrides):
                result = subprocess.run(["bash", "-c", guard], env=env | overrides, check=False)
                self.assertEqual(result.returncode == 0, not overrides)
        self.assertEqual(self.candidate.count("ref: ${{ github.sha }}"), 2)

    def test_candidate_follows_release_matrix_and_builds_real_archives_and_images(self):
        def matrix(text):
            entries = re.findall(r"^          - rid: ([^\n]+)\n((?:            [^\n]+\n)+)", text, re.M)
            return {rid: dict(line.strip().split(": ", 1) for line in block.splitlines())
                    for rid, block in entries}

        rid_targets = matrix(self.candidate)
        self.assertEqual(set(rid_targets), {"linux-x64", "linux-arm", "linux-arm64", "win-x64"})
        release_targets = matrix(self.release)
        self.assertEqual({rid: {k: v for k, v in entry.items() if k != "platform"}
                          for rid, entry in rid_targets.items()}, release_targets)
        self.assertEqual({entry["platform"] for entry in rid_targets.values()},
                         {'""', "linux/amd64", "linux/arm64", "linux/arm/v7"})
        self.assertIn('--archive "$ARCHIVE_PATH"', self.candidate)
        self.assertIn('--runtime-image "$ARCHIVE_RUNTIME"', self.candidate)
        self.assertIn('--image "$LOCAL_IMAGE"', self.candidate)
        self.assertIn('ersatzrs-release.output=type=docker', self.candidate)
        for action in ("release-web-assets", "release-host-build", "release-host-archive", "release-docker-inputs"):
            call = f"uses: ./.github/actions/{action}"
            self.assertIn(call, self.candidate)
            self.assertIn(call, self.release)

    def test_only_arm_archives_use_the_glibc_239_probe(self):
        step = self.candidate.split("      - name: Exercise the extracted host archive\n", 1)[1]
        script = textwrap.dedent(step.split("        run: |\n", 1)[1].split("      - name:", 1)[0])
        stubs = """
docker() {
    grep -Eq '^FROM ubuntu:24[.]04@sha256:[0-9a-f]{64}$'
    echo "$@"
}
python() { echo "$@"; }
"""
        recipe = Path("scripts/release/Dockerfile.archive-probe")
        self.assertIn("tzdata", (self.root / recipe).read_text())
        for rid, platform in (("linux-arm", "linux/arm/v7"), ("linux-arm64", "linux/arm64"),
                              ("linux-x64", "linux/amd64"), ("win-x64", "")):
            with self.subTest(rid=rid):
                env = dict(os.environ, RID=rid, PLATFORM=platform, GITHUB_SHA=SHA,
                           ARCHIVE_PATH="package", ARCHIVE_RUNTIME="probe", LOCAL_IMAGE="production")
                with tempfile.TemporaryDirectory() as temp:
                    (Path(temp) / recipe).parent.mkdir(parents=True)
                    (Path(temp) / recipe).write_bytes((self.root / recipe).read_bytes())
                    result = subprocess.run(["bash", "-c", stubs + script], cwd=temp, env=env,
                                            text=True, capture_output=True, check=True)
                probe = f"scripts/release/qualify-official-addon-host.py --rid {rid} --sha {SHA} --archive package"
                expected = []
                if platform.startswith("linux/arm"):
                    expected.append(f"buildx build --platform {platform} --load --tag probe "
                                    f"--label org.opencontainers.image.revision={SHA} -")
                    probe += " --runtime-image probe"
                expected.append(f"{probe} --evidence evidence/{rid}-archive.json")
                self.assertEqual(result.stdout.splitlines(), expected)

    def test_publication_remains_in_tag_workflow(self):
        recipes = [path.read_text() for path in (self.root / ".github/actions").glob("release-*/action.yml")]
        effects = ("secrets.", "contents: write", "packages: write", "id-token: write", "docker push",
                   "--push", "push: true", "docker/login-action", "azure/login", "gh release upload",
                   "gh release create", "gh release edit", "git tag", "git push", "imagetools create")
        for source in [self.candidate, *recipes]:
            for effect in effects:
                self.assertNotIn(effect, source)
        self.assertIn("contents: read", self.candidate)
        self.assertIn("tags:", self.release)
        self.assertNotIn("workflow_dispatch:", self.release)
        self.assertIn("gh release upload", self.release)
        self.assertIn("push: true", self.release)
        sign = self.release.index("azure/trusted-signing-action")
        self.assertLess(self.release.index("uses: ./.github/actions/release-host-build"), sign)
        self.assertLess(sign, self.release.index("uses: ./.github/actions/release-host-archive"))



if __name__ == "__main__":
    unittest.main()
