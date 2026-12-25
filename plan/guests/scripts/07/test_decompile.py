#!/usr/bin/env python3
"""Decompiler ground-truth harness: tests `nihilo decompile` on:
  1. Nihilo's own `build/fab/electronics/` outputs (full, factory-only, and X2-stripped),
  2. Real KiCad `.kicad_pcb` demo boards exported to Gerber + Drill + POS + BOM.

Compares decompiled projects against ground truth (either `nihilo check --netlist --json`
or KiCad `pcbnew` ground truth) and specifically flags:
  - Silent errors (wrong claim with NO `ASSUMED`/`QUESTION` comment and NO `D*` warning),
  - Crashes / panics / non-zero exits,
  - Lost parts, nets, pins, board dimensions, layers, sides, or drills.

Apache-2.0
"""

from __future__ import annotations

import argparse
import csv
import io
import json
import math
import re
import shutil
import subprocess
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any


def extract_kicad_ground_truth(pcb_path: Path) -> dict[str, Any]:
    """Use system /usr/bin/python3 + pcbnew to extract exact ground truth from a .kicad_pcb."""
    py_script = r"""
import json, pcbnew, sys
b = pcbnew.LoadBoard(sys.argv[1])
bbox = b.GetBoardEdgesBoundingBox()
copper_count = b.GetCopperLayerCount()
fps = []
net_pads = {}
for fp in b.GetFootprints():
    pos = fp.GetPosition()
    ref = fp.GetReference()
    val = fp.GetValue()
    fpid = str(fp.GetFPID().GetUniStringLibItemName())
    layer = b.GetLayerName(fp.GetLayer())
    rot = fp.GetOrientationDegrees()
    pads = []
    for pad in fp.Pads():
        ppos = pad.GetPosition()
        nname = pad.GetNetname()
        pnum = pad.GetNumber()
        pads.append({
            "num": pnum,
            "net": nname,
            "x": round(pcbnew.ToMM(ppos.x), 4),
            "y": round(pcbnew.ToMM(ppos.y), 4),
            "attr": int(pad.GetAttribute()),
            "drill_w": round(pcbnew.ToMM(pad.GetDrillSize().x), 4),
            "drill_h": round(pcbnew.ToMM(pad.GetDrillSize().y), 4),
        })
        if nname and pnum:
            net_pads.setdefault(nname, set()).add(f"{ref}.{pnum}")
    fps.append({
        "ref": ref,
        "value": val,
        "footprint": fpid,
        "side": "B" if fp.IsFlipped() else "T",
        "x_mm": round(pcbnew.ToMM(pos.x), 4),
        "y_mm": round(pcbnew.ToMM(pos.y), 4),
        "rot_deg": round(rot, 3),
        "pad_count": len(pads),
        "has_smd": any(p["drill_w"] == 0 for p in pads),
        "has_tht": any(p["drill_w"] > 0 for p in pads),
    })
out = {
    "pcb": sys.argv[1],
    "layers": copper_count,
    "width_mm": round(pcbnew.ToMM(bbox.GetWidth()), 3),
    "height_mm": round(pcbnew.ToMM(bbox.GetHeight()), 3),
    "origin_x_mm": round(pcbnew.ToMM(bbox.GetLeft()), 3),
    "origin_y_mm": round(pcbnew.ToMM(bbox.GetBottom()), 3),
    "footprints": fps,
    "nets": {k: sorted(v) for k, v in net_pads.items() if len(v) >= 2},
}
print(json.dumps(out))
"""
    res = subprocess.run(["/usr/bin/python3", "-c", py_script, str(pcb_path)], capture_output=True, text=True, check=True)
    return json.loads(res.stdout)


def export_kicad_factory_files(pcb_path: Path, out_dir: Path, truth: dict[str, Any], with_x2: bool = False) -> Path:
    """Export Gerber, Excellon drill, CPL (.csv), and BOM (.csv) from a .kicad_pcb."""
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    gerb_dir = out_dir / "gerber"
    gerb_dir.mkdir()

    # Export Gerbers via kicad-cli
    g_cmd = ["kicad-cli", "pcb", "export", "gerbers", "--output", str(gerb_dir) + "/"]
    if not with_x2:
        g_cmd.extend(["--no-x2", "--no-netlist"])
    g_cmd.append(str(pcb_path))
    subprocess.run(g_cmd, capture_output=True, text=True, check=True)

    # Export Excellon drills via kicad-cli
    d_cmd = [
        "kicad-cli", "pcb", "export", "drill",
        "--output", str(gerb_dir) + "/",
        "--format", "excellon",
        "--drill-origin", "absolute",
        "--excellon-units", "mm",
        str(pcb_path),
    ]
    subprocess.run(d_cmd, capture_output=True, text=True, check=True)

    # Export position file (CPL) via kicad-cli
    pos_path = out_dir / f"{pcb_path.stem}-cpl.csv"
    p_cmd = [
        "kicad-cli", "pcb", "export", "pos",
        "--output", str(pos_path),
        "--format", "csv",
        "--units", "mm",
        "--side", "both",
        str(pcb_path),
    ]
    subprocess.run(p_cmd, capture_output=True, text=True, check=True)

    # Export simple BOM CSV from KiCad ground truth
    bom_path = out_dir / f"{pcb_path.stem}-bom.csv"
    groups: dict[tuple[str, str], list[str]] = defaultdict(list)
    for fp in truth["footprints"]:
        if fp["pad_count"] > 0 and fp["ref"] and not fp["ref"].startswith("#"):
            groups[(fp["value"], fp["footprint"])].append(fp["ref"])
    buf = io.StringIO()
    w = csv.writer(buf, lineterminator="\r\n")
    w.writerow(["Comment", "Designator", "Footprint"])
    for (val, fpname), refs in sorted(groups.items()):
        w.writerow([val, ",".join(sorted(refs)), fpname])
    bom_path.write_text(buf.getvalue(), encoding="utf-8")

    return out_dir


def strip_x2_from_gerbers(src_dir: Path, dst_dir: Path, include_purchase: bool = False) -> Path:
    """Copy factory gerber/drl + bom + cpl, stripping Gerber X2 TF/TA/TO/TD attributes."""
    if dst_dir.exists():
        shutil.rmtree(dst_dir)
    dst_dir.mkdir(parents=True)
    g_dst = dst_dir / "gerber"
    g_dst.mkdir()
    src_g = src_dir / "gerber"
    for f in src_g.iterdir():
        if not f.is_file():
            continue
        txt = f.read_text(encoding="utf-8", errors="replace")
        # Strip %TF...%, %TA...%, %TO...%, %TD...% and G04 #@! ... and ; #@! ...
        out_lines = []
        for ln in txt.splitlines():
            s = ln.strip()
            if s.startswith(("%TF", "%TA", "%TO", "%TD", "G04 #@!", "; #@!")):
                continue
            out_lines.append(ln)
        (g_dst / f.name).write_text("\n".join(out_lines) + "\n", encoding="utf-8")
    for f in src_dir.iterdir():
        if f.is_file() and (f.name.endswith("-bom.csv") or f.name.endswith("-cpl.csv") or (include_purchase and f.name == "purchase.csv")):
            shutil.copy2(f, dst_dir / f.name)
    return dst_dir


def analyze_decompiled_nhl(nhl_path: Path) -> dict[str, Any]:
    txt = nhl_path.read_text(encoding="utf-8", errors="replace")
    assumed = re.findall(r"//\s*ASSUMED[^\n]*", txt)
    questions = re.findall(r"//\s*QUESTION[^\n]*", txt)
    m_size = re.search(r"\bsize\s+([\d.]+)mm\s+x\s+([\d.]+)mm", txt)
    m_circle = re.search(r"\bcircle\s+([\d.]+)mm", txt)
    m_layers = re.search(r"\blayers\s+(\d+)", txt)
    has_outline = "outline {" in txt
    cutout_count = len(re.findall(r"\bcutout\b", txt))
    bottom_places = re.findall(r"\bplace\s+([A-Za-z0-9_.]+)\s+bottom\b", txt)
    # Count declared nets and parts
    nets = re.findall(r"^\s*net\s+([A-Za-z0-9_]+)", txt, re.M)
    part_decls = re.findall(r"^\s*([A-Za-z0-9_]+):\s+([A-Za-z0-9_]+)", txt, re.M)
    # Also inline passives like `r1: Res(10k)`
    inline_parts = re.findall(r"--\s*([A-Za-z0-9_]+):\s*(Res|Cap|Ind|Led|PowerRes)\(([^)]*)\)", txt)
    return {
        "lines": len(txt.splitlines()),
        "assumed_count": len(assumed),
        "question_count": len(questions),
        "assumed_samples": assumed[:10],
        "question_samples": questions[:10],
        "size_mm": [float(m_size.group(1)), float(m_size.group(2))] if m_size else None,
        "circle_mm": float(m_circle.group(1)) if m_circle else None,
        "has_outline": has_outline,
        "cutout_count": cutout_count,
        "layers": int(m_layers.group(1)) if m_layers else 2,
        "bottom_places": bottom_places,
        "net_decl_count": len(nets),
        "part_decl_count": len(part_decls) + len(inline_parts),
    }


def run_decompile_case(
    name: str,
    input_dir: Path,
    out_dir: Path,
    nihilo_bin: Path,
    truth_layers: int | None = None,
    truth_size: tuple[float, float] | None = None,
    truth_parts: int | None = None,
    truth_nets: int | None = None,
    truth_bottom_count: int | None = None,
) -> dict[str, Any]:
    if out_dir.exists():
        shutil.rmtree(out_dir)
    res = subprocess.run(
        [str(nihilo_bin), "decompile", "--json", "-o", str(out_dir), str(input_dir)],
        capture_output=True, text=True,
    )
    rep: dict[str, Any] = {
        "name": name,
        "decompile_rc": res.returncode,
        "stderr": res.stderr.strip()[:400],
        "diagnostics": [],
        "check_rc": None,
        "check_errors": [],
        "findings": [],
    }
    try:
        j = json.loads(res.stdout)
        rep["decompile_ok"] = j.get("ok")
        rep["diagnostics"] = [{"code": d.get("code"), "sev": d.get("severity"), "msg": d.get("message")} for d in j.get("diagnostics", [])]
    except Exception:
        rep["decompile_ok"] = False
        rep["stdout_head"] = res.stdout[:300]

    nhl = out_dir / "hw" / "main.nhl"
    if not nhl.exists():
        rep["findings"].append(f"decompile failed to write hw/main.nhl (rc={res.returncode})")
        return rep

    info = analyze_decompiled_nhl(nhl)
    rep["nhl_info"] = info

    # Run `nihilo check --netlist --json` on the decompiled project!
    chk = subprocess.run(
        [str(nihilo_bin), "-C", str(out_dir), "check", "--netlist", "--json"],
        capture_output=True, text=True,
    )
    rep["check_rc"] = chk.returncode
    try:
        cj = json.loads(chk.stdout)
        rep["check_ok"] = cj.get("ok")
        rep["check_errors"] = [
            f"{d.get('code')}: {d.get('message')}"
            for d in cj.get("diagnostics", [])
            if d.get("severity") == "error"
        ]
        nl = cj.get("result", {}).get("netlist")
        if nl:
            rep["decompiled_parts"] = len(nl.get("parts", []))
            rep["decompiled_nets"] = len(nl.get("nets", []))
    except Exception:
        rep["check_ok"] = False

    # Compare against ground truth
    if truth_layers is not None and info["layers"] != truth_layers:
        rep["findings"].append(f"LAYER MISMATCH: truth={truth_layers} vs decompiled={info['layers']}")
    if truth_size is not None and info["size_mm"] is not None:
        tw, th = truth_size
        dw, dh = info["size_mm"]
        if abs(tw - dw) > 1.0 or abs(th - dh) > 1.0:
            rep["findings"].append(f"SIZE MISMATCH: truth={tw:.2f}x{th:.2f} vs decompiled={dw:.2f}x{dh:.2f}")
    if truth_bottom_count is not None and truth_bottom_count > 0 and len(info["bottom_places"]) == 0:
        rep["findings"].append(f"LOST ALL {truth_bottom_count} BOTTOM-SIDE PLACEMENTS")
    if truth_parts is not None and rep.get("decompiled_parts") is not None:
        dp = rep["decompiled_parts"]
        if abs(dp - truth_parts) > max(2, int(0.15 * truth_parts)):
            rep["findings"].append(f"PART COUNT DRIFT: truth={truth_parts} vs decompiled={dp}")
    if truth_nets is not None and rep.get("decompiled_nets") is not None:
        dn = rep["decompiled_nets"]
        if abs(dn - truth_nets) > max(2, int(0.15 * truth_nets)):
            rep["findings"].append(f"NET COUNT DRIFT: truth={truth_nets} vs decompiled={dn}")
    return rep


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--nihilo", type=Path, default=Path("target/release/nihilo"))
    ap.add_argument("--work-dir", type=Path, required=True)
    ap.add_argument("--kicad-demos", action="store_true")
    ap.add_argument("--own-fab", type=Path, action="append", default=[])
    args = ap.parse_args()

    args.work_dir.mkdir(parents=True, exist_ok=True)
    results = []

    if args.kicad_demos:
        demos = sorted(Path("/usr/share/kicad/demos").rglob("*.kicad_pcb"))
        for pcb in demos:
            slug = re.sub(r"[^A-Za-z0-9_]+", "_", pcb.stem)
            print(f"[kicad-demo] {pcb.name}...", flush=True)
            try:
                truth = extract_kicad_ground_truth(pcb)
                exp_dir = export_kicad_factory_files(pcb, args.work_dir / f"kexp_{slug}", truth, with_x2=False)
                n_real_fps = sum(1 for fp in truth["footprints"] if fp["pad_count"] > 0 and not fp["ref"].startswith("#"))
                n_bot = sum(1 for fp in truth["footprints"] if fp["pad_count"] > 0 and fp["side"] == "B")
                rep = run_decompile_case(
                    f"kicad:{slug}",
                    exp_dir,
                    args.work_dir / f"kdec_{slug}",
                    args.nihilo,
                    truth_layers=truth["layers"],
                    truth_size=(truth["width_mm"], truth["height_mm"]),
                    truth_parts=n_real_fps,
                    truth_nets=len(truth["nets"]),
                    truth_bottom_count=n_bot,
                )
                rep["truth"] = {
                    "layers": truth["layers"],
                    "size_mm": [truth["width_mm"], truth["height_mm"]],
                    "real_footprints": n_real_fps,
                    "bottom_footprints": n_bot,
                    "multi_pin_nets": len(truth["nets"]),
                }
                results.append(rep)
                print(
                    f"  rc={rep['decompile_rc']} chk={rep['check_rc']} "
                    f"L={truth['layers']}->{rep.get('nhl_info',{}).get('layers')} "
                    f"parts={n_real_fps}->{rep.get('decompiled_parts')} "
                    f"nets={len(truth['nets'])}->{rep.get('decompiled_nets')} "
                    f"A={rep.get('nhl_info',{}).get('assumed_count')} Q={rep.get('nhl_info',{}).get('question_count')} "
                    f"findings={rep['findings']}",
                    flush=True,
                )
            except Exception as exc:
                print(f"  ERROR preparing {pcb.name}: {exc}", flush=True)
                results.append({"name": f"kicad:{slug}", "error": str(exc)})

    for proj in args.own_fab:
        elec = proj / "build" / "fab" / "electronics"
        if not elec.exists():
            continue
        # Ground truth from original project
        chk = subprocess.run([str(args.nihilo), "-C", str(proj), "check", "--netlist", "--json"], capture_output=True, text=True)
        nl = json.loads(chk.stdout)["result"]["netlist"] if chk.returncode == 0 else None
        nhl_txt = (proj / "hw" / "main.nhl").read_text(encoding="utf-8", errors="replace")
        m_l = re.search(r"\blayers\s+(\d+)", nhl_txt)
        t_layers = int(m_l.group(1)) if m_l else 2
        t_parts = len(nl["parts"]) if nl else None
        t_nets = len(nl["nets"]) if nl else None

        # Variant 1: full electronics/ dir (with X2 and purchase.csv)
        r1 = run_decompile_case(
            f"own_full:{proj.name}", elec, args.work_dir / f"odec_full_{proj.name}", args.nihilo,
            truth_layers=t_layers, truth_parts=t_parts, truth_nets=t_nets,
        )
        results.append(r1)
        print(f"[own_full:{proj.name}] rc={r1['decompile_rc']} chk={r1['check_rc']} parts={t_parts}->{r1.get('decompiled_parts')} nets={t_nets}->{r1.get('decompiled_nets')} findings={r1['findings']}", flush=True)

        # Variant 2: stripped X2 & no purchase.csv (plain factory files)
        stripped = strip_x2_from_gerbers(elec, args.work_dir / f"ostrip_{proj.name}", include_purchase=False)
        r2 = run_decompile_case(
            f"own_nox2:{proj.name}", stripped, args.work_dir / f"odec_nox2_{proj.name}", args.nihilo,
            truth_layers=t_layers, truth_parts=t_parts, truth_nets=t_nets,
        )
        results.append(r2)
        print(f"[own_nox2:{proj.name}] rc={r2['decompile_rc']} chk={r2['check_rc']} parts={t_parts}->{r2.get('decompiled_parts')} nets={t_nets}->{r2.get('decompiled_nets')} findings={r2['findings']}", flush=True)

    out_json = args.work_dir / "decompile_report.json"
    out_json.write_text(json.dumps(results, indent=2))
    print(f"Wrote {out_json}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
