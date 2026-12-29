"""Render Actions job metadata and existing test reports as GitHub step summaries."""

import argparse
from datetime import datetime
from html import escape
import json
from pathlib import Path
import re
import shlex
import subprocess
import xml.etree.ElementTree as ET


def code(value):
    return f"<code>{escape(str(value))}</code>"


def minutes(seconds):
    return f"{seconds / 60:.1f} min"


def github(path):
    return json.loads(subprocess.check_output(["gh", "api", path]))


def report_jobs(repo, run, attempt, lane):
    endpoint = f"repos/{repo}/actions/runs/{run}/attempts/{attempt}"
    start = datetime.fromisoformat(github(endpoint)["run_started_at"].replace("Z", "+00:00"))
    pages = json.loads(subprocess.check_output(["gh", "api", "--paginate", "--slurp",
                                                f"{endpoint}/jobs?per_page=100"]))
    jobs = [job for page in pages for job in page["jobs"]]
    completed = [job for job in jobs if job.get("runner_name") and job.get("started_at")
                 and job.get("completed_at") and job.get("conclusion") not in (None, "skipped")]
    print(f"### CI results · {code(lane)} · attempt {attempt}\n")
    timings = []
    failures = []
    for job in completed:
        began = datetime.fromisoformat(job["started_at"].replace("Z", "+00:00"))
        ended = datetime.fromisoformat(job["completed_at"].replace("Z", "+00:00"))
        timings.append((began, ended, job))
        for step in job.get("steps", []):
            if step["conclusion"] == "failure" and step.get("completed_at"):
                failures.append((step["completed_at"], job["name"], step["name"],
                                 f"{job['html_url']}#step:{step['number']}:1"))
    if timings:
        seconds = sum((ended - began).total_seconds() for began, ended, _ in timings)
        elapsed = (max(ended for _, ended, _ in timings) - start).total_seconds()
        print(f"Runner time: **{minutes(seconds)}** across completed jobs. "
              f"Elapsed through their completion: **{minutes(elapsed)}**.")
    if failures:
        when, job, step, url = min(failures)
        delay = (datetime.fromisoformat(when.replace("Z", "+00:00")) - start).total_seconds()
        print(f"\nFirst failed step after {minutes(delay)}: {code(job)} / {code(step)}. [Open log]({url})")
        hints = {
            "Clippy": "cargo clippy --workspace --all-targets -- -D warnings",
            "Cargo deny": "cargo deny check",
            "Lint pull request commits": "npx commitlint --from <base-sha> --to HEAD",
            "New Clippy allow policy": "python3 scripts/check_new_clippy_allows.py --base <base-sha>",
            "Validate changed progress records on light PRs": "cargo xtask progress check",
            "Architecture lint": "cargo xtask architecture-lint",
            "Hydration lint": "cargo xtask hydration-lint -p ersatzrs-web",
            "Run cargo fmt --all -- --check": "cargo fmt --all -- --check",
        }
        local = hints.get(step)
        if "worker lockfile" in step or "Audit worker lockfile" in job:
            local = "bash scripts/release/audit-next-worker.sh <candidate-manifest>"
            print("\nUse cargo-deny 0.21.0 and the candidate manifest shown in the audit log.")
        if local:
            print(f"\nLocal check: {code(local)}")
        elif "Playwright" in job or job.split(" / ")[-1] in ("Test", "Teletext 1.5", "Teletext 2.5", "Next engine"):
            print("\nSee the failed job's test summary for case names and local reproduction commands.")
    print("\nStart offsets include both dependencies and runner waits.\n")
    print("| Job | Start after | Execution | Result |\n|---|---:|---:|---|")
    for began, ended, job in sorted(timings, key=lambda row: row[0]):
        offset = minutes((began - start).total_seconds())
        runtime = minutes((ended - began).total_seconds())
        print(f"| [{escape(job['name'])}]({job['html_url']}) | {offset} | {runtime} | {escape(job['conclusion'])} |")
    skipped = [code(job["name"]) for job in jobs if job["conclusion"] == "skipped"]
    if skipped:
        print("\nSkipped: " + ", ".join(skipped))


def report_tests(rows):
    if not rows:
        print("No executed tests in this report.")
        return
    failed = [row for row in rows if row[2]]
    print(f"Executed cases: **{len(rows)}**. Unexpected or flaky: **{len(failed)}**.")
    for name, _, _, command in failed[:10]:
        print(f"\n{code(name)} · local reproduction: {code(shlex.join(command))}")
    print("\nSlowest cases:\n")
    for name, duration, _, _ in sorted(rows, key=lambda row: row[1], reverse=True)[:5]:
        print(f"- {duration:.1f}s · {code(name)}")


def junit_rows(path, runtime=False):
    for case in ET.parse(path).iter("testcase"):
        if case.find("skipped") is not None:
            continue
        name = case.attrib["name"]
        binary = case.attrib["classname"]
        failed = case.find("failure") is not None or case.find("error") is not None
        options = ["--run-ignored", "all", "--test-threads", "1"] if runtime else []
        yield (f"{binary} · {name}", float(case.get("time", 0)), failed,
               ["./run.sh", "test", "-p", binary.split("::")[0], *options, name])


def browser_rows(suites):
    for suite in suites:
        yield from browser_rows(suite.get("suites", []))
        for spec in suite.get("specs", []):
            for test in spec["tests"]:
                if test["status"] == "skipped":
                    continue
                path = Path(spec["file"])
                if path.parts[:2] != ("tests", "e2e"):
                    path = Path("tests/e2e") / path
                project = test["projectName"]
                duration = sum(max(0, result["duration"]) for result in test["results"])
                yield (f"{project} · {spec['title']}", duration / 1000, test["status"] != "expected",
                       ["scripts/e2e/playwright-e2e.sh", f"{path}:{spec['line']}", f"--project={project}",
                        "--grep", re.escape(spec["title"]) + "$"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    jobs = commands.add_parser("jobs")
    jobs.add_argument("repo")
    jobs.add_argument("run", type=int)
    jobs.add_argument("attempt", type=int)
    jobs.add_argument("lane")
    junit = commands.add_parser("junit")
    junit.add_argument("report", type=Path)
    junit.add_argument("--runtime", action="store_true", help="include ignored runtime cases in reproductions")
    commands.add_parser("playwright").add_argument("report", type=Path)
    args = parser.parse_args()
    if args.command == "jobs":
        report_jobs(args.repo, args.run, args.attempt, args.lane)
    elif args.command == "junit":
        if args.runtime:
            print("Local runtime tests require the staged runtimes and fixture environment from the job log.\n")
        report_tests(list(junit_rows(args.report, args.runtime)))
    else:
        report_tests(list(browser_rows(json.loads(args.report.read_text())["suites"])))
