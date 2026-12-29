"""The branch `deploy` is what a server checks out: operating files only, and they work on their own."""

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

    def test_main_is_mirrored_without_force(self):
        workflow = (ROOT / ".github/workflows/deploy-branch.yml").read_text()
        self.assertIn("deploy/branch/export.sh", workflow)
        self.assertIn("git push origin HEAD:deploy", workflow)
        self.assertNotIn("--force", workflow)


if __name__ == "__main__":
    unittest.main()
