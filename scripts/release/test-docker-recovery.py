#!/usr/bin/env python3
"""Offline regressions for release recovery and stable Docker promotion."""

from contextlib import redirect_stdout
import io
import json
import os
from pathlib import Path
import re
import runpy
import textwrap
import unittest
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = (ROOT / ".github/workflows/release-docker-recovery.yml").read_text()
RELEASE = (ROOT / ".github/workflows/release.yml").read_text()
PROMOTION = (ROOT / ".github/workflows/release-docker-promote.yml").read_text()
PUBLISH = runpy.run_path(str(ROOT / "scripts/release/docker-channel.py"))["publish"]
GUARD = textwrap.dedent(re.search(
    r"          python3 - <<'PY'\n(.*?)\n          PY", WORKFLOW, re.S
).group(1))
WINDOWS_WORKFLOW = (ROOT / ".github/workflows/release-windows-recovery.yml").read_text()
WINDOWS_GUARD = textwrap.dedent(re.search(
    r"          @'\n(.*?)\n          '@ \| Set-Content", WINDOWS_WORKFLOW, re.S
).group(1))
EVIDENCE = runpy.run_path(str(ROOT / "scripts/release/ci-evidence.py"))
CI_WORKFLOW = (ROOT / ".github/workflows/ci.yml").read_text()
SOURCE = "a" * 40
TAG = "v1.2.0"
ENDPOINT = "repos/example/ersatzrs/actions/runs/123"
REQUIRED = {
    "Preflight", "Format", "Documentation links", "Cargo deny", "Clippy",
    "Build CI artifacts", "Next engine", "Test", "Teletext 1.5",
    "Playwright E2E (general, chromium)", "Playwright E2E (general, firefox)",
    "Playwright E2E (1.5, chromium)", "Playwright E2E (1.5, firefox)",
}
ENHANCED = {"Teletext 2.5", "Playwright E2E (2.5, chromium)",
            "Playwright E2E (2.5, firefox)"}


def passed_jobs(names):
    return [{"name": name, "status": "completed", "conclusion": "success"}
            for name in sorted(names)]


class DockerPromotion(unittest.TestCase):
    def setUp(self):
        self.repo = "Example/ErsatzRS"
        self.image = "ghcr.io/example/ersatzrs"
        self.digest = "sha256:" + "a" * 64
        self.release = {"tag_name": TAG, "draft": False, "prerelease": False,
                        "published_at": "2026-12-01T10:00:00Z"}
        self.platforms = [
            {"os": "linux", "architecture": "amd64"},
            {"os": "linux", "architecture": "arm64", "variant": "v8"},
            {"os": "linux", "architecture": "arm", "variant": "v7"},
            {"os": "unknown", "architecture": "unknown"},
        ]
        self.command = ["docker", "buildx", "imagetools"]
        self.latest = ["gh", "api", f"repos/{self.repo}/releases/latest"]
        self.events = []

    def publish(self, tag=TAG, action="latest", channel_digest=None):
        def check_output(command, *, text):
            self.events.append(command)
            if command == self.latest:
                return json.dumps(self.release)
            self.assertEqual(command[:4], [*self.command, "inspect"])
            self.assertEqual(command[5:], ["--format", "{{json .Manifest}}"])
            digest = self.digest if command[4].endswith(":" + tag) else channel_digest or self.digest
            return json.dumps({"digest": digest,
                               "manifests": [{"platform": p} for p in self.platforms]})

        with patch("subprocess.check_output", side_effect=check_output), \
                patch("subprocess.run", side_effect=lambda cmd, check: self.events.append(cmd)), \
                patch.object(Path, "write_text"), redirect_stdout(io.StringIO()):
            PUBLISH(self.repo, tag, action)

    def test_tag_push_and_draft_recovery_do_not_move_latest(self):
        for workflow in (RELEASE, WORKFLOW):
            self.assertNotIn("imagetools create", workflow)
            self.assertNotIn("docker-channel.py latest", workflow)
            self.assertRegex(workflow, r'docker-channel\.py"? stage')
        self.assertIn("if: inputs.published_release\n    uses: ./.github/workflows/release-docker-promote.yml",
                      WORKFLOW)
        self.assertIn("types: [published]", PROMOTION)
        self.assertIn("group: release-docker-latest", PROMOTION)
        self.assertIn("docker-channel.py latest", PROMOTION)
        self.publish(action="stage")
        self.assertEqual(len(self.events), 1)
        self.assertEqual(self.events[0][4], f"{self.image}:{TAG}")

    def test_promotion_rechecks_latest_then_copies_verified_digest_and_checks_channel(self):
        self.publish()
        inspected, checked, copied, verified = self.events
        self.assertEqual(inspected[4], f"{self.image}:{TAG}")
        self.assertEqual(checked, self.latest)
        self.assertEqual(copied, [*self.command, "create", "-t",
                                  self.image + ":latest", self.image + "@" + self.digest])
        self.assertEqual(verified[4], self.image + ":latest")

    def test_alpha_still_publishes_separately_and_no_prerelease_becomes_latest(self):
        for suffix in ("-alpha.1", "-beta", "-rc.2", "+build", "/other"):
            with self.subTest(suffix=suffix), self.assertRaisesRegex(SystemExit, "stable version"):
                self.publish(tag=TAG + suffix)
        self.assertEqual(self.events, [])
        self.publish(tag=TAG + "-alpha.1", action="stage")
        self.assertEqual(self.events[1][-2:], [self.image + ":alpha", self.image + "@" + self.digest])

    def test_delayed_retry_draft_and_prerelease_cannot_replace_current_channel(self):
        for change in ({"tag_name": "v1.3.0"}, {"draft": True},
                       {"prerelease": True}, {"published_at": None}):
            self.events.clear()
            with self.subTest(change=change), patch.dict(self.release, change), \
                    self.assertRaisesRegex(SystemExit, "latest published"):
                self.publish()
            self.assertEqual(len(self.events), 2)
            self.assertEqual(self.events[-1], self.latest)

    def test_every_platform_is_mandatory_before_any_channel_change(self):
        for index in range(3):
            self.events.clear()
            with self.subTest(index=index), patch.dict(self.platforms[index], variant="v6"), \
                    self.assertRaisesRegex(SystemExit, "lacks platforms"):
                self.publish()
            self.assertEqual(len(self.events), 1)

    def test_unexpected_or_malformed_digest_fails_closed(self):
        with self.assertRaisesRegex(SystemExit, "does not match"):
            self.publish(channel_digest="sha256:" + "b" * 64)
        self.events.clear()
        self.digest = "sha256:invalid"
        with self.assertRaisesRegex(SystemExit, "Invalid digest"):
            self.publish()
        self.assertEqual(len(self.events), 1)


class ReleaseRecoveryGuard(unittest.TestCase):
    def setUp(self):
        self.release = {"isDraft": True, "isPrerelease": False}
        self.asset_run = {"head_sha": SOURCE, "head_branch": TAG,
                          "status": "completed", "path": ".github/workflows/release.yml"}
        self.asset_jobs = passed_jobs({"Build web assets"})
        self.ci_runs = [{"databaseId": 456, "headSha": SOURCE, "event": "push",
                         "status": "completed", "conclusion": "success"}]
        self.aggregate_log = ""
        self.ci_jobs = passed_jobs(REQUIRED)
        self.ci_jobs.append({"name": "Commit lint", "status": "completed",
                             "conclusion": "skipped"})

    def run_guard(self, ci_workflow=CI_WORKFLOW, *, windows=False):
        def check_output(command, **kwargs):
            if windows and command == ["git", "rev-parse", "HEAD"]:
                return SOURCE + "\n"
            self.assertEqual(command[0], "gh")
            self.assertTrue(kwargs.get("text"))
            args = command[1:]
            if args[:2] == ["release", "view"]:
                response = self.release
            elif args == ["api", f"repos/example/ersatzrs/git/ref/tags/{TAG}"]:
                response = {"object": {"type": "commit", "sha": SOURCE}}
            elif args == ["api", ENDPOINT]:
                response = self.asset_run
            elif args == ["api", ENDPOINT + "/jobs?per_page=100"]:
                jobs = self.asset_jobs
                if windows:
                    jobs = [*jobs, {
                        "id": 789,
                        "name": "Release archive (win-x64)",
                        "status": "completed",
                        "conclusion": "failure",
                        "steps": [*passed_jobs({"Build (cargo)", "Test Windows startup registration"}), {
                            "name": "Run actions/setup-python@v7",
                            "conclusion": "failure",
                        }],
                    }]
                response = {"jobs": jobs}
            elif args == ["api", "--help"]:
                return ""
            elif args == ["api", "repos/example/ersatzrs/actions/jobs/888/logs"]:
                return self.aggregate_log
            elif args[:2] == ["run", "list"]:
                self.assertEqual(args[args.index("--commit") + 1], SOURCE)
                response = self.ci_runs
            elif args[:3] == ["run", "view", "456"]:
                response = {"jobs": self.ci_jobs}
            else:
                self.fail(f"Unexpected external command: {command}")
            return json.dumps(response)

        output = io.StringIO()
        with patch.dict(os.environ, {"TAG": TAG, "SOURCE_SHA": SOURCE,
                                     "ASSETS_RUN": "123", "GITHUB_REPOSITORY": "example/ersatzrs",
                                     "GITHUB_SHA": "b" * 40, "RUNNER_TEMP": "/fixture"}), \
                patch("subprocess.check_output", side_effect=check_output), \
                patch.object(Path, "read_text", return_value=ci_workflow), \
                patch("runpy.run_path", return_value=EVIDENCE), redirect_stdout(output):
            guard = WINDOWS_GUARD if windows else GUARD
            exec(compile(guard, "release recovery CI guard", "exec"), {})
        return output.getvalue()

    def test_current_full_push_accepts_thirteen_jobs_without_optional_enhanced(self):
        self.assertEqual(len(REQUIRED), 13)
        self.assertIn("Accepted source CI: 456", self.run_guard())

    def test_recovery_accepts_verified_artifacts_from_exact_source_full_ci(self):
        jobs = REQUIRED - {"Build CI artifacts"}
        verified = {"Verify reused CI artifacts", "CI ok"}
        self.ci_runs[0]["event"] = "workflow_dispatch"
        for windows in (False, True):
            with self.subTest(windows=windows):
                self.ci_jobs = passed_jobs(jobs | verified | {"Commit lint"})
                self.assertIn("456", self.run_guard(windows=windows))
                self.ci_runs[0]["headSha"] = "b" * 40
                with self.assertRaisesRegex(SystemExit, "No complete successful source CI"):
                    self.run_guard(windows=windows)
                self.ci_runs[0]["headSha"] = SOURCE

    def test_reuse_does_not_accept_partial_coverage_or_unverified_artifacts(self):
        jobs = REQUIRED - {"Build CI artifacts"} | {"Verify reused CI artifacts", "Commit lint", "CI ok"}
        self.ci_runs[0]["event"] = "workflow_dispatch"
        for windows in (False, True):
            for missing in ("Verify reused CI artifacts", "CI ok", "Playwright E2E (1.5, firefox)"):
                for conclusion in ("skipped", "failure"):
                    with self.subTest(windows=windows, job=missing, conclusion=conclusion):
                        self.ci_jobs = passed_jobs(jobs - {missing}) + [
                            {"name": missing, "status": "completed", "conclusion": conclusion}
                        ]
                        with self.assertRaisesRegex(SystemExit, "No complete successful source CI"):
                            self.run_guard(windows=windows)

    def test_release_accepts_full_ci_with_recorded_prior_checks(self):
        browser = "Playwright E2E (1.5, chromium)"
        self.ci_runs[0]["event"] = "workflow_dispatch"
        self.ci_jobs = passed_jobs(REQUIRED - {"Build CI artifacts", "Test", browser} |
                                   {"Verify reused CI artifacts", "Commit lint"})
        self.ci_jobs.append({"name": "CI ok", "status": "completed", "conclusion": "success",
                             "databaseId": 888})
        proof = {
            "execution_sha": SOURCE, "source_sha": "c" * 40, "jobs": {"test": [31]},
            "browser_passed": [42],
            "browser_pending": [{"suite": suite, "project": project} for suite, project in
                                (("general", "chromium"), ("general", "firefox"), ("1.5", "firefox"))],
        }
        self.aggregate_log = ("2026-11-25T19:00:00Z Verified reused check provenance: "
                              + json.dumps(proof) + "\nAll gate jobs passed (full lane).\n")
        for windows in (False, True):
            with self.subTest(windows=windows):
                self.assertIn("456", self.run_guard(windows=windows))
        for log in ("", self.aggregate_log.replace(SOURCE, "d" * 40),
                    self.aggregate_log.replace("full lane", "pr lane")):
            self.aggregate_log = log
            for windows in (False, True):
                with self.subTest(windows=windows), self.assertRaisesRegex(
                    SystemExit, "No complete successful source CI"
                ):
                    self.run_guard(windows=windows)

    def test_each_required_job_remains_mandatory(self):
        for missing in sorted(REQUIRED):
            with self.subTest(missing=missing):
                self.ci_jobs = passed_jobs(REQUIRED - {missing})
                with self.assertRaisesRegex(SystemExit, "No complete successful source CI"):
                    self.run_guard()

    def test_enhanced_only_dispatch_cannot_replace_full_ci(self):
        self.ci_runs[0]["event"] = "workflow_dispatch"
        self.ci_jobs = passed_jobs(ENHANCED | {"Format", "Commit lint"})
        with self.assertRaisesRegex(SystemExit, "No complete successful source CI"):
            self.run_guard()

    def test_non_push_runs_still_require_commit_lint(self):
        for event in ("pull_request", "workflow_dispatch"):
            with self.subTest(event=event):
                self.ci_runs[0]["event"] = event
                self.ci_jobs = passed_jobs(REQUIRED)
                with self.assertRaisesRegex(SystemExit, "No complete successful source CI"):
                    self.run_guard()
                self.ci_jobs += passed_jobs({"Commit lint"})
                self.assertIn("Accepted source CI: 456", self.run_guard())

    def test_historical_split_contract_still_requires_enhanced_jobs(self):
        historical = "teletext_only:\nname: Preflight\nname: Build CI artifacts\n"
        self.ci_jobs = passed_jobs(REQUIRED | {"Commit lint"})
        with self.assertRaisesRegex(SystemExit, "No complete successful source CI"):
            self.run_guard(historical)
        self.ci_jobs += passed_jobs(ENHANCED)
        self.assertIn("Accepted source CI: 456", self.run_guard(historical))

    def test_historical_two_browser_contract_is_retained(self):
        self.ci_jobs = passed_jobs({"Format", "Clippy", "Test", "Cargo deny",
                                   "Documentation links", "Commit lint", "Next engine",
                                   "Playwright E2E (chromium)", "Playwright E2E (firefox)"})
        self.assertIn("Accepted source CI: 456", self.run_guard("historical unsplit workflow"))

    def test_wrong_ci_source_and_incomplete_or_failed_runs_are_rejected(self):
        for change in ({"headSha": "b" * 40}, {"status": "in_progress"},
                       {"conclusion": "failure"}):
            with self.subTest(change=change):
                original = self.ci_runs[0].copy()
                self.ci_runs[0].update(change)
                with self.assertRaisesRegex(SystemExit, "No complete successful source CI"):
                    self.run_guard()
                self.ci_runs[0] = original

    def test_wrong_original_release_identity_or_live_run_is_rejected(self):
        for change in ({"head_sha": "b" * 40}, {"head_branch": "v1.1.0"},
                       {"path": ".github/workflows/ci.yml"}, {"status": "in_progress"}):
            with self.subTest(change=change):
                original = self.asset_run.copy()
                self.asset_run.update(change)
                with self.assertRaisesRegex(SystemExit, "Web-assets run does not match"):
                    self.run_guard()
                self.asset_run = original

    def test_published_or_prerelease_is_rejected(self):
        for change in ({"isDraft": False}, {"isPrerelease": True}):
            with self.subTest(change=change):
                original = self.release.copy()
                self.release.update(change)
                with self.assertRaisesRegex(SystemExit, "unpublished stable draft"):
                    self.run_guard()
                self.release = original

    def test_published_recovery_requires_the_latest_stable_release(self):
        self.release = {"isDraft": False, "isPrerelease": False, "tagName": TAG}
        with patch.dict(os.environ, {"PUBLISHED_RELEASE": "true"}):
            self.assertIn("Accepted source CI: 456", self.run_guard())
            for change in ({"isDraft": True}, {"isPrerelease": True}, {"tagName": "v1.3.0"}):
                with self.subTest(change=change):
                    original = self.release.copy()
                    self.release.update(change)
                    with self.assertRaisesRegex(SystemExit, "latest stable release"):
                        self.run_guard()
                    self.release = original

    def test_matching_web_producer_must_have_completed_successfully(self):
        for change in ({"status": "in_progress"}, {"conclusion": "failure"},
                       {"name": "Unrelated producer"}):
            with self.subTest(change=change):
                original = self.asset_jobs[0].copy()
                self.asset_jobs[0].update(change)
                with self.assertRaisesRegex(SystemExit, "Matching web-assets job did not succeed"):
                    self.run_guard()
                self.asset_jobs[0] = original


if __name__ == "__main__":
    unittest.main()
