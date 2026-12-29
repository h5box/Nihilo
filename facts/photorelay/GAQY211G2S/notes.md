Source: SUPSiC Rev 1.2 (Dec, 2016), www.gjsemi.com footer, via LCSC C7435104 HTTPS datasheet (SUPSiC DMOS relays are now listed under APSEMI on DigiKey).
`light_off` (`IFoff`, p.2) prints TYP 0.35 mA and MAX 0.5 mA with blank MIN (copied as printed; `VFoff` MIN 0.7 V is also given).
`on_ohms` (`Ron`, p.2) has only one row with condition `IF=5mA, IL=Max, Time to flow is within 1 sec.`
`derating` is `-` (no numeric derating rate printed in table/text); p.3 curve `Load current Vs. Ambient temperature` drops linearly from 2.5 A at 25 C to 1.25 A at 85 C (~20.8 mA/C).
`junction` and `creepage` are not printed anywhere in the datasheet (`-`).
`isolation` (2500 Vrms, RH=60%, 1 min, p.2) is placed in `least` per photorelay rule in forms.md.
`height` is `-` because total seated height from the board is not printed; `2.0 +/- 0.2 mm` (p.4) is body height only, and a 0.10 mm standoff sits beneath the body to the lead feet.
p.4 prints general tolerances of +/-0.1 mm on both the package outline and recommended mounting pad drawings (dimensions without individual tolerances are entered in `typical`).
p.2 AMR also lists `IFP=1000 mA` (100 Hz, duty=1%), `Pin=75 mW`, `Pout=400 mW`, `PT=500 mW`, `Tstg=-40..100 C`.
