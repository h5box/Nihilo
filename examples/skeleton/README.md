# Skeleton

A body of 32 joints on two feet, made up to see how fast a machine of that size can be moved and judged. Its sizes and weights are round numbers after no
robot there is. It has no boards, no cables and no motors, and nothing of it can be built.

    nihilo -C examples/skeleton sim squat --frames

lets it go down on its knees, get up and wave, writes `build/sim/squat/film.html`, and says whether it can do that. Its joints are the drive of `examples/joint24` in a
few numbers, behind twice its gear in legs and waist (`joints.toml`). The seconds that press the motor, the gear and the speed of a leg and of an arm hardest are then played by that
drive in full, with its circuit and its firmware. So the answer is about a drive that exists, behind gears that nobody has built.

    nihilo -C examples/skeleton watch

moves it only to be looked at, and writes a page in which one can pull at it.

Its feet meet the floor with four corners each, everything else with some balls in it: enough to lie on, not its exact shape. Links are kept apart by the ranges of their joints, one by one, not while it moves.
