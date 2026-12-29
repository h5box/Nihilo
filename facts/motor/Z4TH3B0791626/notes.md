Official KOTL (Jinlong Machinery & Electronics Co., Ltd.) spec `KOTL-B-417` (`code:0`, dated `2008.12.20`), from LCSC datasheet CDN; revision history page 9 is blank.
Pad 1 (`M1`) is `(+)` and pad 2 (`M2`) is `(-)` viewed from the terminal end (p.8); CW and CCW rotation supported (p.3 item 2-3; p.8 shows CW at counterweight end).
`limits.csv` `volts` uses max operating voltage `3.6V` (`Operating voltage: 2.2~3.6V DC`, `Rated voltage: 3.0V DC`, p.3 items 2-1 and 2-5).
`resistance` is `35 ohm (+/-20%)` at 20 C (p.4 item 5-6; tolerance omitted from `motor` form); `rated_speed`, `rated_current`, and `start_voltage` are measured with counterweight at 3.0V DC.
`diameter` is the inner motor can (`phi 4` mm, p.8); `length` and `body_across` use holder length `8.7 +/- 0.2` mm (inner can `8.4 +/- 0.1` mm; overall with `2.8` mm counterweight `12.5 +/- 0.3` mm; counterweight `R2.5`, `162` deg).
`height` is mounted height on PCB `5.8 +/- 0.2` mm (free height with uncompressed spring contacts is `6.9 +/- 0.3` mm, p.8); `phi 2.3` is the front boss, not `shaft_diameter`; unmarked linear tolerance on p.8 is `+/-0.1` mm.
PCB land drawing (p.8, no `lands.csv` per `motor` form): two pads `3 x 2.2` mm starting `6.5` mm from the front `standard line`; contact point is `8.1 +/- 0.2` mm from `standard line`; pad pitch is not printed on the land drawing.
Packing (p.7): `50 PCS / tray`, 20 trays/bundle, 6 bundles/carton (`6000 PCS/CTN`, `52 x 35 x 22` cm).
`mass` is not stated (`700g` on p.4 is noise test jig weight; `100g` on p.5 is drop-test block weight including the motor).
