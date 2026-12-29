#!/usr/bin/env python3
"""Regression tests for the capacity-proof gate (scripts/ci-capacity-proofs.py)."""

import importlib.util
import json
import os
import re
import subprocess
import tempfile
import textwrap
import tomllib
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("ci_capacity", ROOT / "scripts/ci-capacity-proofs.py")
capacity = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(capacity)


class CapacityProofs(unittest.TestCase):
    def test_four_cpus_skip_and_more_run(self):
        self.assertFalse(capacity.capable(4))
        self.assertTrue(capacity.capable(5))
        self.assertTrue(capacity.capable(24))

    def test_every_listed_case_exists(self):
        sources = "\n".join(path.read_text() for path in (ROOT / "crates/ersatzrs-infra/src").rglob("*.rs"))
        for name in capacity.NEXT_TESTS:
            with self.subTest(name=name):
                self.assertIn(f"fn {name.rsplit('::', 1)[1]}(", sources)
        specs = "\n".join(path.read_text() for path in (ROOT / "tests/e2e").glob("*.spec.ts"))
        for title in capacity.BROWSER_TITLES:
            with self.subTest(title=title):
                self.assertIn(f"test('{title}'", specs)

    def test_filters_name_exactly_the_listed_cases(self):
        self.assertEqual(capacity.nextest_exclude(),
                         "not (" + " | ".join(f"test(={n})" for n in capacity.NEXT_TESTS) + ")")
        pattern = re.compile(capacity.browser_grep())
        for title in capacity.BROWSER_TITLES:
            self.assertTrue(pattern.search(f"channel-watch.spec.ts {title}"))
        self.assertFalse(pattern.search("finding 09 decodes compact PNG in a full native broadcast graph"))

    def test_next_slots_and_exclusive_budget_keep_the_ci_profile(self):
        self.assertEqual([capacity.next_threads(n) for n in (4, 5, 23, 24, 48)], [1, 1, 1, 2, 2])
        config = tomllib.loads(capacity.next_config())
        ci = config["profile"]["ci"]
        self.assertEqual(ci.pop("scripts"), [{"filter": "all()", "run-wrapper": "next-case"}])
        self.assertEqual(ci.pop("overrides"), [{
            "filter": " | ".join(f"test(={name})" for name in capacity.NEXT_TESTS),
            "threads-required": "num-test-threads",
        }])
        self.assertEqual(ci, tomllib.loads((ROOT / ".config/nextest.toml").read_text())["profile"]["ci"])

    def test_wrapper_isolates_each_case_and_preserves_args_and_failure(self):
        config = tomllib.loads(capacity.next_config())
        command = config["scripts"]["wrapper"]["next-case"]["command"]
        self.assertEqual(command["relative-to"], "workspace-root")
        wrapper = ROOT / command["command-line"]
        with tempfile.TemporaryDirectory() as tmp:
            roots = set()
            for _ in range(2):
                result = subprocess.run([wrapper, "bash", "-c", """
                    set -eu
                    [[ "$1" == "one argument" ]]
                    [[ -d "$TMPDIR" && ! -e "$ERSATZRS_APP_DATA_DIR" ]]
                    echo "$TMPDIR" "$ERSATZRS_APP_DATA_DIR" "$ERSATZRS_APP_STATE_DIR"
                    mkdir "$ERSATZRS_APP_DATA_DIR" "$ERSATZRS_APP_STATE_DIR"
                    exit 42
                """, "case", "one argument"], env=dict(os.environ, TMPDIR=tmp),
                    capture_output=True, text=True)
                self.assertEqual(result.returncode, 42, result.stderr)
                root, data, state = map(Path, result.stdout.split())
                self.assertEqual(root.parent, Path(tmp))
                self.assertEqual((data, state), (root / "app-data", root / "state"))
                roots.add(root)
            self.assertEqual(len(roots), 2)

    def test_next_report_must_prove_the_gap_and_applicable_capacity_cases(self):
        with tempfile.TemporaryDirectory() as tmp:
            report = Path(tmp) / "junit.xml"
            suite = ET.Element("testsuite")
            ET.SubElement(suite, "testcase", classname="ersatzrs-infra", name=capacity.BACKGROUND_GAP)
            ET.ElementTree(suite).write(report)
            capacity.verify_next(report, cpus=4)
            with self.assertRaises(ValueError):
                capacity.verify_next(report, cpus=24)
            for name in capacity.NEXT_TESTS:
                ET.SubElement(suite, "testcase", classname="ersatzrs-infra", name=name)
            ET.ElementTree(suite).write(report)
            capacity.verify_next(report, cpus=24)
            for case in list(suite):
                for tag in ("skipped", "error", "failure"):
                    marker = ET.SubElement(case, tag)
                    ET.ElementTree(suite).write(report)
                    with self.assertRaises(ValueError):
                        capacity.verify_next(report, cpus=24)
                    case.remove(marker)
            suite.remove(suite[0])
            ET.ElementTree(suite).write(report)
            with self.assertRaises(ValueError):
                capacity.verify_next(report, cpus=24)

    def test_report_names_the_skipped_cases_and_cpu_count(self):
        text = capacity.report("next", cpus=4)
        self.assertIn("4 CPUs", text)
        for name in capacity.NEXT_TESTS:
            self.assertIn(name, text)
        self.assertIn(capacity.BROWSER_TITLES[0], capacity.report("browser", cpus=4))

    def test_workflow_applies_the_gate_only_when_incapable(self):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        next_step = workflow.split("name: Next components, real-engine decoding and HTTP EOF", 1)[1].split("\n      - name:", 1)[0]
        self.assertIn("if ! python3 scripts/ci-capacity-proofs.py capable; then", next_step)
        self.assertIn('filter="($filter) & $(python3 scripts/ci-capacity-proofs.py nextest-exclude)"', next_step)
        self.assertIn('--config-file "$config" --test-threads "$threads" --run-ignored all -E "$filter"', next_step)
        self.assertIn('ci-capacity-proofs.py next-config', next_step)
        self.assertIn('ci-capacity-proofs.py next-threads', next_step)
        self.assertNotIn('not test(=next_engine::', next_step)
        verification = next_step.rsplit('if [[ "$NEXT_CASE_SET" == all ]]; then', 1)[1]
        self.assertIn('ci-capacity-proofs.py verify-next "$report"', verification.split("fi", 1)[0])
        browser_step = workflow.split("name: Playwright E2E suite or bounded fixture recovery", 1)[1].split("\n      - name:", 1)[0]
        self.assertIn("! python3 scripts/ci-capacity-proofs.py capable", browser_step)
        self.assertIn('--grep-invert "$(python3 scripts/ci-capacity-proofs.py browser-grep)"', browser_step)
        self.assertLess(browser_step.index("--grep-invert"), browser_step.index("host-lock.py"))

    def test_capacity_signal_requires_unfiltered_capable_selection(self):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        # Exercise the actual runner branches with a controlled capability probe.
        stub = """
        python3() { [[ "$2" != capable || "$CAPABLE" == yes ]]; }
        unset PR_GENERAL_FILTER BROWSER_ONLY
        GITHUB_OUTPUT=/dev/stdout
        GITHUB_STEP_SUMMARY=/dev/null
        """
        for step, cases in [
            ("next_components", [
                ("NEXT_CASE_SET=all", True), ("NEXT_CASE_SET=subtitle-nul", False),
            ]),
            ("browser_tests", [
                ("BROWSER_SUITE=general BROWSER_ONLY=none", True),
                ("BROWSER_SUITE=general BROWSER_ONLY=both", False),
                ("BROWSER_SUITE=general PR_GENERAL_FILTER=partial", False),
                ("BROWSER_SUITE=smoke", False), ("BROWSER_SUITE=1.5", False),
            ]),
        ]:
            block = workflow.split(f"id: {step}\n", 1)[1]
            gate = re.search(r"^          if [^\n]*(?:ci-capacity-proofs\.py capable|BROWSER_SUITE[^\n]*!= smoke).*?^          fi$",
                             block, re.M | re.S)[0]
            self.assertIn(f"Confirm capacity coverage\n        if: steps.{step}.outputs.capacity == 'true'", block)
            for settings, full in cases:
                for capable in ("yes", "no"):
                    with self.subTest(settings=settings, capable=capable):
                        script = f"{stub}\nCAPABLE={capable} {settings}\n{gate}"
                        result = subprocess.run(["bash", "-ec", script], check=True, capture_output=True, text=True)
                        self.assertEqual("capacity=true" in result.stdout, full and capable == "yes")

    def test_weekly_skip_requires_capacity_in_next_and_both_general_browsers(self):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        code = textwrap.dedent(workflow.split("- id: duplicate", 1)[1].split("script: |\n", 1)[1]
                               .split("\n      - ", 1)[0])
        harness = r"""
        const code = require('fs').readFileSync(0, 'utf8');
        const AsyncFunction = Object.getPrototypeOf(async function(){}).constructor;
        const select = new AsyncFunction('github','context','core',code);
        const context = {eventName:'schedule',sha:'main',repo:{owner:'fixture',repo:'repo'}};
        const jobs = ['Next engine','Playwright E2E (general, chromium)','Playwright E2E (general, firefox)'];
        async function lane(wrapper, missing, outcome) {
          const run = {id:123,path:'.github/workflows/' + (wrapper ? 'full-verification.yml' : 'ci.yml'),
            event:'workflow_dispatch',head_repository:{full_name:'fixture/repo'},status:'completed',conclusion:'success'};
          const github = {rest:{
            git:{getCommit:async()=>({data:{tree:{sha:'exact'}}})},
            actions:{listArtifactsForRepo:'artifacts',getWorkflowRun:async()=>({data:run})}},
            paginate:async (route,args) => {
              if (route === 'artifacts' && args.name === 'ci-full-exact') return [{expired:false,workflow_run:{id:123}}];
              if (args.run_id !== 123 || args.filter !== 'latest' || outcome === 'unavailable') throw Error();
              return jobs.map((name,i)=>({name:(wrapper?'verify / ':'')+name,conclusion:'success',
                steps:i===missing && !outcome ? [] : [{name:'Confirm capacity coverage',
                  conclusion:i===missing ? outcome : 'success'}]}));
            }};
          const output = {};
          await select(github,context,{setOutput:(k,v)=>output[k]=v,notice:()=>{},warning:()=>{}});
          return output;
        }
        (async()=>{
          for (const wrapper of [true,false]) {
            if ((await lane(wrapper)).lane !== 'skip') throw Error('Complete run was repeated');
            for (const i of jobs.keys()) for (const outcome of [null,'skipped','failure','unavailable']) {
              const result = await lane(wrapper,i,outcome);
              if (result.lane !== 'full' || result.tree !== 'exact') throw Error('Unproven weekly skip');
            }
          }
        })().catch(error=>{console.error(error);process.exitCode=1;});
        """
        subprocess.run(["node", "-e", harness], input=code, check=True, text=True)


if __name__ == "__main__":
    unittest.main()
