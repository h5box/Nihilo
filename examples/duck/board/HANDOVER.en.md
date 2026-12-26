# The board in the belly of the duck, second round

**The files for the factory are not there yet: please do not order before the other computer has done its part.** The board itself is finished. In my last layout of it every connection is laid, every word stands beside its part, and the capacitor and the copper that stopped it last time are as they have to be. In the computer the twelve stories that I made of your two letters came out right, the 20 attacks called `first` did no harm, and neither did the 20 that cut the battery off. (`first` and the stories about the button and the empty battery were made one small step earlier: since then two parts against sparks have been added and three capacitors changed.)
The program hands the files out only when all of its 542 attacks have been made, and you wanted to leave the rest of them to another computer. There run `nihilo fab --effort 4` in `device`. It lays the board out once more and makes all attacks; after about an hour with four idle cores the board's files are in `device/build/fab`, if it finds nothing to complain about. If it does, its message says what to change. The papers for the test of finished boards take some hours more.
100 x 65 mm, 15 mm thick, 18 mm with the computer on it. **Price: 41.4 US dollars each if you order five** (last time 41.7): parts, boards and soldering at the factory; without shipping, taxes, computer, battery, servos and loudspeaker.

## Your nine points

1. **Joints.** Servos 1 to 5 hang on the two sockets of the left leg, 6 to 10 on the two of the right leg, 11 to 14 on the one for the neck.
2. **Upright.** The board knows how it stands; there is nothing to set. Place, size, screws and plugs are where they were.
3. **Charger and button.** The board keeps its socket; a cable leads there from the left side of the body (list below). The switches in the soles are gone, with their sockets.
4. **The finished program.** A leg may take 4 A, and up to twice as much for some hundredths of a second, so 4.7 A for 20 milliseconds pass, and 6.9 A for all.
   Half of the servos blocked: a leg that wants too much goes limp for a moment and comes back with less force; nothing burns, the computer stays on. New: if all together ever want more than 12 A, the board lets go of the leg that takes most, before your battery cuts everything off (above 15 A).
5. **The fall after eight seconds.** The board no longer listens to the signal that misled it. It measures the volts behind each breaker itself and gives a limb up only when they are really gone. On the simulated board it now walks for twelve seconds and turns for eight without falling. The servos still push the supply of a leg up to 12.9 V, above the battery, and the board lets that pass: see the table below.
6. **The kick of a worn wire.** Behind each breaker sits a transistor that closes by itself before the breaker's output can get below ground: with a long wire, with a short one, and whatever the servos have stored. On the simulated board the output never gets below 0 V (its maker allows 0.3 V below), while the wire behind it swings to 3.9 V below, where nothing minds.
7. **Turned by hand.** The board compares how fast the weight wanders with how fast the sensor says it turns; only what differs counts as a fault of the sensor. In the case that you describe "up" is now wrong by 1.4 degrees at most, one of which is what the sensor itself may be wrong by. It stays below 2 degrees at every slow turn (up to 6 degrees a second) once the duck has rested for two seconds after it was switched on. Worst of 1920 tries: 2.8 degrees for some seconds, when it is turned by 45 degrees right after it was switched on.
8. **A battery that has switched itself off.** You can leave it in: plug the charger in, and the board wakes it within a moment. The exception: some batteries refuse for good, for safety, when a cell has been almost at 0 V for months. If the green light burns and it is not full after four hours, it is dead.
9. **Before the first servo:** see the next section.

## Before you plug in the first servo

Take a multimeter, set to 20 V, direct current. Battery in, no servo plugged in; whether the computer is on the board does not matter. Press the button once.

1. Lay the board on the table with the parts up and the edge "LEFT LEG" away from you. Each servo socket has three contacts. **Plus is always the one in the middle, where the board says "+". Minus is the left one at both sockets of the left leg, the right one at both sockets of the right leg, and at the neck the one farther from you** (seen from behind, its solder joint is square). The third is data.
2. Black tip on minus, red tip on the middle: **10 to 12.6 V, without a minus sign in front**. Then the red tip on the third contact: about 3.3 V. Do this at all five sockets. If there is a minus sign, or nothing, plug nothing in.
3. Now the cable: plug it into the board only and measure the same at its other end. The servo has its plus in the middle as well, so a cable made the wrong way round cannot exchange plus and minus. It exchanges minus and data, and you see it here: the 3.3 V are on the wrong side.
4. Hold the button for three seconds, wait until everything is dark, then plug in the servos.

## How to use it

- **Press once:** on. **Press again:** within 0.1 seconds all joints are limp, the computer runs on. **And again:** it slowly takes up the pose that the program wants.
- **Hold for 3 seconds:** the joints go limp, the computer is told, ten seconds later everything is off.
- **Battery low:** two beeps every ten seconds, and the computer is told. About a quarter of an hour of walking later it switches itself off in the same orderly way. A full battery lasts for a good hour of walking.
- **Charging:** plug it in, switched on or off. Green alone: it charges. Green and red: the wrong charger, the one with 19 V. No light: plus and minus are exchanged in its plug. In both cases nothing breaks and nothing is charged.
- **In the cupboard:** charge it first. In three months the board takes 4 % of the battery, 10 % at worst.
- **A worn cable in a leg:** that leg goes dead, everything else goes on. Switch off, change the cable, switch on.

## What you still have to do and to buy

1. **Order the boards.** Not yet, see the first lines. When the files are there, `order.md` in `device/build/fab` says step by step what to upload, what to choose and what to look at before you pay.
2. **Somebody who knows electronics** writes the program into each board once: the file that will lie in `device/build/fab/firmware`, with an ST-Link, a tool for a few dollars, at the small round spots marked TP on the back (PA13, PA14, PG10 of the controller, 3.3 V, ground).
3. **Solder on the socket with 40 contacts for the computer** (Adafruit 2222, one for each board); the factory does not. Hold the computer against it first.
4. **Raspberry Pi Zero 2 WH**, the one with pins. It lies face down, its own sockets towards the left leg. **The wrong way round destroys it.** Two spacers M2.5, 11 mm high, hold its other side. Touch bare metal before you take it: these 40 contacts are not protected against sparks.
5. **On the computer:** add the lines of `device/pi/config.txt` and copy `device/pi/duck_senses.py`; its `feel` is what your `program.py` asks for: which way is up and how fast the duck turns. Do not feed the computer over USB at the same time.
6. **Cables:** five servo cables 5264-3P (each leg two, **use both**, two or three servos on each; one for the neck); **an extension for the charger, socket and plug 5.5 x 2.1 mm, no longer than 1.5 m, for 2 A or more**, its socket in the left side of the body; a button with a plug XH 2P; a loudspeaker of 8 ohm with a plug PH 2P; four screws M3.
7. **Into the belly:** parts ahead, the edge "RIGHT LEG" up; "UP ^" is printed there. At the first start stand the duck on a level floor and hold the small button LEVEL for a second: then it remembers what is level.

## How it walks on this board

Your finished program and your body, on the simulated board. The program knew which way is up and how fast it turns only from what the board told, and the sensor had the largest errors that its maker allows.

| | time | way | turned | fell | leans at most | answers missed | 5 V | battery, lowest | legs and neck, lowest | "up" wrong at most |
|---|---|---|---|---|---|---|---|---|---|---|
| ahead, full battery | 8 s | 0.86 m | 6° to the left | no | 13° | 0 / 6300 | 4.99–5.01 | 11.8 V | 11.7 V | 1.7° |
| ahead, once more and longer | 12 s | 1.31 m | 3° to the left | no | 12° | 0 / 9100 | 4.99–5.01 | 11.8 V | 11.7 V | 1.7° |
| turns to the right on the spot | 8 s | 0.12 m | 208° to the right | no | 7° | 0 / 6300 | 4.99–5.01 | 11.6 V | 11.4 V | 1.7° |

To repeat it, with the Python in which `duck2/on_board.py` runs: `export PYTHON=../python`, then

    device/walk/walk.sh ahead 1
    device/walk/walk.sh long 1 --seconds 13
    device/walk/walk.sh right 1 --ahead 0 --turn -0.5

Not walked yet: to the left (`left 1 --ahead 0 --turn 0.5`), with a nearly empty battery (`low 0.2`), and a whole minute (`minute 1 --seconds 61`, a quarter of an hour on an idle computer).

## Where I decided for you, and what nobody has tried

- Your wish has seven blocked servos, which take 19 A, and a battery that cuts everything off above 15 A. Both at once cannot be had. So each leg and the neck have a breaker of their own, and a blocked leg goes limp for a moment.
- Pins of the computer: 8 and 10 the servos, as in your program; 21, 23, 24 up, turning and volts; 11 "I am switching off", 15 "battery low"; 7, 12, 35, 40 the loudspeaker. Battery low is 10.35 V, switching off 9.6 V.
- All of this is calculated; no board exists yet. Not tried at all: a real Raspberry Pi with `duck_senses.py`, the sound of the loudspeaker, radio beside the board, how worn wires really touch, and a real battery whose protection has opened (I know the protection chips only from their papers).
