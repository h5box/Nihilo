#!/usr/bin/env python3
"""decide.py DIR FORMS: fills `decided` in DIR/differ.csv where two readers wrote the same number in two ways, or where forms.md itself
settles it. FORMS/01/facts, FORMS/02/facts .. are the readers' forms.
Every rule is one sentence of forms.md. What needs a look at the document stays open."""
import csv, os, re, sys
from collections import Counter
path = sys.argv[1] + '/differ.csv'
READ = sys.argv[2]
rows = list(csv.DictReader(open(path, encoding='utf-8')))
at = {(r['part'], r['file'], r['item']): r for r in rows}
why = Counter()

def decide(r, value, rule):
    if not r['decided']:
        r['decided'] = value
        why[rule] += 1

def agreed(part, number, item):
    """Whether both have the same `most` for this item."""
    path = f'{sys.argv[1]}/agreed/{part}/values.csv'
    lines = list(csv.DictReader(open(path, encoding='utf-8'))) if os.path.exists(path) else []
    name, _, pin = item.partition(' ')
    return any(q['item'] == name and pin in q['condition'].split() and q['most'] not in ('-', '?') and q.get('part', 'all') in ('all', number or 'all') for q in lines)

def sister(part, number):
    """What both say that another order number has of its own."""
    path = f'{sys.argv[1]}/agreed/{part}/source.csv'
    return next((q['differs'] for q in csv.DictReader(open(path, encoding='utf-8')) if q['value'] == number), '') if os.path.exists(path) else ''

def between(part, case, item, text):
    """Whether both have the same ends for this dimension, and the number lies in their middle."""
    path = f'{sys.argv[1]}/agreed/{part}/case.csv'
    mm = lambda cell: float(cell.removesuffix('mm'))
    for q in csv.DictReader(open(path, encoding='utf-8')) if os.path.exists(path) else []:
        if q['item'] == item and q['part'] == (case or 'all') and not {q['least'], q['most']} & {'-', '?'}: return abs(mm(text) - (mm(q['least']) + mm(q['most'])) / 2) < 0.006
    return False

def volts(text):
    return float(re.fullmatch(r'([\d.]+)V', text).group(1))

STEPS = {'p': 1e-12, 'n': 1e-9, 'u': 1e-6, 'm': 1e-3, '': 1, 'k': 1e3, 'M': 1e6, 'G': 1e9}

def choices(text):
    """What a cell of `differs` names, item by item, in one spelling, and as numbers to compare; words behind `;` do not count."""
    said, meant = {}, {}
    for word in text.split(';')[0].split():
        name, _, value = word.partition('=')
        value = {'adj': 'adjustable'}.get(value, value)
        if m := re.fullmatch(r'([\d.]+)%', value) if name == 'tolerance' else None: value = f'-{m[1]}%..{m[1]}%'
        if m := re.fullmatch(r'(-?[\d.]+)\.\.(-?[\d.]+)(\D+)', value): value = f'{m[1]}{m[3]}..{m[2]}{m[3]}'
        ends = [re.fullmatch(r'(-?\d+(?:\.\d+)?)([pnumkMG]?)([A-Za-z%/]*)', end) for end in value.split('..')]
        said[name], meant[name] = value, [(float('%.4g' % (float(m[1]) * STEPS[m[2]])), m[3]) for m in ends] if all(ends) else value
    return said, meant

def tells_apart(part, number, reader, names):
    """Whether these items, with case, range and packing, are enough to choose this number among all that this reader has."""
    lines = [q for q in csv.DictReader(open(f'{READ}/{int(reader):02d}/facts/{part}/source.csv', encoding='utf-8')) if q['item'] == 'number']
    mine = next((q for q in lines if q['value'] == number), None)
    key = lambda q: (q['case'], q['ambient'], q['packing'], [choices(q['differs'])[1].get(name) for name in names])
    return mine is not None and sum(key(q) == key(mine) for q in lines) == 1

def ends_of(meant):
    return [end[0] for end in meant] if isinstance(meant, list) else []

def pin_of(name):
    """A name of an input or output without its spelling: `-IN B` and `IN- B` are one pin, and so are `IN-2` and `IN2-`."""
    plain = re.sub('GROUND', 'GND', re.sub('OUTPUT', 'OUT', re.sub('INPUT', 'IN', re.sub(r'[ _]', '', name.upper()))))
    m = re.fullmatch(r'([+-]?)([1-4]?)(IN|OUT)([+-]?)([A-D1-4]?)([+-]?)', plain)
    return (m[3], m[1] or m[4] or m[6], m[2] or m[5]) if m and sum(map(bool, (m[1], m[4], m[6]))) < 2 and not (m[2] and m[5]) else plain

for r in rows:
    part, file, item, a, b = r['part'], r['file'], r['item'], r['A'], r['B']
    one = {a, b} - {'-'}
    alone = one.pop() if len(one) == 1 and '-' in (a, b) else None
    # These ask yes or no: what the document does not show is `no`.
    if re.search(r'(gate_diode|slope_formula|interlock|boot_diode|manual_reset|feeds_system) typical$', item) and alone == 'no': decide(r, 'no', 'yes or no')
    # The highest current that the table prints for a pin is one number, under `most`.
    m = re.fullmatch(r'(?:(\S+): )?(input_current pin=\S+) (least|typical)', item)
    if m and alone and agreed(part, m[1], m[2]): decide(r, '-', 'the highest one')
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
    if file == 'source.csv' and item.endswith(' differs') and '-' not in (a, b):
        number, readers = item[:-len(' differs')], r['readers'].split()
        (said, meant), (other, theirs) = choices(a), choices(b)
        both = [name for name in meant if name in theirs]
        same = both and all(meant[name] == theirs[name] for name in both)
        # One item with one value may be spelled in two ways: `tolerance=20%` and `tolerance=-20%..20%`, `adj` and `adjustable`.
        if same and len(both) == len(meant) == len(theirs): decide(r, ' '.join(f'{k}={v}' for k, v in said.items()), 'one choice, two spellings')
        # "What one chooses with this number, and nothing that only follows from it": what both name, where that tells it from its sisters.
        elif same and all(tells_apart(part, number, reader, both) for reader in readers): decide(r, ' '.join(f'{name}={said[name]}' for name in both), 'what one chooses')
        # A Zener diode is chosen by the voltage in its name; the other one has written the ends of the same line.
        elif both == ['zener'] and len(meant) == len(theirs) == 1 and sorted(map(len, (meant['zener'], theirs['zener']))) == [1, 2]:
            short, wide = sorted((meant['zener'], theirs['zener']), key=len)
            if ends_of(wide)[0] <= ends_of(short)[0] <= ends_of(wide)[1]: decide(r, 'zener=' + (said if len(meant['zener']) == 1 else other)['zener'], 'the voltage in its name')
    # A revision without the word before it, and the star that Texas Instruments prints for the first one.
    if item == 'revision value':
        one, other = (re.sub(r'(?i)^(revision|rev|version|ver|v)[. ]*(?=[0-9A-Z*])', '', cell) if len(cell) > 1 else cell for cell in (a, b))
        if one == other: decide(r, one, 'a revision without its word')
        elif {one, other} == {'*', '-'}: decide(r, '*', 'the star of the first revision')
    # The number of a document with the letter of its revision behind it, as Texas Instruments prints it, and without.
    if item == 'document value' and '-' not in (a, b) and (rev := at.get((part, file, 'revision value'))) is None:
        short, long = sorted((a, b), key=len)
        if long.startswith(short) and re.fullmatch(r'[ -]?[A-Z0-9]', long[len(short):]): decide(r, long, 'with the letter of its revision')
    # A table that has inches beside millimetres.
    m, q = (re.fullmatch(r'([\d.]+)(mil|mm)', cell) for cell in (a, b))
    if file == 'case.csv' and m and q and m[2] != q[2]:
        mil, mm = (float(m[1]), float(q[1])) if m[2] == 'mil' else (float(q[1]), float(m[1]))
        if abs(mil * 0.0254 - mm) < 0.013: decide(r, a if m[2] == 'mm' else b, 'inches beside millimetres')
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

# A bar over a name is an `n` before it, and a sign is written as it is printed. Two names of one pin mean the same in every line that has them.
def name_of(a, b):
    """The name that counts and the other one, if the two differ in nothing else."""
    for keep, drop in ((a, b), (b, a)):
        if keep == 'n' + drop or keep[-1:] in ('+', '-') and drop == keep[:-1] + {'+': 'P', '-': 'N'}[keep[-1]]: return keep, drop
    # `IN+`, as forms.md writes it, before `+IN`; the short word before the long one.
    if a != b and pin_of(a) == pin_of(b): return sorted((a, b), key=lambda name: (name[0] in '+-', len(name), name))
names = {(r['part'], *found) for r in rows if r['file'] == 'pins.csv' and r['item'].endswith(' name') and len(r['A']) > 1 < len(r['B']) and (found := name_of(r['A'], r['B']))}
for r in rows:
    part, file, item, a, b = r['part'], r['file'], r['item'], r['A'], r['B']
    for keep, drop in ((k, d) for p, k, d in names if p == part):
        if file == 'pins.csv' and item.endswith(' name') and {a, b} == {keep, drop}: decide(r, keep, 'one pin, two names')
        spelled = re.sub(rf'(?<![\w+-]){re.escape(keep)}(?![\w+-])', drop, item)
        q = at.get((part, file, spelled)) if spelled != item else None
        if q and '-' in (a, b) and (a, b) == (q['B'], q['A']):
            decide(r, a if b == '-' else b, 'one pin, two names')
            decide(q, '-', 'one pin, two names')
    # What hangs on another pin has one end, `high`.
    if re.search(r'(^|: )over-supply .* low$', item) and file == 'limits.csv': decide(r, '-', 'over-supply has one end')
    # `VS - 0.3 V` to `VB + 0.3 V`: one has read the lower end, the other the upper one, and the upper one is asked for.
    m = re.fullmatch(r'((?:\S+: )?)over-supply (\S+) high', item)
    if file == 'limits.csv' and m and '-' in (a, b) and (low := at.get((part, file, item[:-4] + 'low'))) and (low['A'] == '-') != (a == '-'):
        decide(r, a if b == '-' else b, 'the upper end')
        if q := at.get((part, 'values.csv', f'{m[1]}counts_from pin={m[2]} typical')): decide(q, q['A'] if b == '-' else q['B'], 'the upper end')
    # The two directions of a clamp stand in one line of its table.
    m = re.fullmatch(r'(SMAJ[\d.]+)CA differs', item)
    if m and (longer := max(a, b, key=len)) == 'direction=both ' + sister(part, m[1] + 'A'): decide(r, longer, 'one line for both directions')
    # What stands above the table counts for its lines: one has seen it there.
    if file == 'values.csv' and re.search(r' (vin|vcc|iout|temperature)$', item) and '-' in (a, b) and a != b and not r['said_A' if a == '-' else 'said_B']: decide(r, a if b == '-' else b, 'said above the table')
    m = re.fullmatch(r'(.*(?:on_ohms|current|delay)) vin=(\S+\.\.\S+) (least|typical|most)', item)
    if m:
        lines = [q for q in rows if q['part'] == part and q['file'] == file and q['item'].startswith(m[1] + ' vin=') and q['item'].endswith(' ' + m[3])]
        q = at.get((part, file, f'{m[1]} vin=- {m[3]}'))
        if q and len(lines) == 2 and '-' in (a, b) and (a, b) == (q['B'], q['A']):
            decide(r, a if b == '-' else b, 'said above the table')
            decide(q, '-', 'said above the table')
    # How far below the full voltage it charges again is an amount.
    m = re.fullmatch(r'(.*again_threshold) (least|typical|most)', item)
    if m:
        q = at.get((part, file, f"{m[1]} {dict(least='most', most='least').get(m[2], m[2])}"))
        if q and '-' + a == q['B']: decide(r, a, 'an amount')
        if q and '-' + b == q['A']: decide(r, b, 'an amount')
    # A dimension with its tolerance behind it has all three numbers.
    m = re.fullmatch(r'(?:(\S+): )?(\w+) typical', item)
    if file == 'case.csv' and m and '-' in (a, b) and between(part, m[1], m[2], a if b == '-' else b): decide(r, a if b == '-' else b, 'the middle of a tolerance')
    # The metal pad below the case is `EP`, whatever number the document gives it.
    m = re.fullmatch(r'(.*pad )\d+ name', item)
    if file == 'pins.csv' and m and {a, b} == {'EP', '-'} and (q := at.get((part, file, m[1] + 'EP kind'))) and (n := at.get((part, file, item[:-4] + 'kind'))):
        decide(r, '-', 'the pad below'); decide(n, '-', 'the pad below'); decide(q, q['A'] if q['B'] == '-' else q['B'], 'the pad below')
    # One line for a pin, and both have the same level: whether its range of supply is named or not makes no difference.
    m = re.fullmatch(r'(.*input_(?:high|low|rise|fall) pin=\S+) vcc=(\S+) (least|typical|most)', item)
    if m and m[2] != '-':
        lines = [q for q in rows if q['part'] == part and q['file'] == file and (n := re.fullmatch(r'(.*input_\w+ pin=\S+) vcc=(\S+) (\w+)', q['item'])) and n[1] == m[1] and n[3] == m[3]]
        q = at.get((part, file, f'{m[1]} vcc=- {m[3]}'))
        if q and len(lines) == 2 and '-' in (a, b) and (a, b) == (q['B'], q['A']):
            decide(q, a if b == '-' else b, 'the level is the same')
            decide(r, '-', 'the level is the same')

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
    # The tables of recommended conditions name these pins: UCC27282 page 4, UCC27517 and UCC27524 (case DSD) page 5, DRV8212 page 5, DRV8231, DRV8251A and DRV8874 page 4.
    **{(f'{family}/{p}', 'limits.csv', f'{who}operating {pin} {end}'): v for family, p, who, pins, low, high in (
        ('gate-driver', 'UCC27282', '', 'HI LI LO', '0V', None), ('gate-driver', 'UCC27282', 'UCC27282DRCR: ', 'EN', '0V', None), ('gate-driver', 'UCC27517', '', 'IN+ IN- INN', '0V', '18V'),
        ('gate-driver', 'UCC27524', '', 'INA INB', '0V', '18V'), ('gate-driver', 'UCC27524', '', 'ENA ENB', '-2V', '18V'), ('h-bridge', 'DRV8212', '', 'IN2/EN IN1/PH MODE', '0V', '5.5V'),
        ('h-bridge', 'DRV8231', '', 'IN1 IN2', '0V', '5.5V'), ('h-bridge', 'DRV8231', '', 'VREF', '0V', '5V'), ('h-bridge', 'DRV8251A', '', 'IN1 IN2', '0V', '5.5V'), ('h-bridge', 'DRV8251A', '', 'VREF', '0V', '3.6V'),
        ('h-bridge', 'DRV8874', '', 'EN/IN1 PH/IN2 nSLEEP IMODE PMODE nFAULT', '0V', '5.5V'), ('h-bridge', 'DRV8874', '', 'VREF', '0V', '3.6V')) for pin in pins.split() for end, v in (('low', low), ('high', high)) if v},
    ('gate-driver/UCC27282', 'limits.csv', 'esd-hbm high'): '500V',             # page 4, note 3: HS, HB and HO
    # Page 5: thresholds and the resistor to ground, the same for both inputs.
    **{('gate-driver/UCC27282', 'values.csv', f'UCC27282DRCR: {k} pin={pin}{at} {end}'): v for pin in ('HI', 'LI') for k, at, line in (('input_rise', ' vcc=12V', '1.9V 2.1V 2.4V'), ('input_fall', ' vcc=12V', '0.9V 1.1V 1.3V'),
       ('input_ohms', '', '100kohm 250kohm 350kohm'), ('input_pull', '', '- down -')) for end, v in zip(('least', 'typical', 'most'), line.split())},
    ('gate-driver/UCC27524', 'limits.csv', 'ambient high'): '150C',             # page 6, the head of the characteristics
    ('h-bridge/DRV8212', 'values.csv', 'both_ohms typical'): '280mohm',         # page 1 and the table of the family
    ('h-bridge/DRV8212', 'values.csv', 'input_ohms pin=MODE typical'): '130kohm',    # page 6, while it works; 1 Mohm asleep
    ('h-bridge/DRV8251A', 'limits.csv', 'ambient high'): '125C',                # page 4
    ('h-bridge/DRV8838', 'values.csv', 'shutdown_release most'): '150C',        # page 16
    # Two drawings of the case, pages 22 and 24: the first counts.
    **{('h-bridge/DRV8871', 'case.csv', k): v for k, v in (('below_across least', '1.65mm'), ('below_across most', '2.40mm'), ('below_along least', '2.65mm'), ('below_along most', '3.10mm'),
       ('land_centres typical', '5.75mm'), ('land_length typical', '2.2mm'), ('land_width typical', '0.5mm'))},
    ('h-bridge/DRV8874', 'limits.csv', 'absolute PGND low'): '-0.3V',           # page 4, between the two grounds
    ('h-bridge/DRV8874', 'limits.csv', 'absolute PGND high'): '0.3V',
    ('h-bridge/DRV8874', 'values.csv', 'sleep_current most'): '5uA',            # page 5, over the whole range; 1 uA at 24 V and 25 C
    # Page 5: the low level hangs on the supply; IMODE is low at level 1 and high at level 4.
    **{('h-bridge/DRV8874', 'values.csv', f'input_low pin={pin} vcc={v} most'): n for pin in ('EN/IN1', 'PH/IN2', 'nSLEEP') for v, n in (('..5V', '0.7V'), ('5V..', '0.8V'), ('-', '-'))},
    ('h-bridge/DRV8874', 'values.csv', 'input_high pin=IMODE vcc=- least'): '2.5V',
    ('h-bridge/DRV8874', 'values.csv', 'input_low pin=IMODE vcc=- most'): '0.45V',
    ('h-bridge/DRV8874', 'values.csv', 'input_ohms pin=PMODE typical'): '44kohm',
    ('h-bridge/DRV8874', 'values.csv', 'input_ohms pin=IMODE typical'): '136kohm',
    ('can/TCAN334', 'values.csv', 'data_rate typical'): '-',                    # page 1, "1 Mbps operation": what it is made for
    ('can/TCAN334', 'values.csv', 'data_rate most'): '1Mbit/s',
    ('can/TCAN334', 'values.csv', 'input_high pin=TXD vcc=- least'): '2V',      # page 8, the first lines on TXD; page 4 for the resistor
    ('can/TCAN334', 'values.csv', 'input_low pin=TXD vcc=- most'): '0.8V',
    ('can/TCAN334', 'values.csv', 'input_pull pin=TXD typical'): 'up',
    ('can/TCAN334', 'values.csv', 'input_current pin=TXD most'): '4uA',
    ('supervisor/TLV809E', 'values.csv', 'junction_most most'): '125C',         # page 6: as high as the ambient, says note 3
    ('supervisor/TPS3808', 'source.csv', 'TPS3808G33DBVR differs'): 'threshold=3.07V',    # the hysteresis only follows from it
    ('supervisor/TPS3808', 'limits.csv', 'junction high'): '150C',              # page 5, "operating junction"
    ('supervisor/TPS3840', 'source.csv', 'TPS3840PL30DBVR differs'): 'output=push-pull',
    ('supervisor/TPS3840', 'pins.csv', 'TPS3840PL30DBVR: pad 1 kind'): 'output',
    ('supervisor/TPS3840', 'limits.csv', 'operating nMR low'): '0V',            # page 5
    ('supervisor/TPS3840', 'limits.csv', 'operating MR low'): '-',
    ('supervisor/TPS3890', 'source.csv', 'TPS389001DSER differs'): 'threshold=1.15V',
    ('supervisor/TPS3890', 'values.csv', 'output_low vcc'): '1.5V..',           # page 5, "VDD >= 1.5 V"
    # The input has two ranges, what it bears and where it charges: the second one is asked for. TS is no enable pin, although it stops the charger at ground.
    ('charger/BQ21040', 'limits.csv', 'operating VIN low'): '4.45V',            # page 4
    ('charger/BQ21040', 'limits.csv', 'operating VIN high'): '6.45V',
    ('charger/BQ21040', 'values.csv', 'standby_current most'): '-',             # 6 uA flow out of the cell, 125 uA with TS at ground
    **{('charger/BQ21040', 'values.csv', f'enable_{k}'): '-' for k in ('rise least', 'rise typical', 'rise most', 'active typical', 'current least', 'current typical', 'current most')},
    ('charger/BQ21040', 'values.csv', 'charge_current rset=675ohm typical'): '800mA',    # page 3
    ('charger/BQ21040', 'values.csv', 'charge_current rset=10.8kohm typical'): '50mA',
    **{('charger/BQ21040', 'values.csv', f'{k}_capacitor {end}'): v for k in ('input', 'output') for end, v in (('least', '1uF'), ('most', '10uF'))},    # page 3
    ('charger/BQ24072', 'limits.csv', 'operating IN high'): '6.4V',             # page 10
    ('charger/BQ24072', 'values.csv', 'input_capacitor least'): '1uF',          # page 8
    ('charger/BQ24072', 'values.csv', 'input_capacitor most'): '10uF',
    ('charger/BQ24072', 'values.csv', 'output_capacitor least'): '4.7uF',
    ('charger/BQ24072', 'values.csv', 'output_capacitor most'): '47uF',
    ('charger/BQ24072', 'values.csv', 'enable_current most'): '10uA',           # page 14, the higher of the two lines
    # Without leads that stand out `span` is the case itself.
    **{('charger/BQ24072', 'case.csv', f'{k} {end}'): v for k in ('span', 'span_along') for end, v in (('least', '2.9mm'), ('most', '3.1mm'))},
    ('charger/BQ25185', 'case.csv', 'span least'): '2.1mm',
    ('charger/BQ25185', 'case.csv', 'span most'): '2.3mm',
    ('tvs/TPD4E05U06', 'case.csv', 'span least'): '0.9mm',
    ('tvs/TPD4E05U06', 'case.csv', 'span most'): '1.1mm',
    ('tvs/TPD1E10B06', 'case.csv', 'span least'): '0.9mm',
    ('tvs/TPD1E10B06', 'case.csv', 'span most'): '1.1mm',
    # A chip with two pads has its longer side across, and no row in which a pitch could be counted.
    **{('tvs/TPD1E10B06', 'case.csv', k): v for k, v in (('pitch typical', '-'), ('land_pitch typical', '-'), ('body_across least', '0.9mm'), ('body_across most', '1.1mm'), ('body_along least', '0.5mm'), ('body_along most', '0.7mm'))},
    ('tvs/PRTR5V0U2X', 'case.csv', 'pitch typical'): '1.7mm',                   # the smaller of the two steps of a SOT-143
    **{('tvs/SMAJ', 'case.csv', k): v for k, v in (('body_across least', '3.990mm'), ('body_across most', '4.600mm'), ('body_along least', '2.400mm'), ('body_along most', '2.790mm'))},    # a lead at either end
    ('tvs/SMAJ', 'source.csv', 'revision value'): '-',                          # a date
    ('tvs/SMAJ', 'values.csv', 'pulse_power typical'): '-',                     # what it bears is a maximum
    ('tvs/SMAJ', 'values.csv', 'pulse_power most'): '400W',
    # Page 5 names IN and SYS, which are no outputs in the sense of `max`; the low level of STAT is promised at 5 mA, page 8.
    ('charger/BQ25185', 'limits.csv', 'max IN high'): '-',
    ('charger/BQ25185', 'limits.csv', 'max SYS high'): '-',
    ('charger/BQ25185', 'limits.csv', 'max STAT1 high'): '5mA',
    ('charger/BQ25185', 'limits.csv', 'max STAT2 high'): '5mA',
    ('charger/BQ25185', 'limits.csv', 'operating BAT low'): '2.2V',
    ('charger/BQ25185', 'limits.csv', 'operating BAT high'): '4.6V',
    ('charger/BQ25185', 'values.csv', 'input_capacitor least'): '1uF',          # page 21
    ('charger/BQ25185', 'values.csv', 'output_capacitor least'): '1uF',
    ('charger/BQ25185', 'values.csv', 'output_capacitor most'): '100uF',
    ('step-down/TPS54340B', 'limits.csv', 'operating VIN low'): '4.5V',         # page 5
    ('step-down/TPS54340B', 'values.csv', 'softstart_time typical'): '2.1ms',   # page 6, the first line, at 500 kHz
    ('step-down/TPS54340B', 'values.csv', 'control typical'): 'peak-current',   # page 11
    ('step-down/TPS54340B', 'values.csv', 'shutdown_release typical'): '164C',  # page 18, in the text
    ('step-down/TPS54340B', 'values.csv', 'duty_most typical'): '100%',         # page 12, in the text; a least one is not printed
    ('step-down/TPS54340B', 'values.csv', 'duty_most least'): '-',
    ('gate-driver/UCC27517', 'values.csv', 'control typical'): 'one',           # page 1: a single output
    ('tvs/SMAJ', 'source.csv', 'SMAJ12CA differs'): 'direction=both',           # its sister SMAJ12A is the first of the list
    # As printed, with the sign: -1.5 mV/V and -2.7 mV/V.
    **{(f'reference/{p}', 'values.csv', f'line_regulation {k}'): v for p, typical in (('TLV431', '-1.5mV/V'), ('ATL431', '-0.4mV/V')) for k, v in (('least', '-2.7mV/V'), ('typical', typical), ('most', '-'))},
    # A version with a fixed voltage has neither a reference to feed back nor a range.
    **{('step-up/TPS61099', 'values.csv', f'TPS610995DRVR: {k}'): '-' for k in ('feedback_voltage least', 'feedback_voltage typical', 'feedback_voltage most', 'output_range least', 'output_range most')},
    ('load-switch/TPS2553', 'values.csv', 'input_capacitor typical'): '0.1uF',  # page 5
    ('load-switch/TPS2553', 'values.csv', 'limit_set rset=- least'): '50mA',    # page 7, the pin at the input
    ('load-switch/TPS2553', 'values.csv', 'limit_set rset=- typical'): '75mA',
    ('load-switch/TPS2553', 'values.csv', 'limit_set rset=- most'): '100mA',
    # One chooses the inductance; the rest follows.
    **{('inductor/MWSA0603S', 'source.csv', f'MWSA0603S-{n} differs'): f'inductance={v}' for n, v in (('R24MTY02', '0.24uH'), ('1R5MTB01', '1.5uH'), ('330MTB01', '33uH'))},
    **{('inductor/SRN4018', 'source.csv', f'SRN4018-{n} differs'): f'inductance={v}' for n, v in (('R82Y', '0.82uH'), ('1R0Y', '1.0uH'), ('1R2Y', '1.2uH'), ('1R5Y', '1.5uH'))},
}
for key, value in seen.items():
    if key in at: decide(at[key], value, 'looked up')
with open(path, 'w', encoding='utf-8', newline='') as f:
    w = csv.DictWriter(f, rows[0].keys(), lineterminator='\n')
    w.writeheader(); w.writerows(rows)
print(dict(why), 'open', sum(not r['decided'] for r in rows), 'of', len(rows))
