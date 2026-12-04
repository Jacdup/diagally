"""Writes crates/diag/data/addressing.json from ddt4all's projects.json.

    python -I tools/gen_addressing.py <path-to-ddt4all-checkout>

projects.json repeats the same address tables for each of its ~185 vehicle
projects; diagally keeps one copy plus the vehicle names. DoIP tables are
left out until diagally supports DoIP.
"""
import json
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "crates/diag/data/addressing.json"
SOURCE = Path(sys.argv[1]) / "src/ddt4all/resources/projects.json"
TABLES = ("dnat", "snat", "dnat_ext", "snat_ext")

projects = json.loads(SOURCE.read_text(encoding="utf-8"))["projects"]
everything = projects.pop("All")
for name, project in projects.items():
    for table in ("addressing", *TABLES):
        if project[table] != everything[table]:
            sys.exit(f"{name}: {table} differs from All; per-project tables are needed")

out = {
    # "[X84] - Renault Megane II" -> "Renault Megane II"
    "projects": {p["code"]: name.split("] - ", 1)[-1] for name, p in projects.items()},
    "names": everything["addressing"],
    **{table: everything[table] for table in TABLES},
}
OUT.parent.mkdir(parents=True, exist_ok=True)
OUT.write_text(json.dumps(out, indent=1, sort_keys=True, ensure_ascii=False) + "\n",
               encoding="utf-8", newline="\n")
print(f"{OUT}: {len(out['projects'])} projects, {len(out['names'])} addresses")
