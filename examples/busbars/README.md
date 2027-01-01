# Sixty thermometers on one line

Three rows of twenty [busbar thermometers](../blind/busbar-thermometer) on one cable of 60 m, and a display on the door that feeds them, asks one after
the other over Modbus and shows the hottest, how many answer, and which are missing. **Nobody has built any of it.**

It is an example of a machine that consists of machines: `row` is one of its own, `hw/main.nhl` uses it three times and gives each module its address.
`nihilo -C examples/busbars check` looks at all 62 boards as one: 0.9 A on the line at most, and no module may lose more than a tenth of its 24 V.

- `four` is the same line with four modules. Its scenarios play every board in full: all are read, a wire is torn, two have the same address.
- `reader` alone is tested against a model of sixty modules, `packages/my/line`, that answers by the documents of Modbus.
- `nihilo sim` plays all sixty with every board in its small form, which was the same as the board in full in the 18 scenarios of the modules and the reader and in three
  more with what they meet here: the 29 mA that a module takes from its 3.3 V, instead of 12 alone, while it drives the long line, the voltage and the load at the reader. All sixty are read after 2.6 s and the
  hottest is named; with a wire torn 20 are left, and two with one address are both missing. 4 min 52 s on four cores on 1 January 2027, 5 s when nothing has changed since.
  `nihilo sim --whole` plays them down to the last capacitor of each board, which takes hours, and nobody has waited for it.
- Two cables share each plug, in ferrules for two wires. That they hold 0.5 mm2 each is an estimate; the maker of the plug says nothing of it.
- The weights are estimates.
