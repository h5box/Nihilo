maker is printed as Maxim Integrated (now Analog Devices) on 19-0344 Rev 11 (10/17); revision is 11 (without "Rev").
Order numbers: p7 lists template MAX809_EUR+T (-40..105C, 3 SOT23, 2.5k reels) and Selector Guide suffixes T=3.08V, S=2.93V, L=4.63V; full numbers printed in Ordering Info are SC70 MAX803 only.
limits.csv max for nRESET uses VOL test current per forms.md §4 (1.2mA for T/S, 3.2mA for L), not AMR 20mA (p2). watts is - because p2 gives 320mW at TA=+70C (derate 4mW/C above +70C), not 25C.
threshold (SOT only, p2): typ at +25C; ends use widest range -40..+125C (T: 2.92..3.23V, S: 2.78..3.08V, L: 4.40..4.86V; -40..+85C rows are T 3.00..3.15, S 2.85..3.00, L 4.50..4.75V).
delay (SOT23, p3): splits -40..+85C (140/240/560ms) and +85..+105C (100/-/840ms); recorded envelope 100/240/840ms over -40..+105C. glitch is VCC to Reset Delay 20us typ (p3; p5 notes 100mV/20us immunity typ for L/M).
output_low (p3, first line per part): T/S max 0.3V at ISINK=1.2mA, VCC=VTH(min); L max 0.4V at ISINK=3.2mA, VCC=VTH(min).
output_high (p3): T/S min 0.8 xVCC at ISOURCE=500uA, VCC>VTH(max) (table misprints MAX803R/S/T/Z too); L is printed as formula VCC - 1.5V at ISOURCE=800uA, recorded as - per rule 1.5.
valid_from: 1.0V (p3 VOL row VCC>1.0V ISINK=50uA max 0.3V; p1 guaranteed valid down to +1V; p5 open circuit below 1V). operating VCC range for EUR (-40..+105C) is 1.2..5.5V (p2).
supply_current (SOT23, p2): T/S (VCC<3.6V) typ 17uA at 3.3V/+25C, max 50uA (-40..+85C) / 100uA (+85..+105C); L (VCC<5.5V) typ 24uA at 5V/+25C, max 60uA (-40..+85C) / 100uA (+85..+105C).
case.csv uses Maxim 21-0051 Rev F (ref from p7: U3+1/U3-1 -> 21-0051), taken from B6 of MAX6520 (19-1130 Rev 1, 7/05); note analog.com is blocked and B6 warns it may not be latest rev. pitch is e=0.950 BSC (e1=1.900 BSC).
