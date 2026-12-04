"""Decodes the sample reply of every request in a sample of an ecu.zip's ECUs with
ddt4all, for tests/real_database.rs to compare diagally against. Keep the output
local: it is derived from the database, which isn't ours to publish.

    python -I tools/crosscheck_ddt4all.py <ddt4all-checkout> <ecu.zip> <out.jsonl> [every=20]

Takes every Nth ECU file in href order.
"""
import json
import sys
import tempfile
import types
import zipfile
from pathlib import Path

ddt4all, ecu_zip, out = Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3])
every = int(sys.argv[4]) if len(sys.argv) > 4 else 20

sys.path.insert(0, str(ddt4all / "src"))
# Decoding needs only these two names from ddt4all.options, which loads user config.
options = types.ModuleType("ddt4all.options")
options.translator = lambda domain: (lambda text: text)
options.debug = False
sys.modules["ddt4all.options"] = options
# ecu_file imports the adapter driver (pyserial, pyusb), which decoding doesn't use.
sys.modules["ddt4all.core.elm"] = types.ModuleType("ddt4all.core.elm")
sys.modules["ddt4all.core.elm.elm"] = types.ModuleType("ddt4all.core.elm.elm")

from ddt4all.core.ecu.ecu_file import EcuFile  # noqa: E402


def decode(ecu, request):
    values = {}
    for name, item in request.dataitems.items():
        data = ecu.data.get(name)
        try:
            values[name] = data.getDisplayValue(request.replybytes, item, ecu.endianness) if data else None
        except Exception as e:  # ddt4all crashes on some definitions; diagally must not
            values[name] = {"error": type(e).__name__}
    return values


archive = zipfile.ZipFile(ecu_zip)
hrefs = sorted(json.loads(archive.read("db.json")))[::every]
with tempfile.TemporaryDirectory() as tmp, out.open("w", encoding="utf-8", newline="\n") as f:
    for href in hrefs:
        try:
            raw = archive.read(href)
        except KeyError:
            continue
        path = Path(tmp) / "ecu.json"
        path.write_bytes(raw)
        ecu = EcuFile(str(path), isfile=True)
        requests = {
            name: {"reply": request.replybytes, "values": decode(ecu, request)}
            for name, request in ecu.requests.items()
        }
        f.write(json.dumps({"href": href, "requests": requests}, ensure_ascii=False) + "\n")
print(f"{out}: {len(hrefs)} ECU files")
