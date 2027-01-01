"""The key and the model of the built-in AI, through setup.sh and settings.sh, with a stand-in for docker."""

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
KEY = "sk-ant-api03-Abc_def-123"
# Says yes to everything the scripts ask about a swarm; there are no secrets yet.
DOCKER = """#!/bin/sh
case "$*" in
  *ControlAvailable*) echo true ;;
  *NodeID*) echo node1 ;;
  "secret inspect"*) exit 1 ;;
  "secret create"*) cat >/dev/null ;;
esac
"""
SETUP = {
    "compose": ["--yes", "--public-url", "https://routes.example.org", "--port", "18099"],
    "swarm": ["--yes", "--public-url", "https://routes.example.org", "--port", "18099", "--db-host", "db"],
}


class DeployAi(unittest.TestCase):
    def installation(self, way):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        out = Path(folder.name) / "out"
        out.mkdir()
        subprocess.run([ROOT / "deploy/branch/export.sh", out], check=True, capture_output=True)
        bin_ = Path(folder.name) / "bin"
        bin_.mkdir()
        # What would start containers is replaced: only the values are looked at here.
        for path in (bin_ / "docker", bin_ / "curl"):
            path.write_text(DOCKER if path.name == "docker" else "#!/bin/sh\n")
        for path in (out / f"deploy/{way}/update.sh", out / f"deploy/{way}/admin.sh"):
            path.write_text("#!/bin/sh\n")
        for path in bin_.iterdir():
            path.chmod(0o755)
        (out / "key").write_text(KEY + "\n")
        (out / "password").write_text("secret\n")
        self.env = {**os.environ, "PATH": f"{bin_}:{os.environ['PATH']}"}
        return out

    def run_script(self, out, script, *args):
        return subprocess.run([out / script, *args], env=self.env, capture_output=True, text=True, stdin=subprocess.DEVNULL)

    def setup_way(self, way, *args):
        out = self.installation(way)
        extra = ["--db-password-file", str(out / "password")] if way == "swarm" else []
        args = [str(out / "key") if a == "KEY" else a for a in args]
        return out, self.run_script(out, f"deploy/{way}/setup.sh", *SETUP[way], *extra, *args)

    def values(self, out):
        return dict(line.split("=", 1) for line in (out / ".env").read_text().splitlines() if "=" in line and line[0] != "#")

    def test_patterns_work_in_every_shell_the_scripts_run_in(self):
        # Alpine, where the Swarm smoke runs them, repeats at most 255 times.
        for script in (ROOT / "deploy").rglob("*.sh"):
            for bound in re.findall(r"\{\d*,?(\d+)\}", script.read_text()):
                self.assertLessEqual(int(bound), 255, script)

    def test_setup_takes_key_and_model(self):
        for way in SETUP:
            with self.subTest(way):
                out, done = self.setup_way(way, "--ai-key-file", "KEY", "--ai-model", "claude-haiku-5-5")
                self.assertEqual(done.returncode, 0, done.stderr)
                self.assertEqual(self.values(out)["ROUTE_PLANNER_AI_KEY"], KEY)
                self.assertEqual(self.values(out)["ROUTE_PLANNER_AI_MODEL"], "claude-haiku-5-5")
                self.assertNotIn(KEY, done.stdout + done.stderr)

    def test_without_a_key_the_values_stay_empty(self):
        for way in SETUP:
            with self.subTest(way):
                out, done = self.setup_way(way)
                self.assertEqual(done.returncode, 0, done.stderr)
                self.assertEqual(self.values(out)["ROUTE_PLANNER_AI_KEY"], "")
                self.assertEqual(self.values(out)["ROUTE_PLANNER_AI_MODEL"], "")

    def test_setup_refuses_a_wrong_model_and_writes_nothing(self):
        for way in SETUP:
            with self.subTest(way):
                out, done = self.setup_way(way, "--ai-model", "a model; rm -rf /")
                self.assertNotEqual(done.returncode, 0)
                self.assertFalse((out / ".env").exists())

    def test_settings_change_them_and_never_show_the_key(self):
        for way in SETUP:
            with self.subTest(way):
                out, done = self.setup_way(way)
                script = f"deploy/{way}/settings.sh"
                changed = self.run_script(out, script, "--ai-key-file", str(out / "key"), "--set", "ROUTE_PLANNER_AI_MODEL=claude-sonnet-5-6")
                self.assertEqual(changed.returncode, 0, changed.stderr)
                self.assertEqual(self.values(out)["ROUTE_PLANNER_AI_KEY"], KEY)
                self.assertEqual(self.values(out)["ROUTE_PLANNER_AI_MODEL"], "claude-sonnet-5-6")
                shown = self.run_script(out, script)
                self.assertIn("ROUTE_PLANNER_AI_KEY=(gesetzt)", shown.stdout)
                self.assertNotIn(KEY, changed.stdout + changed.stderr + shown.stdout + shown.stderr)
                self.assertEqual(self.run_script(out, script, "--check").returncode, 0)
                wrong = self.run_script(out, script, "--set", "ROUTE_PLANNER_AI_KEY=two words")
                self.assertNotEqual(wrong.returncode, 0)
                self.assertNotIn("two words", wrong.stdout + wrong.stderr)
                self.assertEqual(self.values(out)["ROUTE_PLANNER_AI_KEY"], KEY)
                # Empty takes it away again: the stand-in answers.
                self.assertEqual(self.run_script(out, script, "--set", "ROUTE_PLANNER_AI_KEY=").returncode, 0)
                self.assertEqual(self.values(out)["ROUTE_PLANNER_AI_KEY"], "")


if __name__ == "__main__":
    unittest.main()
