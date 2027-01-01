# SO-101

The arm SO-101 of The Robot Studio on a table, with the board of [arm-driver](../arm-driver/README.md) behind it, a camera above it, a tray and two blocks. The board
runs its real firmware, the six servos speak their own protocol, and LeRobot talks to them through a serial port as to a real arm: it does not know that there is none.

    nihilo check                                                    # right after each change
    nihilo dev --ports                                              # the arm, its page, and its serial port, build/live/driver/pc
    PYTHONPATH=../../python python3 eyes.py                         # beside it: switches the supply on and passes the pictures of the camera on
    python3 take.py build/live/driver/pc                            # beside both: LeRobot takes the blue block to the tray

`eyes.py` and `take.py` need what `tools/lerobot.txt` names. LeRobot finds servos that have forgotten their calibration, as every new simulation has, and asks whether to use its
file: Enter. The file is `calibration/simulated.json`: with it every joint is at 0 where the model of the arm has its 0, half way between its stops.

`take.py` is told where the camera hangs, how large a block is and where the tray stands, and nothing else. `SO101Follower` and `ZMQCamera` are LeRobot's own, untouched; `eyes.py` speaks
as LeRobot's image server does. Other programs of LeRobot find the arm the same way:

    lerobot-teleoperate --robot.type=so101_follower --robot.port=build/live/driver/pc --robot.id=simulated --robot.calibration_dir=calibration ..

## What has been seen

On a computer with four processors and nothing else to do LeRobot connected, looked, took the block and stood it into the tray, 2 mm beside the middle, in five runs of five, each in some 25 s
(`cargo test -p nihilo --test so101` with `NIHILO_LEROBOT` repeats one). That is with the block where the source puts it. `take.py` is no more than a beginning; at six other places, once each,

| Block | Seen at | What became of it |
|---|---|---|
| 230, 20 mm, turned by 30 degrees | 230, 20 mm | in the tray, 8 mm beside the middle |
| 300, 0 mm, turned by 45 degrees | 300, 1 mm | out of reach of a hand that comes straight from above, and the program says so |
| 280, 90 mm, turned by 10 degrees | 280, 88 mm | the same |
| 240, 90 mm, turned by 80 degrees | 240, 88 mm | the fingers closed on nothing |
| 290, -40 mm | 290, -40 mm | the same, and pushed it 9 mm |
| 220, 50 mm, turned by 60 degrees | 221, 50 mm | the fingers closed on nothing |

It does not look how the block is turned, and never turns its wrist to it. With a compiler running beside it LeRobot lost servos or pictures and gave up, as the next section says.

## What to know

- **Everything goes by the clock here**, for LeRobot does. A computer that simulates the arm at half its pace lets LeRobot wait twice as long for each answer, and it gives up after 50 ms; a picture older than 1 s it refuses as well. Close what
  else is running. The page tells the pace.
- **The numbers of the arm** are those of the MuJoCo Menagerie: weights, joints and the small shapes on the fingers, and no link stands 5 µm beside that model in any pose
  (`cargo test -p nihilo-motion --test so101`). Centres and moments of the links are told apart from the parts drawn here (J018), by up to 4 mm: they are filled evenly, real ones are not.
- **The elbow** folds to 85 degrees, not to 97 as in that model: with the upper arm upright the hand is at the shoulder by then. Its makers let a person find the stops; so does `lerobot-calibrate`.
- **The fingers** touch with three balls each, as in that model. Friction, 0.5, and the 60 ms of a picture are estimates.
- **The board sits behind the base** at a place that nobody has made a holder for, and no cable is drawn.
- Before you run it at a real arm read the README of the board, above all what the emergency stop does.
