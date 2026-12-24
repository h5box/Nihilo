"""Writes layouts as KiCad boards and lets KiCad 7 check them with our rules.

Usage: python3 kicad.py DIR   (every DIR/*.json becomes a board and a report)
Prints one line of JSON per board: name, and every violation as [kind, text].
"""

import glob
import json
import os
import sys

import pcbnew

LAYERS = {"top": pcbnew.F_Cu, "bottom": pcbnew.B_Cu}


def MM(mm):
    """Nanometres. pcbnew.FromMM cuts off instead of rounding."""
    return round(mm * 1e6)


class Board:
    def __init__(self, data, path):
        self.data, self.height = data, data["height"]
        self.board = pcbnew.NewBoard(path)
        self.nets = []
        for i, name in enumerate(data["nets"]):
            net = pcbnew.NETINFO_ITEM(self.board, f"{i}:{name}")
            self.board.Add(net)
            self.nets.append(net)
        self.board.SetCopperLayerCount(data["layers"])
        self.rules()
        self.outline()
        for part in data["parts"]:
            self.part(part)
        for hole in data["screws"]:
            self.screw(hole)
        for t in data["tracks"]:
            self.track(t)
        for v in data["vias"]:
            self.via(v)
        for p in data["pours"]:
            self.pour(p)

    def at(self, p):
        return pcbnew.VECTOR2I(MM(p[0]), MM(self.height - p[1]))

    def rules(self):
        r, s = self.data["rules"], self.board.GetDesignSettings()
        s.m_MinClearance = MM(r["clearance_mm"])
        s.m_TrackMinWidth = MM(r["track_mm"])
        s.m_ViasMinSize = MM(r["via_mm"])
        s.m_ViasMinAnnularWidth = MM((r["via_mm"] - r["via_drill_mm"]) / 2)
        s.m_MinThroughDrill = MM(r["via_drill_mm"])
        s.m_HoleClearance = MM(r["hole_clearance_mm"])
        s.m_HoleToHoleMin = MM(r["hole_to_hole_mm"])
        s.m_CopperEdgeClearance = MM(r["edge_mm"])
        s.m_MinResolvedSpokes = 1
        default = s.m_NetSettings.m_DefaultNetClass
        default.SetClearance(MM(r["clearance_mm"]))
        default.SetTrackWidth(MM(r["track_mm"]))

    def copper(self, layer):
        """Layers of copper are counted from the component side downwards."""
        last = self.data["layers"] - 1
        return {0: pcbnew.F_Cu, last: pcbnew.B_Cu}.get(layer, pcbnew.F_Cu + layer)

    def edge(self, a, b, middle=None):
        s = pcbnew.PCB_SHAPE(self.board)
        s.SetLayer(pcbnew.Edge_Cuts)
        s.SetWidth(MM(0.05))
        if middle:
            s.SetShape(pcbnew.SHAPE_T_ARC)
            s.SetArcGeometry(self.at(a), self.at(middle), self.at(b))
        else:
            s.SetShape(pcbnew.SHAPE_T_SEGMENT)
            s.SetStart(self.at(a))
            s.SetEnd(self.at(b))
        self.board.Add(s)

    def outline(self):
        w, h, r = self.data["width"], self.data["height"], self.data["corner"]
        k = r * (1 - 0.5**0.5)
        self.edge((r, 0), (w - r, 0))
        self.edge((w, r), (w, h - r))
        self.edge((w - r, h), (r, h))
        self.edge((0, h - r), (0, r))
        if r > 0:
            self.edge((w - r, 0), (w, r), (w - k, k))
            self.edge((w, h - r), (w - r, h), (w - k, h - k))
            self.edge((r, h), (0, h - r), (k, h - k))
            self.edge((0, r), (r, 0), (k, k))

    def footprint(self, ref, at):
        fp = pcbnew.FOOTPRINT(self.board)
        fp.SetReference(ref)
        fp.SetPosition(self.at(at))
        fp.Reference().SetVisible(False)
        self.board.Add(fp)
        return fp

    def part(self, part):
        fp = self.footprint(part["name"], part["at"])
        for p in part["pads"]:
            pad = pcbnew.PAD(fp)
            pad.SetNumber(p["num"])
            drill = p["drill"]
            if p["kind"] == "npth":
                pad.SetAttribute(pcbnew.PAD_ATTRIB_NPTH)
                pad.SetLayerSet(pcbnew.PAD.UnplatedHoleMask())
            elif p["kind"] in ("tht", "via"):
                pad.SetAttribute(pcbnew.PAD_ATTRIB_PTH)
                pad.SetLayerSet(pcbnew.PAD.PTHMask())
            else:
                pad.SetAttribute(pcbnew.PAD_ATTRIB_SMD)
                layers = pcbnew.LSET()
                top = p["layer"] == "top"
                layers.AddLayer(pcbnew.F_Cu if top else pcbnew.B_Cu)
                layers.AddLayer(pcbnew.F_Mask if top else pcbnew.B_Mask)
                pad.SetLayerSet(layers)
            shape = {"rect": pcbnew.PAD_SHAPE_RECT, "round_rect": pcbnew.PAD_SHAPE_ROUNDRECT, "oval": pcbnew.PAD_SHAPE_OVAL}
            pad.SetShape(shape.get(p["shape"], pcbnew.PAD_SHAPE_CIRCLE))
            if p["shape"] == "round_rect":
                pad.SetRoundRectRadiusRatio(0.25)
            size = p["size"] if p["kind"] != "npth" else drill
            pad.SetSize(pcbnew.VECTOR2I(MM(size[0]), MM(size[1])))
            if drill:
                if drill[0] != drill[1]:
                    pad.SetDrillShape(pcbnew.PAD_DRILL_SHAPE_OBLONG)
                pad.SetDrillSize(pcbnew.VECTOR2I(MM(drill[0]), MM(drill[1])))
            pad.SetPosition(self.at(p["at"]))
            pad.SetOrientationDegrees(p["rot"])
            fp.Add(pad)
            if p["net"] is not None:
                pad.SetNet(self.nets[p["net"]])
        for k in part["keepouts"]:
            self.keepout(k)

    def screw(self, h):
        fp = self.footprint("H", h["at"])
        pad = pcbnew.PAD(fp)
        pad.SetAttribute(pcbnew.PAD_ATTRIB_NPTH)
        pad.SetLayerSet(pcbnew.PAD.UnplatedHoleMask())
        pad.SetShape(pcbnew.PAD_SHAPE_CIRCLE)
        pad.SetSize(pcbnew.VECTOR2I(MM(h["drill"]), MM(h["drill"])))
        pad.SetDrillSize(pcbnew.VECTOR2I(MM(h["drill"]), MM(h["drill"])))
        pad.SetPosition(self.at(h["at"]))
        fp.Add(pad)
        for layer in range(self.data["layers"]):
            self.keepout({"ring": h["ring"], "copper": layer, "tracks": True, "vias": True, "pour": True})

    def area(self, ring):
        zone = pcbnew.ZONE(self.board)
        zone.Outline().NewOutline()
        for p in ring:
            zone.Outline().Append(self.at(p))
        return zone

    def keepout(self, k):
        zone = self.area(k["ring"])
        zone.SetLayer(self.copper(k["copper"]) if "copper" in k else LAYERS[k["layer"]])
        zone.SetIsRuleArea(True)
        zone.SetDoNotAllowTracks(k["tracks"])
        zone.SetDoNotAllowVias(k["vias"])
        zone.SetDoNotAllowCopperPour(k["pour"])
        zone.SetDoNotAllowPads(False)
        zone.SetDoNotAllowFootprints(False)
        self.board.Add(zone)

    def track(self, t):
        x = pcbnew.PCB_TRACK(self.board)
        x.SetStart(self.at(t["from"]))
        x.SetEnd(self.at(t["to"]))
        x.SetWidth(MM(t["width_mm"]))
        x.SetLayer(self.copper(t["layer"]))
        x.SetNet(self.nets[t["net"]])
        self.board.Add(x)

    def via(self, v):
        x = pcbnew.PCB_VIA(self.board)
        x.SetPosition(self.at((v["x_mm"], v["y_mm"])))
        x.SetDrill(MM(v["drill_mm"]))
        x.SetWidth(MM(v["diameter_mm"]))
        x.SetNet(self.nets[v["net"]])
        self.board.Add(x)

    def pour(self, p):
        w, h = self.data["width"], self.data["height"]
        zone = self.area([(0, 0), (w, 0), (w, h), (0, h)])
        zone.SetLayer(self.copper(p["layer"]))
        zone.SetNet(self.nets[p["net"]])
        zone.SetMinThickness(MM(self.data["rules"]["track_mm"]))
        zone.SetLocalClearance(MM(self.data["rules"]["clearance_mm"]))
        zone.SetPadConnection(pcbnew.ZONE_CONNECTION_THT_THERMAL)
        fill = pcbnew.SHAPE_POLY_SET()
        for polygon in p["polygons"]:
            fill.NewOutline()
            for q in polygon["outer"]:
                fill.Append(self.at(q))
            for ring in polygon["holes"]:
                fill.NewHole()
                for q in ring:
                    fill.Append(self.at(q), -1, fill.HoleCount(fill.OutlineCount() - 1) - 1)
        zone.SetFilledPolysList(self.copper(p["layer"]), fill)
        zone.SetIsFilled(True)
        self.board.Add(zone)


# These boards have no library that their footprints could be compared with.
NOT_MEANT = {"lib_footprint_issues"}


def findings(report):
    """The report is a list of blocks `[kind]: text`, then what it is about."""
    out = []
    for block in report.split("\n[")[1:]:
        kind, rest = block.split("]", 1)
        if kind in NOT_MEANT:
            continue
        lines = [line.strip() for line in rest.splitlines()]
        out.append([kind, " | ".join(line.lstrip(": ") for line in lines[:4] if not line.startswith("**"))])
    return out


def main(folder):
    for path in sorted(glob.glob(os.path.join(folder, "*.json"))):
        stem = path[: -len(".json")]
        with open(path) as f:
            data = json.load(f)
        board = Board(data, stem + ".kicad_pcb").board
        board.BuildConnectivity()
        pcbnew.SaveBoard(stem + ".kicad_pcb", board, True)
        report = stem + ".rpt"
        pcbnew.WriteDRCReport(board, report, pcbnew.EDA_UNITS_MILLIMETRES, True)
        with open(report) as f:
            print(json.dumps({"name": os.path.basename(stem), "found": findings(f.read())}), flush=True)


if __name__ == "__main__":
    main(sys.argv[1])
