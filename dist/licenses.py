#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Lists the libraries inside a program with their licences: licenses.py TARGET > THIRD-PARTY.txt"""
import json
import subprocess
import sys
from pathlib import Path


def cargo(*arguments):
    return subprocess.run(["cargo", *arguments, "--locked"], check=True, capture_output=True, text=True, encoding="utf-8").stdout


target = sys.argv[1]
tree = cargo("tree", "-p", "catandmouse", "--target", target, "-e", "normal", "--prefix", "none", "-f", "{p}")
inside = {tuple(line.split()[:2]) for line in tree.splitlines()}
packages = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", target))["packages"]
texts = {}   # many share the same text
print("Cat and Mouse contains these libraries. All of them may be used under the terms named here.\n")
print("The Rust standard library: MIT OR Apache-2.0, https://github.com/rust-lang/rust")
for package in sorted(packages, key=lambda package: package["name"]):
    if (package["name"], "v" + package["version"]) not in inside or not package["source"]:   # not our own
        continue
    print(f"{package['name']} {package['version']}: {package['license']}, {package['repository']}")
    for file in sorted(Path(package["manifest_path"]).parent.iterdir()):
        if file.name.upper().startswith(("LICENSE", "COPYRIGHT")) and file.is_file():
            texts.setdefault(file.read_text("utf-8", "replace").strip(), []).append(f"{package['name']} ({file.name})")
for text, names in texts.items():
    print(f"\n\n{'=' * 88}\n{', '.join(names)}\n\n{text}")
