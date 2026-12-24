# Component library: sources, method, first parts

State of 2026-12-24, 10:20 UTC. Everything marked "measured" was run in this session; the scripts are in `scripts/`, the data in `db/` and `lists/`. The licence readings are an engineer's, not a lawyer's.

## Decisions

1. Draw every footprint ourselves, from the package drawing in the datasheet and the IPC-7351 formula. Ship no footprint from KiCad, EasyEDA, SnapMagic or Ultra Librarian.
2. Use KiCad's libraries as the second source of a check, outside the repository. Only the result of the comparison goes into the repository.
3. Take numbers, prices, stock and class from the community copies of JLCPCB's part list. Ship only the rows that are used.
4. Build families: 28 shared C models and 105 catalog entries made of circuit elements, instead of one model per part.
5. Before the packages with models can start, the compiler needs SPI, CAN, five new circuit elements, a `quad` footprint word, catalog columns for ratings and pins, and tests that lie beside their package.
6. A pin-out counts as checked when two readers who do not see each other's result agree, and KiCad's symbol agrees where there is one.

## Sources

| source | what it is, measured | licence and terms | use |
|---|---|---|---|
| [CDFER jlcpcb-parts-database](https://github.com/CDFER/jlcpcb-parts-database) | CSV of 1586 parts (352 Basic, 1234 Preferred), 1.3 MB, rebuilt 2026-12-24. Its prices and stock were fetched between 2026-09-21 and 2026-11-20. The SQLite file of the same project did not answer within 30 s | [MIT](https://github.com/CDFER/jlcpcb-parts-database/blob/main/LICENSE) for the code, silent about the data | yes, for the class |
| [Bouni kicad-jlcpcb-tools](https://bouni.github.io/kicad-jlcpcb-tools/) | SQLite with full-text index, 7,188,120 parts, of 2026-12-21, 891 MB in 12 pieces, 5.4 GB unpacked. It calls Preferred parts Extended | [MIT](https://github.com/Bouni/kicad-jlcpcb-tools/blob/main/LICENSE) for the code | yes, for price and stock |
| [yaqwsx jlcparts](https://github.com/yaqwsx/jlcparts) | the origin of both, updated 2026-12-22 through JLCPCB's own interface | [MIT](https://github.com/yaqwsx/jlcparts/blob/master/LICENSE) for the code, silent about the data | through the two above |
| [jlcsearch](https://jlcsearch.tscircuit.com) | open search interface, answered in 0.5 s, calls itself unofficial | [MIT](https://github.com/tscircuit/jlcsearch/blob/main/LICENSE) for the code | for single questions |
| LCSC product pages | each page carries maker, part number, package, price and stock as JSON-LD | [robots.txt](https://www.lcsc.com/robots.txt) excludes only cart, checkout, order and account pages. No clause about automated reading was found, the terms page is built by script and could not be read in full | one page at a time, to check a number |
| jlcpcb.com | | [robots.txt](https://jlcpcb.com/robots.txt) excludes `/api`; there is an [official interface on application](https://jlcpcb.com/help/article/jlcpcb-online-api-available-now) | do not scrape; apply for the interface |
| EasyEDA footprints and symbols | | [Terms](https://easyeda.com/legal): no robot, scraper or script may "access, scrape, download, copy, index or mirror any Content", no derivative works. [robots.txt](https://easyeda.com/robots.txt) excludes Claude's agents by name | no, also not through easyeda2kicad |
| [KiCad footprints](https://gitlab.com/kicad/libraries/kicad-footprints) and [symbols](https://gitlab.com/kicad/libraries/kicad-symbols) | 15,476 footprints, 22,829 symbols | [CC-BY-SA 4.0 with an exception](https://www.kicad.org/libraries/license/): designs are free, but a collection that is passed on, "including in modified form", keeps the licence and the attribution | as second source. A converter that a user runs for a design of their own is fine. Converted footprints in our registry would put those files under CC-BY-SA |
| [KiCad footprint generator](https://gitlab.com/kicad/libraries/kicad-footprint-generator) | 4.3 MB of package dimensions | GPL-3.0-or-later (README) | read it, copy nothing from it |
| IPC-7351 | the standard is sold; its formula and its goals for toe, heel and side are quoted in public | numbers and formulas are facts | yes, from our own code |
| [SnapMagic (SnapEDA)](https://support.snapmagic.com/en/articles/2957814-what-is-the-license-for-symbols-and-footprints) | | CC-BY-SA 4.0 with a design exception, and "you cannot use the SnapMagic website for the purpose of sharing the content on the Internet or within an EDA tool" | no |
| Ultra Librarian | | terms could not be read | no, until read |
| SPICE models and datasheets of TI | | [notice in every datasheet](https://www.ti.com/lit/ds/symlink/sn74lv1t34.pdf): use only for an application with TI's products, "other reproduction and display of these resources is prohibited" | read values from the datasheet and fit our own model; ship no text, drawing or model |
| rotation table of [JLC-Plugin-for-KiCad](https://github.com/bennymeg/JLC-Plugin-for-KiCad/blob/master/plugins/transformations.csv) | 50 rules from package name to angle | Apache-2.0 | first guess for `cpl`, never as `seen` |

The repository has no licence of its own yet. Without one nobody may reuse the packages. That is for the owner to decide, before parts of others come in.

## What others do

- [tscircuit footprinter](https://github.com/tscircuit/footprinter) (MIT): 107 footprint functions called by a text such as `soic8_w3.9mm_p1.27mm`, and 94 tests that lay the result over KiCad's footprint. Copy both ideas: one line per footprint, and the comparison as a test.
- [atopile packages](https://github.com/atopile/packages): 157 packages. Each part file records its origin, its date and a checksum, and loses the mark `is_auto_generated` when a person changes it. Copy that. Do not copy their part files: they say `source="easyeda:C80862"`, 1393 files mention EasyEDA, and the licence on top is MIT.
- [JITX](https://docs.jitx.com/reference/utilities/land-patterns.html): land patterns as functions of the package dimensions, parts as functions of a query. The same direction as ours.
- [SKiDL](https://github.com/devbisme/skidl): takes symbols and footprints from the KiCad libraries installed on the machine. No library of its own to copy.
- KiCad: size through volunteers and a style checker. Worth copying: every footprint names the drawing that it was made from.

## What was measured

**Our own formula against KiCad's footprints.** `scripts/ipc.py`, about 20 lines, IPC-7351 nominal density, fabrication tolerance 0.1 mm, placement tolerance 0.05 mm. Differences in mm:

| package | centre of the pad | length | width |
|---|---|---|---|
| SOIC-8, SOIC-16 | 0.000 | 0.000 | 0.000 |
| LQFP-64 | 0.000 | 0.000 | 0.000 |
| TSSOP-20 | 0.013 | 0.025 | 0.000 |
| QFN-24 4x4 | 0.012 | 0.025 | 0.000 |
| LQFP-48 | 0.013 | 0.075 | 0.000 |
| SOT-23-5 | 0.013 | 0.075 | 0.000 |

**Seven footprints that we ship against KiCad's.** The pad numbers agree in all seven. The largest difference is 0.26 mm in position and 0.68 mm in size, both at the AO3400A, whose pads follow another drawing. So a check on equal dimensions would cry wolf; pad numbers and overlap are the right measure.

**Six pin-outs that we ship against KiCad's symbols** (AP2112K, AO3400A, AO3401A, SHT40, SN74LV1T34, WS2812B): all the same.

**60 numbers drawn at random from the list against LCSC's own pages:** 57 the same part, none another part, 3 without a page there (JLCPCB carries some parts that the shop does not).

**404 part numbers written down from memory:** 25 had no stock, 12 fewer than 200 pieces, 4 were not found, 1 was only found as something else. In about 20 cases the best-stocked hit came from another maker than the original.

**KiCad has a symbol for about 240 of 403 parts** (by the beginning of the name, not looked at one by one).

## What goes wrong, and what catches it

| mistake | example | check |
|---|---|---|
| drawing seen from below taken as from above | [LIS3DH, library footprints that disagree about the corner of pin 1](https://community.st.com/mems-sensors-48/lis3dh-footprint-discrepancy-161827) | second blind reading; KiCad's symbol; the record names the page and the view |
| same package, other pin-out | SOT-23 transistors, SOT-23-5 regulators | the pin-out belongs to the part, never to the package |
| package name of the supplier is wrong or vague | TPS54560BDDAR stands as `SO-8`, TPS54360BDDAR as `SOIC-8-EP`; both are the DDA package with a thermal pad | body, pitch and span from the datasheet; number of pads from the pin table |
| two widths under one name | W25Q128JVSIQ is `SOIC-8-208mil`, the EEPROMs are 150 mil | span is a required field |
| a copy with the original's number | `ICM-42688-P(TOKMAS)` C54308212, `FT232RL-REEL-S` of JSMSEMI C49018905 | maker and number compared with LCSC's page |
| numbers that nobody can order | C9900... numbers had no stock; one names "sent in by the customer" as its maker | refuse them; stock above 0 |
| rotation on the assembly line | we have 270 degrees (seen) for one SOT-23-5 and 180 degrees (alike) for another | nothing automatic. One board with all parts, looked at once in JLCPCB's preview by a person |
| a shared model hides what one part does differently | reset values, interrupt pins | each row brings its own test vector from its datasheet |
| foreign files in a public repository | see above | the check refuses files with a KiCad or EasyEDA generator mark |

## What the compiler lacks today

- Interfaces are `i2c uart in out pwm adc swio usb` (`crates/nihilo-ir/src/part.rs:205`): no SPI, CAN, I2S, step/direction.
- Circuit elements are `resistor capacitor inductor diode nmos pmos ldo switch supply load` (`crates/nihilo-lang/src/partdef.rs:1022`): no bipolar transistor, op-amp, switching converter, battery or motor.
- Models can be an I2C target and drive digital pins (`crates/nihilo-native/rt/nh_model.h`). An analog output is possible only by tuning a `supply` element from a timer.
- Footprint words are `pad hole dual body courtyard silk pin1 edge keepout` (`partdef.rs:1217`): no four-sided package, no thermal pad with windows in the paste and vias, no footprint shared between packages.
- Ratings and pin voltages are fixed in the part (`partdef.rs:999`), further catalog columns serve `model` and `behavior` only. So today a family of MOSFETs or regulators cannot be one part with a catalog.
- All model tests are listed in `crates/nihilo-native/tests/models.rs` and `tests/models/parts.nhl`. Thirteen sessions would collide there. Packages themselves are found by directory and do not collide.

## What a package costs

| package | package.nhl | C model | driver | tests | sum |
|---|---|---|---|---|---|
| sensor/sht40 | 42 | 374 | 70 | 723 | 1209 |
| power/ap2112k | 44 | 44 | none | 45 | 133 |
| logic/level-shift | 32 | 70 | none | 150 | 252 |
| transistor/ao3400a | 32 | 51 | none | 61 | 144 |
| power/usb-c-3v3 (module) | 50 | none | none | not counted | 50 |

Of the SHT40, 60 % are tests. Can be generated: footprint, body, `source` block, prices, decoupling. Can be shared: the model, the register access of the driver, the frame of the tests. Has to be read each time: pin table, limits, registers with their reset values, and one worked example from the datasheet as a test.

The history gives an upper bound for the time only: the registry began on 2026-12-23 at 05:38, the model of the SHT40 came at 07:50 and its driver at 08:17, with other work in between. Eight further commits touched the package until 05:48 the next day.

## Not verified

- The terms of Ultra Librarian and the full terms of LCSC.
- What JLCPCB's interface agreement says about passing on its data. The community copies have been public for years; that is no permission.
- Analog Devices' licence for SPICE models: a search result says that they may be passed on unchanged, except models of third parties. The page itself could not be loaded.
- Database rights in the EU and China.
- Three parts of the random sample have no page at LCSC, so their links lead nowhere: C3659421, C1035, C23894.
- That smart servos use JST EH sockets is from memory.
- No pin-out in the list has been read from a datasheet. The list proves that the numbers exist and belong to the named part, nothing more.
- Data of a stock drawn on 2026-12-21; prices move.
- Whether ST publishes the registers of the VL53L0X. If not, its model has to follow ST's driver.
