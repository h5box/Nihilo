Primary doc is `PS-105448-001` Rev C (`2019/06/14`, via `docs.rs-online.com`); secondary `_b` sales drawing is `SD-105450-001` Rev `9` (`2015/12/11`, via `rxelectronics.sg`). `molex.com` skipped per README; `farnell.com` timed out; `unitecd.com` returned 403.
Both `1054500101` (Note 2(2): gold flash over 0.76 µm Pd-Ni) and `1054500001` (Note 2(1): 0.76 µm gold) appear on `SD-105450-001` pB1; `differs` is `-` because only contact area plating differs.
Reel quantity is not stated in either document (`packing` is `-`); PS §6.0 refers to packaging spec `PK-105450-001`.
`amps` uses `0.25 A` (smallest per-contact rating, PS §4.2): `5 A` max total for VBUS (A4/A9/B4/B9), `1.25 A` max for Vconn (B5), `0.25 A` min for all other contacts. `volts` is `30 V` DC/AC max.
`contact_ohms` is `40 mΩ` max initial (`50 mΩ` max after environmental test, PS §5.1.1); `withstand` is `100 VAC (RMS)` for 1 min (PS §5.1.3).
`mount` is `surface` (`TOP MOUNT SMT TAIL`), while the 4 shell legs (`M1..M4`) are plated through-hole slots reaching `0.80 mm` below the shell seating plane (`leads_down`, pB1).
Outer `height` is `-`: `2.56 ± 0.04 mm` (pB1) is the mating opening height, and `1.58 mm` is tongue centerline height. General tolerance on `SD-105450-001` is `±0.20 mm` (1–2 decimal places).
`lead_length` spans row B (`0.30 mm`) and row A (`0.34 mm`, Section Z-Z, pB1); `edge` is `-` because `(7.13) mm` (pB2) runs from rear shell slot centerline (not row A center) to PCB edge.
`lands.csv` origin is connector symmetry center (`x=0`) × rear shell slot centerline (`y=0`), top view (pB2). Row B runs `B12` (left) to `B1` (right); `B1`/`B12` pads are `1.00 mm` wide at `x=±3.10 mm`, inner 22 pads are `0.30 mm` wide.
Typos in PDFs: PS §5.1.8 "Supper Speed", §5.3.2 "appearance s."; SD pB2 Note 2 "MICROMETR", Note 6 "CONTROLED", Note 7 "COMPLANT TO ROHS DIERTIVE".
