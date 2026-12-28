import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "tools" / "ci"))
from check_docs import broken_links  # noqa: E402
from scope import scope  # noqa: E402


class ScopeTest(unittest.TestCase):
    def test_only_markdown_is_docs(self):
        self.assertEqual(scope(["README.md", "docs/a.md\n"]), "docs")

    def test_everything_else_is_full(self):
        for name in ["Cargo.lock", ".github/workflows/ci.yml", "tools/ci/scope.py", "unknown.xyz", "docs/picture.svg"]:
            self.assertEqual(scope(["README.md", name]), "full", name)

    def test_no_files_is_full(self):
        self.assertEqual(scope([]), "full")


class LinkTest(unittest.TestCase):
    def test_reports_only_missing_relative_targets(self):
        with tempfile.TemporaryDirectory() as folder:
            Path(folder, "a.md").write_text("[ok](b.md#x) [web](https://example.org) [gone](c.md)")
            Path(folder, "b.md").write_text("")
            self.assertEqual(list(broken_links(Path(folder))), ["a.md: c.md"])


if __name__ == "__main__":
    unittest.main()
