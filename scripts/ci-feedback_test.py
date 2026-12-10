"""Regression tests for the CI summaries printed from Actions and test reports."""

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

spec = importlib.util.spec_from_file_location("feedback", Path(__file__).with_name("ci-feedback.py"))
feedback = importlib.util.module_from_spec(spec)
spec.loader.exec_module(feedback)


class FeedbackTests(unittest.TestCase):
    def test_overlapping_jobs_and_first_failed_step(self):
        def job(name, start, end, result, steps=()):
            return dict(name=name, started_at=f"2026-12-09T12:{start}:00Z",
                        completed_at=f"2026-12-09T12:{end}:00Z", conclusion=result,
                        runner_name="runner", html_url="https://example.test/job", steps=steps)

        failure = dict(name="Cargo deny", conclusion="failure", number=4,
                       completed_at="2026-12-09T12:06:00Z")
        jobs = [job("Build", "01", "09", "success"), job("Cargo deny", "02", "07", "failure", [failure]),
                job("Next engine", "00", "00", "skipped")]
        output = io.StringIO()
        with patch.object(feedback, "github", return_value={"run_started_at": "2026-12-09T12:00:00Z"}), \
             patch.object(feedback.subprocess, "check_output", return_value=json.dumps([{"jobs": jobs}])), \
             contextlib.redirect_stdout(output):
            feedback.report_jobs("owner/repo", 1, 2, "pr")
        summary = output.getvalue()
        self.assertIn("**13.0 min**", summary)
        self.assertIn("**9.0 min**", summary)
        self.assertIn("First failed step after 6.0 min", summary)
        self.assertIn("#step:4:1", summary)
        self.assertIn("cargo deny check", summary)
        self.assertIn("Skipped: <code>Next engine</code>", summary)

    def test_browser_reproduction_identifies_the_project_and_parameterized_case(self):
        spec = dict(title="localized case (NL)", line=18, file="teletext.spec.ts",
                    tests=[dict(projectName="firefox", status="unexpected", results=[dict(duration=5000)]),
                           dict(projectName="chromium", status="skipped", results=[])])
        rows = list(feedback.browser_rows([{"suites": [{"specs": [spec]}]}]))
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0][1:3], (5, True))
        self.assertEqual(rows[0][3], ["scripts/e2e/playwright-e2e.sh", "tests/e2e/teletext.spec.ts:18",
                                     "--project=firefox", "--grep", r"localized\ case\ \(NL\)$"])

    def test_browser_summary_reads_the_matrix_and_migration_reports(self):
        root = Path(__file__).resolve().parents[1]
        workflow = (root / ".github/workflows/ci.yml").read_text()
        step = workflow.split("      - name: Summarize browser cases\n")[1].split("      - name:")[0]
        script = step.split("        run: |\n")[1]
        with tempfile.TemporaryDirectory() as directory:
            checkout = Path(directory)
            (checkout / "scripts").symlink_to(root / "scripts")
            results = "test-results/general-chromium"
            for path, title in ((results, "general case"), ("test-results-migration/key", "migration case")):
                report_dir = checkout / path
                report_dir.mkdir(parents=True)
                case = dict(title=title, file="test.spec.ts", line=10, tests=[dict(
                    status="expected", projectName="chromium", results=[dict(duration=500)])])
                (report_dir / "playwright-results.json").write_text(json.dumps({"suites": [{"specs": [case]}]}))
            summary = checkout / "summary.md"
            subprocess.run(["bash", "-e", "-c", script], cwd=checkout, check=True,
                           env=dict(os.environ, ERSATZRS_E2E_RESULT_DIR=results, GITHUB_STEP_SUMMARY=str(summary)))
            for title in ("general case", "migration case"):
                self.assertIn(title, summary.read_text())

    def test_rust_failure_reproduces_from_the_owning_crate(self):
        with tempfile.TemporaryDirectory() as directory:
            report = Path(directory) / "junit.xml"
            report.write_text('<testsuite><testcase classname="ersatzrs-web::integration" name="restart" '
                              'time="1.25"><failure/></testcase><testcase><skipped/></testcase></testsuite>')
            [row] = feedback.junit_rows(report)
            self.assertEqual(row[1:], (1.25, True, ["./run.sh", "test", "-p", "ersatzrs-web", "restart"]))
            [runtime] = feedback.junit_rows(report, runtime=True)
            self.assertEqual(runtime[3][-5:], ["--run-ignored", "all", "--test-threads", "1", "restart"])


if __name__ == "__main__":
    unittest.main()
