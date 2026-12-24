"""Tells as JSON what KiCad finds in a board, in the coordinates of the layout:
millimetres from the lower left corner, y upwards.

    read.py board.kicad_pcb [refilled.kicad_pcb]

With a second file the areas are filled anew before they are read, and the board
is written there."""

import json
import sys

import pcbnew

board = pcbnew.LoadBoard(sys.argv[1])
if len(sys.argv) > 2:
    pcbnew.ZONE_FILLER(board).Fill(board.Zones())
    pcbnew.SaveBoard(sys.argv[2], board)
board.BuildConnectivity()
origin = board.GetDesignSettings().GetAuxOrigin()
FINE = 500  # nm that a polygon may lack of an arc
INSIDE = {f"In{i}": i for i in range(1, board.GetCopperLayerCount() - 1)}
COPPER = {"Top": pcbnew.F_Cu, **INSIDE, "Bottom": pcbnew.B_Cu}
SILK = {"Top": pcbnew.F_SilkS, "Bottom": pcbnew.B_SilkS}
YARD = {"Top": pcbnew.F_CrtYd, "Bottom": pcbnew.B_CrtYd}


def at(p):
    return [(p.x - origin.x) / 1e6, (origin.y - p.y) / 1e6]


def ring(line, wanted):
    points = [at(line.CPoint(i)) for i in range(line.PointCount())]
    double = sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(points, points[1:] + points[:1]))
    return points if (double > 0) == wanted else points[::-1]


def polygons(area):
    return [
        {"outer": ring(area.Outline(i), True), "holes": [ring(area.Hole(i, k), False) for k in range(area.HoleCount(i))]}
        for i in range(area.OutlineCount())
    ]


def copper(item, layer):
    area = pcbnew.SHAPE_POLY_SET()
    item.TransformShapeToPolygon(area, layer, 0, FINE)
    return polygons(area)


def side(layer):
    return "Top" if layer in (pcbnew.F_Cu, pcbnew.F_SilkS, pcbnew.F_Fab) else "Bottom"


def track_layer(layer):
    return next(name for name, own in COPPER.items() if own == layer)


def pad(p):
    plated = p.GetAttribute() != pcbnew.PAD_ATTRIB_NPTH
    hole = None
    if p.GetDrillSizeX() > 0:
        slot = p.GetEffectiveHoleShape()
        hole = [at(slot.GetSeg().A), at(slot.GetSeg().B), slot.GetWidth() / 1e6]
    layers = {"Top": [pcbnew.F_Mask, pcbnew.F_Paste], "Bottom": [pcbnew.B_Mask, pcbnew.B_Paste]}
    return {
        "num": p.GetNumber(),
        "net": p.GetNetname(),
        "pin": p.GetPinFunction(),
        "test": p.GetProperty() == pcbnew.PAD_PROP_TESTPOINT,
        "plated": plated,
        "copper": {name: copper(p, layer) for name, layer in COPPER.items() if plated and p.IsOnLayer(layer)},
        "hole": hole,
        "shape": copper(p, pcbnew.F_Paste if p.IsOnLayer(pcbnew.F_Paste) else pcbnew.B_Paste),
        "mask": [name for name, (mask, _) in layers.items() if p.IsOnLayer(mask)],
        "paste": [name for name, (_, paste) in layers.items() if p.IsOnLayer(paste)],
        "mask_margin": p.GetSolderMaskExpansion() / 1e6,
    }


def yard(f, layer):
    return polygons(f.GetCourtyard(layer))


def strokes():
    items = [x for f in board.GetFootprints() for x in f.GraphicalItems()] + list(board.GetDrawings())
    out = []
    for x in items:
        if x.GetLayer() not in SILK.values():
            continue
        if x.GetShape() == pcbnew.SHAPE_T_CIRCLE:
            assert x.IsFilled() and x.GetWidth() == 0
            out.append([side(x.GetLayer()), at(x.GetCenter()), at(x.GetCenter()), 2 * x.GetRadius() / 1e6])
        else:
            assert x.GetShape() == pcbnew.SHAPE_T_SEGMENT, x.GetShape()
            out.append([side(x.GetLayer()), at(x.GetStart()), at(x.GetEnd()), x.GetWidth() / 1e6])
    return out


def rule_areas():
    zones = [z for f in board.GetFootprints() for z in f.Zones()] + list(board.Zones())
    return [
        {
            "layers": [name for name, layer in COPPER.items() if z.IsOnLayer(layer)],
            "tracks": z.GetDoNotAllowTracks(),
            "vias": z.GetDoNotAllowVias(),
            "pads": z.GetDoNotAllowPads(),
            "pour": z.GetDoNotAllowCopperPour(),
            "area": polygons(z.Outline()),
        }
        for z in zones
        if z.GetIsRuleArea()
    ]


def rules():
    s = board.GetDesignSettings()
    limits = {
        "clearance": s.m_MinClearance,
        "track": s.m_TrackMinWidth,
        "via": s.m_ViasMinSize,
        "drill": s.m_MinThroughDrill,
        "edge": s.m_CopperEdgeClearance,
        "hole-to-hole": s.m_HoleToHoleMin,
        "hole-clearance": s.m_HoleClearance,
        "mask-margin": s.m_SolderMaskExpansion,
        "mask-web": s.m_SolderMaskMinWidth,
        "silk-width": s.m_MinSilkTextThickness,
        "silk-text": s.m_MinSilkTextHeight,
    }
    return {name: nm / 1e6 for name, nm in limits.items()}


outline = pcbnew.SHAPE_POLY_SET()
closed = board.GetBoardPolygonOutlines(outline)
tracks = list(board.GetTracks())
print(
    json.dumps(
        {
            "closed": closed,
            "copper": list(COPPER),
            "outline": polygons(outline),
            "nets": [n for n in (str(k) for k in board.GetNetsByName().keys()) if n],
            "parts": [
                {
                    "refdes": f.GetReference(),
                    "value": f.GetValue(),
                    "side": side(f.GetLayer()),
                    "at": at(f.GetPosition()),
                    "pads": [pad(p) for p in f.Pads()],
                    "yard": {name: yard(f, layer) for name, layer in YARD.items()},
                }
                for f in board.GetFootprints()
            ],
            "tracks": [
                [t.GetNetname(), track_layer(t.GetLayer()), t.GetWidth() / 1e6, at(t.GetStart()), at(t.GetEnd())]
                for t in tracks
                if t.GetClass() == "PCB_TRACK"
            ],
            "vias": [
                [t.GetNetname(), at(t.GetPosition()), t.GetDrillValue() / 1e6, t.GetWidth() / 1e6]
                for t in tracks
                if t.GetClass() == "PCB_VIA"
            ],
            "areas": [
                {"net": z.GetNetname(), "side": name, "filled": polygons(z.GetFilledPolysList(layer))}
                for z in board.Zones()
                for name, layer in COPPER.items()
                if not z.GetIsRuleArea() and z.IsOnLayer(layer)
            ],
            "strokes": strokes(),
            "rule_areas": rule_areas(),
            "rules": rules(),
            "unconnected": board.GetConnectivity().GetUnconnectedCount(True),
        }
    )
)
