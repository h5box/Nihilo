TLV70233QDBVRQ1 nominal 3.3 V decoded from `33` per Table 3 (p.17); orderable row on p.21.
source.csv omits WSON (`DSE`), SOT-23-THIN (`DDC`, TLV70228QDDCRQ1), and `.A`/`.B` plating variants.
I_SHDN (p.6) has 400 nA typ at V_IN=2 V (no max) and 1 uA typ / 2.5 uA max at 2 V<=V_IN<=4.5 V; used the latter (covers V_IN=3.8 V and matches p.4 "1 uA, nominal").
V_DO (p.6) is specified for V_OUT(nom)>=2.35 V (covers 3.3 V); p.1 bullets (37/75/220 mV) are for V_OUT=2.8 V only.
output_capacitor min 0.1 uF (p.14) is effective capacitance after bias/temp derating; input_capacitor is not required for stability (0.1 uF if source Z > 2 ohm), 1 uF recommended.
EN abs max (p.5 note 3) is V_IN+0.3 V or 6.0 V, whichever is smaller (recorded with over-supply + counts_from=IN).
NC pin 4 (p.4) has no connection but TI notes it can be tied to GND to improve thermal dissipation.
UVLO falling threshold and shutdown_hysteresis are not printed separately; T_sd reset is 145 C (p.6).
DBV0005A outline/land drawings (p.27-28) are rev 4214839/K 08/2024; p.1 body nominal 2.90x1.60 mm not used.
