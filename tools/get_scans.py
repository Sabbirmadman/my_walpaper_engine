"""Fetches the scanned models and surfaces listed in engine/assets/scans.json.

They come from Poly Haven (polyhaven.com) and are free for any use (CC0).
Files that are already there and complete are left alone.

    python tools/get_scans.py
"""

import hashlib
import json
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ASSETS = Path(__file__).resolve().parent.parent / "engine" / "assets"
SOURCE = "https://dl.polyhaven.org/"


def right(data, size, md5):
    return len(data) == size and hashlib.md5(data).hexdigest() == md5


def fetch(entry):
    name, url, size, md5 = entry
    target = (ASSETS / name).resolve()
    if ASSETS not in target.parents or not url.startswith(SOURCE):
        return f"{name}: not allowed"
    if target.exists() and right(target.read_bytes(), size, md5):
        return None
    for _ in range(3):
        try:
            request = urllib.request.Request(url, headers={"User-Agent": "terrarium-assets/1.0"})
            data = urllib.request.urlopen(request, timeout=60).read()
        except OSError as error:
            problem = str(error)
            continue
        if right(data, size, md5):
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
            return None
        problem = "the file is not what was expected"
    return f"{name}: {problem}"


entries = json.loads((ASSETS / "scans.json").read_text(encoding="utf-8"))
with ThreadPoolExecutor(6) as pool:
    problems = [problem for problem in pool.map(fetch, entries) if problem]
print(f"{len(entries) - len(problems)} of {len(entries)} files are ready")
if problems:
    sys.exit("\n".join(problems))
