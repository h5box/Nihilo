No date is printed on any page of Spec No. JENF243A_0018AQ-01 (PDF metadata CreationDate 2025-09-19; HTTP last-modified 2026-04-30); `-01` is part of the Spec No. string, so revision is `-`.
Downloaded genuine Murata PDF from `cdn-reichelt.de`; `pim.murata.com` asset URL returned HTTP 403 and `www.mouser.com/robots.txt` failed HTTP/2 stream.
Covers 60 BLM15_SN1D parts in 0402 (1005 metric) case: BLM15AG/AX "For general use", BLM15BA/BB/BC/BD/BX high-speed signal, BLM15PG/PD/PX/KD DC power.
No impedance-vs-frequency curves and no 1 GHz impedance (`impedance_ghz`) are given; impedance test frequency is 100 MHz ± 1 MHz (p4).
`resistance` records DC resistance max. initial values (0.52 / 0.65 ohm); values after testing are higher (0.62 / 0.75 ohm, p1).
BLM15AG601SN1D and BLM15AG102SN1D have `-` under 85 C rated current and 300 mA under 125 C, so both `amps` and `amps_hot` (ta=125C) are 300 mA; only BLM15PD/PX/KD list 85 C and 125 C ratings (note *1 derating).
In `source.csv`, BLM15AG100SN1D, BLM15AG700SN1D, BLM15AX100SN1D, and BLM15PG100SN1D give impedance as an ohm range (5 to 15 or 40 to 100) rather than ±25%.
`case.csv` land pattern (a=0.4, b=1.2, c=0.5 mm, p8) uses the upper diagram (excluding BLM15P, BLM15AX, BLM15KD, which add a current/copper-dependent thermal pad `d`); `land_length` is not printed directly.
No polarity and no marking (p4); unit mass 0.001 g typical; reflow soldering only (p8); standard packing 10000 pcs/reel (`D` suffix, p6).
`case.csv` `lead_width` is 0.5±0.05 mm (0.45..0.55 mm, p4): the end view shows the shaded electrode spanning the full chip width.
