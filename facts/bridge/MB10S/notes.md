MB10S.pdf (PrimoPDF, en.microdiode.com) renders garbled with PDFium and Poppler due to non-embedded identity-encoded Arial fonts; rendered cleanly with MuPDF (mutool draw).
The URL filename uses (5Omil) with letter O; the PDF prints MB1S through MB10S without a -50MIL suffix or packing quantity. LCSC C2488 maps MB10S-50MIL to this 50mil datasheet.
No document number or separate date is printed; only Rev:2024A2 appears in the footer. Page 1 header says 100 to 1000 V, while pages 2-3 misprint 50 to 1000 V.
Pinout differs from ABS210: top view has `-` on pad 2 and `+` on pad 1; `~` are pads 3 (AC1) and 4 (AC2).
amps (1.0A) is rated at Tc=115C (where=case, matching Fig. 1); header states resistive/inductive load, 60Hz, and 20% derating for capacitive load.
RθJA (85C/W) and RθJC (25C/W) are per leg on Note 2 PCB (glass epoxy with 4x1.5"x1.5" copper pads); I²t (t<8.3ms) is 5.08A²s.
reverse leakage rows (p1) give TA=25C and TA=125C at rated DC blocking voltage (1000V for MB10S); entered as tj=25C and tj=125C.
lead_length uses the flat foot dimension .043(1.10)/.028(0.70)mm (overall vertical lead extension is .083(2.12)/.043(1.10)mm); drawing misprints .053(1.53)mm (0.053 in is ~1.35mm).
Suggested pad layout (p3) labels all four dimensions Min, so land_centres (P1=6.00), land_pitch (P2=2.40), land_length (Q1=1.84), and land_width (Q2=1.20) are placed in least.
Minor typos: p1 prints unlss, capactiance, V olts; p2 Fig. 3 prints 00..00 and 300s (for us), Fig. 5 prints Surage; Fig. 2 TJ=125C curve exceeds the table's 40uA max at 100% VRRM.
