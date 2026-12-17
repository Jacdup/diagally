"""Generate the English catalogue from OBDex (CC0-1.0).

Download generic.json from the URL in app/public/obd-codes.source.json or
build the pinned upstream revision if the live download has changed. Verify
with python -I tools/gen_obd_codes.py generic.json --check. Omit --check to
regenerate. Review the revision, license and SHA-256 together on updates.
"""
import argparse
import hashlib
import json
import re
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "app/public/obd-codes.json"
SOURCE = OUT.with_suffix(".source.json")


def english(value):
    text = value.get("en") if isinstance(value, dict) else None
    if not isinstance(text, str) or not text.strip():
        raise ValueError("missing English text")
    return text


def records(items):
    if not isinstance(items, list) or any(not isinstance(item, dict) for item in items):
        raise ValueError("expected a list of records")
    return items


def render(codes):
    entries = {}
    for item in records(codes):
        code = item.get("code")
        if not isinstance(code, str) or not re.fullmatch(r"[PCBU][0-3][0-9A-F]{3}", code):
            raise ValueError(f"invalid code {code!r}")
        if code in entries:
            raise ValueError(f"duplicate code {code}")
        causes = []
        for cause in records(item.get("common_causes", [])):
            likelihood = cause.get("likelihood")
            if likelihood not in ("high", "medium", "low"):
                raise ValueError(f"{code} invalid likelihood")
            causes.append({"likelihood": likelihood, "text": english(cause.get("label"))})
        entries[code] = {
            "title": english(item.get("title")),
            "description": english(item.get("description")),
            "causes": causes,
            "symptoms": [english(s) for s in records(item.get("symptoms", []))],
        }
    if not entries:
        raise ValueError("empty catalogue")
    compact = {"ensure_ascii": False, "separators": (",", ":")}
    lines = (f'"{c}":{json.dumps(entries[c], **compact)}' for c in sorted(entries))
    return "{\n" + ",\n".join(lines) + "\n}\n"


def generate(data, digest):
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError("generic.json differs from the pinned SHA-256")
    return render(json.loads(data))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    metadata = json.loads(SOURCE.read_text(encoding="utf-8"))
    output = generate(args.source.read_bytes(), metadata["sha256"])
    if args.check:
        if OUT.read_text(encoding="utf-8") != output:
            parser.error("catalogue needs regeneration")
    else:
        OUT.write_text(output, encoding="utf-8", newline="\n")
