"""Writes app/public/obd-codes.json from obdex's generic.json (CC0-1.0).

    curl -sLO https://foerbsnavi.github.io/OBDex/generic.json
    python -I tools/gen_obd_codes.py generic.json

obdex (https://github.com/foerbsnavi/obdex) describes the standard OBD-II fault
codes of SAE J2012, each written from its sources. diagally keeps the English
title, description, likely causes and symptoms of each, one code a line, so
that an update reads as a diff.
"""
import json
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "app/public/obd-codes.json"
LIKELIHOODS = ("high", "medium", "low")

codes = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
entries = {}
for code in sorted(codes, key=lambda c: c["code"]):
    causes = code.get("common_causes", [])
    if any(cause["likelihood"] not in LIKELIHOODS for cause in causes):
        sys.exit(f"{code['code']}: a likelihood other than {LIKELIHOODS}")
    entries[code["code"]] = {
        "title": code["title"]["en"],
        "description": code["description"]["en"],
        "causes": [{"likelihood": c["likelihood"], "text": c["label"]["en"]} for c in causes],
        "symptoms": [symptom["en"] for symptom in code.get("symptoms", [])],
    }

compact = {"ensure_ascii": False, "separators": (",", ":")}
lines = (f"{json.dumps(c)}:{json.dumps(e, **compact)}" for c, e in entries.items())
OUT.parent.mkdir(parents=True, exist_ok=True)
OUT.write_text("{\n" + ",\n".join(lines) + "\n}\n", encoding="utf-8", newline="\n")
print(f"{len(entries)} codes to {OUT}")
