"""Writes crates/diag/data/addressing.json from ddt4all's projects.json.

    python -I tools/gen_addressing.py <path-to-ddt4all-checkout>

Keep the default tables and share identical sets of vehicle overrides.
A null override means that the vehicle has no CAN pair at that address.
"""
import json
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "crates/diag/data/addressing.json"
SOURCE = Path(sys.argv[1]) / "src/ddt4all/resources/projects.json"
TABLES = ("dnat", "snat", "dnat_ext", "snat_ext")

projects = json.loads(SOURCE.read_text(encoding="utf-8"))["projects"]
everything = projects.pop("All")
def routes(project):
    pairs = {}
    for suffix in ("_ext", ""):
        tx, rx = (project[key + suffix] for key in ("dnat", "snat"))
        for address in tx.keys() & rx.keys():
            pairs[address] = [tx[address], rx[address]]
    return pairs


default = routes(everything)
profiles = []
vehicles = {}
for project in projects.values():
    vehicle = routes(project)
    changes = {key: vehicle.get(key) for key in default.keys() | vehicle.keys()
               if vehicle.get(key) != default.get(key)}
    if changes not in profiles:
        profiles.append(changes)
    vehicles[project["code"]] = profiles.index(changes)

out = {
    # "[X84] - Renault Megane II" -> "Renault Megane II"
    "projects": {p["code"]: name.split("] - ", 1)[-1] for name, p in projects.items()},
    "profiles": profiles,
    "vehicles": vehicles,
    "names": everything["addressing"],
    **{table: everything[table] for table in TABLES},
}
OUT.parent.mkdir(parents=True, exist_ok=True)
OUT.write_text(json.dumps(out, indent=1, sort_keys=True, ensure_ascii=False) + "\n",
               encoding="utf-8", newline="\n")
print(f"{OUT}: {len(out['projects'])} projects, {len(out['names'])} addresses")
