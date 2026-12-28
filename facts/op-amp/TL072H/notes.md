Production datasheet SLOS080S (July 2021, 90 pages) mirrored at Ozdisan (`cdn.ozdisan.com`); newer revisions (up to SLOS080W per PCN 20251210002.0) exist on ti.com.
`TL072HIDR` (SOIC-8 `D`, reel 3000, `-40C..125C`, marking `TL072D`) is the only `TL072H` orderable in the `D` package in SLOS080S (other `TL072H` packages are DDF and PW; legacy `TL072*` devices are omitted).
Table 6.17 (p.17-18) lists `VCM` = `(VCC-) + 1.5 V` to `(VCC+)`, whereas Table 6.5 ROC (p.13) lists `VI` = `(VCC-) + 2 V` to `(VCC+) + 0.1 V`; `common_low`/`common_high` take Table 6.17 (`1.5 V`, `0 V`).
AMR (p.12) clamps signal input pins to `(VCC-) - 0.5 V` and `(VCC+) + 0.5 V` (differential `VS + 0.2 V`, current `+-10 mA`); `over-supply` records `+0.5 V` from `VCC+`.
`amps` is `-` because AMR lists output short-circuit as Continuous (one amp per package), not a continuous current limit; `ISC` is `+-26 mA` typ.
`supply_current` combines 25 C typ `937.5 uA` (general TL07xH row) and -40 C..125 C max `1143 uA` (TL072H row; 25 C max is `1125 uA`).
Second `AOL` row (`RL=2 kohm`, `VS=40 V`, `-40..125 C`): min `115 dB`, typ `120 dB`; `IB` max over `-40..125 C` is `+-5 nA` (characterization).
ESD (Table 6.3, p.12): `TL072H and TL071H` are `+-2000 V` HBM / `+-1000 V` CDM (`TL074H` is `+-1500 V` HBM; p.1 intro text still quotes 1.5 kV).
Thermal Table 6.9 (p.14) for TL072H `D` (SOIC-8): `RthetaJA=147.8`, `RthetaJC(top)=88.2`, `RthetaJB=91.4`, `psiJT=36.8`, `psiJB=90.6 C/W`, `RthetaJC(bot)=N/A`.
D0008A (p.78-79, 4214825/C 02/2019) states controlling dimensions are in inches; mm values in brackets are copied directly.
