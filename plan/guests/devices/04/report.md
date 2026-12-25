# solesense 0.1.0

4-corner 500 Hz sole force and CoP board, 24 V (31 V brake) hot-plug daisy-chained CAN

## Promises

The real firmware ran on the simulated device, with the fine tolerances.

| scenario | expected | seen |
|---|---|---|
| steady_weigh_and_cop | `expect volts VBUS 22V..26V from 25ms` | 23.99V..24V |
| steady_weigh_and_cop | `expect volts V5 4.85V..5.15V from 25ms` | 4.987V..5.007V |
| steady_weigh_and_cop | `expect volts V3V3 3.2V..3.4V from 25ms` | 3.3V..3.301V |
| steady_weigh_and_cop | `expect volts V2V5 2.45V..2.55V from 25ms` | 2.501V |
| steady_weigh_and_cop | `expect volts led_ok 2.8V..3.4V from 25ms` | 3.232V..3.233V |
| steady_weigh_and_cop | `expect volts led_err -0.1V..0.2V from 25ms` | 0V |
| steady_weigh_and_cop | `expect host "300#" from 25ms` | at 26.979ms |
| steady_weigh_and_cop | `expect host never "300#FF7F" from 25ms` | not received |
| steady_weigh_and_cop | `expect host never "300#0000" from 25ms` | not received |
| weigh_and_cop | `expect volts VBUS 22V..26V from 25ms` | 23.99V..24V |
| weigh_and_cop | `expect volts V5 4.85V..5.15V from 25ms` | 4.984V..5.011V |
| weigh_and_cop | `expect volts V3V3 3.2V..3.4V from 25ms` | 3.3V..3.301V |
| weigh_and_cop | `expect volts V2V5 2.45V..2.55V from 25ms` | 2.501V |
| weigh_and_cop | `expect volts led_ok 2.8V..3.4V from 25ms to 47ms` | 3.231V..3.233V |
| weigh_and_cop | `expect volts led_err -0.1V..0.2V from 25ms to 47ms` | 0V |
| weigh_and_cop | `expect host "300#EC0A440041004000" by 22ms` | at 19.01ms |
| weigh_and_cop | `expect host "300#EC0A44004100400A" from 37ms to 43ms` | at 38.967ms |
| weigh_and_cop | `expect host "303#" from 32ms to 40ms` | at 33.085ms |
| weigh_and_cop | `expect host "300#FF7FFF7FFF7F82" from 48ms to 53ms` | at 48.907ms |
| weigh_and_cop | `expect host never "300#EC0A" from 49ms` | not received |
| weigh_and_cop | `expect host never "0040" from 49ms` | not received |
| weigh_and_cop | `expect volts led_err 2.8V..3.4V from 54ms` | 3.231V..3.233V |
| tare_and_thermal | `expect host "300#0000FF7FFF7F20" from 45ms to 78ms` | at 65.973ms |
| tare_and_thermal | `expect host "300#EB0A0000000060" from 140ms to 175ms` | at 141.999ms |
| tare_and_thermal | `expect host "300#F00A0000010060" from 250ms to 315ms` | at 250.317ms |
| thermal_comp_worst_case | `expect host "300#EA0A0000000060" from 200ms to 258ms` | at 200.377ms |
| brake_spike_31v | `expect volts VBUS 21.5V..33.5V from 25ms` | 23.39V..30.4V |
| brake_spike_31v | `expect volts V5 4.85V..5.15V from 25ms` | 4.985V..5.012V |
| brake_spike_31v | `expect volts V3V3 3.2V..3.4V from 25ms` | 3.3V..3.301V |
| brake_spike_31v | `expect volts V2V5 2.45V..2.55V from 25ms` | 2.501V |
| brake_spike_31v | `expect host "300#" from 35ms to 50ms` | at 36.971ms |
| brake_spike_31v | `expect host "0A0000000040" from 35ms to 50ms` | at 36.971ms |
| brake_spike_31v | `expect host never "300#FF7F" from 25ms` | not received |
| overvoltage_42v | `expect volts V_FUSED -1V..45V` | 0V..42.01V |
| overvoltage_42v | `expect volts VBUS -0.1V..4.2V from 40ms to 54ms` | 3.512V..3.64V |
| overvoltage_42v | `expect volts V5 -0.1V..0.8V from 40ms to 54ms` | 469.9mV..495.3mV |
| overvoltage_42v | `expect volts V3V3 -0.1V..1.6V from 40ms to 54ms` | 1.385V..1.398V |
| overvoltage_42v | `expect host never "300#" from 38ms to 55ms` | not received |
| overvoltage_42v | `expect volts V3V3 3.2V..3.4V from 90ms` | 3.3V..3.301V |
| overvoltage_42v | `expect host "300#EC0A0000000040" from 90ms` | at 90.383ms |
| hot_plug_live | `expect volts V_FUSED -1V..45V` | 0V..31.23V |
| hot_plug_live | `expect host "300#EC0A0000000040" from 25ms to 44ms` | at 25.987ms |
| hot_plug_live | `expect host "300#EC0A0000000040" from 80ms to 99ms` | at 80.985ms |
| reversed_polarity | `expect volts V_FUSED -42V..42V` | -31.24V..29.9V |
| reversed_polarity | `expect volts VBUS -0.3V..0.3V to 35ms` | -1.4016356128235496e-47V..0V |
| reversed_polarity | `expect volts V3V3 3.2V..3.4V from 60ms` | 3.3V..3.301V |
| reversed_polarity | `expect host "300#0000FF7FFF7F00" from 60ms` | at 60.93ms |
| break_exc_plus | `expect host "300#EC0A0000000040" by 28ms` | at 19.003ms |
| break_exc_plus | `expect host "300#FF7FFF7FFF7F84" from 30ms to 36ms` | at 30.9ms |
| break_exc_plus | `expect host never "000040" from 31ms` | not received |
| break_exc_minus | `expect host "300#EC0A0000000040" by 28ms` | at 19.003ms |
| break_exc_minus | `expect host "300#FF7FFF7FFF7F88" from 30ms to 36ms` | at 30.9ms |
| break_exc_minus | `expect host never "000040" from 31ms` | not received |
| break_sig_minus | `expect host "300#EC0A0000000040" by 28ms` | at 19.003ms |
| break_sig_minus | `expect host "300#FF7FFF7FFF7F81" from 30ms to 36ms` | at 30.901ms |
| break_sig_minus | `expect host never "000040" from 31ms` | not received |
| unplug_and_exc_short | `expect volts V2V5 2.45V..2.55V from 25ms` | 2.499V..2.501V |
| unplug_and_exc_short | `expect host "300#EC0A0000000040" by 27ms` | at 19.003ms |
| unplug_and_exc_short | `expect host "300#FF7FFF7FFF7F81" from 28ms to 34ms` | at 28.901ms |
| unplug_and_exc_short | `expect host never "000040" from 29ms to 40ms` | not received |
| unplug_and_exc_short | `expect host "300#EC0A0000000040" from 42ms to 55ms` | at 42.961ms |
| unplug_and_exc_short | `expect host "300#FF7FFF7FFF7F82" from 56ms to 62ms` | at 57ms |
| unplug_and_exc_short | `expect host never "000040" from 57ms` | not received |
| passthrough_right_foot | `expect host "310#EC0A44009EFF40" from 25ms` | at 26.982ms |
| passthrough_right_foot | `expect host never "300#" from 20ms` | not received |
| impact_strike_28kg | `expect host "300#D8150000000040" from 28ms to 36ms` | at 30.966ms |

Supply current: 10A on average in the hungriest scenario, 17.6A at most, over 1us, at 3.49us of `brake_spike_31v`. Such a peak when a supply comes on charges the capacitors. The inductance of a real cable is not counted and keeps it lower.
Firmware: 15540 of 131072 bytes flash, 4336 of 32768 bytes RAM.

What parts, and the world around the device, remarked, and in which scenarios:

- mcu: PA1 has 1.82 V, but its converter reads 1.76 V at most (tare_and_thermal)
- mcu: PA1 has 1.77 V, but its converter reads 1.72 V at most (overvoltage_42v)
- mcu: PA1 has 1.94 V, but its converter reads 1.89 V at most (hot_plug_live)

## Attacks

The attacks were judged by scenario `steady_weigh_and_cop`, 0.045 s long, unless a finding names another; and some once more in `brake_spike_31v`, while downstream takes 230W; and some once more in `reversed_polarity`, while efuse takes 500mW; but by `impact_strike_28kg`, which looks at what they do: `stimulus term_sw.bounce at 0s` and 1 more; but by `overvoltage_42v`, which looks at what they do: `stimulus temp.deviation at -1` and 2 more; but by `passthrough_right_foot`, which looks at what they do: `operator id_sw bounces for 100ms` and 2 more; but by `thermal_comp_worst_case`, which looks at what they do: `stimulus cell_fl.zero_drift at -1` and 14 more; but by `unplug_and_exc_short`, which looks at what they do: `stimulus temp.slowness at 1` and 1 more.

| kind | attacks | worst result | tolerated |
|---|---|---|---|
| bus | 36 | unharmed | recovered |
| clock | 1 | unharmed | unharmed |
| esd | 120 | unharmed | recovered |
| miswire | 220 | recovered | recovered |
| operator | 20 | recovered | recovered |
| power-loss | 44 | recovered | recovered |
| second-blow | 8 | unharmed | recovered |
| stimulus | 149 | recovered | recovered |
| supply | 25 | recovered | recovered |
| temperature | 6 | unharmed | recovered |
| tolerance | 40 | unharmed | unharmed |

## Board

92 x 48 x 1.6 mm, 4 layers of copper, 35 um outside and 15.2 um inside, built as JLC04161H-7628, 164 parts, 355 vias. Our own check found no error against the rules that the package's KiCad project states, letters included; KiCad itself was not asked.

What nets ask of their copper:

- VBAT_BUS: 11A ask for 8.21 mm of copper 35 um thick outside, which gets 10 K warmer than the board (IPC-2221), and for 14 vias of 840mA each wherever all of it changes the layer
- V_FUSED: 40mA ask for 0.00 mm of copper 35 um thick outside, which gets 10 K warmer than the board (IPC-2221), and for 1 vias of 840mA each wherever all of it changes the layer
- VBUS: 40mA ask for 0.00 mm of copper 35 um thick outside, which gets 10 K warmer than the board (IPC-2221), and for 1 vias of 840mA each wherever all of it changes the layer
- V5: 150mA ask for 0.02 mm of copper 35 um thick outside, which gets 10 K warmer than the board (IPC-2221), and for 1 vias of 840mA each wherever all of it changes the layer
- V3V3: 50mA ask for 0.00 mm of copper 35 um thick outside, which gets 10 K warmer than the board (IPC-2221), and for 1 vias of 840mA each wherever all of it changes the layer
- V2V5: 60mA ask for 0.01 mm of copper 35 um thick outside, which gets 10 K warmer than the board (IPC-2221), and for 1 vias of 840mA each wherever all of it changes the layer

## Heat

Steady state with 55 C around the device: 55 C air inside, 71 C at the hottest spot of the board.

Currents make 222mW of heat in the copper of the board.

| part | heat | board below | chip | limit |
|---|---|---|---|---|
| ldo25 | 87.7mW | 70 C | 80 C | 125 C |
| adc | 173mW | 68 C | 76 C | 150 C |
| ldo33 | 46.3mW | 66 C | 73 C | 125 C |
| efuse | 56.3mW | 71 C | 71 C | 150 C |
| r_uv1 | 9.6mW | 67 C | 68 C | 155 C |
| mcu | 82.5mW | 65 C | 68 C | 105 C |
| r_ov1 | 6.22mW | 67 C | 67 C | 155 C |
| buck | 68.5mW | 67 C | 67 C | 150 C |

## Supplies

| net | current | lost in copper | at | densest |
|---|---|---|---|---|
| VBAT_BUS | 10A | 10.9mV | j_out.PLUS | 1.5A per mm |
| V_FUSED | 27.1mA | 566uV | efuse.IN | 69.8mA per mm |
| VBUS | 24.9mA | 278uV | buck.VIN | 76.2mA per mm |
| V5 | 95.1mA | 2.86mV | ldo25.IN | 195mA per mm |
| V3V3 | 27.1mA | 240uV | mcu.VDD_24 | 48.7mA per mm |
| V2V5 | 35.6mA | 1.04mV | ch1.r_upn.A | 85.3mA per mm |
| GND | 10A | 10.5mV | j_out.MINUS | 2.91A per mm |

## Signals

| net | rise | fall | allowed | margin high | margin low |
|---|---|---|---|---|---|
| efuse.UVLO | 4.14us | 8.73ms | - | 2.92V | 25.9mV |
| efuse.OVP | 0s | 0s | - | 152mV | 1.12V |
| exc_gate | 1.36ms | 1.08ms | - | 2.5V | 166mV |
| ADC_CS | 2.66ns | 2.78ns | - | 658mV | 595mV |
| ADC_DIN | 1ns | 1ns | - | 659mV | 660mV |
| ADC_SCLK | 1ns | 1ns | - | 659mV | 660mV |
| I2C_SDA | 63.7ns | 1.87ns | 300ns | 938mV | 899mV |
| I2C_SCL | 63.7ns | 1ns | 300ns | 989mV | 955mV |

## Emissions

An estimate from loops and edges, not a measurement.

| net | frequency | at 3 m | limit |
|---|---|---|---|
| I2C_SCL | 124MHz | 9 dBuV/m | 40 dBuV/m |
| I2C_SDA | 124MHz | 8 dBuV/m | 40 dBuV/m |
| ADC_SCLK | 124MHz | 7 dBuV/m | 40 dBuV/m |
| ADC_DIN | 124MHz | 2 dBuV/m | 40 dBuV/m |
| ADC_DRDY | 110MHz | -5 dBuV/m | 40 dBuV/m |
| ADC_DOUT | 110MHz | -5 dBuV/m | 40 dBuV/m |
| BUS_RX | 124MHz | -11 dBuV/m | 40 dBuV/m |
| ADC_CS | 54.5MHz | -14 dBuV/m | 40 dBuV/m |

## Cost

Per device, 10 pieces, prices of 2024-03 or later.

| item | USD | how it came about |
|---|---|---|
| parts | 16.88 | electronics/purchase.csv |
| bare boards | 1.03 | 10 boards of 92 x 48 mm with 4 layers: 10.27, an estimate from the factory's price for 100 boards of 100 x 100 mm in 2024-03, for other numbers and sizes in proportion to boards with two layers; prices of 2024-03 |
| set-up and stencil | 0.97 | Economic service (parts on one side, all of them allowed there, on a board it takes), 8.18 + 1.53; prices of 2026-12-23 |
| feeders | 4.60 | 15 of 48 part numbers are not Basic, 3.07 each: C98192, C13832, C19077590, C48467, C3029379, C167883, C28186, C90665, C132227, C544399, C165132, C404027, C529355, C28927, C2682775; prices of 2026-12-23 |
| surface joints | 0.73 | 459 joints on 10 boards at 0.0016; prices of 2026-12-23 |
| joints by hand | 0.65 | 18 joints on 10 boards at 0.0164, and 3.58 once: J5, J6, SW1, SW2; prices of 2026-12-23 |
| placement check | 0.04 | option Confirm Parts Placement, once; prices of 2026-12-23 |
| parts that are there already | 0.00 | not in the sum, worth 56.00 USD a device: U4, U5, U6, U7 |
| **total** | **24.92** | without shipping, customs and taxes |

## Production test

Not worked out yet, and what it finds is not counted yet: this was written as soon as the board had passed everything. `nihilo fab` adds the test when it is run to its end.

## Assumed about the parts of this device

What no document says, and what their models leave out. The simulation is no better than this.

| parts | assumed |
|---|---|
| mcu (STM32G4, STM32G031) | time from the end of a reset to the first instruction, time for VOSF beside the boost and for a change of the system clock, factors that the ADC's calibration finds and its error without them, on the STM32G4 the output resistance of the DAC, on the STM32G031 the clocks from a new choice of channels to CCRDY; an edge at a pin reaches the converter's trigger only if its line of EXTI lets it through |
| temp (TMP112, TMP102) | the voltages from which on they work are estimates; writing the configuration while a conversion runs lets that one finish. Left out: the SMBus alert response, the timeout of a held bus, and the warming by its own current |
| can (CAN transceivers) | where the datasheet has only limits, a delay or a current is their middle. Left out: the current of dominant bits of frames, so on a busy bus a transceiver takes some 5 mA here and up to 60 to 80 mA in truth: give its supply room for that; waking up by the bus, slower edges by a resistor at RS |
| adc (ADS1256) | a result is the voltage at the end of the conversion, without the filter and without noise. RDATAC works with wires that firmware moves, not through an `spi` port. Left out: the current into the inputs without the buffer, 150 kohm by the gain; the reset by a pattern at SCLK; whether a crystal is there |
| id_sw, term_sw (TS-1088, MSK12C02, SK12D07) | as the TS-1187A; the MSK12C02 joins nothing for 5 ms while it moves, the SK12D07 all three contacts, both estimates of the time. More than 20 mA between the outer contacts then are a fault |
| buck (LM2596, XL1509, MP1584, TPS5430, TPS54331, TPS54360B, TPS54560B, LMR14050, LMR16030) | in `sim` without `--exact` the current of the diode on the board flows in the chip, through a diode whose curve is an estimate: rating and heat of the real one are checked in `--exact` alone. The smallest pulse of the LM2596, the TPS5430 and the XL1509, the 50 kHz of the LM2596 in a short circuit and where the XL1509 begins with its 50 kHz are estimates |
| ldo33 (Linear regulators of `power/`) | no thermal shutdown, no noise, no drift with the temperature; the current through GND is that without a load. The limit of the 78L05 (above 10 V across it), the L78M05 (above 10 V) and the LM317 (above 15 V) really falls and here does not, so a short circuit at a high input looks better supplied than it is. AMS1117 and LM317 need a least load and may ring with ceramic capacitors: neither is simulated. Where the limit of the ME6211 begins (600 mA) and the dropout of the LM317 are estimates |
| efuse (TPS25940, TPS259474, TPS26600, SY6280, TPS22918, LM5069) | capacitances of their pins and the gain of the limit of the LM5069. Left out: the shutdown by heat, which ends a lasting short circuit in the real ones, the simulation says that the chip becomes too hot; that the limit of the TPS25940 falls above 10 W and its delays at EN and OVP are shorter; that the discharge of the TPS22918 is weaker at 1.8 V; 11 and 55 us at UVLO and OVLO of the LM5069 |

## Remarks

- S026: bridges went by the mean of their pulses; every pulse of `passthrough_right_foot` from 3.3ms for 6ms gives 2.207V at V2V5 where the mean gives 2.214V (0.3 % of the nominal voltage, no other supply differs more), a swing of 670.2uV there, not 666uV, and 10.03A from the supply, not 10.02A; the heat of `d_buck` is 25.52mW, not 296uW, that of no other part differs more
- S026: bridges went by the mean of their pulses; every pulse of `passthrough_right_foot` from 0s for 6ms gives 836.3mV at V2V5 where the mean gives 839.3mV (0.1 % of the nominal voltage, no other supply differs more), a swing of 2.499V there, not 2.499V, and 10.03A from the supply, not 10.02A; the heat of `d_buck` is 17.15mW, not 131.1uW, that of no other part differs more
- F029: with all that `amps` says, copper of VBAT_BUS carries 820.7mA per mm of width at (31.0, 38.4) on the component side and gets 11 K warmer than the board
- P007: temp gets 6.0 K warmer than the room while the device works hardest, and reads as much too high
- P011: V_FUSED and efuse.UVLO have up to 61 V between them and come within 0.20 mm at 17.5 mm 24.2 mm on the component side: it takes 0.3 mm
- Q003: no scenario says what the firmware sends to a terminal: the test sees of the firmware only what a person sees
- R012: without what `reversed_polarity` does to the supply it does not hold what it promises: expect volts VBUS -0.3V..0.3V to 35ms (seen: -1.4428648528465826e-50V..24V)
- R006: esd +4kV on ch0.j.P1 at rest: m_pull.G left the guaranteed level once without switching: another chip of the same type may switch there (also `esd +4kV on ch0.j.P1 while the bus is busy`, `esd +8kV on ch0.j.P1 at rest` and 37 more)
- R009: contacts that were not struck: ch0.j.P4, ch1.j.P4, ch2.j.P4, ch3.j.P4, j_in.MINUS, j_out.MINUS (on ground); ch0.j.TAB1, ch0.j.TAB2, ch1.j.TAB1, ch1.j.TAB2, ch2.j.TAB1, ch2.j.TAB2, ch3.j.TAB1, ch3.j.TAB2 (not connected)
- R006: esd -4kV on ch0.j.P1 at rest: ch0.m_pass.G left the guaranteed level once without switching: another chip of the same type may switch there (also `esd -4kV on ch0.j.P1 while the bus is busy`, `esd -4kV on ch1.j.P1 at rest` and 5 more)
- R006: esd -4kV on ch0.j.P1 at rest: ch1.m_pass.G left the guaranteed level once without switching: another chip of the same type may switch there (also `esd -4kV on ch0.j.P1 while the bus is busy`, `esd -4kV on ch1.j.P1 at rest` and 5 more)
- R006: esd -4kV on ch0.j.P1 at rest: ch2.m_pass.G left the guaranteed level once without switching: another chip of the same type may switch there (also `esd -4kV on ch0.j.P1 while the bus is busy`, `esd -4kV on ch1.j.P1 at rest` and 5 more)
- R006: esd -4kV on ch0.j.P1 at rest: ch3.m_pass.G left the guaranteed level once without switching: another chip of the same type may switch there (also `esd -4kV on ch0.j.P1 while the bus is busy`, `esd -4kV on ch1.j.P1 at rest` and 5 more)
- R010: miswire ch0.j.P1 to VBAT_BUS (24V) for 1s: adc: the inputs are at 5.612 V and 5.612 V, with the buffer they may be 0.0 V to 2.96 V (also `miswire ch0.j.P1 to VBAT_BUS (24V) for good`, `miswire ch0.j.P2 to VBAT_BUS (24V) for 1s` and 53 more)
- R010: miswire ch0.j.P1 to VBAT_BUS (24V) for 1s: cell_fl: 23.16 V excitation on DYMH-103 exceeds 10 V limit (also `miswire ch0.j.P1 to VBAT_BUS (24V) for good`, `miswire ch0.j.P1 to VBAT_BUS (24V) without supply` and 6 more)
- R010: miswire ch0.j.P1 to V5 (5V) for 1s: adc: the reference has 2.79 V, 0.5 V to 2.6 V are allowed (also `miswire ch0.j.P1 to V5 (5V) for good`, `miswire ch0.j.P2 to VBAT_BUS (24V) for 1s` and 21 more)
- R010: miswire ch1.j.P1 to VBAT_BUS (24V) for 1s: cell_fr: 23.16 V excitation on DYMH-103 exceeds 10 V limit (also `miswire ch1.j.P1 to VBAT_BUS (24V) for good`, `miswire ch1.j.P1 to VBAT_BUS (24V) without supply` and 6 more)
- R010: miswire ch2.j.P1 to VBAT_BUS (24V) for 1s: cell_rl: 23.16 V excitation on DYMH-103 exceeds 10 V limit (also `miswire ch2.j.P1 to VBAT_BUS (24V) for good`, `miswire ch2.j.P1 to VBAT_BUS (24V) without supply` and 6 more)
- R010: miswire ch3.j.P1 to VBAT_BUS (24V) for 1s: cell_rr: 23.16 V excitation on DYMH-103 exceeds 10 V limit (also `miswire ch3.j.P1 to VBAT_BUS (24V) for good`, `miswire ch3.j.P1 to VBAT_BUS (24V) without supply` and 6 more)
- R006: bus I2C_SDA low for 1s while efuse takes 500mW: ldo25.EN left the guaranteed level 3 times without switching: another chip of the same type may switch there (also `bus I2C_SCL low for 1s while efuse takes 500mW`, `operator id_sw pressed for good while efuse takes 500mW` and 2 more)
- R024: while nobody could speak on i2c for a second in `brake_spike_31v`, downstream went on with 230W, and (plug) went on with 1W
- R012: without what `overvoltage_42v` does to the supply it does not hold what it promises: expect volts VBUS -0.1V..4.2V from 40ms to 54ms (seen: 23.99V..24V), expect volts V5 -0.1V..0.8V from 40ms to 54ms (seen: 4.986V..5.01V), expect volts V3V3 -0.1V..1.6V from 40ms to 54ms (seen: 3.3V..3.301V), expect host never "300#" from 38ms to 55ms (seen: at 38.952ms)
- R022: turned from end to end, and no promise of any scenario finds anything else: cell_fl.creep, cell_fl.gain_drift, cell_fr.creep, cell_fr.gain_drift, cell_rl.creep, cell_rl.gain_drift, cell_rr.creep, cell_rr.gain_drift, id_sw.bounce
- R023: no scenario goes there, so nobody looked at what the device measures and tells: cell_fl.load below 0 and above 7k, cell_fl.temperature below 15C and above 55C, cell_fl.gain_error below 0 and above 0, cell_fl.zero below 0 and above 800m, cell_fl.bend below 0 and above 0, cell_fl.zero_drift below 0, cell_fr.load below 0 and above 7k, cell_fr.temperature below 15C and above 55C, cell_fr.gain_error below 0 and above 0, cell_fr.zero below -600m and above 0, cell_fr.bend below 0 and above 0, cell_fr.zero_drift below -200m, cell_rl.load below 0 and above 7k, cell_rl.temperature below 15C and above 55C, cell_rl.gain_error below 0 and above 0, cell_rl.zero below 0 and above 500m, cell_rl.bend below 0 and above 0, cell_rl.zero_drift below 0, cell_rr.load below 0 and above 7k, cell_rr.temperature below 15C and above 55C, cell_rr.gain_error below 0 and above 0, cell_rr.zero below -900m and above 0, cell_rr.bend below 0 and above 0, cell_rr.zero_drift below -200m, temp.temperature below 15C and above 55C, temp.deviation below 0 and above 0, temp.slowness above 0, term_sw.bounce below 10ms and above 10ms
