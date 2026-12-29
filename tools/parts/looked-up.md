# Items that only looked-up.csv has

`plan/reading/forms.md` says what readers fill in, and it stays as it is: a line that is added there later opens every table of its
family again, and what two readers agreed on falls out of `agreed/`. What a package needs beyond its form is looked up in the
document and goes into `looked-up.csv` with its page. These are the items, and the wider meaning that some of the form have here.

| family | item | unit | at | which number |
|---|---|---|---|---|
| bipolar | inner_ohms | ohm | | Darlington: resistor between base and emitter of the first transistor; `shunt_ohms` is that of the second |
| level-shifter | pass_ohms | ohm | ven; vi io | on-resistance of the transistor between the sides, a line for each voltage of its gate |
| level-shifter | threshold | V | | how far that gate lies above the lower reference, if the text says so |
| switch | closes | text | | two poles: the pairs of the first, then those of the second, `1-2/2-3/4-5/5-6`; a limit switch: first the pair that is joined at rest |
| switch, `case.csv` | lever_along | mm | | thickness of the lever of a slide switch along its way |
| switch, `case.csv` | lever_across | mm | | the same across its way |
| switch, `case.csv` | bush | mm | | outer diameter of the bush of an encoder |
| switch, `case.csv` | height | mm | | a limit switch: of its lever at rest; an encoder: of its body without the bush |
| h-bridge | limit_constant | V | | the voltage at a shunt, if nothing outside sets the limit |
| efuse | slope_constant | A | | slope of the output times the capacitance at the slope pin, where the document has no current of that pin |
| efuse | retry_time | s | | 0 for one that waits for nothing but its chip to cool |
| rs232 | pump_volts | V | | what the pump makes at V+ |
| rs232 | delay_receive | s | | from the line to the output of a receiver |
| rs232 | driver_slew | V/s | | only if a typical one is printed |
| lin | start_mode | word: sleep standby | | what it does with a supply before anybody wakes it |
| lin | normal_delay | s | | from the enable to normal mode, until characters pass |
| lin | sleep_delay | s | | from the enable to sleep |
| lin | wake_dominant | s | | how long the wire has to be low to wake it |
| optocoupler | saturation_high | V | ic | push-pull outputs: what the output stays below its supply while it gives this current; gate drivers: with a small and with a large one |
| optocoupler | lockout_rise | V | | gate drivers: supply at which it begins to work |
| optocoupler | lockout_fall | V | | gate drivers: supply at which it ends to |
| optocoupler | lit | word: low high | | logic outputs: the output while there is light |
| optocoupler | enable_low | V | | logic outputs with a pin `VE`: `most` for low |
| optocoupler | enable_high | V | | the same: `least` for high |
| optocoupler | enable_current | A | | the same: the current out of that pin at 0.5 V |
| digital-isolator | output_low_loaded | V | isink | signals only: what the output keeps with the highest current printed |
| digital-isolator | output_high_loaded | V | isource | signals only: what it lacks from its supply then |
| digital-isolator | output_low_2 | V | isink | two-wire only: side 2, while `output_low` is that of side 1 |
| digital-isolator | delay_rise_12, delay_fall_12 | s | vcc | two-wire only: both edges from side 1 to side 2, at the highest supply printed |
| digital-isolator | delay_rise_21, delay_fall_21 | s | vcc | two-wire only: the same from side 2 to side 1 |
| digital-isolator | lockout_rise_1, lockout_rise_2 | V | | voltage from which on a side works |
| fan | speed_least | rpm | | with PWM: the speed at no duty |
| fan | tach_current | A | | highest current that TACH takes |
| fan | tach_low | V | | the voltage that it keeps then |
| fan | tach_volts | V | | the highest that it bears |
| fan | input_high, input_low | V | pin=PWM | |
