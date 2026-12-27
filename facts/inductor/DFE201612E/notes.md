Primary source is Murata catalog Cat. No. O05E-26 (Apr.28,2017, specs as of Nov 2016, mirrored at LCSC); pim.murata.com returned HTTP 403 and mouser.com returned an Akamai block, so neither was re-requested.
O05E-26 PDF p.340 (printed p.338) lists 7 DFE201612E entries with placeholder square and sole packaging code =P2 (180mm embossed tape, 3000 pcs); all 7 =P2 numbers are listed in source.csv (assigned two first).
volts (20V) is printed as "Absolute maximum voltage: 20V DC" on p.340; ambient (-40C..125C) explicitly includes self-temperature rise.
Isat (30% inductance drop) and Itemp (40C rise) are both referenced to 20C ambient; O05E-26 gives single (max) ratings only, no typical values.
shield is yes from "Class of Magnetic Shield: Metal Alloy" (O05E-26 distinguishes Metal Alloy/Ferrite Core/Magnetic Resin/No Shield; Murata's 2025 DFE201612E-2R2M# sheet confirms "Shielded (Metal Alloy)").
lead_width is 1.4/1.6/1.8 mm because the wrap-around terminals span the full 1.6±0.2 mm width on p.340; span and body_across are both 1.8/2.0/2.2 mm for this flush 2-terminal chip.
resonance (SRF) is - (absent from all tables); land_centres and land_length are - (only 0.8 inner, 2.4 outer, 1.8 width are printed on PDF p.418 / printed p.416).
An older 1-page TOKO/Murata sheet (farnell.com/datasheets/2339714.pdf, PDF created 2016-06-06, mislabeled DFE201612C in metadata) also lists R24M=P2, typical DCR/Isat/Itemp, and a smaller land pattern (0.9/2.0/1.6 mm); not mixed in here.
