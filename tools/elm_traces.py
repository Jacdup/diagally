"""Builds crates/diag/tests/fixtures/elm_traces.txt: replay cases for diagally's
ELM driver, cut from a real ddt4all session log.

    python -I tools/elm_traces.py <logs dir> [out file]

<logs dir> holds ddt4all's elm_ddt.txt (what went to and from the adapter) and
ecu_ddt.txt (the reply ddt4all made of each request: each case's expected
result). Takes the first case of each kind. Requests that can carry a VIN are
left out, so the output can be committed.

Fixture format: ddt4all's own log lines ("> [time] Request: ..." and
"< [time] Response: ..."), with "#>" lines saying what diagally does there:

    #> case <name>
    #> init = <adapter identity> | error <kind>
    #> manual                         (flow control already manual)
    #> connect can <tx> <rx> <500|250>
    #> connected can <tx> <rx> <500|250> [manual] | connected kline
    #> unmasked                       (the next 19 02 xx goes out unchanged)
    #> scan can <address> = <identity as JSON> | none
    #> request <hex> = <hex> | error <kind>
"""
import bisect
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
logs = Path(sys.argv[1])
out = Path(sys.argv[2]) if len(sys.argv) > 2 else ROOT / "crates/diag/tests/fixtures/elm_traces.txt"
VIN_REQUESTS = {"22F190", "2181"}
VIN = re.compile(rb"[A-HJ-NPR-Z0-9]{17}")
# Adapter settings ddt4all sends around a request with manual flow control.
MANUAL_AT = re.compile(r"ATST[0-9A-F]{2}|ATAT1|AT R[01]")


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


def read_elm(path):
    """("mark", line) and ("x", time, command, roundtrip, raw log lines) events."""
    lines = path.read_text(encoding="utf-8", errors="replace").split("\n")
    clock, events, i = Clock(), [], 0
    while i < len(lines):
        request = re.match(r"> \[(.*?)\] Request: (.*)$", lines[i])
        if request and i + 1 < len(lines) and lines[i + 1].startswith("< ["):
            j = i + 2
            while j < len(lines) and not lines[j].startswith(("> [", "< [", "#")):
                j += 1
            raw = lines[i:j]
            while raw and not raw[-1].strip():
                raw.pop()
            roundtrip = float(re.match(r"< \[(.*?)\]", lines[i + 1]).group(1))
            events.append(("x", clock(request.group(1)), request.group(2).strip(), roundtrip, raw))
            i = j
        else:
            if lines[i].startswith("#"):
                events.append(("mark", lines[i]))
            i += 1
    return events


def read_ecu(path):
    clock, rows = Clock(), []
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        parts = line.split(";")
        if not line.startswith("#") and len(parts) >= 5:
            rows.append((clock(parts[0]), parts[2].strip().upper(), parts[3].strip()))
    return rows


def response_text(raw):
    return "\n".join([re.sub(r"^< \[.*?\] Response: ?", "", raw[1])] + raw[2:])


def frames(raw):
    """Hex lines of a reply, without the echo."""
    echo = raw[0].split("Request: ", 1)[1].replace(" ", "")
    lines = [line.strip().replace(" ", "") for line in response_text(raw).split("\n")]
    return [line for line in lines if line and line != echo and re.fullmatch(r"[0-9A-F]+", line)]


def frame_of(command):
    """A data command's CAN frame, without ddt4all's reply-count digit."""
    if not re.fullmatch(r"[0-9A-F]+", command):
        return None
    return command[:-1] if len(command) % 2 else command


class Group:
    def __init__(self, kind, state):
        self.kind, self.state = kind, dict(state)
        self.exchanges, self.payload, self.unmasked = [], None, False

    def start(self):
        return next(x[1] for x in self.exchanges)

    def end(self):
        return self.exchanges[-1][1] + self.exchanges[-1][3]


def group_events(events):
    """Splits the log into init, CAN connect and request groups."""
    groups, held, current = [], [], None
    state = {"proto": None, "manual": False, "tx": None, "rx": None, "rate": None}
    can = {}

    def close():
        nonlocal current
        if current and current.exchanges:
            groups.append(current)
        current = None

    for event in events:
        if event[0] == "mark":
            if "Init CAN" in event[1] or "Init ISO" in event[1]:
                close()
                state["proto"] = "can" if "CAN" in event[1] else "iso"
                current = Group("connect" if state["proto"] == "can" else "iso-setup", state)
            elif "Connect to: [SCAN]" in event[1] and current and current.kind == "connect":
                current.scan = event[1].split("Addr: ")[1].strip()
            continue
        _, time, command, roundtrip, raw = event
        exchange = (command, time, raw, roundtrip)
        if command in ("ATZ", "ATI", "AT@1"):
            if not current or current.kind != "init" or command == "ATZ":
                close()
                current = Group("init", state)
            current.exchanges.append(exchange)
            continue
        if command.startswith("AT") or command.startswith("ST"):
            words = command.split()
            if current and current.kind == "connect":
                current.exchanges.append(exchange)
                if command in ("AT CFC0", "AT CFC1"):
                    state["manual"] = command == "AT CFC0"
                    current.state["manual"] = state["manual"]
                elif words[:2] == ["AT", "SH"]:
                    can["sh"] = words[2]
                elif words[:2] == ["AT", "CP"]:
                    can["cp"] = words[2]
                elif words[:2] == ["AT", "SP"]:
                    can["rate"] = "500" if words[2] in "67" else "250"
                elif words[:2] == ["AT", "CRA"]:
                    tx = can.get("cp", "") + can["sh"] if len(can["sh"]) == 6 else can["sh"]
                    state.update(tx=tx, rx=words[2], rate=can.get("rate"))
                    current.target = (tx, words[2], can.get("rate"))
                    if hasattr(current, "scan"):
                        current.kind = "scan"  # identification requests follow
                    else:
                        close()
                    can = {}
                continue
            if current and current.kind == "request" and command == "AT CFC0":
                current.exchanges.append(exchange)
                current.fallback = True
                state["manual"] = True
                continue
            if state["manual"] and MANUAL_AT.fullmatch(command):
                held.append(exchange)
                continue
            close()
            held = []
            continue
        frame = frame_of(command)
        if frame is None or state["proto"] is None:
            close()
            continue
        if current and current.kind == "scan":
            current.exchanges.append(exchange)
            continue
        if state["proto"] == "iso":
            close()
            current = Group("iso", state)
            current.exchanges.append(exchange)
            current.payload = frame
            close()
            continue
        pci = frame[0]
        retry = current and getattr(current, "fallback", False) and current.payload and frame.startswith(current.first)
        if pci in "01" and not retry:
            close()
            current = Group("request", state)
            current.first = frame
            current.exchanges.extend(held)
            if pci == "0":
                length = int(frame[1], 16)
                current.payload = frame[2:2 + 2 * length]
            else:
                current.length = int(frame[1:4], 16)
                current.payload = frame[4:16]
        elif not current or current.kind != "request":
            held = []
            continue
        else:
            current.exchanges.extend(held)
            if pci == "2" and current.first[0] == "1" and not retry:
                current.payload += frame[2:16]
        held = []
        current.exchanges.append(exchange)
        if hasattr(current, "length") and len(current.payload) > 2 * current.length:
            current.payload = current.payload[: 2 * current.length]
    close()
    return groups


def expected_reply(group, ecu_rows, ecu_times):
    """What ddt4all made of the request, from ecu_ddt.txt."""
    return logged_reply(group.payload, group.end(), ecu_rows, ecu_times)


def logged_reply(payload, end, ecu_rows, ecu_times):
    lo = bisect.bisect_left(ecu_times, end - 0.3)
    hi = bisect.bisect_right(ecu_times, end + 0.3)
    replies = [reply for _, command, reply in ecu_rows[lo:hi] if command == payload]
    for reply in replies:
        compact = reply.replace(" ", "")
        if compact and re.fullmatch(r"[0-9A-F]+", compact) and len(compact) % 2 == 0:
            return compact
    if replies and all(not reply for reply in replies):
        return ""
    return None


def describe(group, expected):
    texts = [response_text(raw) for command, _, raw, _ in group.exchanges if frame_of(command)]
    flags = [flag for flag in ("NO DATA", "CAN ERROR", "BUFFER FULL") if any(flag in t for t in texts)]
    if any(">" not in t for t in texts):
        flags.append("timeout")
    if any(line[2:4] == "7F" and line[6:8] == "78" for _, _, raw, _ in group.exchanges for line in frames(raw)):
        flags.append("pending")
    if expected and expected.startswith("7F"):
        flags.append("negative")
    replies = sum(len(frames(raw)) for command, _, raw, _ in group.exchanges if frame_of(command))
    size = str(replies) if replies <= 1 else "2-3" if replies <= 3 else "4-7" if replies <= 7 else "8+"
    sent = sum(1 for command, _, _, _ in group.exchanges if frame_of(command) and frame_of(command)[0] in "12")
    mode = "manual" if group.state["manual"] else "auto"
    if getattr(group, "fallback", False):
        mode = "fallback"
    return (group.kind, mode, "multi-frame request" if sent else "", size, tuple(flags))


IDENT_REQUESTS = {"1003", "22F1A0", "22F18A", "22F194", "22F195", "1001", "10C0", "2180", "1081"}


def with_scan_requests(groups):
    """Each scan, followed by its single-frame requests as request groups too."""
    for group in groups:
        yield group
        if group.kind != "scan":
            continue
        for exchange in group.exchanges:
            frame = frame_of(exchange[0])
            if frame and frame[0] == "0":
                request = Group("request", group.state)
                request.first, request.exchanges = frame, [exchange]
                request.payload = frame[2:2 + 2 * int(frame[1], 16)]
                yield request


def scan_ident(group, ecu_rows, ecu_times):
    """ddt4all's identification of a scanned ECU (ecu_scanner.py identify_new,
    identify_old, check_ecu) from the replies it got: ("none",) or the four
    identity strings. None if other traffic is mixed in."""
    replies = {}
    for command, time, raw, roundtrip in group.exchanges:
        frame = frame_of(command)
        if not frame:
            continue
        payload = frame[2:2 + 2 * int(frame[1], 16)] if frame[0] == "0" else None
        if payload not in IDENT_REQUESTS:
            return None  # e.g. ddt4all's tester present running alongside
        reply = logged_reply(payload, time + roundtrip, ecu_rows, ecu_times)
        if reply is None:  # sessions aren't logged: read the single frame
            sf = next((f for f in frames(raw) if f[0] == "0"), "")
            reply = sf[2:2 + 2 * int(sf[1], 16)] if sf else ""
        replies[payload] = "" if reply.startswith("7F") else reply

    def text(hexes):
        return bytes.fromhex(hexes).decode("utf-8", "ignore")

    if "22F195" in replies and len(replies.get("22F1A0", "")) >= 8:
        soft = bytes.fromhex(replies["22F194"][6:]).rstrip(b"\x00\xff ").decode("utf-8", "ignore")
        return (str(int(replies["22F1A0"][6:8], 16)), text(replies["22F18A"][6:132]), soft,
                text(replies["22F195"][6:38]))
    record = bytes.fromhex(replies.get("2180", ""))
    if len(record) >= 20:
        return str(record[7]), record[8:12].decode("utf-8", "ignore"), record[16:18].hex().upper(), record[18:20].hex().upper()
    if len(record) >= 15:
        return str(record[2]), record[3:7].decode("utf-8", "ignore"), record[7:11].hex().upper(), record[11:15].hex().upper()
    return ("none",)


def has_vin(group, expected):
    if group.payload in VIN_REQUESTS:
        return True
    data = bytes.fromhex(expected) if expected else b""
    return bool(VIN.search(data)) or any("564631" in "".join(frames(raw)) for _, _, raw, _ in group.exchanges)


def main():
    events = read_elm(logs / "elm_ddt.txt")
    ecu_rows = read_ecu(logs / "ecu_ddt.txt")
    ecu_rows.sort()
    ecu_times = [row[0] for row in ecu_rows]
    cases, seen = [], set()
    for group in with_scan_requests(group_events(events)):
        if group.kind == "init":
            identity = next((line.strip() for _, _, raw, _ in group.exchanges
                             for line in response_text(raw).split("\n")[1:]
                             if "ELM" in line.upper() or "OBDII" in line.upper()), None)
            key = ("init", identity is not None)
            if key in seen:
                continue
            seen.add(key)
            cases.append((f"init {'identifies' if identity else 'gets no answer'}",
                          [f"#> init = {identity}" if identity else "#> init = error NotElm"], group))
        elif group.kind == "connect" and hasattr(group, "target"):
            tx, rx, rate = group.target
            key = ("connect", len(tx) > 3, rate, group.state["manual"])
            if key in seen or rate is None:
                continue
            seen.add(key)
            directives = (["#> manual"] if group.state["manual"] else []) + [f"#> connect can {tx} {rx} {rate}"]
            name = f"connect {'29' if len(tx) > 3 else '11'}-bit {rate}k" + (" after fallback" if group.state["manual"] else "")
            cases.append((name, directives, group))
        elif group.kind == "scan" and hasattr(group, "target"):
            ident = scan_ident(group, ecu_rows, ecu_times)
            if ident is None:
                continue
            sent = [frame_of(c) for c, _, _, _ in group.exchanges if frame_of(c)]
            how = "nothing" if ident == ("none",) else "UDS" if any("22F1A0" in s for s in sent) else "21 80 record"
            key = ("scan", how, group.state["manual"])
            if key in seen:
                continue
            seen.add(key)
            result = "none" if ident == ("none",) else json.dumps(list(ident), ensure_ascii=False)
            directives = (["#> manual"] if group.state["manual"] else []) + [f"#> scan can {group.scan} = {result}"]
            cases.append((f"scan finds {how}" + (" after fallback" if group.state["manual"] else ""), directives, group))
        elif group.kind in ("request", "iso") and group.payload:
            expected = expected_reply(group, ecu_rows, ecu_times)
            if expected is None or has_vin(group, expected):
                continue
            if re.fullmatch(r"7F..78", expected):
                continue  # ddt4all lost the reply after "response pending"; diagally waits for it
            if expected and not any(frames(raw) for _, _, raw, _ in group.exchanges):
                continue  # matched another request's log line

            if group.kind == "request" and any(len(c) % 2 for c, _, _, _ in group.exchanges
                                               if frame_of(c) and not group.state["manual"]
                                               and not getattr(group, "fallback", False)):
                continue  # reply-count cache in automatic mode: diagally doesn't use it
            key = describe(group, expected)
            if key in seen:
                continue
            seen.add(key)
            if expected:
                result = expected
            elif "timeout" in key[4] and not any(frames(raw) for _, _, raw, _ in group.exchanges):
                result = "error Timeout"
            else:
                result = "error Adapter"
            s = group.state
            if group.kind == "iso":
                connected = "#> connected kline"
            else:
                connected = f"#> connected can {s['tx']} {s['rx']} {s['rate']}" + (" manual" if s["manual"] else "")
            directives = [connected]
            if group.payload.startswith("1902") and group.payload != "1902AF":
                directives.append("#> unmasked")
            directives.append(f"#> request {group.payload} = {result}")
            name = " ".join(part for part in (key[0], key[1], key[2], f"{key[3]} reply frames", *key[4]) if part)
            cases.append((name, directives, group))

    header = [
        "# Real ELM327 exchanges recorded by ddt4all, replayed by diagally's ELM driver",
        "# (src/elm/replay.rs). Built by tools/elm_traces.py; see its docstring for the format.",
    ]
    body = []
    for name, directives, group in cases:
        body += ["", f"#> case {name}", *directives]
        for _, _, raw, _ in group.exchanges:
            body += raw
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(header + body) + "\n", encoding="utf-8", newline="\n")
    print(f"{out}: {len(cases)} cases")
    for name, directives, _ in cases:
        print(" ", name, "|", directives[-1])


main()
