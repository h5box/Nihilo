# The hub of the arm and one real joint

Board, firmware and motor of one joint behind the hub, joined by two cables; the other two joints are played on the
bench. `nihilo -C plan/repro/arm-one-joint sim moves stops`: the hub gives the joint its calibration, the joint saves it, turns
30 degrees and stands at 29.87; with the button pressed in motion it stands 0.1 s later. One simulated second takes some
ten minutes, for the four converters switch for real.

Until runtime's 0a5cd8e6 this ended in 1.8 kV on 3.3 V: while the joint wrote its flash, the clock went on inside one
call of the chip's model, and every other part stood still for 22 ms while the converters' models asked for more.

A joint that saves is deaf for these 22 ms, and what the hub asks meanwhile is lost without a word: `here` came too
early at 430 ms and works at 480 ms.

`joint24` has the converter of the hub in place of its `Buck5`, which was not in the repository then.
