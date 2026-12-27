Source: TI SBOS522A (June 2010, revised November 2019; 27 pages incl. 10-Nov-2025 addendum and 08/2024 DBV0005A drawing).
Orderable variants OPA333AQDBVRQ1.A, OPA333AQDBVRQ1G4, OPA333AQDBVRQ1G4.A omitted per forms.md §2 (plating/suffix variants).
Table 6.1 (p. 4): signal input pins min -0.3 V, max (V+) + 0.3 V; footnote 2 warns input signals >0.3 V beyond rails must be current-limited to <=10 mA. Output short circuit is continuous (no current limit value).
Table 6.2 (p. 4): HBM ESD +/-4000 V (level 3A); CDM +/-1000 V (level C6).
Table 6.4 (p. 4): RthJC(bot) is N/A; RthJC(top) is 97.5 C/W; psiJB is 61.1 C/W; RthJB is 61.7 C/W.
Table 6.5 (p. 5): bias_current 25C line is +/-70 pA typ, +/-200 pA max; over -40C..125C is +/-200 pA typ.
Table 6.5 (p. 5): swing_low/swing_high take typ 30 mV (25C) and max 85 mV (-40C..125C) per §1.6(c); 25C max is 50 mV.
Table 6.5 (p. 5): supply_current takes typ 17 uA (25C) and max 30 uA (-40C..125C) per §1.6(c); 25C max is 25 uA.
Table 6.5 (p. 5): output_ohms is open-loop output impedance 2 kohm typ at f=350 kHz, IO=0 A. load_capacitance is "See Typical Characteristics" (Fig. 15 p. 8 curve only), so -.
counts_from uses pin=+IN/-IN to avoid facts.py .strip("-") issue with leading minus on -IN.
