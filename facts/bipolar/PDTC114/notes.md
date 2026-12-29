Three separate maker PDFs cover the three order numbers (all SOT-23, identical outline/reflow land pattern):
- Primary (PDTC114ET,215): PDTC114E_SER Rev.12 (21 Dec 2011, legacy NXP Semiconductors branding, 17 pp + X-ON cover p18), from X-On mirror.
- Doc B (PDTC143ZT,215): PDTC143Z_SER Rev.8 (5 Dec 2011, Nexperia, 17 pp), from LCSC mirror (page refs B1..B17).
- Doc C (PDTC124ET,215; facts.py supports only _b, so page refs for PDTC124ET,215 refer to Doc C): Nexperia PDTC124ET (13 Oct 2022, 13 pp), URL https://datasheet.lcsc.com/datasheet/pdf/4c6bb3dd41b6986c0f2f6455371366dc.pdf?productCode=C282552, sha256 9feeecf456bbc7e81970321c33cc012e12fa54634d519231e6b773c68ac63ca3. Packing info was removed in the 2022 PDTC124ET sheet (so packing=-) and ICM is not listed.
R2/R1 ratio in Characteristics tables: PDTC114ET 0.8/1.0/1.2; PDTC143ZT 8/10/12; PDTC124ET 0.8/1/1.2. shunt_ohms takes the nominal R2 printed in the document titles without computing bounds from R2/R1.
Input voltage rating VI (Limiting values): PDTC114ET +40/-10 V, PDTC143ZT +30/-5 V, PDTC124ET +40/-10 V.
RET switching input voltages (not VBE(on)): PDTC114ET VI(off) 1.1 typ / 0.8 max V, VI(on) 2.5 min / 1.8 typ V; PDTC143ZT VI(off) 0.6 typ / 0.5 max V, VI(on) 1.3 min / 0.9 typ V; PDTC124ET VI(off) 1.1 typ / 0.8 max V, VI(on) 2.5 min / 1.7 typ V.
Thermal resistance Rth(j-a) is printed in K/W (500 K/W max on FR4 standard footprint, single-sided copper), written as 500C/W.
SOT-23 pitch/land_pitch written as 0.95 mm per forms.md rule; drawings print 1.9 mm between pins 1 and 2. Reflow land pattern (Fig 18, p12) uses copper solder lands 0.7×0.6 mm (not solder paste 0.6×0.5 mm) and centre-to-centre 2 mm.
fT (230 MHz typ at VCE=5 V, IC=10 mA, f=100 MHz) is for the built-in transistor only.
