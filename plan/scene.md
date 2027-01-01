# How a source says what a robot touches

Built: what stands still (27 December), what falls, slides and is gripped (1 January). The words stand in [LANGUAGE.md](../docs/LANGUAGE.md) below "What stands around the machine", what is left out in
[LIMITS.md](../docs/LIMITS.md) below "Contact".

**Decided**

1. It stands in the machine, one `scene` without a name. The day a machine needs several, `scene kitchen` comes on top.
2. `loose at` is a place and not a switch: a thing has either `at`, and nothing moves it, or `loose at`, and a mass.
3. A thing stands on its origin, as a `box` and a `cylinder` of a link do: a cup on a table whose top is at 210 mm is `loose at .. 210mm`.
4. `expect finger touches cup` in the order of `expect eye sees cup`; a range behind it is the force across the face. `never touches` for what must not fall.
5. Friction belongs to pairs. `friction cup 0.4` stands outside of the block of the cup, where `friction finger cup 0.9` stands: one place for all of them.
6. A judge in seconds (B012) plays a joint alone, and what the cup does to it is in the load at its shaft.

**How it is computed.** A cup is one more free link behind those of the machine, in the same solve: the fingers feel its weight in the same step in which it feels them. Its corners are pads (eight on each rim of a
cylinder), its shapes are blocks. Compared: a cup that slides, with the formula, 0.2 %; one that tips, with the octagon, 0.3 mm; one between two fingers that is lifted and one that slips, with MuJoCo.

**Next, in this order**

1. The page of `nihilo dev` draws a thing where `place cup` says it is. The wire tells it; drawing is for whoever has the page.
2. Edge against edge, when somebody needs a plank across two rails.
