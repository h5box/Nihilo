Title on p1 names single 8-channel mux (CD405xB), though CD4053B is a triple 2-channel SPDT mux (p14).
CD4053BM96G3 (obsolete, p24) is kept per rule omitting only .A, .B, E4, G4; CD4053BM96.A is omitted.
Table 5.1 (p5) lists only V+ to V- (-0.5..20V ref VSS) and DC Input Voltage (-0.5V..VDD+0.5V, ref ground per footnote 2); applied to control inputs A/B/C/INH (TYPE I; Fig 6-12 p13), not analog I/O pins (TYPE I/O, swing VEE..VDD p10; §8.2.2 p19 non-normative says 0.5V above VDD / below VEE).
amps is -: Table 5.1 (p5) prints DC Input Current, Any One Input (+/-10mA) with no separate switch/channel current rating, and Fig 6-12 (p13) tests Input Current on pins 6, 9, 10, 11 only.
operating ranges come from p1 (3V..20V single supply; +/-3V..+/-10V dual supply; VEE=0V in single-supply tables on p6-8) because Table 5.3 (p5) lists only temperature (-55..125C).
Table 5.5 header (p6) prints VSUPPLY = +/-5V, RL = 100ohm even for single-supply rows; IDD max at 20V, 125C is printed as 3000uA (p6).
VIL (0.8V, p7) and VIH (3.5/7/11V, p8) print in MAX/MIN at 25C and in TYP at other temperatures.
p7 prints CIS=5pF (off_capacitance), COS=9pF (CD4053), and CIOS=0.2pF without ON/OFF labels, so on_capacitance is -.
bandwidth (30MHz, p9) is CD4053 VOS at Common OUT/IN; VOS at Any Channel prints 60MHz. D (SOIC-16) has no land pattern in this PDF (p30 outline only; p32-38 are PW/NS).
Pin names in pins.csv replace spaces with underscores from Table 4-3 (p4) so counts_from parses cleanly; their OUT/IN and IN/OUT slashes collide with the / separator in common/chooses, and A/B/C select the three SPDT switches independently (Table 7-1 p17).
