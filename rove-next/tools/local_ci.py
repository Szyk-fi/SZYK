#!/usr/bin/env python3
"""Run the ROVE Next quality gate on this machine and record the result on GitHub.

Stands in for .github/workflows/rove-next.yml while GitHub Actions cannot run
(the hosted runners refuse jobs when the account's billing is blocked). It runs
the exact same gate, `harness/check.py full`, on a clean checkout of one commit,
then posts a commit status named `local-ci/<os>` so pull requests show whether
that exact revision passed on Linux and on macOS.

Usage, from anywhere inside the repository:
    python3 rove-next/tools/local_ci.py                 # the current HEAD
    python3 rove-next/tools/local_ci.py origin/gpt/rove-next
    python3 rove-next/tools/local_ci.py HEAD --no-status

A clean detached worktree is used so uncommitted edits never leak into a
result that is then attributed to a commit. The log is kept next to the
repository in `.local-ci/` (gitignored by being outside the tracked tree).
Posting needs the `gh` CLI signed in with access to the repository.
"""
import argparse
import datetime
import json
import pathlib
import platform
import shutil
import subprocess
import sys
import tempfile

REPO = pathlib.Path(__file__).resolve().parents[2]


def git(*args, cwd=REPO):
    return subprocess.run(["git", *args], cwd=cwd, check=True,
                          capture_output=True, text=True).stdout.strip()


def repo_slug():
    url = git("remote", "get-url", "origin")
    tail = url.split("github.com", 1)[-1].lstrip(":/")
    if tail.endswith(".git"):
        tail = tail[:-4]
    if "/git/" in tail:  # proxied remotes look like host/git/owner/name
        tail = tail.split("/git/", 1)[1]
    return tail


def post_status(slug, sha, state, context, description):
    if shutil.which("gh") is None:
        print("gh not found: status not posted", file=sys.stderr)
        return False
    body = json.dumps({"state": state, "context": context,
                       "description": description[:140]})
    result = subprocess.run(
        ["gh", "api", "-X", "POST", f"repos/{slug}/statuses/{sha}", "--input", "-"],
        input=body, text=True, capture_output=True)
    if result.returncode:
        print("status not posted:", result.stderr.strip(), file=sys.stderr)
        return False
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("ref", nargs="?", default="HEAD")
    parser.add_argument("--no-status", action="store_true",
                        help="run the gate but do not post a commit status")
    parser.add_argument("--mode", choices=("fast", "full"), default="full")
    args = parser.parse_args()

    sha = git("rev-parse", f"{args.ref}^{{commit}}")
    system = {"Darwin": "macos", "Linux": "linux"}.get(platform.system(),
                                                       platform.system().lower())
    context = f"local-ci/{system}"
    slug = repo_slug()
    logs = REPO.parent / ".local-ci"
    logs.mkdir(exist_ok=True)
    stamp = datetime.datetime.now().strftime("%Y%m%dT%H%M%S")
    log_path = logs / f"{sha[:10]}-{system}-{stamp}.log"

    if not args.no_status:
        post_status(slug, sha, "pending", context, "quality gate running")

    work = pathlib.Path(tempfile.mkdtemp(prefix="rove-local-ci-"))
    tree = work / "tree"
    started = datetime.datetime.now()
    try:
        git("worktree", "add", "--detach", str(tree), sha)
        # Same submodules as a fresh CI checkout would see (none are needed by
        # rove-next today, but keep parity if that changes).
        subprocess.run(["git", "submodule", "update", "--init", "--recursive"],
                       cwd=tree, capture_output=True)
        with open(log_path, "w") as log:
            log.write(f"commit {sha}\nhost {platform.platform()}\n")
            log.flush()
            gate = subprocess.run(
                [sys.executable, "harness/check.py", args.mode],
                cwd=tree / "rove-next", stdout=log, stderr=subprocess.STDOUT)
            code = gate.returncode
            # The device layer is its own workspace (audio, MIDI and UI
            # crates the core allow-list does not admit). Same bar: format,
            # tests, clippy with warnings as errors, plus the headless build.
            device = tree / "rove-next" / "device"
            if code == 0 and device.is_dir():
                for cmd in (["cargo", "fmt", "--check"],
                            ["cargo", "test", "--locked"],
                            ["cargo", "clippy", "--locked", "--all-targets", "--", "-D", "warnings"],
                            ["cargo", "clippy", "--locked", "--no-default-features",
                             "--all-targets", "--", "-D", "warnings"]):
                    log.write("+ (device) " + " ".join(cmd) + "\n")
                    log.flush()
                    code = subprocess.run(cmd, cwd=device, stdout=log,
                                          stderr=subprocess.STDOUT).returncode
                    if code:
                        break
    finally:
        subprocess.run(["git", "worktree", "remove", "--force", str(tree)],
                       cwd=REPO, capture_output=True)
        shutil.rmtree(work, ignore_errors=True)

    minutes = (datetime.datetime.now() - started).total_seconds() / 60
    state = "success" if code == 0 else "failure"
    description = (f"harness/check.py {args.mode} + device "
                   f"{'passed' if code == 0 else f'failed (exit {code})'} "
                   f"in {minutes:.0f} min on {platform.node() or system}")
    print(f"{state}: {description}\nlog: {log_path}")
    if not args.no_status:
        post_status(slug, sha, state, context, description)
    return code


if __name__ == "__main__":
    sys.exit(main())
