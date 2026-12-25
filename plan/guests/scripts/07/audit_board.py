#!/usr/bin/env python3
"""Independent factory-file auditor for Nihilo PCB / enclosure / jig outputs.

Reads ONLY the generated factory files (Gerber, Excellon drill, BOM, CPL,
purchase.csv, KiCad project, STL meshes) and compares reconstructed copper
connectivity, geometry, assembly lists, KiCad DRC, and 3D enclosures against
the source netlist (`nihilo check --netlist --json`) and factory limits.

Apache-2.0
"""

from __future__ import annotations

import argparse
import csv
import io
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import gerbonara
import gerbonara.graphic_objects as go
import gerbonara.graphic_primitives as gp
from gerbonara import ExcellonFile, GerberFile
from gerbonara.graphic_primitives import MM
import networkx as nx
import numpy as np
import shapely
from shapely import affinity
from shapely.geometry import LineString, MultiPolygon, Point, Polygon
from shapely.ops import polygonize, unary_union
from shapely.strtree import STRtree
import trimesh

# PyGerber independent parser check
try:
    from pygerber.gerberx3.api.v2 import GerberFile as PyGerberFile
except Exception:
    PyGerberFile = None


# Tolerance matching docs/FAB.md ("more than 0.0005 mm are missing") + polygonization slack
EPS = 0.002


@dataclass
class Issue:
    severity: str  # "A", "B", "C", "INFO"
    category: str
    message: str
    details: dict[str, Any] = field(default_factory=dict)


def rect_to_polygon(x: float, y: float, w: float, h: float, rot_rad: float) -> Polygon:
    """Exact rotated rectangle centered at (x, y) with CCW rotation rot_rad.
    Avoids gerbonara's buggy Rectangle.to_arc_poly()."""
    c, s = math.cos(rot_rad), math.sin(rot_rad)
    hw, hh = w / 2.0, h / 2.0
    corners = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)]
    pts = [(x + dx * c - dy * s, y + dx * s + dy * c) for dx, dy in corners]
    return Polygon(pts)


def arc_points(x1: float, y1: float, x2: float, y2: float, cx: float, cy: float,
               clockwise: bool, steps_per_circle: int = 64) -> list[tuple[float, float]]:
    r = math.hypot(x1 - cx, y1 - cy)
    if r < 1e-9:
        return [(x1, y1), (x2, y2)]
    a1 = math.atan2(y1 - cy, x1 - cx)
    a2 = math.atan2(y2 - cy, x2 - cx)
    if math.isclose(x1, x2, abs_tol=1e-6) and math.isclose(y1, y2, abs_tol=1e-6):
        sweep = -2.0 * math.pi if clockwise else 2.0 * math.pi
    else:
        if clockwise:
            sweep = (a2 - a1) % (2.0 * math.pi)
            if sweep > 0:
                sweep -= 2.0 * math.pi
            if sweep == 0:
                sweep = -2.0 * math.pi
        else:
            sweep = (a2 - a1) % (2.0 * math.pi)
            if sweep == 0:
                sweep = 2.0 * math.pi
    n = max(4, int(math.ceil(abs(sweep) / (2.0 * math.pi) * steps_per_circle)))
    pts = []
    for i in range(n + 1):
        a = a1 + sweep * (i / n)
        pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    pts[0] = (x1, y1)
    pts[-1] = (x2, y2)
    return pts


def primitive_to_shapely(prim: Any, quad_segs: int = 12) -> Any:
    if isinstance(prim, gp.Circle):
        if prim.r <= 0:
            return Point(prim.x, prim.y).buffer(1e-6, quad_segs=quad_segs)
        return Point(prim.x, prim.y).buffer(prim.r, quad_segs=quad_segs)
    if isinstance(prim, gp.Rectangle):
        if prim.w <= 0 or prim.h <= 0:
            return None
        return rect_to_polygon(prim.x, prim.y, prim.w, prim.h, prim.rotation)
    if isinstance(prim, gp.Line):
        r = max(prim.width / 2.0, 1e-6)
        if math.isclose(prim.x1, prim.x2, abs_tol=1e-7) and math.isclose(prim.y1, prim.y2, abs_tol=1e-7):
            return Point(prim.x1, prim.y1).buffer(r, quad_segs=quad_segs)
        return LineString([(prim.x1, prim.y1), (prim.x2, prim.y2)]).buffer(r, cap_style="round", quad_segs=quad_segs)
    if isinstance(prim, gp.Arc):
        r = max(prim.width / 2.0, 1e-6)
        pts = arc_points(prim.x1, prim.y1, prim.x2, prim.y2, prim.cx, prim.cy, prim.clockwise)
        return LineString(pts).buffer(r, cap_style="round", quad_segs=quad_segs)
    if isinstance(prim, gp.ArcPoly):
        pts: list[tuple[float, float]] = []
        for p1, p2, arc in prim.segments:
            if arc is None or arc[0] is None:
                if not pts or pts[-1] != p1:
                    pts.append(p1)
                pts.append(p2)
            else:
                cw, (cx, cy) = arc
                ap = arc_points(p1[0], p1[1], p2[0], p2[1], cx, cy, cw)
                if pts and pts[-1] == ap[0]:
                    pts.extend(ap[1:])
                else:
                    pts.extend(ap)
        if len(pts) < 3:
            return None
        poly = Polygon(pts)
        if not poly.is_valid:
            poly = poly.buffer(0)
        return poly if not poly.is_empty else None
    return None


def obj_to_shapely(obj: Any, quad_segs: int = 12) -> tuple[Any, bool]:
    """Convert a gerbonara GraphicObject to (shapely geometry, is_dark)."""
    prims = list(obj.to_primitives(unit=MM))
    dark_parts = []
    clear_parts = []
    for p in prims:
        g = primitive_to_shapely(p, quad_segs=quad_segs)
        if g is None or g.is_empty:
            continue
        if p.polarity_dark:
            dark_parts.append(g)
        else:
            clear_parts.append(g)
    if obj.polarity_dark:
        geom = unary_union(dark_parts) if dark_parts else Polygon()
        if clear_parts and not geom.is_empty:
            geom = geom.difference(unary_union(clear_parts))
        return geom, True
    else:
        # Object itself is clear polarity (e.g. %LPC*% region hole)
        parts = clear_parts if clear_parts else dark_parts
        geom = unary_union(parts) if parts else Polygon()
        return geom, False


def parse_x2_tags_from_gerber(path: Path) -> dict[str, Any]:
    """Independently parse Gerber X2 TF/TA/TO/TD attributes and tag every D03/D01/G36 event."""
    text = path.read_text(encoding="utf-8", errors="replace")
    tf: dict[str, str] = {}
    ta: dict[str, str] = {}
    aperture_func: dict[int, str] = {}
    to_state: dict[str, str] = {}
    flashes: list[dict[str, Any]] = []
    draws: list[dict[str, Any]] = []
    regions: list[dict[str, Any]] = []
    cur_tool: int | None = None
    cur_pos: tuple[float, float] = (0.0, 0.0)
    in_region = False
    polarity = "D"
    has_aperture = False
    has_m02 = False
    fmt_int, fmt_dec = 4, 6
    scale = 1e-6

    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line:
            continue
        if line.startswith("%FSLA"):
            m = re.search(r"X(\d)(\d)Y(\d)(\d)", line)
            if m:
                fmt_int, fmt_dec = int(m.group(1)), int(m.group(2))
                scale = 10.0 ** (-fmt_dec)
        elif line == "%MOMM*%":
            pass
        elif line == "%LPC*%":
            polarity = "C"
        elif line == "%LPD*%":
            polarity = "D"
        elif line.startswith("G04 #@! ") or line.startswith("%T"):
            body = line
            if body.startswith("G04 #@! "):
                body = body[len("G04 #@! "):].rstrip("*")
            elif body.startswith("%") and body.endswith("%"):
                body = body[1:-1].rstrip("*")
            if body.startswith("TF."):
                parts = body[3:].split(",", 1)
                tf[parts[0]] = parts[1] if len(parts) > 1 else ""
            elif body.startswith("TA."):
                parts = body[3:].split(",", 1)
                ta[parts[0]] = parts[1] if len(parts) > 1 else ""
            elif body.startswith("TO."):
                parts = body[3:].split(",", 1)
                to_state[parts[0]] = parts[1] if len(parts) > 1 else ""
            elif body.startswith("TD"):
                rest = body[2:].strip()
                if not rest:
                    ta.clear()
                    to_state.clear()
                elif rest.startswith("."):
                    ta.pop(rest[1:], None)
                    to_state.pop(rest[1:], None)
        elif line.startswith("%ADD"):
            has_aperture = True
            m = re.match(r"%ADD(\d+)", line)
            if m:
                aperture_func[int(m.group(1))] = ta.get("AperFunction", "")
        elif line == "G36*":
            in_region = True
            regions.append({
                "polarity": polarity,
                "net": to_state.get("N"),
                "aper_func": ta.get("AperFunction", ""),
            })
        elif line == "G37*":
            in_region = False
        elif line == "M02*":
            has_m02 = True
        elif re.match(r"^D(\d+)\*$", line):
            d = int(line[1:-1])
            if d >= 10:
                cur_tool = d
        elif not in_region and re.search(r"D0[123]\*$", line):
            mx = re.search(r"X(-?\d+)", line)
            my = re.search(r"Y(-?\d+)", line)
            x = int(mx.group(1)) * scale if mx else cur_pos[0]
            y = int(my.group(1)) * scale if my else cur_pos[1]
            op = line[-4:-1]
            if op == "D03":
                flashes.append({
                    "x": x,
                    "y": y,
                    "tool": cur_tool,
                    "aper_func": aperture_func.get(cur_tool, ""),
                    "P": to_state.get("P"),
                    "N": to_state.get("N"),
                    "C": to_state.get("C"),
                    "polarity": polarity,
                })
            elif op == "D01":
                draws.append({
                    "from": cur_pos,
                    "to": (x, y),
                    "tool": cur_tool,
                    "aper_func": aperture_func.get(cur_tool, ""),
                    "N": to_state.get("N"),
                    "C": to_state.get("C"),
                    "polarity": polarity,
                })
            cur_pos = (x, y)

    return {
        "tf": tf,
        "has_aperture": has_aperture,
        "has_m02": has_m02,
        "flashes": flashes,
        "draws": draws,
        "regions": regions,
        "aperture_func": aperture_func,
    }


def build_layer_geometry(gf: GerberFile, quad_segs: int = 12) -> Any:
    """Reconstruct exact composite layer geometry respecting LPD/LPC draw order."""
    acc = Polygon()
    batch_dark: list[Any] = []
    batch_clear: list[Any] = []

    def flush():
        nonlocal acc, batch_dark, batch_clear
        if batch_dark:
            u = unary_union(batch_dark)
            acc = u if acc.is_empty else acc.union(u)
            batch_dark = []
        if batch_clear:
            u = unary_union(batch_clear)
            if not acc.is_empty:
                acc = acc.difference(u)
            batch_clear = []

    for obj in gf.objects:
        g, is_dark = obj_to_shapely(obj, quad_segs=quad_segs)
        if g is None or g.is_empty:
            continue
        if is_dark:
            if batch_clear:
                flush()
            batch_dark.append(g)
        else:
            if batch_dark:
                flush()
            batch_clear.append(g)
    flush()
    if not acc.is_valid:
        acc = acc.buffer(0)
    return acc


def explode_polygons(geom: Any) -> list[Polygon]:
    if geom is None or geom.is_empty:
        return []
    if isinstance(geom, Polygon):
        return [geom]
    if isinstance(geom, MultiPolygon):
        return [p for p in geom.geoms if not p.is_empty]
    if hasattr(geom, "geoms"):
        out = []
        for g in geom.geoms:
            out.extend(explode_polygons(g))
        return out
    return []


def parse_drill_file(path: Path) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    """Parse Excellon drill file both via gerbonara and raw XNC metadata."""
    text = path.read_text(encoding="utf-8", errors="replace")
    tf: dict[str, str] = {}
    tool_purpose: dict[str, str] = {}
    tool_diam: dict[str, float] = {}
    cur_purpose = ""
    has_m48 = False
    has_metric = False
    has_m30 = False
    raw_hits: list[dict[str, Any]] = []
    cur_tool = None
    in_header = True

    for raw in text.splitlines():
        line = raw.strip()
        if not line:
            continue
        if line == "M48":
            has_m48 = True
        elif line == "METRIC":
            has_metric = True
        elif line == "%":
            in_header = False
        elif line == "M30":
            has_m30 = True
        elif line.startswith("; #@! "):
            body = line[len("; #@! "):].strip()
            if body.startswith("TF."):
                p = body[3:].split(",", 1)
                tf[p[0]] = p[1] if len(p) > 1 else ""
            elif body.startswith("TA.AperFunction,"):
                cur_purpose = body.split(",", 1)[1].strip()
        elif in_header:
            m = re.match(r"^(T\d+)C([\d.]+)$", line)
            if m:
                tool_diam[m.group(1)] = float(m.group(2))
                tool_purpose[m.group(1)] = cur_purpose
        else:
            m_t = re.match(r"^(T\d+)$", line)
            if m_t:
                cur_tool = m_t.group(1)
                continue
            m_slot = re.match(r"^X(-?[\d.]+)Y(-?[\d.]+)G85X(-?[\d.]+)Y(-?[\d.]+)$", line)
            if m_slot and cur_tool:
                x1, y1, x2, y2 = map(float, m_slot.groups())
                d = tool_diam[cur_tool]
                geom = LineString([(x1, y1), (x2, y2)]).buffer(d / 2.0, cap_style="round", quad_segs=16)
                length = math.hypot(x2 - x1, y2 - y1) + d
                raw_hits.append({
                    "kind": "slot",
                    "x1": x1, "y1": y1, "x2": x2, "y2": y2,
                    "cx": (x1 + x2) / 2.0, "cy": (y1 + y2) / 2.0,
                    "diam": d, "length": length,
                    "tool": cur_tool,
                    "purpose": tool_purpose.get(cur_tool, ""),
                    "geom": geom,
                })
                continue
            m_hit = re.match(r"^X(-?[\d.]+)Y(-?[\d.]+)$", line)
            if m_hit and cur_tool:
                x, y = map(float, m_hit.groups())
                d = tool_diam[cur_tool]
                geom = Point(x, y).buffer(d / 2.0, quad_segs=16)
                raw_hits.append({
                    "kind": "hole",
                    "x": x, "y": y, "cx": x, "cy": y,
                    "diam": d, "length": d,
                    "tool": cur_tool,
                    "purpose": tool_purpose.get(cur_tool, ""),
                    "geom": geom,
                })

    # Cross-check with gerbonara ExcellonFile parser
    gerbonara_err = None
    gerbonara_count = 0
    try:
        ef = ExcellonFile.open(str(path))
        gerbonara_count = len(list(ef.objects))
    except Exception as exc:
        gerbonara_err = str(exc)

    meta = {
        "tf": tf,
        "has_m48": has_m48,
        "has_metric": has_metric,
        "has_m30": has_m30,
        "tool_count": len(tool_diam),
        "raw_hit_count": len(raw_hits),
        "gerbonara_count": gerbonara_count,
        "gerbonara_err": gerbonara_err,
    }
    return raw_hits, meta


def parse_outline(gko_path: Path) -> tuple[Polygon | None, list[Polygon], list[Issue]]:
    issues: list[Issue] = []
    gf = GerberFile.open(str(gko_path))
    segments: list[LineString] = []
    widths: set[float] = set()
    for obj in gf.objects:
        for p in obj.to_primitives(unit=MM):
            if isinstance(p, gp.Line):
                widths.add(round(p.width, 4))
                if not (math.isclose(p.x1, p.x2, abs_tol=1e-6) and math.isclose(p.y1, p.y2, abs_tol=1e-6)):
                    segments.append(LineString([(round(p.x1, 5), round(p.y1, 5)), (round(p.x2, 5), round(p.y2, 5))]))
            elif isinstance(p, gp.Arc):
                widths.add(round(p.width, 4))
                pts = arc_points(p.x1, p.y1, p.x2, p.y2, p.cx, p.cy, p.clockwise, steps_per_circle=512)
                pts = [(round(a, 5), round(b, 5)) for a, b in pts]
                segments.append(LineString(pts))
            else:
                issues.append(Issue("B", "outline", f"Unexpected primitive {type(p).__name__} on outline layer"))

    if widths and not all(abs(w - 0.15) < 0.01 for w in widths):
        issues.append(Issue("C", "outline", f"Outline stroke width(s) {sorted(widths)} mm != 0.15 mm"))

    if not segments:
        issues.append(Issue("A", "outline", "Outline layer (.GKO) has no edges"))
        return None, [], issues

    # Polygonize all closed rings
    merged = unary_union(segments)
    polys = list(polygonize(merged))
    if not polys:
        issues.append(Issue("A", "outline", "Outline layer (.GKO) does not form a closed contour"))
        return None, [], issues

    polys.sort(key=lambda p: p.area, reverse=True)
    outer_shell = Polygon(polys[0].exterior)
    outer = outer_shell
    cutouts = []
    for p in polys[1:]:
        if outer_shell.contains(p.representative_point()):
            cutouts.append(p)
        else:
            issues.append(Issue("A", "outline", f"Outline layer has extra contour outside main board (area {p.area:.2f} mm2)"))

    # Check for dangling outline segments not part of any closed loop
    used_edges = unary_union([p.exterior for p in polys])
    leftover = merged.difference(used_edges.buffer(0.002))
    if not leftover.is_empty and leftover.length > 0.05:
        issues.append(Issue("B", "outline", f"Outline layer has {leftover.length:.3f} mm of open/dangling strokes"))

    return outer, cutouts, issues


def parse_csv_strict(path: Path, expected_header: list[str]) -> tuple[list[dict[str, str]], list[Issue]]:
    issues: list[Issue] = []
    raw = path.read_bytes()
    if raw.startswith(b"\xef\xbb\xbf"):
        issues.append(Issue("C", "csv", f"{path.name} has UTF-8 BOM (spec says no BOM)"))
    text = raw.decode("utf-8")
    # Check CRLF line endings
    if "\n" in text:
        stripped = text.replace("\r\n", "")
        if "\n" in stripped or "\r" in stripped:
            issues.append(Issue("C", "csv", f"{path.name} does not use strict CRLF line endings"))
    reader = csv.reader(io.StringIO(text))
    rows = list(reader)
    if not rows:
        issues.append(Issue("A", "csv", f"{path.name} is empty"))
        return [], issues
    if rows[0] != expected_header:
        issues.append(Issue("A", "csv", f"{path.name} header mismatch: got {rows[0]}, want {expected_header}"))
        return [], issues
    out = []
    for idx, r in enumerate(rows[1:], start=2):
        if len(r) != len(expected_header):
            issues.append(Issue("A", "csv", f"{path.name} row {idx} has {len(r)} cols, want {len(expected_header)}"))
            continue
        out.append(dict(zip(expected_header, r)))
    return out, issues


def check_stl(path: Path) -> tuple[dict[str, Any], list[Issue]]:
    issues: list[Issue] = []
    mesh = trimesh.load_mesh(str(path), force="mesh")
    bounds = mesh.bounds
    size = (bounds[1] - bounds[0]).tolist() if bounds is not None else [0, 0, 0]
    components = mesh.split(only_watertight=False)
    info = {
        "file": path.name,
        "vertices": int(len(mesh.vertices)),
        "faces": int(len(mesh.faces)),
        "watertight": bool(mesh.is_watertight),
        "winding_consistent": bool(mesh.is_winding_consistent),
        "volume_mm3": float(mesh.volume),
        "components": len(components),
        "size_mm": [round(s, 3) for s in size],
        "bounds_min": [round(v, 3) for v in bounds[0].tolist()],
        "bounds_max": [round(v, 3) for v in bounds[1].tolist()],
    }
    if not mesh.is_watertight:
        issues.append(Issue("A", "stl", f"{path.name} is NOT watertight (open mesh edges)"))
    if not mesh.is_winding_consistent:
        issues.append(Issue("A", "stl", f"{path.name} has inconsistent face winding"))
    if mesh.volume <= 0:
        issues.append(Issue("A", "stl", f"{path.name} has non-positive volume ({mesh.volume:.3f} mm3)"))
    if len(components) != 1:
        issues.append(Issue("A", "stl", f"{path.name} has {len(components)} disconnected components (expected 1 solid)"))
    # Check degenerate faces
    areas = mesh.area_faces
    degen = int(np.sum(areas < 1e-10))
    if degen > 0:
        issues.append(Issue("C", "stl", f"{path.name} has {degen} degenerate near-zero-area triangles"))
    # Estimate minimum wall thickness by casting inward rays from face centroids
    if mesh.is_watertight and len(mesh.faces) > 0:
        rng = np.random.default_rng(42)
        sample_n = min(600, len(mesh.faces))
        # Weight sampling by face area so tiny chamfers don't dominate, plus include random faces
        probs = areas / areas.sum() if areas.sum() > 0 else None
        idx = rng.choice(len(mesh.faces), size=sample_n, replace=False, p=probs)
        origins = mesh.triangles_center[idx] - mesh.face_normals[idx] * 0.01
        directions = -mesh.face_normals[idx]
        locs, idx_ray, _ = mesh.ray.intersects_location(origins, directions, multiple_hits=False)
        if len(locs) > 0:
            dists = np.linalg.norm(locs - origins[idx_ray], axis=1) + 0.01
            # Filter out tiny self-hits at grazing edges (<0.05mm) and measure true thin walls
            # Actually check if any face has opposing parallel face < 0.78mm!
            min_d = float(np.min(dists))
            p5_d = float(np.percentile(dists, 5))
            info["min_ray_thickness_mm"] = round(min_d, 3)
            info["p5_ray_thickness_mm"] = round(p5_d, 3)
            # Check strict opposing-normal wall thickness (avoid sharp corner grazing hits)
            locs_all, idx_ray_all, idx_tri_all = mesh.ray.intersects_location(origins, directions, multiple_hits=True)
            thin_walls = []
            if len(locs_all) > 0:
                ray_best: dict[int, tuple[float, float]] = {}
                for loc, r_i, t_i in zip(locs_all, idx_ray_all, idx_tri_all):
                    src_f = idx[r_i]
                    if t_i == src_f:
                        continue
                    dot = float(np.dot(mesh.face_normals[src_f], mesh.face_normals[t_i]))
                    d = float(np.linalg.norm(loc - origins[r_i])) + 0.01
                    if r_i not in ray_best or d < ray_best[r_i][0]:
                        ray_best[r_i] = (d, dot)
                for r_i, (d, dot) in ray_best.items():
                    # Opposing faces (nearly anti-parallel normals, dot < -0.9) represent an actual wall thickness
                    if dot < -0.9 and d < 0.75:
                        thin_walls.append((d, origins[r_i].tolist()))
            if thin_walls:
                thin_walls.sort(key=lambda x: x[0])
                info["thin_wall_mm"] = round(thin_walls[0][0], 3)
                issues.append(Issue(
                    "B", "stl_wall",
                    f"{path.name} has opposing-face wall thickness {thin_walls[0][0]:.3f} mm (< 0.8 mm printable minimum) at {[round(v, 2) for v in thin_walls[0][1]]}",
                    {"count": len(thin_walls), "min_mm": round(thin_walls[0][0], 3)},
                ))
    return info, issues


def run_kicad_drc(pcb_path: Path) -> tuple[dict[str, Any], list[Issue]]:
    issues: list[Issue] = []
    # Check raw .kicad_pcb for zero-length gr_line / fp_line segments
    pcb_text = pcb_path.read_text(encoding="utf-8", errors="replace")
    zero_len_lines = 0
    for m in re.finditer(r"\((?:gr_line|fp_line)\s+\(start\s+(-?[\d.]+)\s+(-?[\d.]+)\)\s+\(end\s+(-?[\d.]+)\s+(-?[\d.]+)\)", pcb_text):
        x1, y1, x2, y2 = map(float, m.groups())
        if math.hypot(x2 - x1, y2 - y1) < 1e-6:
            zero_len_lines += 1
    if zero_len_lines > 0:
        issues.append(Issue("C", "kicad_zero_line", f"{pcb_path.name} contains {zero_len_lines} zero-length gr_line/fp_line primitives (start == end)"))

    with tempfile.TemporaryDirectory() as td:
        out_rpt = Path(td) / "drc.rpt"
        out_fp = Path(td) / "fps.json"
        py_script = (
            "import json, pcbnew, sys\n"
            "b = pcbnew.LoadBoard(sys.argv[1])\n"
            "ok = pcbnew.WriteDRCReport(b, sys.argv[2], pcbnew.EDA_UNITS_MILLIMETRES, True)\n"
            "fps = []\n"
            "for fp in b.GetFootprints():\n"
            "    pos = fp.GetPosition()\n"
            "    fps.append({\n"
            "        'ref': fp.GetReference(),\n"
            "        'x_mm': pcbnew.ToMM(pos.x),\n"
            "        'y_mm': pcbnew.ToMM(pos.y),\n"
            "        'layer': b.GetLayerName(fp.GetLayer()),\n"
            "        'rot_deg': fp.GetOrientationDegrees(),\n"
            "    })\n"
            "open(sys.argv[3], 'w').write(json.dumps(fps))\n"
            "sys.exit(0 if ok else 2)\n"
        )
        res = subprocess.run(["/usr/bin/python3", "-c", py_script, str(pcb_path), str(out_rpt), str(out_fp)], capture_output=True, text=True)
        if res.returncode != 0 or not out_rpt.exists():
            issues.append(Issue("B", "kicad_drc", f"KiCad pcbnew WriteDRCReport failed (rc={res.returncode}): {res.stderr.strip()[:300]}"))
            return {"rc": res.returncode, "stderr": res.stderr}, issues
        rpt = out_rpt.read_text(encoding="utf-8", errors="replace")
        fps = json.loads(out_fp.read_text()) if out_fp.exists() else []
        m_v = re.search(r"Found (\d+) DRC violations", rpt)
        m_u = re.search(r"Found (\d+) unconnected pads", rpt)
        m_f = re.search(r"Found (\d+) Footprint errors", rpt)
        n_v = int(m_v.group(1)) if m_v else 0
        n_u = int(m_u.group(1)) if m_u else 0
        n_f = int(m_f.group(1)) if m_f else 0

        # Parse individual entries: `[rule_type]: Description\n    Local override; Severity: error/warning`
        by_type: dict[str, int] = defaultdict(int)
        lines = rpt.splitlines()
        i = 0
        while i < len(lines):
            m = re.match(r"^\[([^\]]+)\]:\s*(.*)$", lines[i].strip())
            if m:
                rule_type, desc = m.group(1), m.group(2)
                sev = "error"
                if i + 1 < len(lines):
                    ms = re.search(r"Severity:\s*(\w+)", lines[i + 1])
                    if ms:
                        sev = ms.group(1).lower()
                by_type[f"{sev}:{rule_type}"] += 1
                if sev == "error":
                    issues.append(Issue("A", "kicad_drc", f"KiCad DRC error [{rule_type}]: {desc}"))
                elif sev == "warning":
                    issues.append(Issue("C", "kicad_drc_warn", f"KiCad DRC warning [{rule_type}]: {desc}"))
            i += 1
        if n_u > 0 and not any("unconnected" in k for k in by_type):
            issues.append(Issue("A", "kicad_drc", f"KiCad DRC reports {n_u} unconnected pads"))
        if n_f > 0 and not any("footprint" in k for k in by_type):
            issues.append(Issue("B", "kicad_drc", f"KiCad DRC reports {n_f} footprint errors"))

        summary = {
            "rc": res.returncode,
            "violations_total": n_v,
            "unconnected_total": n_u,
            "footprint_errors": n_f,
            "zero_len_lines": zero_len_lines,
            "footprint_count": len(fps),
            "footprints": fps,
            "by_type": dict(by_type),
        }
        return summary, issues



def run_gerbv_check(gerber_files: list[Path], drill_files: list[Path]) -> list[Issue]:
    issues: list[Issue] = []
    with tempfile.TemporaryDirectory() as td:
        out_png = Path(td) / "check.png"
        all_files = [str(p) for p in gerber_files + drill_files]
        res = subprocess.run(
            ["gerbv", "--export=png", "--dpi=150", f"--output={out_png}", *all_files],
            capture_output=True, text=True,
        )
        if res.returncode != 0 or not out_png.exists() or out_png.stat().st_size == 0:
            issues.append(Issue("B", "gerbv", f"gerbv failed (rc={res.returncode}): {res.stderr.strip()[:300]}"))
        else:
            # Check for non-benign gerbv stderr warnings
            warns = [ln.strip() for ln in res.stderr.splitlines() if ln.strip() and "CRITICAL" in ln or "ERROR" in ln or "WARNING" in ln]
            # Filter GTK headless display noise
            real_warns = [w for w in warns if not any(k in w for k in ["GTK", "Gdk", "Pango", "DISPLAY", "dbind", "AT-SPI"])]
            if real_warns:
                issues.append(Issue("B", "gerbv", f"gerbv warnings: {'; '.join(real_warns[:3])}"))
    return issues


def audit_project(project_dir: Path, nihilo_bin: Path, render_dir: Path | None = None) -> dict[str, Any]:
    issues: list[Issue] = []
    fab_dir = project_dir / "build" / "fab"
    elec_dir = fab_dir / "electronics"
    gerber_dir = elec_dir / "gerber"
    mech_dir = fab_dir / "mechanics"
    test_dir = fab_dir / "test"

    result: dict[str, Any] = {
        "project": project_dir.name,
        "fab_exists": fab_dir.exists(),
        "stats": {},
        "issues": [],
    }
    if not fab_dir.exists() or not elec_dir.exists():
        issues.append(Issue("B", "missing_fab", f"{fab_dir} does not exist"))
        result["issues"] = [i.__dict__ for i in issues]
        return result

    # 1. Source ground-truth netlist via `nihilo check --netlist --json`
    chk = subprocess.run(
        [str(nihilo_bin), "-C", str(project_dir), "check", "--netlist", "--json"],
        capture_output=True, text=True,
    )
    if chk.returncode != 0:
        issues.append(Issue("B", "source_check", f"nihilo check failed: {chk.stderr[:200]}"))
        result["issues"] = [i.__dict__ for i in issues]
        return result
    chk_json = json.loads(chk.stdout)
    nl = chk_json["result"]["netlist"]
    source_parts_by_path = {p["path"]: p for p in nl["parts"]}
    source_parts_by_refdes = {p["refdes"]: p for p in nl["parts"]}
    source_nets = nl["nets"]

    # Parse board settings from hw/main.nhl for factory rule comparison (color, copper, thickness, rules)
    nhl_text = (project_dir / "hw" / "main.nhl").read_text(encoding="utf-8", errors="replace")
    m_layers = re.search(r"\blayers\s+(\d+)", nhl_text)
    layers_n = int(m_layers.group(1)) if m_layers else 2
    m_copper = re.search(r"\bcopper\s+([\d.]+)um", nhl_text)
    copper_um = float(m_copper.group(1)) if m_copper else 35.0
    m_thick = re.search(r"\bthickness\s+([\d.]+)mm", nhl_text)
    thickness_mm = float(m_thick.group(1)) if m_thick else 1.6
    m_color = re.search(r"\bcolor\s+(green|red|yellow|blue|purple|black|white)\b", nhl_text)
    board_color = m_color.group(1) if m_color else "green"
    m_track = re.search(r"\btrack\s+([\d.]+)mm", nhl_text)
    rule_track = float(m_track.group(1)) if m_track else 0.2
    m_clr = re.search(r"\bclearance\s+([\d.]+)mm", nhl_text)
    rule_clearance = float(m_clr.group(1)) if m_clr else 0.2
    m_edge = re.search(r"\bedge\s+([\d.]+)mm", nhl_text)
    rule_edge = float(m_edge.group(1)) if m_edge else 0.5

    # Factory limits per docs/FAB.md
    if copper_um <= 35.5:
        fac_track_gap = 0.10
        fac_pth_ring = 0.18
        fac_web = 0.13 if board_color in ("white", "black") else 0.10
    elif copper_um <= 70.5:
        fac_track_gap = 0.16
        fac_pth_ring = 0.25
        fac_web = 0.20
    elif copper_um <= 88.0:
        fac_track_gap = 0.20
        fac_pth_ring = 0.25
        fac_web = 0.20
    else:
        fac_track_gap = 0.25
        fac_pth_ring = 0.25
        fac_web = 0.20
    fac_via_ring = 0.05
    fac_smd_pad_gap = max(0.15, fac_track_gap)
    fac_edge = 0.20
    fac_hole_clr = 0.20
    fac_inner_pad_hole_clr = 0.30
    fac_mask_cover = 0.09
    fac_silk_gap = 0.15

    # Find board file stem from *-gerber.zip
    zips = list(elec_dir.glob("*-gerber.zip"))
    if len(zips) != 1:
        issues.append(Issue("A", "archive", f"Expected 1 *-gerber.zip, found {len(zips)}"))
        result["issues"] = [i.__dict__ for i in issues]
        return result
    zip_path = zips[0]
    stem = zip_path.name[:-len("-gerber.zip")]

    # 2. Check ZIP archive vs gerber/ directory and expected layer set
    expected_exts = ["GTL", "GBL", "GTS", "GBS", "GTO", "GBO", "GTP", "GBP", "GKO"]
    for idx in range(1, layers_n - 1):
        expected_exts.append(f"G{idx}")
    expected_files = {f"{stem}.{ext}" for ext in expected_exts} | {f"{stem}-PTH.drl", f"{stem}-NPTH.drl"}
    actual_dir_files = {p.name for p in gerber_dir.iterdir() if p.is_file()}
    if actual_dir_files != expected_files:
        issues.append(Issue("A", "files", f"gerber/ file set mismatch: missing={sorted(expected_files - actual_dir_files)}, extra={sorted(actual_dir_files - expected_files)}"))
    with zipfile.ZipFile(zip_path) as zf:
        zip_names = set(zf.namelist())
        if zip_names != actual_dir_files:
            issues.append(Issue("A", "archive", f"gerber.zip contents differ from gerber/ dir: {sorted(zip_names ^ actual_dir_files)}"))
        for name in sorted(zip_names & actual_dir_files):
            if zf.read(name) != (gerber_dir / name).read_bytes():
                issues.append(Issue("A", "archive", f"gerber.zip/{name} bytes differ from gerber/{name}"))

    # 3. Parse every Gerber file with gerbonara AND PyGerber AND X2 parser
    copper_exts = ["GTL"] + [f"G{i}" for i in range(1, layers_n - 1)] + ["GBL"]
    all_gerber_paths = [gerber_dir / f"{stem}.{ext}" for ext in expected_exts if (gerber_dir / f"{stem}.{ext}").exists()]
    pth_path = gerber_dir / f"{stem}-PTH.drl"
    npth_path = gerber_dir / f"{stem}-NPTH.drl"
    drill_paths = [p for p in [pth_path, npth_path] if p.exists()]

    x2_by_ext: dict[str, dict[str, Any]] = {}
    gf_by_ext: dict[str, GerberFile] = {}
    for ext in expected_exts:
        p = gerber_dir / f"{stem}.{ext}"
        if not p.exists():
            continue
        x2 = parse_x2_tags_from_gerber(p)
        x2_by_ext[ext] = x2
        if not x2["has_aperture"]:
            issues.append(Issue("B", "gerber_format", f"{p.name} has no aperture definition"))
        if not x2["has_m02"]:
            issues.append(Issue("A", "gerber_format", f"{p.name} missing M02* end-of-file"))
        if "FileFunction" not in x2["tf"]:
            issues.append(Issue("B", "gerber_x2", f"{p.name} missing TF.FileFunction"))
        if "SameCoordinates" not in x2["tf"]:
            issues.append(Issue("C", "gerber_x2", f"{p.name} missing TF.SameCoordinates"))
        try:
            gf_by_ext[ext] = GerberFile.open(str(p))
        except Exception as exc:
            issues.append(Issue("A", "gerber_parse", f"gerbonara failed on {p.name}: {exc}"))
        if PyGerberFile is not None:
            try:
                PyGerberFile.from_file(p).parse()
            except Exception as exc:
                issues.append(Issue("B", "pygerber_parse", f"pygerber failed on {p.name}: {exc}"))

    # Run gerbv check
    issues.extend(run_gerbv_check(all_gerber_paths, drill_paths))

    # Parse drill files
    pth_hits, pth_meta = parse_drill_file(pth_path) if pth_path.exists() else ([], {})
    npth_hits, npth_meta = parse_drill_file(npth_path) if npth_path.exists() else ([], {})
    for label, meta, hits in [("PTH", pth_meta, pth_hits), ("NPTH", npth_meta, npth_hits)]:
        if meta.get("gerbonara_err"):
            issues.append(Issue("A", "drill_parse", f"gerbonara failed on {label} drill: {meta['gerbonara_err']}"))
        if not meta.get("has_m48") or not meta.get("has_metric") or not meta.get("has_m30"):
            issues.append(Issue("A", "drill_format", f"{label} drill missing M48/METRIC/M30"))
        if meta.get("raw_hit_count", 0) != meta.get("gerbonara_count", 0):
            issues.append(Issue("B", "drill_parse", f"{label} hit count mismatch: raw={meta.get('raw_hit_count')} vs gerbonara={meta.get('gerbonara_count')}"))

    # 4. Outline & cutouts
    outer_poly, cutouts, outline_issues = parse_outline(gerber_dir / f"{stem}.GKO")
    issues.extend(outline_issues)
    board_poly = outer_poly
    if board_poly is not None and cutouts:
        board_poly = board_poly.difference(unary_union(cutouts))

    # 5. Reconstruct copper polygons per layer
    copper_geoms: dict[str, Any] = {}
    copper_islands: dict[str, list[Polygon]] = {}
    for ext in copper_exts:
        if ext in gf_by_ext:
            g = build_layer_geometry(gf_by_ext[ext])
            copper_geoms[ext] = g
            copper_islands[ext] = explode_polygons(g)
        else:
            copper_geoms[ext] = Polygon()
            copper_islands[ext] = []

    # Build connectivity graph purely from copper islands + PTH drill barrels!
    G = nx.Graph()
    island_tree: dict[str, tuple[STRtree, list[tuple[str, int]]]] = {}
    for ext in copper_exts:
        polys = copper_islands[ext]
        nodes = [(ext, idx) for idx in range(len(polys))]
        for n in nodes:
            G.add_node(n)
        if polys:
            island_tree[ext] = (STRtree(polys), nodes)

    # Connect across copper layers via PTH barrels
    for h_idx, h in enumerate(pth_hits):
        h_node = ("PTH", h_idx)
        G.add_node(h_node)
        h_geom = h["geom"]
        # Slightly expand barrel by 1um to catch boundary-touching copper
        h_probe = h_geom.buffer(0.001)
        touched_layers = 0
        for ext in copper_exts:
            if ext not in island_tree:
                continue
            tree, nodes = island_tree[ext]
            polys = copper_islands[ext]
            hits_i = tree.query(h_probe, predicate="intersects")
            for idx in hits_i:
                G.add_edge(h_node, nodes[int(idx)])
                touched_layers += 1
        if touched_layers == 0:
            issues.append(Issue("A", "drill_orphan", f"PTH {h['kind']} ({h['purpose']}) at ({h['cx']:.3f}, {h['cy']:.3f}) touches NO copper on any layer"))

    # Assign component IDs to every copper island and PTH
    comp_of_node: dict[Any, int] = {}
    comp_islands: dict[int, dict[str, list[Polygon]]] = defaultdict(lambda: defaultdict(list))
    for cid, comp in enumerate(nx.connected_components(G)):
        for node in comp:
            comp_of_node[node] = cid
            if node[0] in copper_exts:
                comp_islands[cid][node[0]].append(copper_islands[node[0]][node[1]])

    # Map every pad flash (from GTL/GBL/inner) to its copper component!
    # Also collect pad geometries per refdes and per (refdes, pin_name)
    pad_flashes_by_refdes: dict[str, list[dict[str, Any]]] = defaultdict(list)
    pad_comps_by_pin: dict[tuple[str, str], set[int]] = defaultdict(set)
    comp_to_pins: dict[int, set[tuple[str, str]]] = defaultdict(set)
    comp_to_x2_nets: dict[int, set[str]] = defaultdict(set)
    pad_geoms_by_face: dict[str, list[dict[str, Any]]] = {"GTL": [], "GBL": []}

    for ext in copper_exts:
        if ext not in gf_by_ext:
            continue
        gf = gf_by_ext[ext]
        x2_flashes = x2_by_ext[ext]["flashes"]
        gf_flashes = [o for o in gf.objects if isinstance(o, go.Flash)]
        if len(x2_flashes) != len(gf_flashes):
            issues.append(Issue("B", "x2_parse", f"{ext}: flash count mismatch raw={len(x2_flashes)} vs gerbonara={len(gf_flashes)}"))
        n_pair = min(len(x2_flashes), len(gf_flashes))
        tree_pair = island_tree.get(ext)
        for i in range(n_pair):
            xf = x2_flashes[i]
            g_obj, _ = obj_to_shapely(gf_flashes[i])
            if g_obj is None or g_obj.is_empty:
                continue
            cid = None
            if tree_pair is not None:
                tree, nodes = tree_pair
                cand = tree.query(g_obj.representative_point(), predicate="intersects")
                if len(cand) == 0:
                    cand = tree.query(g_obj, predicate="intersects")
                if len(cand) > 0:
                    cid = comp_of_node[nodes[int(cand[0])]]
            if cid is not None and xf.get("N") and xf["N"] != "N/C":
                comp_to_x2_nets[cid].add(xf["N"])
            p_tag = xf.get("P")
            if p_tag:
                parts = p_tag.split(",")
                refdes = parts[0]
                pad_num = parts[1] if len(parts) > 1 else ""
                pin_name = parts[2] if len(parts) > 2 else ""
                entry = {
                    "layer": ext,
                    "refdes": refdes,
                    "pad_num": pad_num,
                    "pin_name": pin_name,
                    "x": xf["x"],
                    "y": xf["y"],
                    "x2_net": xf.get("N"),
                    "aper_func": xf.get("aper_func", ""),
                    "comp": cid,
                    "geom": g_obj,
                }
                pad_flashes_by_refdes[refdes].append(entry)
                if ext in pad_geoms_by_face:
                    pad_geoms_by_face[ext].append(entry)
                if pin_name and cid is not None:
                    pad_comps_by_pin[(refdes, pin_name)].add(cid)
                    comp_to_pins[cid].add((refdes, pin_name))

    # 6. Compare copper-reconstructed nets vs source netlist!
    # Map each source net -> expected set of (refdes, pin_name) for on-board parts
    source_pin_to_net: dict[tuple[str, str], str] = {}
    source_net_to_pins: dict[str, set[tuple[str, str]]] = defaultdict(set)
    for net in source_nets:
        nname = net["name"]
        for pin_ref in net["pins"]:
            part_path, pin_name = pin_ref.rsplit(".", 1)
            part_info = source_parts_by_path.get(part_path)
            if not part_info:
                continue
            refdes = part_info["refdes"]
            # Only on-board parts appear in copper (harness/off-board have no pads)
            if refdes in pad_flashes_by_refdes:
                source_pin_to_net[(refdes, pin_name)] = nname
                source_net_to_pins[nname].add((refdes, pin_name))

    # Check OPENS: each source net's pads must all lie in ONE copper component
    open_nets = 0
    for nname, pins in sorted(source_net_to_pins.items()):
        cids = set()
        missing_pins = []
        for pin_key in sorted(pins):
            pc = pad_comps_by_pin.get(pin_key, set())
            if not pc:
                missing_pins.append(pin_key)
            else:
                cids.update(pc)
        if missing_pins:
            issues.append(Issue("A", "net_missing_pad", f"Source net {nname} has pads missing from copper: {missing_pins[:5]}"))
        if len(cids) > 1:
            open_nets += 1
            issues.append(Issue("A", "net_open", f"Source net {nname} is split into {len(cids)} disconnected copper islands in Gerber!", {"pins": sorted(f"{r}.{p}" for r, p in pins)[:8]}))

    # Check SHORTS: each copper component must contain pins from at most ONE source net
    short_comps = 0
    for cid, pins in sorted(comp_to_pins.items()):
        nets_here = set()
        nc_pins = []
        for pk in pins:
            sn = source_pin_to_net.get(pk)
            if sn is None:
                nc_pins.append(pk)
            else:
                nets_here.add(sn)
        if len(nets_here) > 1:
            short_comps += 1
            issues.append(Issue("A", "net_short", f"SHORT CIRCUIT in Gerber copper: nets {sorted(nets_here)} are shorted together!", {"pins": sorted(f"{r}.{p}" for r, p in pins)[:10]}))
        elif len(nets_here) == 1 and nc_pins:
            issues.append(Issue("A", "net_short_nc", f"Unconnected (N/C) pin(s) {nc_pins[:4]} shorted to net {next(iter(nets_here))} in copper!"))

    # Check X2 net attribute consistency
    for cid, x2nets in sorted(comp_to_x2_nets.items()):
        if len(x2nets) > 1:
            issues.append(Issue("A", "x2_conflict", f"Gerber X2 attributes tag same copper island with multiple nets: {sorted(x2nets)}"))

    # Check FLOATING COPPER ISLANDS (copper island with no pads and no PTH)
    floating_count = 0
    for cid, layer_map in comp_islands.items():
        if cid not in comp_to_pins:
            # Check if this island contains any pad flash at all (e.g. mechanical pad with no pin_name)
            has_any_pad = any(e["comp"] == cid for lst in pad_flashes_by_refdes.values() for e in lst)
            if not has_any_pad:
                area_tot = sum(p.area for lst in layer_map.values() for p in lst)
                if area_tot > 0.01:
                    floating_count += 1
                    layers_here = sorted(layer_map.keys())
                    issues.append(Issue("B", "floating_copper", f"Floating unconnected copper island ({area_tot:.2f} mm2) on {layers_here}"))

    # Check NECKING / SHRUNK COPPER CONNECTIVITY
    # Erode copper on each layer by (min_track/2 - 0.005) and verify every multi-pad net stays connected!
    erode_r = max(min(rule_track, fac_track_gap) / 2.0 - 0.005, 0.02)
    G_shrunk = nx.Graph()
    shrunk_islands: dict[str, list[Polygon]] = {}
    shrunk_trees: dict[str, tuple[STRtree, list[tuple[str, int]]]] = {}
    for ext in copper_exts:
        g = copper_geoms[ext]
        if g.is_empty:
            shrunk_islands[ext] = []
            continue
        # Only erode tracks/pours? No, pads are wider than track width so eroding whole copper keeps pads & tracks intact,
        # UNLESS there is a sliver/neck narrower than min_track!
        eg = g.buffer(-erode_r, quad_segs=8)
        polys = explode_polygons(eg)
        shrunk_islands[ext] = polys
        nodes = [(ext, i) for i in range(len(polys))]
        for n in nodes:
            G_shrunk.add_node(n)
        if polys:
            shrunk_trees[ext] = (STRtree(polys), nodes)
    for h_idx, h in enumerate(pth_hits):
        h_node = ("PTH", h_idx)
        G_shrunk.add_node(h_node)
        h_probe = h["geom"].buffer(0.01)
        for ext in copper_exts:
            if ext not in shrunk_trees:
                continue
            tree, nodes = shrunk_trees[ext]
            for idx in tree.query(h_probe, predicate="intersects"):
                G_shrunk.add_edge(h_node, nodes[int(idx)])
    shrunk_comp_of: dict[Any, int] = {}
    for cid, comp in enumerate(nx.connected_components(G_shrunk)):
        for n in comp:
            shrunk_comp_of[n] = cid
    for nname, pins in sorted(source_net_to_pins.items()):
        if len(pins) < 2:
            continue
        scids = set()
        for refdes, pin_name in pins:
            for e in pad_flashes_by_refdes.get(refdes, []):
                if e["pin_name"] != pin_name:
                    continue
                ext = e["layer"]
                if ext not in shrunk_trees:
                    continue
                tree, nodes = shrunk_trees[ext]
                cand = tree.query(e["geom"], predicate="intersects")
                for idx in cand:
                    scids.add(shrunk_comp_of[nodes[int(idx)]])
        if len(scids) > 1 and open_nets == 0:
            issues.append(Issue("A", "copper_neck", f"Net {nname} breaks into {len(scids)} pieces when copper is eroded by {erode_r*2:.3f} mm (narrow neck/sliver)"))

    # 7. Copper-to-copper clearance between DIFFERENT copper components on every layer!
    min_cu_gap = float("inf")
    cu_gap_violations = 0
    for ext in copper_exts:
        polys = copper_islands[ext]
        if len(polys) < 2:
            continue
        # Map island -> cid
        cids = [comp_of_node[(ext, i)] for i in range(len(polys))]
        # Use STRtree with distance query
        tree = STRtree(polys)
        search_d = max(rule_clearance, fac_smd_pad_gap) + 0.01
        seen_pairs: set[tuple[int, int]] = set()
        for i, poly in enumerate(polys):
            c_i = cids[i]
            # Query within search_d
            cand = tree.query(poly.buffer(search_d), predicate="intersects")
            for j in cand:
                j = int(j)
                if j <= i or cids[j] == c_i:
                    continue
                pair = (min(c_i, cids[j]), max(c_i, cids[j]))
                d = poly.distance(polys[j])
                if d < min_cu_gap:
                    min_cu_gap = d
                if d < fac_track_gap - EPS:
                    if pair not in seen_pairs:
                        seen_pairs.add(pair)
                        cu_gap_violations += 1
                        n_i = sorted(comp_to_x2_nets.get(c_i, {f"comp{c_i}"}))
                        n_j = sorted(comp_to_x2_nets.get(cids[j], {f"comp{cids[j]}"}))
                        issues.append(Issue("A", "copper_clearance", f"{ext}: copper gap {d:.4f} mm < factory limit {fac_track_gap:.2f} mm between {n_i} and {n_j}"))
                elif d < rule_clearance - EPS:
                    if pair not in seen_pairs:
                        seen_pairs.add(pair)
                        cu_gap_violations += 1
                        n_i = sorted(comp_to_x2_nets.get(c_i, {f"comp{c_i}"}))
                        n_j = sorted(comp_to_x2_nets.get(cids[j], {f"comp{cids[j]}"}))
                        issues.append(Issue("B", "copper_clearance_rule", f"{ext}: copper gap {d:.4f} mm < board rule {rule_clearance:.2f} mm between {n_i} and {n_j}"))

    # Check SMD pad-to-SMD pad clearance specifically (>= 0.15 mm factory limit)
    for ext in ("GTL", "GBL"):
        smd_pads = [e for e in pad_geoms_by_face[ext] if "SMDPad" in e["aper_func"]]
        if len(smd_pads) >= 2:
            geoms = [e["geom"] for e in smd_pads]
            tree = STRtree(geoms)
            for i, e in enumerate(smd_pads):
                for j in tree.query(e["geom"].buffer(fac_smd_pad_gap), predicate="intersects"):
                    j = int(j)
                    if j <= i:
                        continue
                    e2 = smd_pads[j]
                    if e["comp"] == e2["comp"] and e["comp"] is not None:
                        continue
                    d = e["geom"].distance(e2["geom"])
                    if d < fac_smd_pad_gap - EPS:
                        issues.append(Issue("A", "smd_pad_gap", f"{ext}: SMD pad gap {d:.4f} mm < {fac_smd_pad_gap:.2f} mm between {e['refdes']}.{e['pad_num']} and {e2['refdes']}.{e2['pad_num']}"))

    # 8. Copper-to-edge and copper-to-cutout clearance
    min_edge_gap = float("inf")
    if board_poly is not None:
        boundary = board_poly.boundary
        for ext in copper_exts:
            g = copper_geoms[ext]
            if g.is_empty:
                continue
            # Check if any copper spills outside board_poly
            outside = g.difference(board_poly)
            if not outside.is_empty and outside.area > 1e-4:
                issues.append(Issue("A", "copper_edge", f"{ext}: copper extends outside board outline / into cutout (area {outside.area:.4f} mm2)"))
            # Measure distance from each copper island to boundary
            for poly in copper_islands[ext]:
                d = poly.distance(boundary)
                if d < min_edge_gap:
                    min_edge_gap = d
                if d < fac_edge - EPS:
                    issues.append(Issue("A", "copper_edge", f"{ext}: copper at ({poly.centroid.x:.2f},{poly.centroid.y:.2f}) is {d:.4f} mm from edge/cutout (< {fac_edge:.2f} mm factory limit)"))
                elif d < rule_edge - EPS:
                    issues.append(Issue("B", "copper_edge_rule", f"{ext}: copper at ({poly.centroid.x:.2f},{poly.centroid.y:.2f}) is {d:.4f} mm from edge/cutout (< {rule_edge:.2f} mm rule)"))

    # 9. Drill, Annular Ring, Slot, and Hole-to-Copper Checks
    min_via_ring = float("inf")
    min_pth_ring = float("inf")
    for h_idx, h in enumerate(pth_hits):
        is_via = "Via" in h["purpose"]
        req_ring = fac_via_ring if is_via else fac_pth_ring
        # Aspect ratio & min drill
        if h["diam"] < 0.15 - EPS:
            issues.append(Issue("A", "drill_size", f"PTH drill {h['diam']:.3f} mm < 0.15 mm factory limit"))
        if h["diam"] < thickness_mm / 10.0 - EPS:
            issues.append(Issue("A", "drill_aspect", f"PTH drill {h['diam']:.3f} mm < thickness/10 ({thickness_mm/10:.3f} mm)"))
        if h["kind"] == "slot":
            if h["diam"] < 0.50 - EPS:
                issues.append(Issue("A", "slot_size", f"Plated slot width {h['diam']:.3f} mm < 0.50 mm limit"))
            elif h["diam"] < 0.65 - EPS:
                issues.append(Issue("C", "slot_jlcpcb_caution", f"Plated slot width {h['diam']:.3f} mm in 0.50..0.65 mm JLCPCB ambiguous zone"))
            if h["length"] < 2.0 * h["diam"] - EPS:
                issues.append(Issue("B", "slot_ratio", f"Plated slot {h['diam']:.3f} x {h['length']:.3f} mm shorter than 2x width"))
        # Annular ring on every copper layer + clearance to OTHER nets
        h_cid = comp_of_node.get(("PTH", h_idx))
        for ext in copper_exts:
            g = copper_geoms[ext]
            if g.is_empty:
                continue
            # Check annular ring: erode copper around hole or measure distance from hole to ~copper!
            # Wait: check if hole is completely inside copper of this layer!
            if not g.buffer(1e-4).contains(h["geom"]):
                # Breakout! Does hole touch copper at all on this layer?
                if g.intersects(h["geom"]):
                    issues.append(Issue("A", "annular_ring", f"{ext}: drill BREAKOUT on PTH {h['purpose']} ({h['diam']:.2f}mm) at ({h['cx']:.2f},{h['cy']:.2f})"))
                else:
                    # Completely unconnected on this layer (missing pad on inner layer? Or tented/removed non-functional pad?)
                    # Note: Nihilo puts pads on all copper layers for THT and Via!
                    issues.append(Issue("B", "missing_pad_layer", f"{ext}: PTH {h['purpose']} ({h['diam']:.2f}mm) at ({h['cx']:.2f},{h['cy']:.2f}) has NO copper pad on {ext}"))
            else:
                # Exact annular ring: distance from hole boundary to boundary of copper polygon containing it
                tree, nodes = island_tree[ext]
                cand = tree.query(h["geom"].representative_point(), predicate="intersects")
                if len(cand) > 0:
                    cu_poly = copper_islands[ext][int(cand[0])]
                    ring = h["geom"].distance(cu_poly.boundary)
                    if is_via:
                        min_via_ring = min(min_via_ring, ring)
                    else:
                        min_pth_ring = min(min_pth_ring, ring)
                    if ring < req_ring - EPS:
                        issues.append(Issue("A", "annular_ring", f"{ext}: annular ring {ring:.4f} mm < {req_ring:.2f} mm on {h['purpose']} ({h['diam']:.2f}mm) at ({h['cx']:.2f},{h['cy']:.2f})"))

            # Hole to copper of OTHER nets!
            is_inner = ext not in ("GTL", "GBL")
            req_hclr = fac_inner_pad_hole_clr if (is_inner and not is_via) else fac_hole_clr
            if ext in island_tree:
                tree, nodes = island_tree[ext]
                for idx in tree.query(h["geom"].buffer(req_hclr + 0.01), predicate="intersects"):
                    other_cid = comp_of_node[nodes[int(idx)]]
                    if other_cid == h_cid:
                        continue
                    d = h["geom"].distance(copper_islands[ext][int(idx)])
                    if d < req_hclr - EPS:
                        issues.append(Issue("A", "hole_to_copper", f"{ext}: PTH {h['purpose']} at ({h['cx']:.2f},{h['cy']:.2f}) is {d:.4f} mm from foreign copper (< {req_hclr:.2f} mm)"))

    # NPTH holes: distance to ANY copper, edge, and size
    for h in npth_hits:
        if h["kind"] == "slot":
            issues.append(Issue("B", "npth_slot_in_drl", f"Unplated slot ({h['diam']:.2f}x{h['length']:.2f}mm) in NPTH.drl (JLCPCB misses NPTH slots outside outline!)"))
            if h["diam"] < 1.0 - EPS:
                issues.append(Issue("A", "slot_size", f"Unplated slot width {h['diam']:.3f} mm < 1.0 mm limit"))
        else:
            if h["diam"] < 0.50 - EPS:
                issues.append(Issue("A", "drill_size", f"NPTH drill {h['diam']:.3f} mm < 0.50 mm limit"))
        if board_poly is not None:
            d_edge = h["geom"].distance(board_poly.boundary)
            if not board_poly.contains(h["geom"]) or d_edge < 0.30 - EPS:
                issues.append(Issue("A", "npth_edge", f"NPTH hole ({h['diam']:.2f}mm) at ({h['cx']:.2f},{h['cy']:.2f}) is {d_edge:.4f} mm from board edge (< 0.30 mm)"))
        for ext in copper_exts:
            if ext not in island_tree:
                continue
            tree, _ = island_tree[ext]
            for idx in tree.query(h["geom"].buffer(fac_hole_clr + 0.01), predicate="intersects"):
                d = h["geom"].distance(copper_islands[ext][int(idx)])
                if d < fac_hole_clr - EPS:
                    issues.append(Issue("A", "npth_to_copper", f"{ext}: NPTH hole at ({h['cx']:.2f},{h['cy']:.2f}) is {d:.4f} mm from copper (< {fac_hole_clr:.2f} mm)"))

    # Hole-to-hole wall spacing across ALL holes (PTH + NPTH)
    all_holes = [("PTH", h) for h in pth_hits] + [("NPTH", h) for h in npth_hits]
    if len(all_holes) >= 2:
        h_geoms = [h["geom"] for _, h in all_holes]
        h_tree = STRtree(h_geoms)
        for i, (k1, h1) in enumerate(all_holes):
            for j in h_tree.query(h1["geom"].buffer(0.46), predicate="intersects"):
                j = int(j)
                if j <= i:
                    continue
                k2, h2 = all_holes[j]
                d = h1["geom"].distance(h2["geom"])
                both_vias = (k1 == "PTH" and "Via" in h1["purpose"] and k2 == "PTH" and "Via" in h2["purpose"])
                req = 0.20 if both_vias else 0.45
                if d < req - EPS:
                    issues.append(Issue("A", "hole_to_hole", f"Hole wall spacing {d:.4f} mm < {req:.2f} mm between {k1}/{h1['purpose']} at ({h1['cx']:.2f},{h1['cy']:.2f}) and {k2}/{h2['purpose']} at ({h2['cx']:.2f},{h2['cy']:.2f})"))

    # 10. Solder Mask checks (.GTS, .GBS)
    mask_geoms: dict[str, Any] = {}
    mask_objs: dict[str, list[Polygon]] = {}
    for m_ext, c_ext in [("GTS", "GTL"), ("GBS", "GBL")]:
        if m_ext not in gf_by_ext:
            continue
        mg = build_layer_geometry(gf_by_ext[m_ext])
        mask_geoms[m_ext] = mg
        # Individual mask openings from flashes/objects
        m_items = []
        for obj in gf_by_ext[m_ext].objects:
            g, is_dark = obj_to_shapely(obj)
            if is_dark and g is not None and not g.is_empty:
                m_items.append(g)
        mask_objs[m_ext] = m_items

        # Check every SMD/THT pad (not HeatsinkPad via) is uncovered by solder mask!
        for pad in pad_geoms_by_face[c_ext]:
            if pad["aper_func"] == "HeatsinkPad":
                continue
            uncovered = pad["geom"].intersection(mg).area
            if uncovered < pad["geom"].area * 0.95:
                issues.append(Issue("A", "tented_pad", f"{m_ext}: pad {pad['refdes']}.{pad['pad_num']} ({pad['aper_func']}) is covered by solder mask! ({uncovered/max(pad['geom'].area,1e-9)*100:.1f}% open)"))

        # Check via tenting: ViaDrills should NOT be inside mask openings (unless thermal pad via!)
        for h in pth_hits:
            if "Via" not in h["purpose"]:
                continue
            if mg.intersects(h["geom"]):
                # Check if inside a large SMD pad of same layer (thermal pad)
                in_large_pad = any(
                    "SMDPad" in p["aper_func"] and p["geom"].area >= 3.0 and p["geom"].contains(Point(h["cx"], h["cy"]))
                    for p in pad_geoms_by_face[c_ext]
                )
                if not in_large_pad:
                    issues.append(Issue("B", "exposed_via", f"{m_ext}: via drill ({h['diam']:.2f}mm) at ({h['cx']:.2f},{h['cy']:.2f}) is exposed in solder mask opening (not in thermal pad)"))

        # Solder mask web between pads of DIFFERENT nets
        pads = [p for p in pad_geoms_by_face[c_ext] if p["aper_func"] != "HeatsinkPad"]
        if len(pads) >= 2 and m_items:
            m_tree = STRtree(m_items)
            pad_mask: list[tuple[dict[str, Any], Any]] = []
            for p in pads:
                cand = m_tree.query(p["geom"].representative_point(), predicate="intersects")
                if len(cand) > 0:
                    pad_mask.append((p, m_items[int(cand[0])]))
            if len(pad_mask) >= 2:
                pm_geoms = [m for _, m in pad_mask]
                pm_tree = STRtree(pm_geoms)
                for i, (p1, m1) in enumerate(pad_mask):
                    for j in pm_tree.query(m1.buffer(fac_web), predicate="intersects"):
                        j = int(j)
                        if j <= i:
                            continue
                        p2, m2 = pad_mask[j]
                        if p1["comp"] is not None and p1["comp"] == p2["comp"]:
                            continue
                        d = m1.distance(m2)
                        if d < fac_web - EPS:
                            issues.append(Issue("B", "mask_web", f"{m_ext}: solder mask web {d:.4f} mm < {fac_web:.2f} mm between {p1['refdes']}.{p1['pad_num']} and {p2['refdes']}.{p2['pad_num']}"))

        # Mask opening exposing foreign copper (< 0.09 mm)
        if m_items and c_ext in island_tree:
            cu_tree, cu_nodes = island_tree[c_ext]
            for m_poly in m_items:
                # Find which copper component owns this opening (via pads inside it)
                own_cids = set()
                for p in pad_geoms_by_face[c_ext]:
                    if m_poly.intersects(p["geom"].representative_point()) and p["comp"] is not None:
                        own_cids.add(p["comp"])
                for idx in cu_tree.query(m_poly.buffer(fac_mask_cover), predicate="intersects"):
                    cid = comp_of_node[cu_nodes[int(idx)]]
                    if cid in own_cids:
                        continue
                    d = m_poly.distance(copper_islands[c_ext][int(idx)])
                    if d < fac_mask_cover - EPS:
                        issues.append(Issue("A" if d < 0.005 else "B", "mask_exposes_copper", f"{m_ext}: mask opening at ({m_poly.centroid.x:.2f},{m_poly.centroid.y:.2f}) is {d:.4f} mm from foreign copper (< {fac_mask_cover:.2f} mm)"))

    # 11. Solder Paste checks (.GTP, .GBP)
    for p_ext, c_ext in [("GTP", "GTL"), ("GBP", "GBL")]:
        if p_ext not in gf_by_ext:
            continue
        cu = copper_geoms[c_ext]
        for obj in gf_by_ext[p_ext].objects:
            pg, is_dark = obj_to_shapely(obj)
            if not is_dark or pg is None or pg.is_empty:
                continue
            # Check paste lies inside copper
            outside = pg.difference(cu.buffer(0.01))
            if not outside.is_empty and outside.area > 0.005:
                issues.append(Issue("A", "paste_off_copper", f"{p_ext}: paste opening at ({pg.centroid.x:.2f},{pg.centroid.y:.2f}) extends outside copper by {outside.area:.4f} mm2"))
            # Check paste does not bridge two different copper components!
            if c_ext in island_tree:
                tree, nodes = island_tree[c_ext]
                cids = {comp_of_node[nodes[int(i)]] for i in tree.query(pg, predicate="intersects")}
                if len(cids) > 1:
                    issues.append(Issue("A", "paste_bridge", f"{p_ext}: paste opening at ({pg.centroid.x:.2f},{pg.centroid.y:.2f}) bridges {len(cids)} different copper nets!"))

    # 12. Silkscreen checks (.GTO, .GBO)
    for s_ext, m_ext in [("GTO", "GTS"), ("GBO", "GBS")]:
        if s_ext not in gf_by_ext:
            continue
        gf = gf_by_ext[s_ext]
        mg = mask_geoms.get(m_ext, Polygon())
        silk_on_pad = 0
        silk_near_pad = 0
        thin_silk = 0
        silk_edge_bad = 0
        silk_dot_on_via = 0
        via_holes = [h for h in pth_hits if "Via" in h["purpose"]]
        for obj in gf.objects:
            # Check stroke width and pin-1/cathode dots on via drills
            prims = list(obj.to_primitives(unit=MM))
            for p in prims:
                w = None
                if isinstance(p, (gp.Line, gp.Arc)):
                    w = p.width
                elif isinstance(p, gp.Circle):
                    w = 2.0 * p.r
                    if 0.25 <= w <= 0.65:
                        for vh in via_holes:
                            if math.hypot(p.x - vh["cx"], p.y - vh["cy"]) < p.r + vh["diam"] / 2.0 - EPS:
                                silk_dot_on_via += 1
                                break
                if w is not None and w < 0.15 - EPS:
                    thin_silk += 1
            sg, is_dark = obj_to_shapely(obj, quad_segs=8)
            if not is_dark or sg is None or sg.is_empty:
                continue
            if not mg.is_empty:
                d = sg.distance(mg)
                if d < 0.001:
                    silk_on_pad += 1
                elif d < fac_silk_gap - EPS:
                    silk_near_pad += 1
            if board_poly is not None:
                if not board_poly.contains(sg) or sg.distance(board_poly.boundary) < fac_silk_gap - EPS:
                    silk_edge_bad += 1
        if silk_on_pad:
            issues.append(Issue("A", "silk_on_pad", f"{s_ext}: {silk_on_pad} silkscreen strokes/dots PRINT DIRECTLY ON solder mask openings (pads)!"))
        if silk_near_pad:
            issues.append(Issue("B", "silk_near_pad", f"{s_ext}: {silk_near_pad} silkscreen strokes/dots within {fac_silk_gap:.2f} mm of mask openings"))
        if silk_dot_on_via:
            issues.append(Issue("B", "silk_dot_on_via", f"{s_ext}: {silk_dot_on_via} pin-1/cathode silkscreen dot(s) overlap a via drill hole!"))
        if thin_silk:
            issues.append(Issue("B", "silk_width", f"{s_ext}: {thin_silk} silkscreen primitives narrower than 0.15 mm"))
        if silk_edge_bad:
            issues.append(Issue("B", "silk_edge", f"{s_ext}: {silk_edge_bad} silkscreen strokes/dots within 0.15 mm of or outside board outline/cutouts"))

    # 13. BOM & CPL & Purchase list verification against source AND copper pads!
    bom_path = elec_dir / f"{stem}-bom.csv"
    cpl_path = elec_dir / f"{stem}-cpl.csv"
    purch_path = elec_dir / "purchase.csv"

    bom_des: dict[str, dict[str, str]] = {}
    if bom_path.exists():
        bom_rows, csv_issues = parse_csv_strict(bom_path, ["Comment", "Designator", "Footprint", "JLCPCB Part #"])
        issues.extend(csv_issues)
        for r in bom_rows:
            des_list = [d.strip() for d in r["Designator"].split(",") if d.strip()]
            if len(des_list) > 200:
                issues.append(Issue("B", "bom", f"BOM row has {len(des_list)} designators (> 200 JLCPCB limit)"))
            if not re.match(r"^C\d+$", r["JLCPCB Part #"]):
                issues.append(Issue("B", "bom", f"Invalid LCSC part number '{r['JLCPCB Part #']}' in BOM for {des_list[:3]}"))
            for des in des_list:
                if des in bom_des:
                    issues.append(Issue("A", "bom_dup", f"Duplicate designator {des} in BOM"))
                bom_des[des] = r
    else:
        issues.append(Issue("A", "missing_bom", f"{bom_path.name} missing"))

    cpl_des: dict[str, dict[str, str]] = {}
    if cpl_path.exists():
        cpl_rows, csv_issues = parse_csv_strict(cpl_path, ["Designator", "Mid X", "Mid Y", "Layer", "Rotation"])
        issues.extend(csv_issues)
        for r in cpl_rows:
            des = r["Designator"]
            if des in cpl_des:
                issues.append(Issue("A", "cpl_dup", f"Duplicate designator {des} in CPL"))
            cpl_des[des] = r
            if r["Layer"] not in ("T", "B"):
                issues.append(Issue("A", "cpl_layer", f"CPL {des} has invalid Layer '{r['Layer']}'"))
            try:
                mx, my, rot = float(r["Mid X"]), float(r["Mid Y"]), float(r["Rotation"])
                if not (0.0 <= rot < 360.0):
                    issues.append(Issue("B", "cpl_rot", f"CPL {des} Rotation {rot} outside [0, 360)"))
            except ValueError:
                issues.append(Issue("A", "cpl_num", f"CPL {des} has non-numeric coordinates/rotation: {r}"))
                continue

            # Compare CPL (Mid X, Mid Y, Layer) against ACTUAL copper pads!
            pads_of_part = pad_flashes_by_refdes.get(des, [])
            if not pads_of_part:
                issues.append(Issue("A", "cpl_no_pads", f"CPL part {des} has NO copper pads in Gerbers!"))
            else:
                expected_cu_ext = "GTL" if r["Layer"] == "T" else "GBL"
                face_pads = [p for p in pads_of_part if p["layer"] == expected_cu_ext]
                if not face_pads:
                    actual_layers = sorted({p["layer"] for p in pads_of_part})
                    issues.append(Issue("A", "cpl_wrong_side", f"CPL puts {des} on {r['Layer']} ({expected_cu_ext}), but its copper pads are only on {actual_layers}!"))
                else:
                    # Check CPL midpoint vs pad bounding box!
                    pad_union = unary_union([p["geom"] for p in face_pads])
                    minx, miny, maxx, maxy = pad_union.bounds
                    pcx, pcy = (minx + maxx) / 2.0, (miny + maxy) / 2.0
                    dist_from_bbox = Point(mx, my).distance(Polygon([(minx, miny), (maxx, miny), (maxx, maxy), (minx, maxy)]))
                    dist_from_center = math.hypot(mx - pcx, my - pcy)
                    # Note: connectors like USB-C can have ~1.5-4mm CPL offset from pad bbox center toward body center;
                    # flag if CPL midpoint is outside the board or > 6mm away from pad bbox!
                    if board_poly is not None and not board_poly.buffer(5.0).contains(Point(mx, my)):
                        issues.append(Issue("A", "cpl_off_board", f"CPL {des} at ({mx:.2f}, {my:.2f}) is way outside board!"))
                    elif dist_from_bbox > 4.0:
                        issues.append(Issue("B", "cpl_offset_large", f"CPL {des} ({mx:.2f},{my:.2f}) is {dist_from_bbox:.2f} mm outside its pad bbox (center {pcx:.2f},{pcy:.2f})"))
    else:
        issues.append(Issue("A", "missing_cpl", f"{cpl_path.name} missing"))

    # BOM vs CPL parity
    if set(bom_des.keys()) != set(cpl_des.keys()):
        only_bom = sorted(set(bom_des) - set(cpl_des))
        only_cpl = sorted(set(cpl_des) - set(bom_des))
        issues.append(Issue("A", "bom_cpl_mismatch", f"BOM/CPL designator mismatch: only_in_bom={only_bom[:5]}, only_in_cpl={only_cpl[:5]}"))

    # BOM vs source netlist check (every BOM designator must exist in source; check values & completeness)
    for des, row in bom_des.items():
        sp = source_parts_by_refdes.get(des)
        if sp is None:
            issues.append(Issue("A", "bom_extra_part", f"BOM lists designator {des} which does not exist in source netlist!"))
        else:
            # Verify BOM Comment matches value or MPN when source has a value
            val = sp.get("value")
            if isinstance(val, dict) and "value" in val and "unit" in val:
                # Basic sanity: parse numeric value from Comment like 10k, 100nF, 470R, 2.2uF
                c_txt = row["Comment"].strip()
                m_val = re.match(r"^([\d.]+)\s*(p|n|u|µ|m|k|M|G)?([RFHΩ]|ohm)?$", c_txt)
                if m_val:
                    mults = {"p": 1e-12, "n": 1e-9, "u": 1e-6, "µ": 1e-6, "m": 1e-3, None: 1.0, "k": 1e3, "M": 1e6, "G": 1e9}
                    parsed_v = float(m_val.group(1)) * mults[m_val.group(2)]
                    src_v = float(val["value"])
                    if src_v > 0 and abs(parsed_v - src_v) / src_v > 0.02:
                        issues.append(Issue("A", "bom_value_mismatch", f"BOM value mismatch for {des}: BOM='{c_txt}' ({parsed_v:g}) vs source={src_v:g} {val['unit']}"))

    purch_rows: list[dict[str, str]] = []
    if purch_path.exists():
        purch_rows, p_issues = parse_csv_strict(
            purch_path,
            ["Fitted by", "Designator", "Comment", "Description", "Per device", "Buy", "Unit USD",
             "Total USD", "Price from", "Maker", "Maker part #", "LCSC part #", "Supplier", "Datasheet"],
        )
        issues.extend(p_issues)
        purch_des: set[str] = set()
        for r in purch_rows:
            for d in [x.strip() for x in r["Designator"].split(",") if x.strip()]:
                purch_des.add(d)
            if r["Unit USD"].strip() and r["Total USD"].strip() and r["Buy"].strip():
                try:
                    calc = float(r["Unit USD"]) * int(r["Buy"])
                    tot = float(r["Total USD"])
                    if abs(calc - tot) > max(0.05, 0.02 * calc):
                        issues.append(Issue("B", "purchase_math", f"purchase.csv math mismatch for {r['Designator'][:20]}: {r['Unit USD']}*{r['Buy']}={calc:.2f} != {tot:.2f}"))
                except ValueError:
                    pass
        # Every electronic part on the board (copper pads, excluding TP* and H*) must be accounted for in BOM or purchase.csv
        for refdes in sorted(pad_flashes_by_refdes):
            if re.match(r"^(TP|H|FID|MH)\d+$", refdes):
                continue
            if refdes not in bom_des and refdes not in purch_des:
                issues.append(Issue("A", "unlisted_part", f"Board copper has pads for {refdes}, but it appears in NEITHER BOM nor purchase.csv!"))

    # 14. KiCad CLI DRC on exported .kicad_pcb + CPL/KiCad cross-check
    pcbs = list(elec_dir.glob("*.kicad_pcb"))
    kicad_summary = {}
    if len(pcbs) == 1:
        kicad_summary, k_issues = run_kicad_drc(pcbs[0])
        issues.extend(k_issues)
        # Cross-check KiCad footprint side vs CPL Layer
        k_fps = {f["ref"]: f for f in kicad_summary.get("footprints", [])}
        for des, r in cpl_des.items():
            kf = k_fps.get(des)
            if kf is None:
                issues.append(Issue("B", "kicad_missing_fp", f"CPL part {des} missing from {pcbs[0].name}"))
            else:
                k_side = "T" if kf["layer"] == "F.Cu" else "B"
                if k_side != r["Layer"]:
                    issues.append(Issue("A", "kicad_cpl_side", f"{des}: CPL says Layer={r['Layer']}, but KiCad places it on {kf['layer']}"))
    else:
        issues.append(Issue("B", "missing_kicad", f"Expected 1 .kicad_pcb in electronics/, found {len(pcbs)}"))

    # 14b. Audit order.md truthfulness against actual files
    order_path = fab_dir / "order.md"
    if order_path.exists():
        omd = order_path.read_text(encoding="utf-8", errors="replace")
        # Check bottom-side text claim: if source has `text "..." near <part>` where <part> is on bottom,
        # check whether order.md claims all words are on component side!
        m_words = re.search(r"\|\s*component side\s*\|\s*the words (.*?) can be read", omd)
        if m_words:
            # Check if GBO has user text while GTO does not, or if any bottom part has `text "..." near <part>`
            for m_txt in re.finditer(r'text\s+"([^"]+)"\s+near\s+([A-Za-z0-9_.]+)', nhl_text):
                word, target = m_txt.group(1), m_txt.group(2).split(".")[0]
                if re.search(rf"place\s+{re.escape(target)}\b[^\n]*\bbottom\b", nhl_text):
                    if f'"{word}"' in m_words.group(1):
                        issues.append(Issue("B", "order_bottom_text", f'order.md claims text "{word}" (placed near bottom part {target}) is on the component (top) side!'))
        # Check round / non-rectangular board edge-rail remark in order.md
        is_round_or_poly = bool(re.search(r"\b(circle|outline\s*\{)", nhl_text))
        if is_round_or_poly and "Please put the edge rails on the" in omd:
            issues.append(Issue("B", "order_round_rails", "order.md tells JLCPCB to add straight edge rails along left/right or top/bottom edges on a circular/polygon board!"))
        # Check Economic + 2oz (70um) copper combination
        if copper_um >= 70.0 - 0.5 and "| type of assembly | **Economic** |" in omd:
            issues.append(Issue("C", "order_econ_heavy_cu", f"order.md recommends Economic PCBA on {copper_um:.0f} um (2 oz) copper board — verify JLCPCB Economic 2oz eligibility"))
        # Check Via Covering = Tented on 6-layer board or board with thermal-pad vias
        has_via_in_pad = False
        for h in pth_hits:
            if "Via" in h["purpose"]:
                for c_ext in ("GTL", "GBL"):
                    if any("SMDPad" in p["aper_func"] and p["geom"].contains(Point(h["cx"], h["cy"])) for p in pad_geoms_by_face[c_ext]):
                        has_via_in_pad = True
        if has_via_in_pad and "| Via Covering | Tented |" in omd:
            issues.append(Issue("B", "order_tented_vip", "Board has via-in-pad (vias inside SMD thermal pad), yet order.md instructs 'Via Covering: Tented' (risks solder wicking / EQ; 6L has free Epoxy Filled & Capped)"))
        if layers_n >= 6 and "| Via Covering | Tented |" in omd:
            issues.append(Issue("C", "order_6l_via_cover", "6-layer board order.md says 'Via Covering: Tented' (JLCPCB 6L offers free Epoxy Filled & Capped)"))

    # 14c. Check test/test.py Python syntax if present
    test_py = test_dir / "test.py"
    if test_py.exists():
        py_chk = subprocess.run([sys.executable, "-m", "py_compile", str(test_py)], capture_output=True, text=True)
        if py_chk.returncode != 0:
            issues.append(Issue("A", "test_py_syntax", f"test/test.py fails py_compile: {py_chk.stderr.strip()[:200]}"))

    # 15. STL checks (mechanics/ + test/)
    stl_reports = []
    for folder in (mech_dir, mech_dir / "solids", test_dir):
        if folder.exists():
            for stl in sorted(folder.glob("*.stl")):
                s_info, s_issues = check_stl(stl)
                stl_reports.append(s_info)
                issues.extend(s_issues)

    # Board-inside-enclosure, base-vs-lid overlap, and screw-hole access checks
    base_stl = mech_dir / "base.stl"
    lid_stl = mech_dir / "lid.stl"
    if base_stl.exists() and lid_stl.exists() and board_poly is not None:
        base_m = trimesh.load_mesh(str(base_stl), force="mesh")
        lid_m = trimesh.load_mesh(str(lid_stl), force="mesh")
        try:
            b_shrunk = board_poly.buffer(-0.05)
            npth_union = unary_union([h["geom"].buffer(0.1) for h in npth_hits]) if npth_hits else Polygon()
            if not npth_union.is_empty:
                b_shrunk = b_shrunk.difference(npth_union)
            if not b_shrunk.is_empty:
                minx, miny, maxx, maxy = b_shrunk.bounds
                gx = np.linspace(minx, maxx, 25)
                gy = np.linspace(miny, maxy, 25)
                pts = []
                for x in gx:
                    for y in gy:
                        if b_shrunk.contains(Point(x, y)):
                            pts.append([x, y, -thickness_mm * 0.5])
                if pts:
                    pts_arr = np.array(pts)
                    if base_m.is_watertight:
                        in_base = int(np.sum(base_m.contains(pts_arr)))
                        if in_base > 0:
                            issues.append(Issue("A", "enclosure_collision", f"Board slab collides with base.stl at {in_base}/{len(pts)} sampled points!"))
                    if lid_m.is_watertight:
                        in_lid = int(np.sum(lid_m.contains(pts_arr)))
                        if in_lid > 0:
                            issues.append(Issue("A", "enclosure_collision", f"Board slab collides with lid.stl at {in_lid}/{len(pts)} sampled points!"))
            # Check base vs lid interpenetration (sample lid inward-offset face centers against base)
            if base_m.is_watertight and lid_m.is_watertight and len(lid_m.faces) > 0:
                rng = np.random.default_rng(7)
                n_s = min(400, len(lid_m.faces))
                s_idx = rng.choice(len(lid_m.faces), size=n_s, replace=False)
                lid_inner = lid_m.triangles_center[s_idx] - lid_m.face_normals[s_idx] * 0.05
                pen = int(np.sum(base_m.contains(lid_inner)))
                if pen > 0:
                    issues.append(Issue("A", "enclosure_overlap", f"lid.stl and base.stl interpenetrate at {pen}/{n_s} interior samples!"))
            # Check screw access: cast vertical ray at each board mounting screw NPTH hole center through base & lid
            declared_holes = [
                (float(mx), float(my))
                for mx, my in re.findall(r"\bhole\b[^\n]*?\bat\s+([\d.]+)mm\s+([\d.]+)mm", nhl_text)
            ]
            for h in npth_hits:
                if h["diam"] >= 2.0 and h["kind"] == "hole":
                    hx, hy = h["cx"], h["cy"]
                    if declared_holes and not any(math.hypot(hx - dx, hy - dy) < 0.25 for dx, dy in declared_holes):
                        continue
                    if base_m.is_watertight:
                        locs, _, _ = base_m.ray.intersects_location(np.array([[hx, hy, -50.0]]), np.array([[0.0, 0.0, 1.0]]), multiple_hits=True)
                        if len(locs) > 0:
                            # If ray hits solid base material at screw center, check if it's a blind boss floor vs blocked!
                            zs = sorted(locs[:, 2].tolist())
                            if len(zs) >= 2 and (zs[-1] - zs[0]) > 1.0 and min(zs) < -thickness_mm - 0.5:
                                # Check whether center itself is open from bottom (through-hole for screw) or closed
                                if base_m.contains(np.array([[hx, hy, base_m.bounds[0][2] + 0.3]]))[0]:
                                    issues.append(Issue("B", "screw_blocked_base", f"Mounting screw hole ({h['diam']:.1f}mm) at ({hx:.2f},{hy:.2f}) has solid base.stl floor beneath it (cannot pass screw from bottom)"))
        except Exception as exc:
            issues.append(Issue("C", "enclosure_check_err", f"Board-in-enclosure check error: {exc}"))

    # 16. Optional high-res gerbv rendering for visual inspection ("the eye")
    if render_dir is not None:
        render_dir.mkdir(parents=True, exist_ok=True)
        # Note: gerbv draws first-listed layer on TOP and last-listed layer on BOTTOM!
        top_layers = [
            (gerber_dir / f"{stem}.GKO", "#ffff00"),
            (npth_path, "#ff00ff"),
            (pth_path, "#00ffff"),
            (gerber_dir / f"{stem}.GTO", "#ffffff"),
            (gerber_dir / f"{stem}.GTP", "#ffaa00aa"),
            (gerber_dir / f"{stem}.GTS", "#22cc5588"),
            (gerber_dir / f"{stem}.GTL", "#cc2222"),
        ]
        bot_layers = [
            (gerber_dir / f"{stem}.GKO", "#ffff00"),
            (npth_path, "#ff00ff"),
            (pth_path, "#00ffff"),
            (gerber_dir / f"{stem}.GBO", "#ffffff"),
            (gerber_dir / f"{stem}.GBP", "#ffaa00aa"),
            (gerber_dir / f"{stem}.GBS", "#22cc5588"),
            (gerber_dir / f"{stem}.GBL", "#2266ee"),
        ]
        for side_name, spec in [("top", top_layers), ("bottom", bot_layers)]:
            cmd = ["gerbv", "--export=png", "--dpi=400", "--background=#14181e", f"--output={render_dir}/{project_dir.name}-{side_name}.png"]
            for fpath, color in spec:
                if fpath.exists():
                    cmd.extend([f"--foreground={color}", str(fpath)])
            subprocess.run(cmd, capture_output=True)

    result["stats"] = {
        "layers": layers_n,
        "copper_um": copper_um,
        "thickness_mm": thickness_mm,
        "color": board_color,
        "source_parts": len(source_parts_by_path),
        "bom_parts": len(bom_des),
        "cpl_parts": len(cpl_des),
        "source_nets_on_board": len(source_net_to_pins),
        "pth_hits": len(pth_hits),
        "npth_hits": len(npth_hits),
        "open_nets": open_nets,
        "short_comps": short_comps,
        "floating_copper": floating_count,
        "min_cu_gap_mm": None if math.isinf(min_cu_gap) else round(min_cu_gap, 4),
        "min_edge_gap_mm": None if math.isinf(min_edge_gap) else round(min_edge_gap, 4),
        "min_via_ring_mm": None if math.isinf(min_via_ring) else round(min_via_ring, 4),
        "min_pth_ring_mm": None if math.isinf(min_pth_ring) else round(min_pth_ring, 4),
        "kicad_drc": kicad_summary,
        "stls": stl_reports,
    }
    result["issues"] = [i.__dict__ for i in issues]
    return result


def main() -> int:
    ap = argparse.ArgumentParser(description="Independent Nihilo factory-file auditor")
    ap.add_argument("project_dir", type=Path)
    ap.add_argument("--nihilo", type=Path, default=Path("target/release/nihilo"))
    ap.add_argument("--render-dir", type=Path, default=None)
    ap.add_argument("--out-json", type=Path, default=None)
    args = ap.parse_args()

    res = audit_project(args.project_dir, args.nihilo, args.render_dir)
    if args.out_json:
        args.out_json.write_text(json.dumps(res, indent=2))
    # Concise summary to stdout
    counts = defaultdict(int)
    for it in res["issues"]:
        counts[it["severity"]] += 1
    st = res["stats"]
    print(
        f"[{res['project']}] L={st.get('layers')} parts={st.get('source_parts')}(bom={st.get('bom_parts')}) "
        f"nets={st.get('source_nets_on_board')} opens={st.get('open_nets')} shorts={st.get('short_comps')} "
        f"min_gap={st.get('min_cu_gap_mm')} edge={st.get('min_edge_gap_mm')} "
        f"via_ring={st.get('min_via_ring_mm')} pth_ring={st.get('min_pth_ring_mm')} "
        f"kicad_err={st.get('kicad_drc', {}).get('violations_total')} "
        f"issues: A={counts['A']} B={counts['B']} C={counts['C']}"
    )
    for it in res["issues"]:
        if it["severity"] in ("A", "B"):
            print(f"  [{it['severity']}] {it['category']}: {it['message']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
