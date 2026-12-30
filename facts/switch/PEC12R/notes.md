Source: bourns.com skipped per README; win-source.net returned HTTP 403 challenge. Used exact Bourns REV. 07/21 PDF via ic-vietnam.com.vn (pp.1-5; p.6 is an appended Mouser distributor page with typos like PEC12R-4020F-N00121 and PEC12R-41BBF-S0012, not used for order numbers).
Order numbers: only PEC12R-4020F-S0012 is printed in full on p.1 (How To Order example, shaft L=20.0 mm vs 22.5 mm, 0 detents, 12 pulses). PEC12R-4222F-S0024 decodes from p.1 key to horizontal/no-bushing, 24 detents, L=22.5 mm (LB=5.0 mm, F=7.0 mm), insulated flatted shaft, push switch, 24 pulses.
poles: 1 from Switch Characteristics (SPST, p.1); encoder section has 2 quadrature channels (A, B) sharing common C with no pole count printed.
closes: A-C/B-C for the encoder channels, omitting the button per forms.md; push switch closes 1-2 (p.2 Switch Circuit, p.4 drawing).
momentary: yes for the push switch (p.1); encoder rotation is continuous/non-returning.
force: p.1 prints "610 ± 306 gf (8.47 ± 4.24 oz.-in.)"; converted gf to N using 9.80665 m/s² (2.98, 5.98, 8.98 N). The oz.-in. figure is a Bourns misprint (divided by 72 instead of 28.35 gf/ozf).
travel: p.1 Switch Characteristics prints 0.5 ± 0.3 mm (used per rule 1.3); p.4 horizontal-mount drawing prints 0.4 +0.3/-0.2 mm.
cycles: 30000 min rotational life (p.1); switch life is 20000 cycles min (p.1).
case.csv: pitch is 5.0 mm, the smallest printed lead-to-lead dimension on p.4 (A-B and 1-2); C sits midway on the centerline (actual adjacent pitch 2.5 mm, unprinted on p.4). span (7.0+7.5=14.5 mm) is unprinted (-). Body 12.4 x 13.4 mm and lead width 0.8 mm come from the 4xxxF-Nxxxx drawing (p.4 top).
lands.csv: p.4 PCB layout is component-side view (matching front view); 13.2 mm is outer-to-outer across the two 2.0x2.1 mm mounting slots (centers ±5.6 mm). M1 and M2 are bent legs of the shared metal housing (SHELL, no-connect).
