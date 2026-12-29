"""Time the same synthetic hex replies in both projects, from the repo root.

    cargo test --release -p diag --test golden benchmark_decode -- --ignored --nocapture
    python -I tools/benchmark_decode.py ../ddt4all

Both runs skip truncated replies and unsupported signed widths to avoid timing
console warnings. They verify the remaining values before timing. Each sample
repeats them 200 times, including hex parsing and formatting but excluding setup.
Discard one warm-up batch and report the median of the next 11 batches.

The comparison in docs/promo.md used diagally's decoder at 23291fc (Rust
1.100.0, release) and Jacdup/ddt4all at 66c19f7 (CPython 3.12.10).
"""

import json
import statistics
import sys
import time
import types
from pathlib import Path

sys.path.insert(0, str(Path(sys.argv[1]).resolve() / "src"))
# As in gen_golden.py, avoid loading GUI settings or the user's configuration.
options = types.ModuleType("ddt4all.options")
options.translator = lambda domain: (lambda text: text)
options.debug = False
sys.modules["ddt4all.options"] = options

from ddt4all.core.ecu.data_item import DataItem  # noqa: E402
from ddt4all.core.ecu.ecu_data import EcuData  # noqa: E402

FIXTURE = Path(__file__).resolve().parents[1] / "crates/diag/tests/golden/ecu_data.json"
PASSES = 200


def batch(cases):
    start = time.perf_counter()
    for _ in range(PASSES):
        for data, response, item, endian in cases:
            data.getDisplayValue(response, item, endian)
    return time.perf_counter() - start


def main():
    cases = []
    fixture = json.loads(FIXTURE.read_text(encoding="utf-8"))
    for index, case in enumerate(fixture["decode"]):
        fields = case["data"]
        unsupported = fields.get("signed") and fields["bytescount"] not in (1, 2)
        if case["expected"] is None or unsupported:
            continue
        data = EcuData(fields)
        item = DataItem(case["item"], "")
        response, endian = case["response"], case["ecu_endian"]
        result = data.getDisplayValue(response, item, endian)
        if result != case["expected"]:
            raise ValueError(f"case {index}: got {result!r}, expected {case['expected']!r}")
        cases.append((data, response, item, endian))

    if not cases:
        raise ValueError("No comparable readings in the fixture")
    batch(cases)
    seconds = statistics.median(batch(cases) for _ in range(11))
    count = len(cases) * PASSES
    print(f"DDT4All: {count} cases in {seconds * 1000:.2f} ms, {count / seconds:.0f} cases/s")


if __name__ == "__main__":
    main()
