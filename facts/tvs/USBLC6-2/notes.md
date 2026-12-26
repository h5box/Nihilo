# USBLC6-2
- Genuine STMicroelectronics datasheet `Doc ID 11265 Rev 5` (October 2011), downloaded via LCSC `C7519` (ignores clones `C2687116`, `C2827654`, `C5261088`). `USBLC6-2P6` (`SOT-666`) omitted from `source.csv`.
- Internal contradiction on IEC 61000-4-2 contact discharge: p. 1 lists `8 kV` (level 4 compliance), while Table 1 (p. 2) rates `15 kV` (entered in `limits.csv`). Air discharge is `15 kV` on both pages.
- `esd-hbm` uses `MIL STD883G-Method 3015-7` = `25 kV` (p. 2). Storage `-55..150 C`, `Tj = -40..125 C` (`ambient` is `-`), lead solder temp `260 C` (10 s, p. 2). No `watts`, `theta-ja`, or `pulse_power` printed.
- `standoff` is `VRM = 5.25 V` from the `IRM` test condition in Table 2 (p. 2; revised in Rev 4, p. 13). `peak-amps = 5 A` (`8/20 us`) is taken from the highest `VCL` test pulse (p. 2).
- Extra capacitances (`VR = 1.65 V`, `Tamb = 25 C`, p. 2): `Ci/o-i/o` 1.2 typ / 1.7 max pF; `ΔCi/o-GND` 0.015 pF typ; `ΔCi/o-i/o` 0.04 pF typ.
- `SOT23-6L` (p. 12 Table 4): standoff `A1` 0..0.10 mm, body height `A2` 0.90..1.30 mm, lead thickness `c` 0.09..0.20 mm. Fig. 22 gives all 6 land dimensions directly.
