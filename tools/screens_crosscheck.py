"""Turns what ddt4all displayed on screens during a real session into a cross-check
file for tests/real_database.rs (the same format as crosscheck_ddt4all.py).

    python -I tools/screens_crosscheck.py <logs dir> <ecu.zip> <out.jsonl>

<logs dir> holds ddt4all's screens.txt (values shown per request) and ecu_ddt.txt
(the reply each request got). Keep the output local: it holds database content
and can hold the vehicle's VIN.
"""
import bisect
import json
import re
import sys
import zipfile
from pathlib import Path

logs, ecu_zip, out = Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3])


class Clock:
    """Times of day as seconds, counting on across midnight."""

    def __init__(self):
        self.day, self.last = 0, None

    def __call__(self, stamp):
        h, m, s = stamp.split(":")
        t = int(h) * 3600 + int(m) * 60 + float(s)
        if self.last is not None and t < self.last - 12 * 3600:
            self.day += 1
        self.last = t
        return t + self.day * 86400


def read_ecu_log():
    """(time, command) -> reply, in time order."""
    clock, rows = Clock(), []
    for line in (logs / "ecu_ddt.txt").read_text(encoding="utf-8", errors="replace").splitlines():
        parts = line.split(";")
        if not line.startswith("#") and len(parts) >= 5:
            rows.append((clock(parts[0]), parts[2].strip().upper(), parts[3].strip()))
    return rows


def read_screens():
    """(href, time, request name, values) for each logged screen update."""
    clock, entries, href, time = Clock(), [], None, None
    lines = (logs / "screens.txt").read_text(encoding="utf-8", errors="replace").splitlines()
    for i, line in enumerate(lines):
        if line.startswith("ECU : "):
            href = line[6:].strip()
        elif line.strip().startswith("@ "):
            time = clock(line.strip()[2:])
        elif "Request : " in line and i + 1 < len(lines):
            request = line.split("Request : ", 1)[1].strip()
            entries.append((href, time, request, json.loads(lines[i + 1].strip())))
    return entries


def main():
    rows = read_ecu_log()
    times = [row[0] for row in rows]
    archive = zipfile.ZipFile(ecu_zip)
    names = set(archive.namelist())
    ecus, written, skipped = {}, 0, 0
    with out.open("w", encoding="utf-8", newline="\n") as f:
        for href, time, name, values in read_screens():
            if href not in names:  # custom ECU files outside ecu.zip
                skipped += 1
                continue
            if href not in ecus:
                ecus = {href: {r["name"]: r for r in json.loads(archive.read(href))["requests"]}}
            request = ecus[href].get(name)
            if request is None:
                skipped += 1
                continue
            command = request.get("sentbytes", "").upper()
            # The request's latest reply logged before its values were shown.
            lo, hi = bisect.bisect_left(times, time - 2), bisect.bisect_right(times, time + 0.05)
            replies = [reply for _, c, reply in rows[lo:hi] if c == command]
            if not replies:
                skipped += 1
                continue
            reply = replies[-1].replace(" ", "")
            if not re.fullmatch(r"(?:[0-9A-F]{2})*", reply):
                reply = ""  # an error: ddt4all shows NO DATA
            shown = {item: None if value == "NO DATA" else value for item, value in values.items()}
            line = {"href": href, "requests": {name: {"reply": reply, "values": shown}}}
            f.write(json.dumps(line, ensure_ascii=False) + "\n")
            written += 1
    print(f"{out}: {written} screen updates, {skipped} skipped (not in ecu.zip or no logged reply)")


main()
