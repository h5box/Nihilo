Catalog PDF mirrored on static.chipdip.ru (hirose.com skipped); HRS No. 609-0031-0, Operation Manual ETAD-F0345 (p11). DM3BT/DM3CS/DM3D on p5-10 are different mounting/ejection styles and omitted.
Date conflict: left margin prints Aug.1.2026 copyright, p1 footer prints 2017.1(3), p12 disclaimer says 01/2017. No document or revision code printed.
volts=125V is the connector AC rating (p2), not microSD card supply voltage. ambient=-25C..85C includes temperature rise caused by current flow (p2 Note 1).
contacts=8 follows p2 Product Number Structure ("Number of contacts : 8"); socket also has 2 normally-open card-detect switch contacts (SWA, SWB; closed with card inserted) and 4 metal cover tabs (M1-M4).
M1-M4 are named SHELL (passive) because p1 Feature 3 states the 4 cover points connect the ground circuit and provide EMI shielding. VSS (pad 6) is kind ground.
lands.csv origin (0,0) is pad 1 (DAT2) centerline x and bottom edge of the top pad row y (all top pads y=0..1.2, center 0.6). M4 has a C0.15 corner chamfer.
On p3 PCB pattern, pad 1 (DAT2) top/bottom strokes are omitted in the PDF vector export, though its side edges and datum centerline (from P=1.1, 7.7, 8.65, 1.55) are present; verified via overlay.
p2 durability row has typo "DM3B" for DM3BT (10,000 cycles, 400-600 cycles/h). Metal mask 0.12mm thick, max 2 reflow cycles (p11). Oblique-hatched areas on p3 prohibit conductive traces.
