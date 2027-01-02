Shared datasheet with TMUX1209 (4:1 2-channel differential mux in same TSSOP-16 PW package, included in source.csv; note TMUX1209 has different pinout on p.4 and 125 MHz BW / 42 pF C_ON).
Lead-finish variants (.A, G4) and UQFN-16 (RSV) package options on p.26 are omitted per rules.
Control inputs (EN, A0, A1, A2) feature fail-safe logic up to 5.5 V (abs max 6 V) even when VDD=0 V, and have 1.8 V-compatible thresholds across all supplies (p.5, p.20).
off_leakage takes I_S(OFF) (first printed, single source channel: +-75 nA typ at 25 C, +-175 nA max over -40..125 C); common drain I_D(OFF) is +-200 nA typ / +-750 nA max (p.6).
off_capacitance takes source C_SOFF = 13 pF (drain C_DOFF is 76 pF for TMUX1208, p.7); t_TRAN between channels is 14 ns typ / 33 ns max at 5 V (p.7).
