Document: TI SCDS165F (Rev F, May 2004, revised Jan 2019); Package Option Addendum (p.22) is dated 8-Apr-2026 and Pack Materials (p.24) is dated 14-Dec-2024.
Omitted orderable numbers on p.22: TS5A23157DGSR.B, TS5A23157DGSRG4, TS5A23157DGSRG4.B (lead-finish/plating suffixes per forms.md §2), and TS5A23157RSER/.B/G4.B (different package, UQFN-10 RSE). Page 1 lists generic stub TS5A23157DGS (not orderable).
Temp range nuance: recommended TA is -40C to 125C (p.4), but headings of tables 6.5-6.8 define Full as -40C to 85C; only r_on (all tables), V_IH (5V table), t_ON, and t_OFF have explicit -40C to 125C rows.
on_ohms uses the widest-temp (-40C to 125C) rows (15/23/50/180 ohm at 4.5/3/2.3/1.65 V); Full (-40C to 85C) max values are lower (10/18/45/140 ohm).
on_time/off_time on p.5 use the -40C to 125C row (1.2..8.7 ns and 0.5..6.8 ns, V+=4.75V..5.25V); the Full (-40C to 85C) row allows V+=4.5V..5.5V with 1.7..5.7 ns and 0.8..3.8 ns.
off_leakage (p.5) and supply_current (p.6) Full max values (1 uA and 10 uA) cover -40C to 85C only (25C max I+ is 1 uA); no 125C spec is printed for leakage or supply current.
Analog pin AMR (p.4): V_NC/V_NO/V_COM max is V+ + 0.5 V, limited by footnote (4) to 5.5 V max; both absolute (5.5V) and over-supply (0.5V, counts_from V+) are recorded. amps is 50 mA per switch (V+/GND continuous max is 100 mA; CDM ESD is ±1000 V).
Misprints: tables 6.5-6.8 (pp.5,7,8,9) label control inputs (IN12, IN2) instead of (IN1, IN2); table 6.5 (p.5) charge injection says RL=50 ohm vs Fig.17 (p.14) RL=1 Mohm, and p.7 says CL=0.1 nF.
signal_low=0V and signal_high=0V reflect 0 to V+ rail-to-rail analog range (p.4 V_I/O, also pp.5-9); p.18 recommends 0.1 uF bypass cap. Table 3 (p.21) summary lists 10 ohm/5.7 ns/3.8 ns (-40C to 85C numbers) and typo Crosstalk 9XTALK).
