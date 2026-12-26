"""Assemble the Windows dependency notices from the exact Cargo lockfile."""
import json
import subprocess
from pathlib import Path

desktop = Path(__file__).resolve().parents[1] / "desktop"
metadata = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--format-version", "1",
     "--filter-platform", "x86_64-pc-windows-msvc"], cwd=desktop / "rust"
))
out = desktop / "dist/rust/THIRD-PARTY.txt"
with out.open("w", encoding="utf-8") as stream:
    for crate in sorted(metadata["packages"], key=lambda c: (c["name"], c["version"])):
        if not crate["source"]:
            continue
        name, version = crate["name"], crate["version"]
        print(f"\n{'=' * 72}\n{name} {version}  |  {crate['license'] or 'see package'}",
              f"https://crates.io/crates/{name}/{version}", sep="\n", file=stream)
        root = Path(crate["manifest_path"]).parent
        for path in sorted(root.iterdir()):
            if path.is_file() and path.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")):
                print(path.name, path.read_text("utf-8", errors="replace"), sep="\n", file=stream)
