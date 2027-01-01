"""Offline regression tests for beta-only CI selection."""

import importlib.util
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("beta", Path(__file__).with_name("ci-beta-evidence.py"))
beta = importlib.util.module_from_spec(spec)
spec.loader.exec_module(beta)


class BetaEvidence(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(tmp.name)
        beta.git("init", "-q")
        beta.git("config", "user.name", "CI")
        beta.git("config", "user.email", "ci@example.invalid")
        root = Path("crates/app")
        root.mkdir(parents=True)
        Path("Cargo.toml").write_text(
            '[workspace]\nmembers = ["crates/app"]\n[workspace.package]\nversion = "1.2.0-beta.1"\n'
            '[workspace.dependencies]\napp = { path = "crates/app", version = "1.2.0-beta.1" }\n')
        (root / "Cargo.toml").write_text('[package]\nname = "app"\nversion.workspace = true\n')
        Path("Cargo.lock").write_text('[[package]]\nname = "app"\nversion = "1.2.0-beta.1"\n'
                                      '[[package]]\nname = "external"\nversion = "1.2.0-beta.1"\n')
        Path("CHANGELOG.md").write_text("Notes")
        Path("lib.rs").write_text("fn main() {}")
        self.base = self.commit()
        self.tree = beta.git("rev-parse", "HEAD^{tree}").strip()
        for file in ("Cargo.toml", "Cargo.lock"):
            p = Path(file)
            p.write_text(p.read_text().replace("beta.1", "beta.2", 1 if file == "Cargo.lock" else 2))
        Path("CHANGELOG.md").write_text("New notes")
        self.sha = self.commit()
        self.marker = dict(expired=False, id=1, name="ci-full-" + self.tree,
                           workflow_run=dict(id=2, repository_id=7, head_repository_id=7, head_sha=self.base))
        self.run = dict(id=2, run_attempt=1, path=".github/workflows/ci.yml", status="completed",
                        conclusion="success", head_repository={"full_name": "org/repo"},
                        head_sha=self.base, event="workflow_dispatch")
        self.jobs = [dict(id=i, name=name, status="completed", conclusion="success", run_id=2,
                          run_attempt=1, steps=[dict(name="Confirm capacity coverage", conclusion="success")])
                     for i, name in enumerate(sorted(beta.REQUIRED), 10)]

    def commit(self):
        beta.git("add", ".")
        beta.git("commit", "-qm", "test")
        return beta.git("rev-parse", "HEAD").strip()

    def proof(self):
        with patch.object(beta, "api", side_effect=[{"artifacts": [self.marker]}, self.run,
                                                    {"jobs": self.jobs, "total_count": len(self.jobs)}]):
            return beta.evidence("org/repo", self.sha)

    def test_internal_versions_and_notes(self):
        proof = self.proof()
        self.assertEqual(proof["versions"], ("1.2.0-beta.1", "1.2.0-beta.2"))
        self.assertEqual(proof["candidate"], self.sha)
        self.assertEqual(set(proof["jobs"]), beta.REQUIRED)

    def test_full_pr_requires_the_actual_second_parent(self):
        def commit_tree(tree, *parents):
            return beta.git("commit-tree", tree, *parents, "-m", "test").strip()

        head = commit_tree(self.tree, "-p", self.base)
        merge = commit_tree(self.tree, "-p", self.base, "-p", head)
        self.sha = commit_tree(beta.git("rev-parse", "HEAD^{tree}").strip(), "-p", merge)
        beta.git("checkout", "-q", "--detach", self.sha)
        self.run.update(event="pull_request", head_sha=head)
        self.marker["workflow_run"]["head_sha"] = head
        self.assertEqual(self.proof()["base"], merge)
        self.run["head_sha"] = self.marker["workflow_run"]["head_sha"] = self.base
        self.assertIsNone(self.proof())

    def test_other_edits_fall_back(self):
        for file, before, after in [
            ("Cargo.lock", 'external"\nversion = "1.2.0-beta.1', 'external"\nversion = "1.2.0-beta.2'),
            ("Cargo.toml", "beta.2", "beta.3"), ("Cargo.toml", "beta.2", "beta.1"),
            ("Cargo.toml", "crates/app", "crates/other"),
            ("crates/app/Cargo.toml", "true", "true\n[features]\nx=[]"),
            ("lib.rs", "{}", "{ panic!() }"),
        ]:
            with self.subTest(file=file, after=after):
                beta.git("checkout", "-q", "--detach", self.sha)
                path = Path(file)
                path.write_text(path.read_text().replace(before, after))
                self.assertIsNone(beta.version_change(self.base, self.commit()))

    def test_unqualified_evidence_falls_back(self):
        for target, key, value in [
            (self.marker, "expired", True), (self.marker, "name", "ci-tree-" + self.tree),
            (self.marker["workflow_run"], "head_repository_id", 9),
            (self.run, "run_attempt", 2), (self.run, "conclusion", "failure"),
            (self.run, "head_sha", self.sha), (self.run, "event", "pull_request"),
            (self.run, "path", "other.yml"), (self.jobs[0], "conclusion", "skipped"),
            (self.jobs[0], "run_id", 3), (self.jobs[0], "run_attempt", 2),
            (next(j for j in self.jobs if j["name"] == "Next engine"), "steps", []),
        ]:
            with self.subTest(key=key), patch.dict(target, {key: value}):
                self.assertIsNone(self.proof())
        self.jobs.pop()
        self.assertIsNone(self.proof())


if __name__ == "__main__":
    unittest.main()
