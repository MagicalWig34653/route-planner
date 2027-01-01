import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools" / "licenses"))
import collect  # noqa: E402


def write(root, files):
    for name, text in files.items():
        path = Path(root, name)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    return Path(root)


class Licenses(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def test_finds_texts_also_of_vendored_code_but_not_source_files(self):
        folder = write(self.root, {"LICENSE-MIT": "mit", "vendor/COPYING": "c", "src/license.rs": "code",
                                   "tests/LICENSE": "test data"})
        self.assertEqual([text for _, text in collect.license_texts(folder)], ["mit", "c"])

    def test_a_package_without_a_text_stops_the_build(self):
        folder = write(self.root, {"NOTICE": "only a notice"})
        with self.assertRaisesRegex(SystemExit, "no license text.*silent 1.0"):
            collect.page([collect.package("silent", "1.0", "MIT", [], folder, self.root / "texts")], [])

    def test_a_checked_in_text_stands_in(self):
        write(self.root, {"texts/silent.txt": "kept here", "empty/readme": ""})
        entry = collect.package("silent", "1.0", "MIT", [], self.root / "empty", self.root / "texts")
        self.assertIn("kept here", collect.page([entry], []))

    def test_each_text_appears_once_with_everybody_it_belongs_to(self):
        folder = write(self.root, {"a/LICENSE": "same <text>", "b/LICENSE": "same <text>"})
        entries = [collect.package(name, "1", "MIT", [], folder / name, folder) for name in "ab"]
        page = collect.page(entries, [("Fixed part", "fixed text")])
        self.assertEqual(page.count("same &lt;text&gt;"), 1)
        self.assertIn("a 1, b 1", page)
        self.assertIn("fixed text", page)

    def test_npm_takes_what_is_installed_for_running_and_what_the_bundler_used(self):
        write(self.root, {
            "package-lock.json": json.dumps({"packages": {
                "": {}, "node_modules/run": {}, "node_modules/tool": {"dev": True}, "node_modules/used": {"dev": True}}}),
            "bundled-packages.json": json.dumps(["node_modules/used"]),
            "node_modules/run/package.json": '{"name": "run", "version": "1", "license": "ISC"}',
            "node_modules/run/LICENSE": "r",
            "node_modules/used/package.json": '{"name": "used", "version": "2", "license": "MIT"}',
            "node_modules/used/LICENSE": "u",
        })
        self.assertEqual([entry["name"] for entry in collect.npm_packages(self.root, self.root)], ["run", "used"])


if __name__ == "__main__":
    unittest.main()
