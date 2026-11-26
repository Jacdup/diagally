"""Writes crates/diag/tests/golden/ecu_data.json: values decoded and encoded by
ddt4all's own EcuData, which diagally's port must reproduce.

    python -I tools/gen_golden.py <path-to-ddt4all-checkout>

Cases where diagally deliberately differs from ddt4all are left out:
exponent notation in displayed numbers, truncating (not rounding) scaled
input, and multi-byte little-endian writes.
"""
import json
import math
import random
import sys
import types
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "crates/diag/tests/golden/ecu_data.json"

sys.path.insert(0, str(Path(sys.argv[1]) / "src"))
# ecu_data needs only these two names from ddt4all.options, which loads user config.
options = types.ModuleType("ddt4all.options")
options.translator = lambda domain: (lambda text: text)
options.debug = False
sys.modules["ddt4all.options"] = options

from ddt4all.core.ecu.data_item import DataItem  # noqa: E402
from ddt4all.core.ecu.ecu_data import EcuData  # noqa: E402

rng = random.Random(1126)
BITS = [1, 2, 3, 4, 5, 7, 8, 9, 12, 15, 16, 17, 20, 24, 31, 32, 40, 48, 64]
OFFSETS = [0, 3, 7]
SCALINGS = [  # step, offset, divideby
    (1, 0, 1), (0.5, -40, 1), (0.1, 0, 1), (0.03125, 12.5, 1), (2.5, 0, 10), (1, -100, 3),
]
FORMATS = ["0.0", "0.00", "##0.000"]


def placement(endian, first_byte, bit_offset):
    """Item and ECU endianness giving `endian`, half the time via the item override."""
    item = {"firstbyte": first_byte, "bitoffset": bit_offset}
    if rng.random() < 0.5:
        item["endian"] = endian
        return item, "Big" if endian == "Little" else "Little"
    return item, endian


def scaled(data, with_format):
    step, offset, divideby = rng.choice(SCALINGS)
    data.update(scaled=True, step=step, offset=offset, divideby=divideby)
    if with_format:
        data["format"] = rng.choice(FORMATS)
    return data


def frame(first_byte, window):
    return bytes(rng.randrange(256) for _ in range(first_byte - 1 + window + rng.randint(0, 2)))


def decode_case(data, item, ecu_endian, response):
    value = EcuData(data).getDisplayValue(response.hex(" "), DataItem(item, ""), ecu_endian)
    return {"data": data, "item": item, "ecu_endian": ecu_endian,
            "response": response.hex().upper(), "expected": value}


def encode_case(data, item, ecu_endian, request, value):
    out = EcuData(data).setValue(value, [f"{b:02X}" for b in request], DataItem(item, ""), ecu_endian)
    return {"data": data, "item": item, "ecu_endian": ecu_endian, "request": request.hex().upper(),
            "value": value, "expected": "".join(out) if out is not None else None}


def decode_cases():
    cases = []
    for bits in BITS:
        for bit_offset in OFFSETS:
            for endian in ("Big", "Little"):
                for kind in ("hex", "scaled", "format", "signed", "list"):
                    data = {"bitscount": bits, "bytescount": math.ceil(bits / 8)}
                    if kind in ("scaled", "format"):
                        scaled(data, kind == "format")
                    elif kind == "signed":
                        data.update(signed=True, scaled=rng.random() < 0.5)
                    first_byte = rng.randint(1, 3)
                    item, ecu_endian = placement(endian, first_byte, bit_offset)
                    window = math.ceil((bits + bit_offset) / 8)
                    response = frame(first_byte, window)
                    if rng.random() < 0.1:
                        response = response[:first_byte - 2 + window]  # too short
                    if kind == "list":
                        raw = EcuData(data).getIntValue(response.hex(), DataItem(item, ""), ecu_endian)
                        keys = {0, 1} | ({raw} if raw is not None and rng.random() < 0.7 else set())
                        data["lists"] = {str(k): f"Label {k}" for k in sorted(keys)}
                    case = decode_case(data, item, ecu_endian, response)
                    if data.get("scaled") and case["expected"] and "e" in case["expected"]:
                        continue  # exponent notation, see module docstring
                    cases.append(case)
    for count in (1, 2, 5, 17):
        for endian in ("Big", "Little"):
            data = {"bitscount": count * 8, "bytescount": count, "bytesascii": True}
            item, ecu_endian = placement(endian, rng.randint(1, 3), 0)
            text = bytes(rng.choice(b"ABCXYZ0189 -\xff\xc3") for _ in range(item["firstbyte"] + count))
            cases.append(decode_case(data, item, ecu_endian, text))
    return cases


def encode_cases():
    cases = []
    for bits in BITS:
        for bit_offset in OFFSETS:
            window = math.ceil((bits + bit_offset) / 8)
            # Little endian only where ddt4all's write agrees with its read: one byte.
            for endian in ("Big", "Little") if window == 1 else ("Big",):
                first_byte = rng.randint(1, 3)
                item, ecu_endian = placement(endian, first_byte, bit_offset)
                request = frame(first_byte, window)

                hex_data = {"bitscount": bits, "bytescount": math.ceil(bits / 8)}
                cases.append(encode_case(hex_data, item, ecu_endian, request, f"{rng.randrange(1 << bits):X}"))

                data = scaled(dict(hex_data), False)
                raw = rng.randrange(1 << min(bits, 20))
                number = (raw * data["step"] + data["offset"]) / data["divideby"]
                exact = (number * data["divideby"] - data["offset"]) / data["step"]
                if int(exact) == round(exact):  # see module docstring
                    cases.append(encode_case(data, item, ecu_endian, request, repr(number)))
    for count in (1, 4, 17):
        data = {"bitscount": count * 8, "bytescount": count, "bytesascii": True}
        item, ecu_endian = placement("Big", 1, 0)
        text = "".join(rng.choice("ABC xyz019") for _ in range(count + rng.randint(-1, 2)))
        cases.append(encode_case(data, item, ecu_endian, frame(1, count), text))
    first = {"firstbyte": 1}
    cases.append(encode_case({"bitscount": 8}, first, "Big", b"\x00", "XY"))
    cases.append(encode_case({"scaled": True}, first, "Big", b"\x00", "abc"))
    return cases


def main():
    sections = {"decode": decode_cases(), "encode": encode_cases()}
    body = ",\n".join(
        f'"{name}": [\n' + ",\n".join(json.dumps(c) for c in cases) + "\n]"
        for name, cases in sections.items()
    )
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("{\n" + body + "\n}\n", encoding="utf-8", newline="\n")
    print(f"{OUT}: {len(sections['decode'])} decode, {len(sections['encode'])} encode cases")


main()
