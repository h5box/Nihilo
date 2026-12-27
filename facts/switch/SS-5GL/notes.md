SS-5GL (hinge lever) and SS-5GL2 (hinged roller lever) are solder-terminal models (3.2 mm tabs, 1.6 mm wire holes), not PCB-terminal (-D).
No lands.csv: p6 PCB Mounting Dimensions (Reference) (1.35 to 1.5 dia. holes) applies only to PCB-terminal (-D) models, not solder-terminal SS-5GL/SS-5GL2.
Source is SOS electronic's genuine Omron SS datasheet (no doc number, revision, or date printed); Farnell's 4/98 Cat. No. GC SW5 agrees (forces in gf only).
DC resistive ratings (p2, SS-5): 5 A at 8/14 VDC, 4 A at 30 VDC, 0.4 A at 125 VDC, 0.2 A at 250 VDC; AC: 5 A/125 VAC, 3 A/250 VAC (lamp/inductive/motor lower).
ambient: Characteristics (p3) lists -25C to 85C; EN61058-1 TUV table (p3) lists 0C to 85C and 50,000 cycles vs 200,000 electrical (30,000,000 mechanical).
contact_ohms: SS-5GL/SS-5GL2 lack -F, so they are standard-force (150 gf pin-plunger rating, 30 mohm max. on p3), not 50 mohm.
travel (PT max.) is -: only pin-plunger models list PT max. (0.5 mm); lever models list OT min. 1.2 mm, MD max. 0.8 mm, FP max. 13.6/19.3 mm, OP 8.8/14.5±0.8 mm.
load_least is -: p1's 1 mA at 5 VDC is for microvoltage/current models (SS-01 crossbar); no minimum load is stated for SS-5 rivet contacts.
case.csv: height is body height 10.2 mm (lever FP max. 13.6/19.3 mm from mounting-hole centerline); leads_down is - (6.4 mm from hole centerline, 2.9 mm to boss, 2.5 mm to body flat).
General drawing tolerance is ±0.4 mm (p5). Minor typos in PDF: p1 prints SS-01GK13-FD (for GL13); p5 Note 3 prints "page NO TAG".
