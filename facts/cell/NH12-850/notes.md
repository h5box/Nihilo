`data.energizer.com/PDFs/nh12-850.pdf` returned HTTP 404, so the Energizer datasheet PDF hosted on Farnell (`https://www.farnell.com/datasheets/925885.pdf`) was used.
Footer prints `Form No. EBC - 7101O` (trailing capital letter `O`, not digit `0`); no issue date or separate revision string is printed (PDF creation metadata 2010-04-09).
No maximum continuous discharge current, pulse current, charge voltage, charge current, or cycle life rating is printed. The lower discharge plot shows curves up to 1700 mA (2.0C).
`capacity` (`850 mAh` at 21 C) and `cutoff_voltage` (`1.0 V`) come from the footnote `* Based on 170 mA (0.2C rate) continuous discharge to 1.0 volts.`
`ac_ohms` is `35` mohm at 1000 Hz, 1.0 A AC, charged cell (±20% tolerance not expanded into min/max). `dc_ohms` is from "Internal Resistance" (`100` mohm charged, `120` mohm 1/2 discharged, ±20% tolerance).
`discharge_curve` is read from the slowest curve (`85 mA`, `0.1C`, at 21 C) scaled to `10.0 h` (850 mAh); the curve drops steeply through `1.0 V` at ~9.95 h and reaches `0.9 V` at ~10.02 h.
Storage temperature is `-20 C` to `30 C`, humidity `65±20%`, designation `ANSI-1.2H1`, typical volume `3.8 cm3`, plastic jacket, flat contact terminals, bare cell.
Terminal drawing also shows positive button diameter `3.80 mm` max, height `0.80 mm` min, and negative flat diameter `4.30 mm` min.
