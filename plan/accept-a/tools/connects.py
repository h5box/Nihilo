"""Every time that LeRobot connected to the board in my trials: how fast the simulation lived meanwhile, and whether it worked.
From the stamped outputs evidence/*.txt (wall and simulated seconds). A connect that a fault of the trial explains is left out."""
import pathlib, re
E = pathlib.Path(__file__).resolve().parent.parent / "evidence"; rows = []
explained = {"c1n.again1", "c3r.again1", "c7.second", "s1.mover"}   # stop pressed, board holds, port taken, transistor leaks
for f in sorted(E.glob("*.txt")):
    if f.stem in explained: continue
    L = [(float(m[1]), float(m[2]), m[3]) for m in (re.match(r"\[wall\s+([\d.]+) sim\s+([\d.]+)\] (.*)", l) for l in f.read_text(errors="replace").splitlines()) if m]
    a = next((x for x in L if x[2].startswith("-> Enter")), None) or next((x for x in L if x[2].startswith("started")), None)
    b = next((x for x in L if x[2] == "| connected"), None); e = next((x for x in L if "Error: " in x[2] and "|" in x[2]), None)
    if not a or not (b or e): continue
    ok = b is not None and (e is None or b[0] <= e[0]); z = b if ok else e
    if z[0] - a[0] > 0.05: rows.append(((z[1] - a[1]) / (z[0] - a[0]), ok, f.stem, z[2][2:140] if not ok else ""))
for r in sorted(rows): print(f"pace {r[0]:5.2f}  {'connected' if r[1] else 'FAILED   '}  {r[2]:14s} {r[3]}")
print(len(rows), "connects,", sum(not r[1] for r in rows), "failed")
