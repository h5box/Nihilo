Datasheet prints `MODEL INR-21700-P42A` (with hyphen after `INR`); list spells `INR21700-P42A`. No document number or date is printed on the page (filename includes `80092`; PDF CreationDate metadata is 2023-06-14; Version: 1.7 printed on p.1).
Capacity table lists 4000 mAh min / 4200 mAh typ (14.7 / 15.5 Wh) with no discharge rate condition, so `rate=-`.
`charge_current` `most` is `-`: table gives only Standard 4.2 A (no max rating), though the Charge Characteristics plot shows both 4.2 A and 8.4 A curves.
No pulse/peak discharge current (`peak-amps`) and no numeric cycle-life rating (`cycles`) are printed; the Cycle Characteristics plot runs to 500 cycles at 10 A and 20 A discharge (23 C, ~85–87% remaining) without stating an end-of-life limit.
`discharge_curve` read from the slowest curve (0.84 A) in Discharge Rate Characteristics, measured at 23 C (no 25 C curve is provided); 100% is the curve's 2.50 V cutoff at ~4236 mAh (at rated 4200 mAh, voltage is ~2.68 V).
Charge temperature is 0 C to 45 C (`charge_ambient`); discharge temperature is -40 C to 60 C (`ambient`).
Diameter (21.55 mm), height (70.15 mm), and mass (70 g) are explicitly marked `(Max)` and placed in `most`; `span` left `-` per `cell` rule naming `body_across`, `body_along`, and `height`.
Bare cylindrical steel-can cell with no protection circuit mentioned (`protection=no`) and no leads/plug (`plug=-`). No `lands.csv` required for `cell`.
