# A good-looking duck

Wish of the owner, 26 December: Nihilo takes the outer form of a device from elsewhere, a designer, a CAD program, an AI that makes 3D models, and
says whether the real parts fit into it and whether it can move; and what we prove it with is a **good-looking** walking duck. Fourteen servos, about 40 cm,
about 2 kg. Of three looks the owner has picked the **robot duckling**: warm white shells, dark round caps at hip, knee and ankle, a ribbed neck, orange bill and feet. Nihilo gets no modeller of free forms for this: others are better at that.

## What Nihilo has to do

**1. Hand out the bones.** Whoever makes a skin needs to know what has to fit into it. `nihilo solids` of a machine writes, for each link and for the whole
in its pose at 0: the parts as closed bodies (STL), the room they sweep while the joints move, and a table in JSON: joints with place, axis and
range, boxes of the parts, and every plug, button, lamp, card and loudspeaker with its place, direction and the opening that it wants.
[bones.json](bones.json) and [bones/](bones/) were made by hand and show what was enough for a designer.
They stand in the pose of walking, each joint at its `stands_deg` (hip pitch -36, knee 78, ankle -42), not at 0; the places of the joints are those of this pose too.

The brackets of the public robot meet one another before two of its joints reach the end that its file gives: hip pitch beyond +14 degrees on the left, -14 on the right, head yaw beyond 110 either way.
`examples/duck` stops there.

**2. Take a skin in.** A `solid` whose form is a file, STL or STEP, and which then stands wherever a solid may stand: `body` of a link, `put` in an assembly, film,
`solids`, `fab` (the file to print comes out as it went in). For instance

    solid Trunk { file "skins/trunk.stl" in mm; material "PLA"; made printed; color "#f6e2a0" }

STL knows no unit, so the source says it; STEP brings its own. A mesh is not turned into an exact solid: holes, roundings and loads on it are refused
with a hint for now.

**3. Judge it**, in `check`, in seconds, each time with the part, the place and the millimetres:

| | what is wrong | whose |
|---|---|---|
| a | the file cannot be read, is not closed, is inside out, or its size says that the unit is wrong | boards |
| b | a part sticks out of the skin or into its wall | boards |
| c | a wall is thinner than its maker can do | boards |
| d | a plug, button, lamp, card or loudspeaker has no opening; what has to be cut out is written as a body that a CAD program subtracts | boards |
| e | skins of two links meet when joints move: which joint, from which angle, how deep. Neighbours may lie in one another round their joint | robots |
| f | mass, centre and inertia of the skin count for the link (J018, J019 as today) | robots |

**4. The view and the film** show the skin, and through it what is inside.

**5. The duck**, `examples/duck`, a machine of fourteen joints on the bones of Open Duck Mini v2, with the skin that the owner has picked and the main board that is being
designed blind (goal 1). It walks on this board in the simulator, and `fab` writes what one orders and prints.

Codes: the next free numbers, M016 for solids, J040 for machines. The words are the owners' to choose; the line above is an example.

## What there is

- [frame](frame): everything printed below the skin, with the place of each copy and the screws. **Five servos in each leg, four in neck and head.**
- [skin](skin): the shells of the robot duckling, 49 pieces, 800 g printed, with every screw, the openings, and how far each joint turns in them. The files are in
  [examples/duck/skins](../../examples/duck/skins). `check` of the duck in them has no error. Nobody has printed them.
- [walk](walk): the program for the computer of the duck, and the trained network of the public project with which it walks, with the weight of these shells, in MuJoCo: a minute
  without a fall, ahead and turning on the spot. The network was trained on the servo for 7.4 V; ours for 12 V drag twice as much, and the program makes up for it, else the duck
  treads on the spot. It asks for turn rates and the way up from the board's motion sensor, and for the angles of the servos, fifty times a second.
- [inside](inside): where board, battery, loudspeaker, socket and button sit, every cable with its length, and what hands have to know beside the pictures of the steps, which
  `nihilo -C examples/duck solids` draws.
- [first](first): what comes before the steps with pictures and what after them, [from the box of servos to the first step](first/README.md), in [Chinese](first/README.zh.md) as well, with the two
  programs for it: numbers and middles of the servos, the legs put right, every joint alone, walking by keys. Tried in the simulator only.
- [kit](kit): `kit.py` puts all that whoever builds it needs into one folder that begins with one page, in Chinese or English: what to buy, the 17 beds for the printer, the board, the steps, the programs.
  One shank comes first, with one servo: it says earliest whether the sizes are right.
- [buy](buy): everything that one duck needs, each thing with its price of 26 December, a shop and a reason to believe that it fits, in [English](buy/purchases.md) and in
  [Chinese](buy/purchases.zh.md), 243 screws among it. None of it has been bought or held in a hand.
- What follows for every skin: the foot stands on a tread of 100 x 30 mm that begins 64 mm behind the middle of the hips; with the feet as they were drawn first it falls
  over backwards. The soles need no switches, so no wire goes further down than the ankle servo.

## What it is measured with

[check.py](check.py) judges b and e by a grid of 2 mm, in five seconds, and is not our compiler's work: it is the referee. Two controls it has passed: with
the shells of the public robot nothing meets in a walk; with a trunk 1.7 times as wide thigh and trunk meet from five degrees on. For volume, area, centre and
inertia trimesh is the referee, for STEP the numbers of our own solids written out and read again.

Seven spoilt copies of the skin that was picked have to be refused, each at the right place: 10 % smaller, moved by 5 mm, in metres, with some triangles missing,
with a wall of 0.5 mm, with a plug's opening closed, with a trunk 10 mm wider at each side. The skin itself has to pass.

`check` of the whole duck takes less than a minute on one core. The same input gives the same bytes. It holds since the evening of 26 December: 56 s of one core,
and all seven spoilt skins are refused at the right place. At noon it had taken 57 minutes.

## Who, and until when

| until | what | who |
|---|---|---|
| 26 December | three looks, the owner picks: the robot duckling; then hollow shells with seats, screws and openings. Both done | coordinator |
| 27 December, 18:00 | files are read and judged: a, b, c. Skins that meet: e. The words. Done on the 26th | boards; robots |
| 28 December, 18:00 | openings, bones handed out, view; `examples/duck` complete, `check` without errors. Done on the 26th | boards; robots |
| 29 December, 18:00 | the duck walks on its board in the simulator, with its skin in the film. Done on the 26th: a minute, 5.6 m, and turns on the spot | robots |
| 31 December | board, prints, purchases with prices, steps of assembly | all |

Who begins earlier with the easy half helps the other. If something here is wrong or a better cut offers itself, say so in a line and go on.
