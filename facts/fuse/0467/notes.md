Source is the 3-page Littelfuse 467 Series datasheet from LCSC (footer prints `Revised: GD. 02/27/23`, no document number; `revision=GD`, `date=02/27/23`).
This 2023 revision titles the series `0603 Fast-Acting Fuse` (`speed=fast`), whereas older distributor-hosted revisions (2008/2009) called it `Very Fast-Acting`.
Only `0467002.NRHF` and `046701.5NRHF` are printed in full (p. 3); `0467001.NRHF` is assembled from the p. 3 key (`0467` + amp code `001.` + `NR` + `HF`). Other ratings are omitted as key-assembled.
On p. 1, only 1.25 A and 1.50 A carry an extra `13A @65V DC` interrupting rating alongside `35A @32V AC/DC` while their `Max Voltage Rating` column still reads 32 V.
Page 1 footnotes (`1. Measured at 10% of rated current, 25°C. 2. Measured at rated voltage.`) lack superscript markers in the table headers (correspond to cold resistance and voltage drop).
Nominal power dissipation (not in form, p. 1): 0.0674 W (0467001.NRHF), 0.1564 W (0467002.NRHF).
Page 2 Temperature Rerating Curve (nominal, in addition to 25% standard derating for continuous operation): ~117% at -55C, ~115% at -40C, ~107% at 0C, 100% at 25C, ~80% at 70C (matches example), ~69% at 90C. Above 90C contact Littelfuse.
`case.csv` uses the `REFLOW SOLDER` land pattern (p. 3); `WAVE SOLDER` alternative on p. 3 is 3.20 mm outer, 1.02 mm inner, 1.09 mm length, 1.09 mm width.
`lead_length` uses the side-view terminal length `0.279±0.076` mm (p. 3); the top view also prints `0.127±0.102` mm to the inner edge of the `R 0.18` mm REF notch.
Minor typos printed in PDF: `deratedas` (p. 2), `poisitioned` (p. 3).
