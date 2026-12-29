Source: official Rubycon Corporation PX datasheet (2 pages) mirrored at pajenicko.cz; rubycon.co.jp robots.txt disallows `/wp-content/uploads/*.pdf$`. No document ID, revision, or date is printed; PDF metadata has CreationDate 2016-09-26 and ModDate 2016-09-30.
An older 2008 edition on mantech.co.za matches the ratings and dimensions of these three parts, but omits the `OPTION: EFC = PET Sleeve` table.
The three orderable numbers are built from the `PART NUMBER` key (`EFC` = PET sleeve, blank lead forming = straight leads); none are printed in full.
`ripple` and `ripple_low`: the Standard Size table gives only 120 Hz rated ripple current in mA r.m.s. (105 C), so both items carry 525, 360, and 600 mA.
`esr` and `esr_cold`: no ESR or ohmic impedance is printed; only 120 Hz impedance ratios are given (35 Vdc and 50 Vdc: Z(-25C)/Z(20C) = 2 max, Z(-40C)/Z(20C) = 3 max).
`surge` voltage is not printed in this datasheet.
`vent`: neither the drawing nor the text shows or mentions a pressure relief vent, so `vent` is set to `no` per forms.md section 1.5.
`height` (`L+α MAX`): PX specifies `α=1.5` for `Vdc<=100` (and `α=2.0` for `Vdc>=160`) across φD=5..12.5, so `10x20` at 50 Vdc has max height 21.5 mm (not 22.0 mm).
`leads_down`: shorter (minus) lead is 15 mm min; longer (plus) lead extends at least 4 mm further (19 mm min). No recommended PCB hole diameter is printed.
