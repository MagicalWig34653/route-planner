"""The branch `deploy` is what a server checks out: operating files only, and they work on their own."""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

FILES = {
    ".env.example",
    ".gitignore",
    "LICENSE",
    "README.md",
    "deploy/common/MANIFEST.sha256",
    "deploy/common/README.md",
    "deploy/common/check-drift.sh",
    "deploy/common/deploy-common.sh",
    "deploy/compose/admin.sh",
    "deploy/compose/backup.sh",
    "deploy/compose/compose.yaml",
    "deploy/compose/healthcheck.sh",
    "deploy/compose/lib.sh",
    "deploy/compose/restore.sh",
    "deploy/compose/settings.sh",
    "deploy/compose/setup.sh",
    "deploy/compose/update.sh",
    "deploy/lib.sh",
    "deploy/proxy/nginx.conf.example",
    "deploy/swarm/admin.sh",
    "deploy/swarm/healthcheck.sh",
    "deploy/swarm/lib.sh",
    "deploy/swarm/settings.sh",
    "deploy/swarm/setup.sh",
    "deploy/swarm/stack.yaml",
    "deploy/swarm/update.sh",
    "docs/BETRIEB.md",
    "scripts/backup-db.sh",
    "scripts/restore-db.sh",
}
UPDATE_OPTIONS = ["--tag", "--dry-run", "--rollback", "--redeploy", "--skip-backup", "--yes"]


class DeployBranch(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.folder = tempfile.TemporaryDirectory()
        cls.out = Path(cls.folder.name)
        subprocess.run([ROOT / "deploy/branch/export.sh", cls.out], check=True, capture_output=True)

    @classmethod
    def tearDownClass(cls):
        cls.folder.cleanup()

    def test_exactly_the_operating_files(self):
        found = {str(p.relative_to(self.out)) for p in self.out.rglob("*") if p.is_file()}
        self.assertEqual(found, FILES)

    def test_every_script_starts_from_the_exported_files(self):
        for name in sorted(f for f in FILES if f.endswith(".sh")):
            if name.endswith("lib.sh") or name.startswith("deploy/common/"):
                continue
            with self.subTest(name):
                self.assertTrue((self.out / name).stat().st_mode & 0o100, "not executable")
                done = subprocess.run(["bash", self.out / name, "--help"], capture_output=True, text=True)
                self.assertEqual(done.returncode, 0, done.stderr)
                self.assertTrue(done.stdout.strip())

    def test_both_updates_know_the_common_options(self):
        for way in ("compose", "swarm"):
            done = subprocess.run(["bash", self.out / f"deploy/{way}/update.sh", "--help"],
                                  capture_output=True, text=True)
            for option in UPDATE_OPTIONS:
                with self.subTest(way=way, option=option):
                    self.assertIn(option, done.stdout)

    def test_both_ways_offer_the_channel(self):
        for way in ("compose", "swarm"):
            for script, word in (("setup", "--channel"), ("settings", "ROUTE_PLANNER_CHANNEL")):
                with self.subTest(way=way, script=script):
                    done = subprocess.run(["bash", self.out / f"deploy/{way}/{script}.sh", "--help"],
                                          capture_output=True, text=True)
                    self.assertIn(word, done.stdout)

    def test_a_release_tags_the_stable_image(self):
        workflow = (ROOT / ".github/workflows/stable.yml").read_text()
        self.assertIn("types: [released]", workflow)
        self.assertIn('-t "$IMAGE:stable"', workflow)

    def test_main_is_mirrored_without_force(self):
        workflow = (ROOT / ".github/workflows/deploy-branch.yml").read_text()
        self.assertIn("deploy/branch/export.sh", workflow)
        self.assertIn("git push origin HEAD:deploy", workflow)
        self.assertNotIn("--force", workflow)


class SwarmOneOff(unittest.TestCase):
    def test_a_long_running_job_is_not_cut_off(self):
        """A database import runs as long as it needs; only a job that never starts is given up."""
        with tempfile.TemporaryDirectory() as folder:
            tools = Path(folder)
            (tools / "docker").write_text("""#!/usr/bin/env bash
case "$1 $2" in
  "service ps") n=$(($(cat "$COUNT" 2>/dev/null || echo 0) + 1)); echo "$n" >"$COUNT"
    if [ "$n" -lt 400 ]; then echo "Running 1 second ago: "; else echo "Complete 1 second ago: "; fi ;;
esac
""")
            (tools / "sleep").write_text("#!/usr/bin/env bash\n")
            for tool in ("docker", "sleep"):
                (tools / tool).chmod(0o755)
            run = subprocess.run(
                ["bash", "-c", 'set -euo pipefail; source deploy/swarm/lib.sh; one_off job image'],
                cwd=ROOT, env={**os.environ, "PATH": f"{tools}:{os.environ['PATH']}", "COUNT": str(tools / "count")},
                capture_output=True, text=True, timeout=120)
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)


if __name__ == "__main__":
    unittest.main()
