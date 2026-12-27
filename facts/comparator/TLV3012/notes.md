Source: TI SBOS300C (Feb 2004, rev Apr 2023) from ti.com (tlv3012b.pdf); addendum dated 9-Jan-2026 (p30-31); .A/.B/G4 plating variants and DCK SC-70 parts omitted per forms.md.
Uses non-B TLV3012 specs (sec 6.1, 6.4, 6.6, 6.7, 6.8); B-versions in differs (hysteresis=6mV typ, 2..8mV on p8) also add POR, fail-safe inputs, 1.65V min supply, and 3.1uA max IQ.
limits.csv: amps is `-` (p4 sec 6.1 says Output short circuit: Continuous, no current limit; input pin current abs max is +-10mA; B-version sec 6.2 has 10mA short-circuit current).
limits.csv: p4 abs max input voltage (-0.5V to V++0.5V) is w.r.t. ground (note 2), so -0.5V is in absolute and +0.5V is in over-supply (counts_from V+ via pin=IN* due to facts.py strip("-") bug).
limits.csv: p5 sec 6.6 input operating range (-0.2V from V- to V++0.2V) is relative to supply rails, left `-`; supply VS=(V+)-(V-) is written at V+ (1.8..5.5V operating, 7V abs max).
values.csv: TLV3012 (non-B) has no built-in hysteresis (`-`) and no over-temperature offset_hot spec (dVOS/dT is +-12uV/C typ on p6; B-version offset_hot is +-9mV on p8).
values.csv: common_high is +0.2V above V+ (entered 0.2); common_low is -0.2V below V- (entered -0.2); output_low/high are at VS=5V, isink/isource=5mA (p6).
values.csv: delay_falling/rising cover both 10mV and 100mV overdrive rows from p7 sec 6.8 (f=10kHz, VSTEP=1V, typ only; no min/max printed).
case.csv: DBV0006A (p37) lead width b is 0.25..0.50mm (leads 1-3 may be wider than 4-6); p38 land pattern dimensions are reference (in parentheses -> typical).
