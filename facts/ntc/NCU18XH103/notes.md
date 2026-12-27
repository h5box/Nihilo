Two documents used: R03E (Mar.6,2020) covers automotive NCU18XH103F6SRB (-40C..150C, AEC-Q200) and R/T table/land pattern; doc B (2019/10/22) covers consumer NCU18XH103F60RB (-40C..125C). Both are from LCSC serving Murata PDFs.
amps is left -: R03E p.12 (0.100 mA) and B2 (0.1 mA) define "Maximum Operating Current" as max 0.1C self-heating rise (R03E p.9), excluded by forms.md.
watts and time_constant are not printed in R03E or doc B (an older 2017/09/26 individual sheet for F6SRB listed Rated Electric Power 100.0 mW and Permissive Operating Current 0.31 mA).
ratio uses the NCU__XH103 (10k, 3380K) column on R03E p.15 (printed p.13), not the D (0.7%) column; t=150C applies only to F6SRB (F60RB max ambient is 125C).
In case.csv, land_length (b) takes Flow Soldering (0.8-0.9 mm, first printed on R03E p.14); Reflow Soldering gives 0.6-0.7 mm (a and c are the same for both).
R03E p.12 prints 5 other full 0603 order numbers (plus box-placeholder rows omitted per rule); beta_tolerance applies to B(25/50C).
