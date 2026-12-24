# Router (`router`)

From small boards of two layers to 100 to 400 parts on four. `layers` splits the type `Layer` first and
hands it over within some hours; what you begin with lives in new files.

1. **Escape** of packages with fine pitch before the search: every pin of a QFN or LQFP straight out, then
   a via in staggered rows or a free end outside; vias in a grid below the thermal pad.
2. **Classes of nets**: width, gap, narrower at a pad; high currents as areas instead of tracks, through
   as many vias as they need. Pins that only measure (Kelvin taps of a shunt) are joined at the pad and
   nowhere else.
3. **Inner planes** as targets: a pad of ground or supply gets its via and is done. Supply areas on layer 3
   divided between several supplies, no slot below a fast signal.
4. **Search over N layers**; a coarse search first, so that far nets do not search the whole raster.
5. **Pairs** as one wide track that is split afterwards, with a return via beside each change of layer.
6. Boards that are round or have holes and cut-outs.

Keep what is good: negotiated congestion, exact distances, rip-up, several attempts side by side, the
same bytes with any number of threads. No push-and-shove. A net that cannot be made is reported with
what stands in its way.

Judge: KiCad's rules and our own `drc`; Freerouting outside of the product as a comparison on the same
boards (`placer` builds that bench). Half of the boards with more than 100 pads finished without a
finding is as good as the best open program; the numbers go into docs/STATUS.md whatever they are.

Facts: `plan/facts/boards.md`, sections 1, 2 and 3.
