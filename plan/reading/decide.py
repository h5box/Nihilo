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
    # A highest temperature stands under `most`, for rule 4: a number that is a maximum.
    m = re.fullmatch(r'(.*junction_most) (typical|most)', item)
    if m and alone:
        other = at.get((part, file, m[1] + ' ' + ('most' if m[2] == 'typical' else 'typical')))
        if other and {other['A'], other['B']} == {alone, '-'}: decide(r, '-' if m[2] == 'typical' else alone, 'a maximum')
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
}
for key, value in seen.items():
    if key in at: decide(at[key], value, 'looked up')
with open(path, 'w', encoding='utf-8', newline='') as f:
    w = csv.DictWriter(f, rows[0].keys(), lineterminator='\n')
    w.writeheader(); w.writerows(rows)
print(dict(why), 'open', sum(not r['decided'] for r in rows), 'of', len(rows))
