# The supplies stop while the controller of a joint writes its flash

The hub of the arm and one joint, joined by two cables. `nihilo -C plan/repro/arm-one-joint sim moves` reports 1.8 kV
on 3.3 V; with a scenario of 2.2 s in place of 433 ms it ends with S020 at 0.433058164 s.

What happens, as printed in `converter_wake()` of `registry/model/converter/converter.h`:

- 410 ms: `do 1 6 0` makes the joint save its calibration. Its values stand still from 410.55 to 432.41 ms, most
  likely the time in which its core waits for the flash (not measured).
- From then on `nh_volts()` and `nh_amps()` give each of the three converters the very same values, to the last digit:
  `hub/buck5` 35.6 mA and 0.7364 V at FB, less than its 0.75 V. So it asks for more in each period, with
  `nh_tune(p, ELEM_STAGE_DUTY, ..)` from 0.231 to 0.970. SW stays at 4.941 V all the time.
- 432.407296 ms: something wakes the supplies, and the 0.970 act at once: 21 V at SW, 3 A in the coils, and from there
  it goes wrong.

`joint24` has the converter of the hub in place of its `Buck5`, which is not in the repository.
