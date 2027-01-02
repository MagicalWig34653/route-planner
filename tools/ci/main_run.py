"""What a push to main has to test: main_run.py <commit before the push> writes `base` and `reused` to GITHUB_OUTPUT.

base: the last commit of main with a green run. A push that waits is replaced by the next one (concurrency in ci.yml);
compared with the commit right before it, the changes of a replaced push would never be tested.
reused: the pull request run that already tested exactly these files, so nothing runs twice for them.
Empty values mean a full run.
"""

import json
import os
import subprocess
import sys
from datetime import datetime, timedelta, timezone

# Only main stores caches that every branch can read, so new lock files always run here.
LOCKS = {"Cargo.lock", "app/package-lock.json"}


def output(*command):
    return subprocess.run(command, capture_output=True, text=True, check=True).stdout


def github(path):
    return json.loads(output("gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}"))


def tested_base(ancestors, api=github):
    """The newest of these commits of main (newest first) that has a green run of its own, or ""."""
    runs = api("actions/workflows/ci.yml/runs?branch=main&event=push&status=success&per_page=100")["workflow_runs"]
    green = {run["head_sha"] for run in runs}
    return next((commit for commit in ancestors if commit in green), "")


def proof(before, tree, repository, now, api=github):
    """Address of the full pull request run that tested exactly the files `tree` on top of `before`, or "".

    The branch has to contain `before`: only then the merge that its run tested is the branch itself.
    """
    for run in api("actions/workflows/ci.yml/runs?event=pull_request&status=success&per_page=50")["workflow_runs"]:
        if run["head_commit"]["tree_id"] != tree or (run["head_repository"] or {}).get("full_name") != repository:
            continue
        if now - datetime.fromisoformat(run["updated_at"].replace("Z", "+00:00")) > timedelta(hours=24):
            continue
        change = api(f"compare/{before}...{run['head_sha']}")
        files = {file["filename"] for file in change["files"]}
        if change["status"] != "ahead" or len(files) >= 300 or files & LOCKS:  # GitHub lists at most 300 files
            continue
        jobs = api(f"actions/runs/{run['id']}/jobs?per_page=100")["jobs"]
        if any(job["name"] == "test-scope (full)" and job["conclusion"] == "success" for job in jobs):
            return run["html_url"]
    return ""


def main(before):
    base = reused = ""
    try:
        base = tested_base(output("git", "rev-list", "--first-parent", "-n", "100", before).split())
        tree = output("git", "rev-parse", "HEAD^{tree}").strip()
        reused = proof(before, tree, os.environ["GITHUB_REPOSITORY"], datetime.now(timezone.utc))
    except (subprocess.CalledProcessError, KeyError, TypeError, ValueError) as error:
        print(f"the earlier runs could not be read, so everything runs: {error!r}")
    lines = f"base={base}\nreused={reused}\n"
    print(lines, end="")
    with open(os.environ["GITHUB_OUTPUT"], "a") as file:
        file.write(lines)


if __name__ == "__main__":
    main(sys.argv[1])
