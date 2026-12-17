"""Emit notices for the locked normal dependencies of the shipping targets."""
import json
from pathlib import Path
import subprocess
import sys


def run(*args):
    return subprocess.check_output(args, text=True).strip()


def emit(title, text, last=False):
    print(title, end="\n\n")
    print("\n".join(line.rstrip() for line in text.strip().splitlines()), end="\n" if last else "\n\n")


licenses = Path(run("rustc", "--print", "sysroot")) / "share/doc/rust/licenses"
emit("Rust standard library", (licenses / "MIT.txt").read_text())
if sys.argv[1] == "windows":
    emit("LLVM-MinGW runtime", Path(sys.argv[2]).read_text())
    print("Bundled SQLite is in the public domain.\n")
    targets = ["x86_64-pc-windows-gnullvm", "aarch64-pc-windows-gnullvm"]
else:
    targets = ["x86_64-apple-darwin", "aarch64-apple-darwin"]

packages = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))["packages"]
used = set()
for target in targets:
    tree = run("cargo", "tree", "--locked", "--target", target, "--prefix", "none", "-e", "normal")
    used.update(tuple(line.split()[:2]) for line in tree.splitlines())

# Combine identical texts while retaining every package name and version.
notices = {}
for pkg in sorted(packages, key=lambda p: (p["name"], p["version"])):
    name = pkg["name"], "v" + pkg["version"]
    if not pkg["source"] or name not in used:
        continue
    root = Path(pkg["manifest_path"]).parent
    files = [p for p in sorted(root.iterdir()) if p.is_file() and p.name.lower().startswith("license")]
    if not files:
        raise SystemExit(f"Missing license text for {name}")
    for path in files:
        notices.setdefault(path.read_text().strip(), []).append(" ".join(name))
for i, (body, names) in enumerate(notices.items(), 1):
    emit("\n".join(names), body, last=i == len(notices))
