`SOT-23-6` drawing p13 prints no unit header (mm by context); `lead_length` uses `L1` (`0.30`/`0.45`/`0.60` mm, flat foot in Detail A), not `L` (`0.60 REF`). No land pattern or packing quantity given.
Abs max p6: `OD` is `GND-0.3` to `VCC+0.3` V; `CS` and `OC` are `VCC-24` to `VCC+0.3` V (`absolute` `-` where referenced to `VCC`; `over-supply` `0.3V` from `VCC`; `-24V` lower relative limit has no field); `TD` not listed.
No recommended operating voltage range, `max` output current (`VDH`/`VDL`/`VCH`/`VCL` p7 give no test current), `watts`, `theta-ja`, `junction`, or numeric `esd-hbm` given.
`TD` (p4 "Test pin for reduce delay time", left open in app circuit p5 with internal pull-down to `VSS` feeding `Oscillator Control Circuit`) is marked `input` (no logic levels printed); `OC`/`OD` are `output` per `cell-protector` rule.
`charge_trip`/`charge_delay` are `-`: `VCHA` (`-1.2`/`-0.7`/`-0.2` V, p7) is charger-presence detection to release overdischarge, not charge overcurrent protection.
Contradiction: p7 table gives `empty_delay` (`TOD`) `40`/`100` ms, whereas p8 text says `"default of overdischarge delay time is 10ms"`.
Contradiction: p3 General Description says `±50mV` overcharge accuracy, whereas p3 Features/Ordering, p4, and p7 all give `±25mV` (`4.225`–`4.275` V).
`flat_charging` is `no` per forms.md s1.5 (0 V battery charging is not mentioned anywhere in the datasheet).
p7 names charger detection `VCHA`, while p8/p10/p11 write `VCH` (also used on p7 for OC output high voltage). p5/p8 write `VSS` for pin 6 (`GND`).
`ambient` uses p6 `TOP` (`-40` to `+85` °C, matching p3); p7 header `Ta=25°C` is test temp only. p5 Fig 8 prints garbled `Ω` glyph on `100` and `1k`.
