"""Reads boards of others with KiCad: what is to be connected on them, and where their
designers put the parts. Prints one line of JSON per board, a word instead if it is of no
use here.

    read.py board.kicad_pcb ..."""

import json
import os
import sys

import pcbnew

ROUND = {
    pcbnew.PAD_SHAPE_CIRCLE: "circle",
    pcbnew.PAD_SHAPE_OVAL: "oval",
    pcbnew.PAD_SHAPE_ROUNDRECT: "round_rect",
}


def mm(v):
    return round(v / 1e6, 6)


def box(b):
    return [mm(b.GetLeft()), mm(-b.GetBottom()), mm(b.GetRight()), mm(-b.GetTop())]


def joined(a, b):
    return [min(a[0], b[0]), min(a[1], b[1]), max(a[2], b[2]), max(a[3], b[3])] if a else b


def pad(p):
    """A pad of a footprint that stands unturned at the origin, on the component side."""
    plated = p.GetAttribute() != pcbnew.PAD_ATTRIB_NPTH
    drill = p.GetDrillSize()
    if not plated:
        size, at = drill, p.GetPosition()
    elif p.GetShape() in ROUND and p.GetOrientationDegrees() % 90 == 0:
        size, at = p.GetSize(), p.ShapePos()
        if p.GetOrientationDegrees() % 180 != 0:
            size = pcbnew.VECTOR2I(size.y, size.x)
    else:
        # Rectangles, and what is cut out of one or lies askew: the rectangle around it.
        b = p.GetBoundingBox()
        size, at = pcbnew.VECTOR2I(b.GetWidth(), b.GetHeight()), b.GetCenter()
    hole = [mm(drill.x), mm(drill.y)] if drill.x > 0 else None
    if hole and p.GetOrientationDegrees() % 180 != 0:
        hole.reverse()
    copper = p.IsOnLayer(pcbnew.F_Cu) or p.IsOnLayer(pcbnew.B_Cu)
    if plated and not copper:
        return None
    return {
        "num": p.GetNumber(),
        "net": p.GetNetname() if plated else "",
        "kind": "npth" if not plated else "tht" if hole else "smd",
        "shape": ROUND.get(p.GetShape(), "rect") if plated else "oval",
        "at": [mm(at.x), mm(-at.y)],
        "size": [mm(size.x), mm(size.y)],
        "drill": hole,
    }


def part(fp):
    below = fp.IsFlipped()
    turn, at = fp.GetOrientationDegrees(), fp.GetPosition()
    if below:
        fp.Flip(at, True)
        turn += 180
    fp.SetOrientationDegrees(0)
    fp.SetPosition(pcbnew.VECTOR2I(0, 0))
    pads = [q for q in map(pad, fp.Pads()) if q]
    yard = fp.GetCourtyard(pcbnew.F_CrtYd)
    around = None
    if yard.OutlineCount() > 0:
        around = box(yard.BBox())
    else:
        for p in fp.Pads():
            b = p.GetBoundingBox()
            b.Inflate(250000)
            around = joined(around, box(b))
        for g in fp.GraphicalItems():
            if g.GetLayer() == pcbnew.F_Fab and g.GetClass() == "MGRAPHIC":
                around = joined(around, box(g.GetBoundingBox()))
    return {
        "ref": fp.GetReference(),
        "value": fp.GetValue(),
        "footprint": str(fp.GetFPID().GetLibItemName()),
        "at": [mm(at.x), mm(-at.y)],
        "turn": round(turn % 360, 4),
        "below": below,
        "yard": around,
        "pads": pads,
    }


def read(path):
    board = pcbnew.LoadBoard(path)
    shape = pcbnew.SHAPE_POLY_SET()
    if not board.GetBoardPolygonOutlines(shape) or shape.OutlineCount() != 1:
        return "its outline is not one closed line"
    b, class_ = shape.BBox(), board.GetDesignSettings().m_NetSettings.m_DefaultNetClass
    tracks = [t for t in board.GetTracks() if t.GetClass() != "PCB_VIA"]
    widths = sorted(mm(t.GetWidth()) for t in tracks)
    return {
        "name": os.path.basename(os.path.dirname(os.path.abspath(path))),
        "layers": board.GetCopperLayerCount(),
        "outline": box(b),
        "filled": round(shape.Area() / (b.GetWidth() * b.GetHeight()), 5),
        "clearance": mm(class_.GetClearance()),
        "via": [mm(class_.GetViaDiameter()), mm(class_.GetViaDrill())],
        # What nearly all tracks are at least wide.
        "track": widths[len(widths) // 20] if widths else mm(class_.GetTrackWidth()),
        "track_mm": round(sum(t.GetLength() for t in tracks) / 1e6, 1),
        "vias": len(board.GetTracks()) - len(tracks),
        "parts": [part(fp) for fp in board.GetFootprints()],
    }


for path in sys.argv[1:]:
    print(json.dumps(read(path)), flush=True)
