Source: TI SBOS830I (Sep 2017, rev Oct 2021) from ti.com; addendum dated 9-Nov-2025 (p38) lists SOT-23-5 (DBV) and SOIC-8 (D) parts; .B/G4 plating suffixes and DGK/PW/SOIC-14 parts omitted per forms.md.
pins.csv/limits.csv/values.csv use a part column because OPA189IDBVR (single, SOT-23-5) and OPA2189IDR (dual, SOIC-8) differ in pinout, thermals, and offset specs.
limits.csv: amps is `-` (p7 says output short-circuit Continuous with no current rating; signal input pin current abs max is +-10mA; ISC is +-65mA on p11).
limits.csv: supply VS=(V+)-(V-) is written at V+ (abs max 40V / dual +-20V; operating 4.5..36V / dual +-2.25..+-18V); input abs max is (V-)-0.5V to (V+)+0.5V (low `-` since referenced to V-, over-supply +0.5V from V+; differential (V+)-(V-)+0.2V).
limits.csv: junction max is 150C from abs max (p7 sec 7.3 specifies free-air -40..125C, entered as ambient); theta-ja is 134.5C/W (OPA189 DBV) and 115.7C/W (OPA2189 D), p8.
values.csv: OPA2189IDR uses the OPA2189ID rows on p9 (offset +-1.5/+-5uV, hot +-8uV; drift typ +-0.007uV/C from first printed 0..85C row and max +-0.05uV/C from widest -40..125C row per Rule 6c/6d; -40..125C typ is +-0.01uV/C).
values.csv: gain (RL=10kohm) combines 25C typ 170dB and -40..125C min 140dB (25C min 150dB); swing_low/high (RL=10kohm) combine 25C typ 20mV and -40..125C max 120mV (25C max 110mV).
values.csv: supply_current combines 25C typ 1.3mA and -40..125C max 1.8mA per amplifier (25C max 1.7mA); bandwidth is GBW 14MHz (UGB 8MHz at AV=1); load_capacitance is `-` (curve only, Fig 7-26 p17).
case.csv: SOIC-8 (D0008A, p55-56) uses mm values in brackets (controlling units are inches); SOT-23-5 (DBV0005A, p43-44) uses mm directly; p44/p56 land dims are reference (in parentheses -> typical).
pins.csv: datasheet prints +IN/-IN (+IN A/-IN A); written IN+/IN- (IN+ A/IN- A) per forms.md example; OPA189IDBVR counts_from uses pin=IN* because facts.py strip("-") trims leading/trailing "-" on pin=-IN/IN-.
