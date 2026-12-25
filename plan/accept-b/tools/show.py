#!/usr/bin/env python3
"""Tells the result of `nihilo sim --json` in short: ranges in each window, and what the joint said, decoded.
show.py FILE [SCENARIO..] [+PART..]"""
import json, os, sys, re
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import frames as F
d = json.load(open(sys.argv[1])); only = [a for a in sys.argv[2:] if a[0] != "+"]; parts = [a[1:] for a in sys.argv[2:] if a[0] == "+"]
STATE = {0: "off", 1: "runs", 2: "calibrates", 3: "FAULT"}
for g in d["diagnostics"]:
    if g["code"] not in ("C016", "C022", "S017", "H013"): print(g["code"], g["severity"], g["message"][:200], g.get("data", {}) if g["severity"] == "error" else "")
for s in d["result"]["runs"]:
    if only and s["scenario"] not in only: continue
    print("=====", s["scenario"], "passed" if s["passed"] else "FAILED", "%.2f s in %d s" % (s["seconds"], s["host_seconds"]))
    tab = {}; wins = []
    for c in s["checks"]:
        m = re.match(r"expect volts (\S+) -?\S+(?: from (\S+))?(?: to (\S+))?$", c["text"])
        if m:
            w = (m.group(2) or "0", m.group(3) or "end")
            if w not in wins: wins.append(w)
            tab.setdefault(m.group(1), {})[w] = c["measured"]
        if not m or not c["passed"]: print("  ", "ok  " if c["passed"] else "FAIL", c["text"], "->", c["measured"])
    if tab:
        print("   %-10s" % "", *["%19s" % (a+"-"+b) for a, b in wins])
        for n, r in tab.items(): print("   %-10s" % n, *["%19s" % r.get(w, "") for w in wins])
    for n in s["nodes"]:
        for con, text in n["consoles"].items():
            print("   what", con, "hears:")
            for l in text.split("\n"):
                if l.startswith("18") and "##1" in l and len(l) >= 38:
                    a = F.answer(l.split("##1")[1][:32])
                    print("     %s #%-2d %-6s fault %-2d pos %8.4f speed %7.2f torque %6.2f bus %6.2f winding %d board %d bits %s" % (l[:3], a["counter"], STATE.get(a["state"]), a["fault"], a["pos"], a["speed"], a["torque"], a["bus"], a["winding"], a["board"], bin(a["bits"])[2:].zfill(4)))
                elif l and not l.startswith("281##1020141") and not l.startswith("281##1020142") and not l.startswith("281##1020143") and not l.startswith("281##1020144"): print("    ", l)
        sup = n["supply"]; fw = n["firmware"][0]
        print("   supply %.2f A mean, %.1f A peak at %.4f s; core %.0f %%; watchdog bit %d %s" % (sup["avg_amps"], sup["peak_amps"], sup["peak_at"], fw["busy"]*100, fw["bites"], fw["bitten"]))
        for p in parts:
            for k, v in n["parts"].items():
                if re.fullmatch(p, k): print("   %-10s" % k, {a: float("%.4g" % b) for a, b in v.items() if isinstance(b, (int, float))})
