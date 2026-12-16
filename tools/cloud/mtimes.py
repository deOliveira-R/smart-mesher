"""Let cargo reuse a cached target directory in a fresh clone, without ever trusting a stale one.

Cargo decides freshness by file time, and a clone gives every file the time of the clone, so a
restored target/ would rebuild the whole workspace. `record` stores the content hash of every
file beside the build; `apply` gives each file whose content is unchanged an old time (its
build is reused) and leaves every other file with the time of the clone (it is rebuilt).

    python3 tools/cloud/mtimes.py record|apply MANIFEST
"""

import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path

OLD = 1_577_836_800  # 2020-01-01: older than any build


def hashes() -> dict[str, str]:
    """Content hash of every tracked or untracked (not ignored) regular file of the checkout."""
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"], check=True, capture_output=True
    ).stdout.decode()
    files = sorted({n for n in listed.split("\0") if n and Path(n).is_file() and not Path(n).is_symlink()})
    return {name: hashlib.sha256(Path(name).read_bytes()).hexdigest() for name in files}


def main() -> None:
    action, manifest = sys.argv[1], Path(sys.argv[2])
    now = hashes()
    if action == "record":
        manifest.write_text(json.dumps(now, indent=0, sort_keys=True))
        print(f"mtimes: recorded {len(now)} files")
        return
    if not manifest.is_file():
        print("mtimes: no manifest, everything builds")
        return
    then = json.loads(manifest.read_text())
    same = [name for name, digest in now.items() if then.get(name) == digest]
    for name in same:
        os.utime(name, (OLD, OLD))
    # A directory in a build script's rerun-if-changed is judged by its own time too: it is old
    # only when every file under it is unchanged and none was added or removed.
    changed = {name for name in now.keys() | then.keys() if now.get(name) != then.get(name)}
    dirty = {str(p) for name in changed for p in Path(name).parents}
    for folder in {str(p) for name in now for p in Path(name).parents} - dirty:
        os.utime(folder, (OLD, OLD))
    print(f"mtimes: {len(same)} of {len(now)} files unchanged since the cached build, {len(changed)} differ")


main()
