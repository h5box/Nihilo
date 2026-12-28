# Draft of the second list

500 parts in blocks 26 to 45, for the readers of [the first list](../README.md). Nothing here is handed out yet.

- [list.csv](list.csv): the parts, 25 to a block, in the form of `../list.csv`. A part that a machine of plan/NEXT.md section 6 needs comes before
  one that only rounds off a family; the last blocks can be left out without harm.
- [spare.csv](spare.csv): parts found on the way that are just as well known but weaker in their reason. They have no block; they replace what turns
  out to have no document.
- [forms.md](forms.md): the sections of eight new families, to be put behind the last one of `../forms.md`.

## How the numbers were found

- **Number and sale.** 459 of the 500 parts are in the catalogue of a distributor of 26 December 2026 under exactly this number, nearly all with 20
  pieces or more in stock and a datasheet linked. For Texas Instruments each number was looked up on its product page on 27 December: only those
  that stand as `ACTIVE` are left.
- **Document.** For 50 parts drawn at random the linked file was fetched: 48 are a PDF. The other two are drawings at molex.com that did not come
  through; readers have met this with the first list. The remaining links were not opened.
- **Not in the registry, not in the first list**, not in `elsewhere.csv` as of 27 December, 13:50 UTC: compared by order number and by name.
- **From the pages of the makers** instead, each file opened once:

| maker | where |
|---|---|
| Nanotec | nanotec.com/fileadmin/files/Datenblaetter/BLDC/`DB42/DB42M01.pdf`, and so on by name; `DB59/DB59C/`, else the first four letters |
| Faulhaber | faulhaber.com/fileadmin/Import/Media/`EN_2232_BX4_DFF.pdf`: the number of the list is made of the head of the table and its column |
| ebm-papst | img.ebmpapst.com/products/datasheets/`DC-axial-fan-414F-ENU.pdf` |
| KNF | knf.com/fileadmin/Global_files/Downloads/Product_OEM_Process/Datasheets/`DB_NMP015_EN_04102023.pdf`, `DB_NMS020_EN_12112021.pdf` |
| Molicel | the data sheet on the page of each cell |
| Energizer | data.energizer.com/pdfs/`123.pdf`, `L92GL0725.pdf`, `nh12-850.pdf` |
| Semitec | semitec-global.com/uploads/2022/01/`P18-NT-Thermistor.pdf` |

Did not serve or do not want to be read by programs on that day: noctua.at (429), parker.com, portescap.com, store.tmotor.com, maxell,
littelfuse.com and evisun.com (403), delta-fan.com (robots.txt). pim.murata.com answers 403 for its robots.txt. What of these makers is on the list
has its document at the distributor. No water pump is on the list: no maker's document that names an order number came through.

## From a family to a package

Each new family has a package in the registry that already works, so no family waits for new code in the simulator. The generator in tools/parts
has no writer for them yet; it is written when the first parts are agreed.

| family | made of | precedent | what the package will leave out and say |
|---|---|---|---|
| shunt | a resistor with drift, `watts`, `amps`, `peak-amps` | passive/shunt | inductance, thermal voltage |
| ntc | a resistor that follows the stimulus `temperature` by B or the table | passive/ntc | self-heating |
| varistor | a clamp in both directions, as the writer for `tvs` makes it, and its capacitance | writer `tvs` | direct voltage only; ageing by surges |
| aluminium-capacitor | a capacitor with ESR, polarity, voltage and ripple rating | passive/electrolytic, passive/hybrid | life |
| current-sense-amplifier | the element `sense amplifier` | monitor/ina180, monitor/ina240 | common-mode steps |
| temperature-sensor | a voltage that follows the stimulus `temperature` | writer `hall-linear` | thermal response, if none is printed |
| isolated-converter | a source at the output that loads the input by its efficiency, the grounds parted by 1 Gohm and the printed capacitance | power/b0505s | isolation as a promise: two grounds are not modelled (docs/LIMITS.md) |
| photorelay | a light diode and a switch with resistance and delay | relay/ltv817s | breakdown of the isolation |

## Not on the list, and why

- **Triacs and thyristors, opto-triacs, solid state relays with a triac**: the circuit simulator has no element that stays closed until the current
  ends, and their use is the mains, which docs/LIMITS.md leaves out.
- **Modules from alternating to direct voltage**: mains again (plan/NEXT.md, 6.2). A package could carry a footprint, not a behaviour.
- **IGBT**: no element for them, and no machine of plan/NEXT.md, section 6 needs one.
- **SiC MOSFETs** fit the family `mosfet` as it is, but serve voltages that none of those machines has. Later, without a new form.
- **Motors with a pump head, water**: see above.

## What has to change to hand it out

1. Append the sections of `forms.md`, from `### shunt` on, to `../forms.md`, and the rules above them to its section 1. Append `list.csv` without
   its first line to `../list.csv`.
2. `../README.md`, "Who reads which block": the pairs repeat, so these rows are missing. Its first lines also name how many parts there are.

| block | first | second | block | first | second |
|---|---|---|---|---|---|
| 26 | 1 | 3 | 36 | 1 | 3 |
| 27 | 2 | 4 | 37 | 2 | 4 |
| 28 | 3 | 5 | 38 | 3 | 5 |
| 29 | 4 | 1 | 39 | 4 | 1 |
| 30 | 5 | 2 | 40 | 5 | 2 |
| 31 | 1 | 2 | 41 | 1 | 2 |
| 32 | 3 | 4 | 42 | 3 | 4 |
| 33 | 5 | 1 | 43 | 5 | 1 |
| 34 | 2 | 3 | 44 | 2 | 3 |
| 35 | 4 | 5 | 45 | 4 | 5 |

3. `../facts.py` needs no change to know the families: it reads them from `forms.md`, all limits used here are in volts or in `LIMIT_UNITS`, all
   units are known, and none belongs into `DRAWN`.
4. One repair there is worth it, for the old families as well: `check_row` refuses a `no` without a page ("a number without a page"), while rule 5
   of `forms.md` asks for `no` when the document shows nothing of the thing. A reader then has to invent a page. `no` with `-` as its page should pass.
5. Worth a sentence in `../README.md`: the search page of lcsc.com is empty without JavaScript; the C-number is found with a search engine.

With 1 and 2 done in a copy, `test_facts.py` passes, and `facts.py next` lays out all eight new forms.

## The trial of the forms

One reader without knowledge of the registry filled one form of each new family from its document; all eight passed the check. The places where the
text allowed two answers were then settled in `forms.md`. That second version has not been read against by anybody yet.
