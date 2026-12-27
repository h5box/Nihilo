# Before a merge goes to the tests

No test notices when a merge has lost something, or made it weaker, although every branch was green alone. These look for it. Run in the repository, after
`git fetch`; what they print is a question for the owner, not a verdict.

| | |
|---|---|
| `lost.py BASE TIP` | functions and tests that have gone although no commit took them away |
| `reverted.py BASE TIP` | passages that stand again as they stood before BASE |
| `loosened.py TRAIN WHO..` | tests and limits that a branch has removed or changed: read each, and ask its owner for the reason |
| `codes.py BASE REF..` | codes of diagnostics that two branches gave to different things, and the free numbers |
| `links.py REF` | links in the documents that lead nowhere |
| `pins.py BASE [TIP]` | pins of a controller that moved in a lock file of the examples: right when the design has changed, wrong when the file was written anew |
| `runs.py OLD.json NEW.json` | volts and currents that the merged program computes otherwise than the one of `main`, for the same device: no test looks at them |
| `kicad_parts.py PROGRAM REGISTRY SYMBOLS FOOTPRINTS [PACKAGE..]` | pins of ours that stand at another pad in KiCad's symbols, and pads that do not lie on its footprints: one of the two is wrong, or counts differently |
| `small_benches.py PROGRAM REGISTRY OUT [PACKAGE..]` | the small form of every package's own test board against the board in full: which models it does not carry yet, in groups |
