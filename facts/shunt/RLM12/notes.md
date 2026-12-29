# RLM12 notes

- Part numbers RLM12FTCMR010 / RLM12FTCMR005 / RLM12FTCMR002 are decoded from §2 Type Designation (p.1): RLM12 = 1206 (3216), F = ±1%, T = paper tape (5000 pcs/reel for 1mΩ..50mΩ, p.10), C = 1W, M = MnCu, R010/R005/R002 = 10/5/2mΩ.
- 1W rating note (p.7): "Note*: 1 Watts with total solder pad and trace size of 300mm²". Derating curve (§5.1, p.8) holds 100% power up to 70°C Ambient Temperature and derates linearly to 0% at 170°C.
- Rated current is given only as formula I = √(P ÷ R) in §5.2 (p.9), so `amps` is `-`.
- Short time overload (§5, p.7) specifies "5 X rated power for 5s" (ΔR < ±0.5%), giving 5W for 5s. TCR is ±50ppm/°C tested at +25 to +125°C (p.7).
- Dimensions (§3.2, p.2) and land pattern (§6, p.9) are for the 2mΩ ≤ R ≤ 50mΩ (and 2mΩ ≤ R < 50mΩ) rows; lower resistance ranges have larger terminal C, thickness t, and pad length b.
- `lead_width` matches chip width W (1.6 ± 0.20mm) per the drawing on p.2; §6 land pattern shows optional Kelvin sensing traces tapped off the inner edges of the two pads.
- Inductance, thermal resistance (theta), pulse energy, and thermal EMF are not specified in this datasheet.
