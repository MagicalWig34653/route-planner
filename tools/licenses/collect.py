#!/usr/bin/env python3
"""Write one page with the license texts of everything in the image. Fails when a package has none.

A package that ships no text gets one checked in as texts/<name>.txt next to this file.
"""

import argparse
import html
import json
import os
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TEXT_NAME = re.compile(r"^(licen[cs]es?|copying|copyright|unlicense|notice)([-_.].*)?$", re.IGNORECASE)
SOURCE_SUFFIXES = {".rs", ".py", ".js", ".ts", ".c", ".h", ".sh"}
# Never part of what is built.
SKIPPED = {"tests", "test", "benches", "examples", "target", "node_modules", ".git"}
# What is linked into which program. Only what these roots depend on normally ends up in the image.
RUST_PROGRAMS = [
    ("route-planner", "x86_64-unknown-linux-gnu"),
    ("route-planner", "aarch64-unknown-linux-gnu"),
    ("router-wasm", "wasm32-unknown-unknown"),
]


def license_texts(folder, recursive=True):
    """(path, text) of the license files of a package, vendored code included."""
    found = []
    for path, folders, files in os.walk(folder):
        folders[:] = sorted(f for f in folders if f not in SKIPPED) if recursive else []
        inside = any(TEXT_NAME.match(part) for part in Path(path).relative_to(folder).parts)
        for name in sorted(files):
            if (inside or TEXT_NAME.match(name)) and Path(name).suffix.lower() not in SOURCE_SUFFIXES:
                file = Path(path, name)
                found.append((file.relative_to(folder), file.read_text("utf-8", errors="replace").strip()))
    return found


def package(name, version, license_id, authors, folder, checked_in, root=None):
    """One package with its texts. `root`: the repository it was taken from, whose texts apply to it too."""
    found = license_texts(folder)
    if root and root != folder:
        found += license_texts(root, recursive=False)
    texts = [text for _, text in found if text]
    # A notice alone is not a license.
    if not any(text and not path.name.lower().startswith("notice") for path, text in found):
        spare = Path(checked_in, f"{name.replace('/', '__')}.txt")
        texts = [spare.read_text("utf-8").strip(), *texts] if spare.is_file() else []
    return {"name": name, "version": version, "license": license_id, "authors": authors, "texts": texts}


def npm_packages(app, checked_in):
    """Installed for running (package-lock.json) plus whatever else the bundler put into the app."""
    lock = json.loads(Path(app, "package-lock.json").read_text())["packages"]
    used = json.loads(Path(app, "bundled-packages.json").read_text())
    folders = {folder for folder, entry in lock.items() if folder and not entry.get("dev")} | set(used)
    result = []
    for folder in sorted(folders):
        path = Path(app, folder)
        # Optional packages for other platforms are in the lock but not installed, so not shipped either.
        if not (path / "package.json").is_file() and lock.get(folder, {}).get("optional"):
            continue
        data = json.loads((path / "package.json").read_text())
        author = data.get("author") or []
        author = [author.get("name", "") if isinstance(author, dict) else author] if author else []
        result.append(package(data["name"], data["version"], data.get("license", ""), author, path, checked_in))
    return result


def cargo_packages(checked_in):
    result = {}
    for program, target in RUST_PROGRAMS:
        metadata = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target], cwd=ROOT))
        packages = {p["id"]: p for p in metadata["packages"]}
        nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
        todo = [i for i in metadata["workspace_members"] if packages[i]["name"] == program]
        seen = set()
        while todo:
            current = todo.pop()
            data = packages[current]
            # A macro runs while compiling, neither it nor what it needs is linked in.
            if current in seen or any("proc-macro" in t["kind"] for t in data["targets"]):
                continue
            seen.add(current)
            todo += [d["pkg"] for d in nodes[current]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
        for current in seen - set(metadata["workspace_members"]):
            data = packages[current]
            folder = Path(data["manifest_path"]).parent
            root = None
            if (data["source"] or "").startswith("git+"):
                root = next((p for p in [folder, *folder.parents] if (p / ".git").exists()), None)
            result[current] = package(data["name"], data["version"], data["license"] or "", data["authors"],
                                      folder, checked_in, root)
    return sorted(result.values(), key=lambda p: (p["name"], p["version"]))


def fixed_parts():
    """What is in the image without being a package."""
    def read(path):
        return (ROOT / path).read_text("utf-8").strip()

    return [
        ("BRouter: Routing-Profile und Wegenetz-Format (MIT)", read("crates/router-wasm/profiles/LICENSE-brouter.txt")),
        ("Schrift der Karte: Noto Sans (SIL Open Font License 1.1)", read("app/public/fonts/OFL.txt")),
        ("Länderliste: IP Geolocation by DB-IP (CC BY 4.0)",
         "IP to Country Lite database by DB-IP, https://db-ip.com\n"
         "Licensed under the Creative Commons Attribution 4.0 International License:\n"
         "https://creativecommons.org/licenses/by/4.0/legalcode"),
    ]


def page(packages, parts):
    missing = [f"{p['name']} {p['version']} ({p['license']})" for p in packages if not p["texts"]]
    if missing:
        raise SystemExit("no license text, add tools/licenses/texts/<name>.txt for: " + ", ".join(missing))
    owners = {}
    for p in packages:
        for text in p["texts"]:
            owners.setdefault(text, {})[f"{p['name']} {p['version']}"] = None
    e = html.escape
    lines = [f"<li>{e(p['name'])} {e(p['version'])}: {e(p['license'])}"
             + (f" – {e(', '.join(p['authors']))}" if p["authors"] else "") + "</li>" for p in packages]
    sections = [f"<h2>{e(title)}</h2>\n<pre>{e(text)}</pre>" for title, text in parts]
    sections.append("<h2>Bausteine</h2>\n<ul>\n" + "\n".join(lines) + "\n</ul>\n<h2>Ihre Lizenztexte</h2>")
    sections += [f"<h3>{e(', '.join(names))}</h3>\n<pre>{e(text)}</pre>" for text, names in owners.items()]
    return TEMPLATE.replace("__SECTIONS__", "\n".join(sections))


TEMPLATE = """<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>Lizenzen · Routenplaner</title>
<style>
body { font: 1rem/1.5 system-ui, sans-serif; max-width: 46rem; margin: 0 auto; padding: 1rem 1.1rem 3rem; overflow-wrap: anywhere; }
h1 { font-size: 1.7rem; }
h2 { font-size: 1.15rem; margin-top: 2rem; }
h3 { font-size: 0.95rem; margin-top: 1.6rem; }
pre { font-size: 0.8rem; white-space: pre-wrap; }
ul { padding-left: 1.2rem; font-size: 0.9rem; }
a { color: inherit; }
</style>
</head>
<body>
<p><a href="/">← Zur Karte</a></p>
<h1>Lizenzen</h1>
<p>Der Routenplaner steht unter der <a href="https://github.com/MagicalWig34653/route-planner/blob/main/LICENSE">AGPL-3.0</a>,
der <a href="https://github.com/MagicalWig34653/route-planner">Quelltext ist öffentlich</a>. Er enthält Arbeit anderer,
deren Lizenztexte hier stehen.</p>
<p>Dazu kommen die <a href="/licenses-rust.html">Standardbibliothek von Rust</a> und die Debian-Pakete des Grundsystems.
Deren Texte liegen im Image unter <code>/usr/share/doc</code> und <code>/usr/share/common-licenses</code>.</p>
__SECTIONS__
</body>
</html>
"""


def main():
    arguments = argparse.ArgumentParser(description=__doc__)
    arguments.add_argument("out", type=Path, help="folder of the built app")
    options = arguments.parse_args()
    checked_in = Path(__file__).resolve().parent / "texts"
    packages = cargo_packages(checked_in) + npm_packages(ROOT / "app", checked_in)
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    std = Path(sysroot, "share/doc/rust")
    parts = fixed_parts() + [
        (f"Standardbibliothek von Rust ({name})", (std / "licenses" / f"{name}.txt").read_text("utf-8").strip())
        for name in ("MIT", "Apache-2.0")
    ]
    result = page(packages, parts)
    options.out.mkdir(parents=True, exist_ok=True)
    (options.out / "licenses.html").write_text(result, "utf-8")
    (options.out / "licenses-rust.html").write_bytes((std / "COPYRIGHT-library.html").read_bytes())
    print(f"license texts of {len(packages)} packages in {options.out / 'licenses.html'}")


if __name__ == "__main__":
    main()
