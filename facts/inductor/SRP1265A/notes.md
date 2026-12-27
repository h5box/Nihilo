`document` is `-`: no datasheet document number is printed on pages 1-4; `C1753 12/14/23R` on page 5 belongs only to the generic Legal Disclaimer Notice.
`volts` is `-`: `Test Voltage 1.0 V` on page 1 is the LCR test level at 100 kHz, not an operating voltage rating.
`tolerance` is entered as `-20` to `20` %: the table prints `Tol. (%)` as `20` without a sign, matching tolerance code `M` (±20%).
`Operating Temperature` `-55 °C to +150 °C` includes self-heating (`40 °C at rated Irms`), so ambient at full `Irms` must stay below roughly 110 °C; footnote 1 warns PCB layout and airflow affect part temperature.
`lead_length` uses `2.75 ± 0.35` mm (outer terminal tip to inner terminal edge on the bottom, consistent with `13.5 - 2*2.75 = 8.0` mm land gap); the drawing also prints `2.3 ± 0.3` mm (body wall to inner terminal edge) and `2.0` mm REF (body wall to graduated line).
`body_across` and `land_length` are `-` because neither is printed directly on page 1.
Pages 1-4 show two terminal side-profile types (`Non-Lead Frame` for `R15M`-`R56M`, `Lead Frame` for `R68M`-`470M` including both listed parts); all 23 share identical printed dimensions and recommended layout, so all are listed under `SRP1265A`.
Minor imperial-conversion misprints: page 1 height says `6.2 ± 0.3 (.244 + .012)` (plus instead of ±), and page 4 tape pocket depth says `7.0 ± 0.1 (.217 ± .004)` instead of `.276` (the adjacent view correctly shows `7.0 ± 0.1 (.276 ± .004)`).
