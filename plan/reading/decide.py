#!/usr/bin/env python3
"""decide.py DIR: fills `decided` in DIR/differ.csv where two readers wrote the same number in two ways, or where forms.md itself settles it.
Every rule is one sentence of forms.md. What needs a look at the document stays open."""
import csv, re, sys
from collections import Counter
path = sys.argv[1] + '/differ.csv'
rows = list(csv.DictReader(open(path, encoding='utf-8')))
at = {(r['part'], r['file'], r['item']): r for r in rows}
why = Counter()

def decide(r, value, rule):
    if not r['decided']:
        r['decided'] = value
        why[rule] += 1

def volts(text):
    return float(re.fullmatch(r'([\d.]+)V', text).group(1))

for r in rows:
    part, file, item, a, b = r['part'], r['file'], r['item'], r['A'], r['B']
    one = {a, b} - {'-'}
    alone = one.pop() if len(one) == 1 and '-' in (a, b) else None
    # `gate_diode`, `slope_formula` ask yes or no: what the document does not show is `no`.
    if re.search(r'(gate_diode|slope_formula) typical$', item) and alone == 'no': decide(r, 'no', 'yes or no')
    # A number that its reader has looked up twice, where the other has nothing and has not looked again.
    wrote, left = ('said_A', 'said_B') if b == '-' else ('said_B', 'said_A')
    if alone and r[wrote] in ('confirmed', 'corrected') and not r[left]: decide(r, alone, 'looked at twice')
    # A highest temperature stands under `most`, for rule 4: a number that is a maximum.
    m = re.fullmatch(r'(.*junction_most) (typical|most)', item)
    if m and alone:
        other = at.get((part, file, m[1] + ' ' + ('most' if m[2] == 'typical' else 'typical')))
        if other and {other['A'], other['B']} == {alone, '-'}: decide(r, '-' if m[2] == 'typical' else alone, 'a maximum')
    # No capacitor at the pin for the slope, or no such pin, is `ct=0F`.
    if item == 'rise_time ct' and alone == '0F': decide(r, '0F', 'no capacitor for the slope')
    # What hangs on another pin stands under `over-supply`; the line `absolute` beside it is empty then.
    if re.fullmatch(r'absolute (BOOT|BST|CB|CBOOT) low', item) and alone == '-0.3V': decide(r, '-', 'hangs on another pin')
    # What an order number has of its own: one reader has filled in the column.
    if file == 'source.csv' and item.endswith(' differs') and alone: decide(r, alone, 'what is its own')
    # Rule 8: `1.8 V +- 0.15 V` is `1.65V..1.95V`.
    m = re.fullmatch(r'(delay\w*) vcc=([\d.]+V)(?:\.\.([\d.]+V))? (\w+)', item)
    if m and alone:
        same = [q for q in rows if q['part'] == part and q['file'] == file and q is not r and (n := re.fullmatch(r'(delay\w*) vcc=([\d.]+V)(?:\.\.([\d.]+V))? (\w+)', q['item']))
                and n[1] == m[1] and n[4] == m[4] and bool(n[3]) != bool(m[3]) and alone in (q['A'], q['B'])
                and (lambda wide, middle: volts(wide[2]) < volts(middle[2]) < volts(wide[3]))(*((n, m) if n[3] else (m, n)))]
        if len(same) == 1: decide(r, alone if m[3] else '-', 'a range')
    # The legs of a metal shell are `SHELL` at pads `M1`, `M2`, .., whatever the document calls them.
    m = re.fullmatch(r'pad ([SM])(\d) (\w+)', item)
    if m and alone:
        q = at.get((part, file, f"pad {'M' if m[1] == 'S' else 'S'}{m[2]} {m[3]}"))
        if q and {q['A'], q['B']} == {alone, '-'}: decide(r, alone if m[1] == 'M' else '-', 'legs of a shell')
    # Order numbers that differ only in packing or range get a line: one reader has overlooked it.
    m = re.fullmatch(r'(\S+) (value|ambient|packing)', item)
    if file == 'source.csv' and m and m[1] == at.get((part, file, m[1] + ' value'), {}).get('B' if a == '-' else 'A') and alone: decide(r, alone, 'an order number more')
    # A revision is a letter or a number; a date stands under `date`.
    if item == 'revision value' and re.search(r'\d-[A-Z][a-z]{2}-\d{4}', a + b) and alone: decide(r, '-', 'a date is no revision')
    if item == 'revision value' and re.sub(r'^Rev\.? *', '', a) == re.sub(r'^Rev\.? *', '', b): decide(r, re.sub(r'^Rev\.? *', '', a), 'Rev.')

# Looked up by the coordinator, 26 December 2026.
seen = {
    ('step-down/TLV62568', 'values.csv', 'inductor vout'): '1.8V..',            # "1.8 V <= VOUT" is the line that holds 3.3 V
    ('step-down/TLV62568', 'values.csv', 'output_capacitor vout'): '1.8V..',
    ('linear-regulator/TLV702', 'values.csv', 'shutdown_current typical'): '400nA',  # page 5, the first line, at 25 C
    ('step-down/TPS560430', 'values.csv', 'input_capacitor typical'): '2.2uF',  # page 19: one of 2.2 uF is used
    ('step-down/TPS62825', 'values.csv', 'output_capacitor typical'): '22uF',
    ('step-up/TPS61170', 'values.csv', 'limit_kind typical'): 'peak',
    ('tvs/USBLC6-2', 'limits.csv', 'peak-amps high'): '5A',                      # page 2, the larger of the two currents of the table
    ('step-down/TPS54302', 'values.csv', 'input_capacitor typical'): '10uF',     # page 15
    ('logic/SN74LVC2G14', 'limits.csv', 'absolute 1Y high'): '6.5V',            # as at its sisters: any output without supply
    ('logic/SN74LVC2G14', 'limits.csv', 'absolute 2Y high'): '6.5V',
    # The table for -40 to 125 C, page 7; the other reader took the one that ends at 85 C.
    **{('logic/SN74LVC2G14', 'values.csv', f'delay vcc={v} most'): n for v, n in (('1.65V..1.95V', '10.5ns'), ('2.3V..2.7V', '6.5ns'), ('3V..3.6V', '6ns'),
       ('4.5V..5.5V', '4.7ns'), ('1.8V', '-'), ('2.5V', '-'), ('3.3V', '-'), ('5V', '-'))},
    ('step-down/LM5163', 'values.csv', 'frequency typical'): '300kHz',          # page 17, the maker's example with 100 kohm: its tables have no line
    ('step-down/LM5164', 'values.csv', 'frequency typical'): '300kHz',
    # Page 19, "2.2 uF or higher"; the first two tables; page 14, in the text.
    **{(f'step-down/{p}', 'values.csv', k): n for p in ('LM5163', 'LM5164') for k, n in (('input_capacitor least', '2.2uF'), ('boot_capacitor least', '1.5nF'),
       ('boot_capacitor most', '2.5nF'), ('shutdown_release typical', '165C'))},
    # Page 4. More than 4.8 V only where the output already has 0.7 V when it starts; 30 uF for the whole current.
    ('step-up/TPS61022', 'limits.csv', 'operating VIN high'): '4.8V',
    ('step-up/TPS61022', 'limits.csv', 'operating VOUT low'): '2.2V',
    ('step-up/TPS61022', 'limits.csv', 'operating VOUT high'): '5.5V',
    ('step-up/TPS61022', 'values.csv', 'inductor least'): '0.33uH',
    ('step-up/TPS61022', 'values.csv', 'inductor most'): '2.9uH',
    ('step-up/TPS61022', 'values.csv', 'output_capacitor least'): '30uF',
    ('step-up/TPS61070', 'values.csv', 'inductor least'): '2.2uH',              # page 13, in the text
    ('step-up/TPS61070', 'values.csv', 'inductor most'): '10uH',
    ('step-down/LMR16020', 'values.csv', 'frequency least'): '1758kHz',         # page 7, with 11.5 kohm
    ('step-down/LMR16020', 'values.csv', 'frequency typical'): '1912kHz',
    ('step-down/LMR16020', 'values.csv', 'frequency most'): '2066kHz',
    ('step-down/LMR16020', 'values.csv', 'on_time_least typical'): '90ns',
    ('step-down/LMR16020', 'values.csv', 'lockout_fall typical'): '3.715V',     # page 13, in the text
    ('step-down/LMR16020', 'values.csv', 'shutdown_release typical'): '158C',   # page 17
    ('step-down/LMR16020', 'limits.csv', 'max PGOOD high'): '-',                # 1 mA is a condition of a test
    ('step-down/LMR33640', 'values.csv', 'LMR33640ADDAR: output_capacitor least'): '66uF',    # table 9-2, page 19
    ('step-down/LMR33640', 'values.csv', 'LMR33640ADDAR: output_capacitor typical'): '88uF',
    ('step-down/LMR33640', 'values.csv', 'LMR33640DDDAR: output_capacitor least'): '44uF',
    ('step-down/LMR33640', 'values.csv', 'lockout_rise typical'): '3.7V',       # page 15, of its inner supply
    ('step-down/LMR33640', 'values.csv', 'lockout_fall typical'): '3V',
    ('step-down/LMR33640', 'limits.csv', 'max PG high'): '5mA',                 # page 11, in the text
    ('step-down/LMR33640', 'limits.csv', 'absolute PGND low'): '-0.3V',
    ('step-down/LMR33640', 'limits.csv', 'absolute PGND high'): '0.3V',
    # Two drawings of the case, pages 38 and 41: the first counts.
    **{('step-down/LMR33640', 'case.csv', f'below_{k}'): n for k, n in (('across least', '2.0mm'), ('across most', '2.6mm'), ('along least', '2.5mm'), ('along most', '3.1mm'))},
    ('step-down/LMR36520', 'values.csv', 'output_capacitor least'): '66uF',     # page 18
    **{('step-down/LMR36520', 'values.csv', f'lockout_{k}'): n for k, n in (('rise least', '3.6V'), ('rise typical', '3.8V'), ('rise most', '4.0V'),
       ('fall least', '3.1V'), ('fall typical', '3.3V'), ('fall most', '3.5V'))},                                                                  # page 6
    ('step-down/LMR36520', 'limits.csv', 'max PG high'): '4mA',                 # page 10, in the text
    ('step-down/LMR38010', 'values.csv', 'output_capacitor least'): '44uF',     # page 19
    ('step-down/LMR38010', 'values.csv', 'lockout_fall most'): '3.8V',          # page 5, "once operating"
    ('step-down/LMR38010', 'limits.csv', 'max PG high'): '5mA',                 # page 12, in the text
    ('load-switch/TPS22917', 'values.csv', 'input_capacitor typical'): '1uF',   # page 19
    ('load-switch/TPS22917', 'values.csv', 'leakage most'): '-',                # 1 uA flows backwards, from output to input
    **{('load-switch/TPS22917', 'values.csv', f'{k} vin'): '1V..5.5V' for k in ('quiescent_current', 'shutdown_current', 'off_delay')},  # heads of the tables
    ('load-switch/TPS22917', 'limits.csv', 'operating ON low'): '0V',           # page 5: from the lowest low to the highest high level
    ('load-switch/TPS22917', 'limits.csv', 'operating ON high'): '5.5V',
    ('load-switch/TPS22919', 'limits.csv', 'operating ON low'): '0V',
    ('load-switch/TPS22919', 'limits.csv', 'operating ON high'): '5.5V',
    ('load-switch/TPS22919', 'limits.csv', 'junction low'): '-40C',             # page 1
    ('load-switch/TPS22919', 'limits.csv', 'junction high'): '125C',
    ('load-switch/TPS22919', 'values.csv', 'input_capacitor typical'): '1uF',   # page 17
    ('load-switch/TPS22919', 'values.csv', 'shutdown_hysteresis typical'): '35C',    # page 13
    ('load-switch/TPS22919', 'values.csv', 'reverse typical'): '-',             # the document does not speak of it
    # Two sheets of one maker, of 2016 and newer: the older one, which the shop shows beside the number, allows more.
    ('mosfet/2N7002', 'source.csv', 'revision value'): 'J',
    ('mosfet/2N7002', 'values.csv', 'on_ohms vgs=10V most'): '5ohm',
    ('mosfet/2N7002', 'values.csv', 'on_ohms vgs=5V most'): '7ohm',
    ('reference/REF34', 'values.csv', 'line_regulation vin'): 'vout+50mV..12V',
    ('reference/REF35', 'values.csv', 'line_regulation vin'): 'vout+vdo..6V',
    **{('reference/REF35', 'values.csv', f'counts_from pin={k} typical'): 'VIN' for k in ('EN', 'VREF')},    # as `pins.csv` names it
}
for key, value in seen.items():
    if key in at: decide(at[key], value, 'looked up')
with open(path, 'w', encoding='utf-8', newline='') as f:
    w = csv.DictWriter(f, rows[0].keys(), lineterminator='\n')
    w.writeheader(); w.writerows(rows)
print(dict(why), 'open', sum(not r['decided'] for r in rows), 'of', len(rows))
