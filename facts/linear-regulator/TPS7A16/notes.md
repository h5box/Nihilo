Listed numbers are HVSSOP-8-EP (DGN0008C); .A/G4 plating suffixes and SON (DRB) entries omitted per forms.md s2. Datasheet SBVS171F (Oct 2015); addendum 10-Nov-2025, DGN0008C rev 4218838/A 11/2017.
Pin 2 (FB/DNC) is analog on TPS7A1601DGNR and no-connect on fixed 33/50 (do not connect to GND/IN); PowerPAD (EP) is ground (p.4 allows floating but strongly recommends GND).
limits.csv: OUT, EN, and FB (01) are -62V..0.3V to IN (over-supply 0.3V, counts_from=IN); EN abs max 62V vs operating 40V; OUT operating 1.169..18.5V is the adjustable range (p.1 says 1.2V, p.13 stale 1.194..20V).
amps=100mA (p.1/p.6), but p.6 note 1 limits full-load VIN to 24V (PD~1.14W); higher VIN allows max 50mA within thermal limits. No standalone 25C watts rating; PG max=1mA from VPG,LO test current (p.6).
IGND table (p.6) prints 5 uA typ at IOUT=100mA, contradicting Fig. 3 (p.7, ~47 uA at 25C / ~59 uA at 125C); copied table value 5 uA per rules 1 and 11.
line_regulation and load_regulation print +-1% in TYP column (entered typical=1% per rule 4); IFB prints -0.1/-0.01/0.1 uA and IEN -1/-0.01/1 uA (magnitudes entered per rule 9).
dropout is printed only at VIN=4.5V, VOUT(NOM)=5V (20mA and 100mA); output_tolerance -2%..2% holds across TJ=-40..125C, 10uA..100mA, VIN up to 60V (note 1).
VUVLO=2.7V typ (p.6) has no rising/falling split in the table; placed in lockout_fall because p.11 s7.3.2 states dropping below UVLO shuts down the regulator until VIN recovers above minimum start-up level (no separate start-up threshold printed). reverse is - because text never mentions reverse current/blocking (only abs max OUT-IN<=0.3V).
output_capacitor: p.15 gives min 2.2uF / rec 10uF (no max); Table 2 example range (p.13/16-18) shows 2.2..100uF. input_capacitor: min 0.1uF / rec 10uF (EC table uses 1uF).
DGN0008C land pattern (p.35): EP is SMD; copper pad (METAL COVERED BY SOLDER MASK) is 2x3 mm (note 9, entered), solder mask opening is 1.6x1.92 mm. span prints "5.05 / 4.75 TYP".
