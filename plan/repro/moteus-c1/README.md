# moteus c1, laid out again

A measure for the placer. It is made from the work of others: `hw/` of https://github.com/mjbots/moteus, commit
5d9c6693123a68a71894b2b1acdaa12868313307, Apache License 2.0 (`LICENSE`). KiCad 7 plotted the board `moteus_c1`, `nihilo decompile` read the
plots, a list of parts and the places, and wrote this project.

Changed after that, so that the laws allow it:
- all places dropped but those of the holes, the sensor, the power posts and the connectors; the side of each part kept.
  Connectors, posts and holes stand up to 0.55 mm further in
- rules: edge 0.3 mm, gap 0.15, track 0.127, hole to hole 0.45
- packages: courtyards 0.2 mm and bodies 0.3 mm smaller, rings of holes at least 0.181 mm, no holes of 0.254 mm in the power posts, their
  middle hole 1.7 mm instead of 2
- since 25 December 2026: `part-gap 0.2mm`; what the two regulators take in and give out, so that the check finds what feeds the nets
- six net ties and all texts left out; three pins of the controller called outputs of VDD

    nihilo fab --draft        # default effort and seed

On 24 December 2026, router 4fb540b7: 30 connections missing after 3 min 39 s on a busy machine of 4 cores. With the places of the maker, and 0.1 mm
instead of 0.25 for `EXCESS_MM` in `crates/nihilo-geom/src/place.rs`, none was missing. The rule `part-gap 0.2mm` has taken the place of that change.

`maker-places.txt` holds those places as `place` lines; c23 stands 0.1 mm beside the maker's.
