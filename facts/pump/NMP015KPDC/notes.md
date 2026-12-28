Downloaded KNF 01/2019 datasheet from kiptm.ru because knf.com/robots.txt disallows /fileadmin/.
No document number or revision printed; S and L variants (different motors/bodies) omitted from source.csv, while M_6V and B_6V share the M and B cases.
M is brushed DC (2-wire passive: red +, black -, AWG28 150+-10 mm, stripped 5 mm); B is brushless DC with internal electronics (power-in/ground; AWG26 UL1007 300+-10 mm, stripped 5.5+-0.7 mm). KNF operating manual BA121551-121553 confirms B uses 2 wires (red +, black -) and reverse polarity damages electronics.
Curves only (not in tables): M_12V free ~0.085 A @ 0 mbar, ~0.105 A @ 900 mbar (peak ~0.169 A @ 500 mbar); B_12V free ~0.100 A @ 0 mbar, ~0.088 A @ 900 mbar (peak ~0.141 A @ 500 mbar). Marked - in values.csv per Rule 3.
Duty limit: M_12V flow curve (p.2) is intermittent only outside -200..+200 mbar rel; B_12V curve (p.3) is solid (continuous) across -550..+900 mbar rel.
Suction: table gives 400 mbar abs (0.6 bar below 1 bar atm); both 12 V curves hit zero flow at -550 mbar rel (0.55 bar).
Ambient/media range is +5..+40 C standard (-20..+60 C on request). No max supply voltage, start voltage, noise (dB), or service life (h) printed.
Operating manual warns the pump must not start against pressure or vacuum. Materials: PPS head, EPDM diaphragm/valves (PTFE/FFKM on request); barb OD 4.8 mm, port spacing 8.5 mm.
No lands.csv required for pump. Note p.1 has no photo of NMP015KPDC-B, only S/M/L.
