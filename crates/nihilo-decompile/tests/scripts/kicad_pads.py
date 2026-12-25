"""What is on a board of KiCad, for comparison: pads with their nets, and which of
them copper really joins. Runs with the Python that has KiCad's module pcbnew.

Argument: a .kicad_pcb file. Prints JSON. Positions are in mm with y up, as in the
Gerber files that KiCad writes."""
import json, sys

try:
    import pcbnew
except ImportError:
    print("missing")
    sys.exit(0)


def joined(board, connected):
    """Pads and tracks that copper joins have the same group. KiCad names neighbours
    among pads and tracks; the pieces of a zone are looked at one by one."""
    parent = {}

    def group(key):
        while parent.setdefault(key, key) != key:
            key = parent[key]
        return key

    def join(a, b):
        parent[group(a)] = group(b)

    pads = [p for f in board.GetFootprints() for p in f.Pads()]
    for item in pads + list(board.GetTracks()):
        for other in list(connected.GetConnectedPads(item)) + list(connected.GetConnectedTracks(item)):
            join(item.m_Uuid.AsString(), other.m_Uuid.AsString())
    for number, zone in enumerate(board.Zones()):
        if zone.GetIsRuleArea():
            continue
        for layer in board.GetEnabledLayers().CuStack():
            if not zone.IsOnLayer(layer):
                continue
            fill = zone.GetFilledPolysList(layer)
            for i in range(fill.OutlineCount()):
                piece = pcbnew.SHAPE_POLY_SET(fill.Outline(i))
                for h in range(fill.HoleCount(i)):
                    piece.AddHole(fill.Hole(i, h))
                key = f"zone {number} {layer} {i}"
                here = lambda item: item.GetNetCode() == zone.GetNetCode() and item.IsOnLayer(layer)
                for pad in filter(here, pads):
                    shape = pcbnew.SHAPE_POLY_SET()
                    pad.TransformShapeToPolygon(shape, layer, 0, 5000)
                    shape.BooleanIntersection(piece, pcbnew.SHAPE_POLY_SET.PM_FAST)
                    if shape.Area() > 0:
                        join(pad.m_Uuid.AsString(), key)
                for track in filter(here, board.GetTracks()):
                    if piece.Contains(track.GetStart()) or piece.Contains(track.GetEnd()):
                        join(track.m_Uuid.AsString(), key)
    # Copper drawn inside of footprints has no net for KiCad, but it conducts.
    drawn = [(g, layer) for f in board.GetFootprints() for g in f.GraphicalItems() for layer in (pcbnew.F_Cu, pcbnew.B_Cu) if g.GetLayer() == layer and isinstance(g, pcbnew.FP_SHAPE)]
    areas = [(g.m_Uuid.AsString(), layer, area(g, layer)) for g, layer in drawn]
    if drawn:
        areas += [(p.m_Uuid.AsString(), layer, area(p, layer)) for p in pads for layer in (pcbnew.F_Cu, pcbnew.B_Cu) if p.IsOnLayer(layer)]
    for n, (key, layer, shape) in enumerate(areas[: len(drawn)]):
        for other, other_layer, other_shape in areas[n + 1 :]:
            if layer == other_layer:
                common = pcbnew.SHAPE_POLY_SET(shape)
                common.BooleanIntersection(other_shape, pcbnew.SHAPE_POLY_SET.PM_FAST)
                if common.Area() > 0:
                    join(key, other)
    return group


def area(item, layer):
    shape = pcbnew.SHAPE_POLY_SET()
    if isinstance(item, pcbnew.PAD):
        item.TransformShapeToPolygon(shape, layer, 0, 5000)
    elif item.GetShape() == pcbnew.SHAPE_T_POLY:
        points = pcbnew.SHAPE_POLY_SET(item.GetPolyShape())
        points.Rotate(item.GetParentFootprint().GetOrientation(), pcbnew.VECTOR2I(0, 0))
        points.Move(item.GetParentFootprint().GetPosition())
        points.Inflate(item.GetWidth() // 2, 32)
        shape.Append(points)
    return shape


def middle(pad):
    """Of the area that an odd shape takes."""
    return area(pad, pad.GetPrincipalLayer()).BBox().Centre()


def tied(board):
    """Nets that a footprint made for it joins on purpose. KiCad keeps two names for what is one piece of copper."""
    same = {}

    def name(net):
        while net in same:
            net = same[net]
        return net

    for f in board.GetFootprints():
        for p in f.Pads():
            for other in f.GetNetTiePads(p):
                a, b = sorted((name(p.GetNetname()), name(other.GetNetname())))
                if a != b:
                    same[b] = a
    return name


def main():
    board = pcbnew.LoadBoard(sys.argv[1])
    mm = lambda p: [pcbnew.ToMM(p.x), -pcbnew.ToMM(p.y)]
    connected = board.GetConnectivity()
    connected.Build(board)
    pads, parts, items = [], [], []
    name = tied(board)
    for f in board.GetFootprints():
        fid = f.GetFPID()
        parts.append({"ref": f.GetReference(), "value": f.GetValue(), "footprint": str(fid.GetLibItemName()), "at": mm(f.GetPosition()), "rot": f.GetOrientation().AsDegrees(), "bottom": f.IsFlipped()})
        for p in f.Pads():
            layers = [p.IsOnLayer(pcbnew.F_Cu), p.IsOnLayer(pcbnew.B_Cu)]
            drill = p.GetDrillSize()
            plated = p.GetAttribute() != pcbnew.PAD_ATTRIB_NPTH
            bare = p.IsOnLayer(pcbnew.F_Mask) or p.IsOnLayer(pcbnew.B_Mask)
            items.append(p.m_Uuid.AsString())
            pads.append({"ref": f.GetReference(), "num": p.GetNumber(), "net": name(p.GetNetname()), "at": mm(p.ShapePos()), "middle": mm(middle(p)), "hole": mm(p.GetPosition()), "layers": layers, "drill": [pcbnew.ToMM(drill.x), pcbnew.ToMM(drill.y)], "plated": plated, "open": bare, "size": [pcbnew.ToMM(p.GetSize().x), pcbnew.ToMM(p.GetSize().y)]})
    group = joined(board, connected)
    for p, i in zip(pads, items):
        p["group"] = group(i)
    copper = [n for n in range(pcbnew.PCB_LAYER_ID_COUNT) if board.IsLayerEnabled(n) and pcbnew.IsCopperLayer(n)]
    json.dump({"layers": len(copper), "parts": parts, "pads": pads, "unconnected": connected.GetUnconnectedCount(False)}, sys.stdout)


main()
