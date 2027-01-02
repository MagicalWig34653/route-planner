import sys
import tempfile
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "tools" / "ci"))
from check_docs import broken_links  # noqa: E402
from main_run import proof, tested_base  # noqa: E402
from scope import scope  # noqa: E402


class ScopeTest(unittest.TestCase):
    def test_only_markdown_is_docs(self):
        self.assertEqual(scope(["README.md", "docs/a.md\n"]), "docs")

    def test_everything_else_is_full(self):
        for name in ["Cargo.lock", ".github/workflows/ci.yml", "tools/ci/scope.py", "unknown.xyz", "docs/picture.svg"]:
            self.assertEqual(scope(["README.md", name]), "full", name)

    def test_no_files_is_full(self):
        self.assertEqual(scope([]), "full")


class MainRunTest(unittest.TestCase):
    NOW = datetime(2027, 1, 2, 12, tzinfo=timezone.utc)

    def test_compares_with_the_last_tested_commit(self):
        for green, base in [(["c3", "c1"], "c3"), (["c1"], "c1"), ([], "")]:  # c3 and c2 may have been replaced
            runs = {"workflow_runs": [{"head_sha": commit} for commit in green]}
            self.assertEqual(tested_base(["c3", "c2", "c1"], api=lambda path: runs), base)

    def proof(self, **change):
        facts = {"tree": "tree", "repository": "o/r", "age": timedelta(hours=1), "status": "ahead",
                 "files": ["app/src/a.ts"], "job": "test-scope (full)", "conclusion": "success", **change}
        answers = {
            "actions/workflows/ci.yml/runs?event=pull_request&status=success&per_page=50": {"workflow_runs": [{
                "id": 7, "html_url": "https://example.org/7", "head_sha": "head",
                "head_commit": {"tree_id": facts["tree"]},
                "head_repository": facts["repository"] and {"full_name": facts["repository"]},
                "updated_at": (self.NOW - facts["age"]).isoformat()}]},
            "compare/before...head": {"status": facts["status"],
                                      "files": [{"filename": name} for name in facts["files"]]},
            "actions/runs/7/jobs?per_page=100": {"jobs": [{"name": facts["job"], "conclusion": facts["conclusion"]}]},
        }
        return proof("before", "tree", "o/r", self.NOW, api=answers.__getitem__)

    def test_a_full_run_of_the_same_files_counts(self):
        self.assertEqual(self.proof(), "https://example.org/7")

    def test_anything_unclear_is_no_proof(self):
        for change in [{"tree": "other"}, {"repository": "fork/r"}, {"repository": None}, {"age": timedelta(hours=25)},
                       {"status": "diverged"}, {"files": ["Cargo.lock"]}, {"files": ["app/package-lock.json"]},
                       {"files": [str(number) for number in range(300)]}, {"job": "test-scope (docs)"},
                       {"conclusion": "failure"}]:
            self.assertEqual(self.proof(**change), "", change)


class LinkTest(unittest.TestCase):
    def test_reports_only_missing_relative_targets(self):
        with tempfile.TemporaryDirectory() as folder:
            Path(folder, "a.md").write_text("[ok](b.md#x) [web](https://example.org) [gone](c.md)")
            Path(folder, "b.md").write_text("")
            self.assertEqual(list(broken_links(Path(folder))), ["a.md: c.md"])


if __name__ == "__main__":
    unittest.main()
