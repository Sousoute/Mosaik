"""Rassemble les licences des bibliothèques Rust incluses dans le binaire."""
import json, pathlib, subprocess
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", "x86_64-unknown-linux-gnu"]))
for p in sorted(meta["packages"], key=lambda p: p["name"]):
    if p["source"] is None:
        continue
    print(f"\n{'=' * 70}\n{p['name']} {p['version']} - {p['license'] or 'voir ci-dessous'}\n{p['repository'] or ''}\n")
    for f in sorted(pathlib.Path(p["manifest_path"]).parent.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICEN", "COPYING", "NOTICE", "COPYRIGHT")):
            print(f"--- {f.name}\n{f.read_text(errors='replace')}")
