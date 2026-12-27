Source is Bourns SRN8040 series datasheet REV. 03/20 (3 pages; page 3 is legal disclaimer notice C1753 05/17/18R), served by LCSC (C2041696, SRN8040-150M).
No separate datasheet document number is printed; revision and date are taken from REV. 03/20 on page 2.
This REV. 03/20 edition supersedes earlier revisions that lacked Q/SRF columns and used different package dimensions, land pattern dimensions, terminal finish, and reel quantity.
`Tol. %` is printed unsigned (20 for M, 30 for Y), meaning ±20 % and ±30 %; `tolerance` is written `-20`..`20` in `values.csv` and `tolerance=-30%..30%` in `source.csv` `differs` for Y-suffix rows.
`source.csv` `differs` lists chosen parameters (`inductance`, plus `tolerance` for Y-suffix rows) and omits derived DCR, Irms, Isat, and SRF per `forms.md` section 2.
Inductance is specified at 100 kHz / 1 V; Q (Ref.) is 20 at 2.52 MHz for both SRN8040-100M and SRN8040-220M (not requested by the `inductor` form).
`case.csv` leaves `lead_length`, `lead_width`, `land_centres`, and `land_outer` as `-`: the bottom drawing prints only the 3.0 mm REF gap between terminals, and the land pattern omits centre/outer spans.
Operating temperature is -40 °C to +125 °C with the 40 °C self-heating temperature rise included; no operating voltage limit is given.
