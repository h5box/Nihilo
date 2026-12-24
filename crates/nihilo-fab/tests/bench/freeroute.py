"""Between KiCad's boards and Freerouting, which reads and writes Specctra files.

    freeroute.py ask board.kicad_pcb ground out.dsn      the board with an area of ground on both sides
    freeroute.py answer board.kicad_pcb in.ses out.kicad_pcb

The second prints as JSON what was drawn: millimetres of track, and vias that do not only
lead into the ground."""

import json
import re
import sys

import pcbnew


def areas(board, ground):
    b = board.GetBoardEdgesBoundingBox()
    rules = board.GetDesignSettings()
    for layer in [pcbnew.F_Cu, pcbnew.B_Cu]:
        zone = pcbnew.ZONE(board)
        zone.SetLayer(layer)
        zone.SetNet(board.FindNet(ground))
        zone.SetMinThickness(rules.m_TrackMinWidth)
        zone.SetLocalClearance(rules.m_NetSettings.m_DefaultNetClass.GetClearance())
        zone.SetPadConnection(pcbnew.ZONE_CONNECTION_THT_THERMAL)
        zone.SetIslandRemovalMode(pcbnew.ISLAND_REMOVAL_MODE_ALWAYS)
        zone.Outline().NewOutline()
        for x, y in [(b.GetLeft(), b.GetTop()), (b.GetRight(), b.GetTop()), (b.GetRight(), b.GetBottom()), (b.GetLeft(), b.GetBottom())]:
            zone.Outline().Append(x, y)
        board.Add(zone)


def ask(path, ground, out):
    board = pcbnew.LoadBoard(path)
    areas(board, ground)
    pcbnew.SaveBoard(path, board)
    assert pcbnew.ExportSpecctraDSN(board, out)


def lists(text):
    """The nested lists of a Specctra file."""
    stack = [[]]
    for quoted, bracket, word in re.findall(r'"([^"]*)"|([()])|([^\s()"]+)', text.replace('(string_quote ")', "")):
        if bracket == "(":
            stack.append([])
        elif bracket == ")":
            done = stack.pop()
            stack[-1].append(done)
        else:
            stack[-1].append(quoted or word)
    return stack[0][0]


def below(tree, name):
    return [t for t in tree if isinstance(t, list) and t and t[0] == name]


def draw(board, ses):
    """KiCad can only read an answer into the board that is open in its window."""
    with open(ses, encoding="utf-8") as f:
        routes = below(lists(f.read()), "routes")[0]
    unit, per = below(routes, "resolution")[0][1:3]
    # Nanometres of a step.
    step = {"um": 1000, "mm": 1000000, "mil": 25400, "inch": 25400000}[unit] / float(per)
    at = lambda x, y: pcbnew.VECTOR2I(round(float(x) * step), round(-float(y) * step))
    for net in below(below(routes, "network_out")[0], "net"):
        code = board.FindNet(net[1])
        for wire in below(net, "wire"):
            _, layer, width, *points = below(wire, "path")[0]
            points = [at(*p) for p in zip(points[::2], points[1::2])]
            for a, b in zip(points, points[1:]):
                track = pcbnew.PCB_TRACK(board)
                track.SetStart(a)
                track.SetEnd(b)
                track.SetWidth(round(float(width) * step))
                track.SetLayer(board.GetLayerID(layer))
                track.SetNet(code)
                board.Add(track)
        for v in below(net, "via"):
            # Via[0-1]_600:300_um
            size, drill = re.search(r"_([\d.]+):([\d.]+)_um", v[1]).groups()
            via = pcbnew.PCB_VIA(board)
            via.SetPosition(at(*v[2:4]))
            via.SetWidth(round(float(size) * 1000))
            via.SetDrill(round(float(drill) * 1000))
            via.SetNet(code)
            board.Add(via)


def answer(path, ses, out):
    board = pcbnew.LoadBoard(path)
    draw(board, ses)
    board.BuildConnectivity()
    zones = board.Zones()
    ground = next(z.GetNetname() for z in zones if not z.GetIsRuleArea())
    pcbnew.ZONE_FILLER(board).Fill(zones)
    pcbnew.SaveBoard(out, board)
    tracks = [t for t in board.GetTracks() if t.GetClass() != "PCB_VIA"]
    vias = [t for t in board.GetTracks() if t.GetClass() == "PCB_VIA" and t.GetNetname() != ground]
    print(json.dumps({"track_mm": sum(t.GetLength() for t in tracks) / 1e6, "vias": len(vias)}))


{"ask": ask, "answer": answer}[sys.argv[1]](*sys.argv[2:])
