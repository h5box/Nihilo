# Sixty thermometers on one line

Three rows of twenty [busbar thermometers](../blind/busbar-thermometer) on one cable of 60 m, and a display on the door that feeds them, asks one after
the other over Modbus and shows the hottest, how many answer, and which are missing. **Nobody has built any of it.**

It is an example of a machine that consists of machines: `row` is one of its own, `hw/main.nhl` uses it three times and gives each module its address.
`nihilo -C examples/busbars check` looks at all 62 boards as one: 0.9 A on the line at most, and no module may lose more than a tenth of its 24 V.

- `four` is the same line with four modules. Its scenarios play every board in full: all are read, a wire is torn, two have the same address.
- `reader` alone is tested against a model of sixty modules, `packages/my/line`, that answers by the documents of Modbus.
- `nihilo sim` plays all sixty down to the last capacitor of each board, which takes hours, and nobody has waited for it. In the small form of a machine, which no
  command makes yet, the scenario passed on 28 December: 66 to 87 s for its 6 in five runs on one quiet core, all sixty read after 2.6 s and the hottest named. For `four` that form agrees with the full one.
- Two cables share each plug, in ferrules for two wires. That they hold 0.5 mm2 each is an estimate; the maker of the plug says nothing of it.
- The weights are estimates.
