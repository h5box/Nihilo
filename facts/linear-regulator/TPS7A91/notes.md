Datasheet SBVS282A (revised Sept 2026) lists TPS7A9101DSKR (reel 3000) and TPS7A9101DSKT (reel 250) in DSK-10 (WSON-10); .A and G4 plating variants are omitted.
Page 1 Description has two stale typos: 100 mV max dropout (Features, Sec. 6.1, and Table 5.5 give 200 mV max at 1 A) and 0.8 V to 5.7 V output range (Features, Table 5.3, and Table 5.5 give 0.8 V to 5.2 V).
Abs max IN, PG, EN also allow -0.3 V to 7.5 V transient pulses (5% duty cycle, <= 200 us, p. 4); continuous 7.0 V rating is recorded. OUT abs max current is internally limited.
PG has a 5 mA abs max sink rating (p. 4), but `max` uses the guaranteed VOL(PG) test current of 1 mA (p. 5) per forms.md.
`short_current` is 1.45 A typ (hard short-circuit foldback current, Sec. 6.3.8.2, p. 18), distinct from ILIM (1.5..1.9 A at 0.9xVOUT, p. 5).
`adjust_current` uses IFB (-100..100 nA, unsigned 100 nA max, p. 5). `ambient` uses Op Temp on p. 29 (-40C..125C) since Tables 5.3/5.5 specify TJ.
`startup_time` depends on external CNR/SS and SS_CTRL (tSS = VREF * CNR/SS / INR/SS, p. 22); Table 7-2 (p. 24) shows 800 us typ / 1.48 us max (likely a unit typo for ms) for a 0.1 uF example.
`input_capacitor` and `output_capacitor` record 10 uF min from Table 5.3 (p. 4); Sec. 7.1.3 advises low-ESR ceramic capacitors (X7R/X5R/C0G) with no numeric ESR limit printed.
`reverse` is `-`: prose does not warn of or claim blocking for VOUT > VIN (OUT abs max is VIN + 0.3 V; block diagram p. 15 shows an NMOS pass-FET with body tied to OUT).
`enable_open` is `-` (datasheet requires tying EN to IN if unused). `lockout_fall` and `shutdown_hysteresis` are not printed as standalone numbers. No standalone `watts` rating at 25 C is printed.
