"""Writes what ddt4all's DDT2000 converter (`parameters/helpers.py`
`zipConvertXML`) makes of a sample of ECU files, one JSON line each, for
crates/diag/tests/real_database.rs to check diagally's conversion against. The
output comes from the database: keep it out of the repository.

    python -I tools/xml_crosscheck.py <ddt4all checkout> <DDT2000 data zip> <out.jsonl> [count]

Takes every windows-1252 file, the ten largest, and a fixed random sample of the
rest, `count` in all (300 by default). ddt4all lists a project for each text
node between project tags too ("#text"); those are left out.
"""
import ast
import json
import random
import re
import sys
import tempfile
import types
import zipfile
from pathlib import Path

source, archive, out = Path(sys.argv[1]) / "src", sys.argv[2], Path(sys.argv[3])
count = int(sys.argv[4]) if len(sys.argv) > 4 else 300

sys.path.insert(0, str(source))
# What the converter needs of modules that load user settings, a serial port or Qt.
options = types.ModuleType("ddt4all.options")
options.translator = lambda domain: (lambda text: text)
options.debug = False
options.simulation_mode = True
sys.modules["ddt4all.options"] = options
import ddt4all.core.elm  # noqa: E402

ddt4all.core.elm.elm = sys.modules["ddt4all.core.elm.elm"] = types.ModuleType("ddt4all.core.elm.elm")

from ddt4all.core.ecu.ecu_file import EcuFile  # noqa: E402


def functions(path, names):
    """Function definitions taken from a module that can't be imported (Qt)."""
    tree = ast.parse(Path(path).read_text(encoding="utf-8"))
    return [node for node in tree.body if isinstance(node, ast.FunctionDef) and node.name in names]


namespace = {"json": json}
module = ast.Module(
    body=functions(source / "ddt4all/core/ecu/utils.py", {"getChildNodesByName"})
    + functions(source / "ddt4all/ui/utils.py", {"colorConvert", "getRectangleXML", "getFontColor", "getFontXML"})
    + functions(source / "ddt4all/core/parameters/helpers.py", {"dumpXML", "dumpDOC"}),
    type_ignores=[],
)
import xml.dom.minidom  # noqa: E402

namespace["xml"] = xml
exec(compile(module, "ddt4all converter", "exec"), namespace)
dump_xml = namespace["dumpXML"]

zf = zipfile.ZipFile(archive)
infos = [i for i in zf.infolist()
         if re.fullmatch(r"ecus/[^/]+\.xml", i.filename, re.I) and not i.filename.lower().startswith("ecus/eculist")]
chosen = {i.filename for i in infos if b"windows-1252" in zf.open(i).read(200).lower()}
chosen |= {i.filename for i in sorted(infos, key=lambda i: i.file_size)[-10:]}
rest = sorted(i.filename for i in infos if i.filename not in chosen)
chosen |= set(random.Random(1203).sample(rest, max(0, min(len(rest), count - len(chosen)))))

with tempfile.TemporaryDirectory() as tmp, out.open("w", encoding="utf-8") as lines:
    for n, name in enumerate(sorted(chosen), 1):
        path = Path(tmp) / Path(name).name
        path.write_bytes(zf.read(name))
        case = {"file": name[len("ecus/"):]}
        try:
            layout = dump_xml(str(path))
            ecu = EcuFile(str(path), True)
            idents = ecu.dump_idents()
            idents["projects"] = [p for p in idents["projects"] if p != "#text"]
            case.update(ecu=json.loads(ecu.dumpJson()), layout=layout and json.loads(layout), idents=idents)
        except Exception as error:  # ddt4all can't convert it: diagally's reading is checked elsewhere
            case["error"] = f"{type(error).__name__}: {error}"
        lines.write(json.dumps(case, ensure_ascii=False) + "\n")
        path.unlink()
        print(f"{n}/{len(chosen)} {name}", file=sys.stderr)
print(f"{out}: {len(chosen)} files")
