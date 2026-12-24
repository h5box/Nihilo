# Placer (`placer`)

1. **A bench of whole boards** first: some twenty of 30 to 400 parts, of our own making and from PCBench
   (MIT for the set, each board with an origin of its own: nothing of it into the repository), with one command
   that places, routes, checks with our rules and with KiCad's, and writes a table: finished, findings,
   length, vias, time. Freerouting (GPL, outside of the product) routes the same placements. Router and
   placer are steered by this table.
2. **100 to 400 parts**: groups that belong together stay together; decoupling at its pin; both sides where
   the order allows it; time below ten minutes on four cores.
3. **Rules of thumb that decide whether it works**: the hot loop of a converter or half bridge as small as it
   gets (which pins form it follows from the netlist); shunt and amplifier close, tidy and away from the
   phases; crystal at its pins; the antenna of a module over the edge with its free space; sensors away
   from heat; connectors where cables come in; heavy parts and hot parts spread; an encoder in the
   middle of a round board, exactly on the axis.
4. **Round boards** and boards with a hole.
5. Letters stay readable at this density, or give way in a stated order.

Wishes of the source (`place ..`) always count more than the machine's taste; one that cannot be kept is
reported as today.

Facts: `plan/facts/boards.md`, sections 1 and 3.
