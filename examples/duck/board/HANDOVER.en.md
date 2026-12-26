# The board in the belly of the duck, third round

**The board itself is as it was: parts, plugs, layout and price. New are its program and this page.** The files for the factory come from one long run on another computer that makes board and program together (`nihilo fab`, in this version). **Until it has ended without a complaint, please do not order.** Then take everything from its `device/build/fab`, the program for the boards too: which pin of the controller does what belongs to the board, and board and program have to come from the same run. When it complains, send me its words, and I change what it wants changed.
100 x 65 mm, 15 mm thick, 18 mm with the computer on it. **Price: 41.4 US dollars each if you order five:** parts, boards and soldering at the factory; without shipping, taxes, computer, battery, servos and loudspeaker.

## Your letter

**1. The sensor.** They are right: one degree a second is what the maker calls usual, about each axis one sensor in three is worse, and the maker names no largest error. My word "largest" was wrong. Now each board measures its own sensor, and up to **10 degrees a second about every axis, ten times the usual,** do no harm.
- *LEVEL pressed:* the duck stands on a level floor; one short press, hands off. After three seconds two rising tones: it knows how wrong its sensor is and what is level, and has written both down for good. Two equal low tones after half a minute: it was never still, please once more. Three long low tones: the sensor is broken, see the next section.
- *Never pressed:* the first time that it is switched on it measures how wrong its sense of turning is, as soon as it has stood still for three seconds, mostly before the computer has started. A short high tone says so, and when it is switched off it writes that down. If it is carried about instead, it asks with two falling tones every ten seconds to be put down, and tells the computer that it does not know yet. What is level it cannot find out alone: without LEVEL "up" is off by one degree in most ducks and by three in a few. So press it once in every duck.
- *Your case, 2 degrees a second about every axis:* "up" is now wrong by 1.4° at most while it walks, and by 1.3° once LEVEL has been pressed; with 10 degrees a second by 1.8° and 1.4°. It no longer grows, and nobody is told of a turn that is not there. A slow turn by your hand still counts as a turn, for a hand trembles and a floor does not: after those three seconds of rest "up" stays within 2 degrees however you turn it slowly (up to 6 degrees a second).

**2. The sentences they do not believe.**
- *Three months in the cupboard:* they are right, **about 7 percent at room temperature**, not 4. I had believed the simulation, and it leaves out most of what leaks through parts that are switched off. What the makers promise at most is many times that, so have it measured once on each board (next section, step 5).
- *The wire's kick:* 3.9 volts was one wire with five servos on it. Depending on the wire it is 4 to 14 volts below ground, and 20 in the worst case that I can think of (a breaker that is twice as slow as usual). What sits there bears it: the transistor 30 volts, it sees 22; the diode 40, it sees 33; the capacitor 25, it sees 20. *The pulse:* yes, 23 to 35 amperes with the long wire, and up to 190 if the wire is worn through close to the board, for less than a millionth of a second; the maker's table ends at 25. That end is one of heat, says the maker in a note to it, and by the maker's own heat curve the silicon gets 3 degrees warmer with the long wire and 64 in the worst case, while it may become 150 degrees hot. So I expect it to bear that; but this is calculated (`device/notes/pulse.py`), and no promise of the maker. The first board can prove it (next section, step 6). If the transistor does break one day, the breaker in front of it still switches off: that leg may stay dead, but nothing burns.
- *Is it full?* The green light only says: the right charger. No light on the board can say "full", so there is something new: **when you switch the duck on, it beeps: four times full, three times more than two thirds, twice about half, once: charge it.** Pull the charger out before. From empty to full takes some two and a half hours; if you still do not hear four beeps after five hours, the battery is worn out.
- *Green and red together:* first read the charger's label. Not 12.6 V: the wrong one, nothing breaks and nothing is charged. 12.6 V: pull the battery's plug out of the board. If green now burns alone, the charger is good, and the battery is so empty (below some 2 volts a cell) that it must never be charged again: such cells can catch fire. Take it to where old batteries are collected.
- *Four amperes for minutes:* they are right, the small transistor would get 120 to 170 degrees hot, and 150 is its limit. Walking does not come to that (0.8 amperes a leg on average), but a leg that is stuck can: two servos that push with not quite all their force take 4 amperes together, and a servo gives up by itself only above four fifths of its force. New: the board adds up what warms the transistor and lets such a leg go limp, after nine seconds at 4 amperes; seven seconds later it tries again with less force. Up to 3 amperes may flow for ever: 112 degrees at worst, with 35 degrees in the belly.

**3. The finished board on your table:** the next section. **4. The files for the factory:** see the top.

## When a finished board lies on your table

Do this with each of the five before you build it in. You need the battery and the button on its cable; no computer, no servos.

1. Lay the board flat on the table, parts up. Battery in, press the button. It beeps one to four times (how full the battery is): it lives. A short high tone some seconds later only says that it has lain still. No beep with a charged battery: put the board aside.
2. Press the small button LEVEL on the board shortly (it clicks) and take your hands off. After three seconds comes **one long tone**: at rest the sensor is good.
3. Now three quarter turns by hand, each within a second or two, and after each hold still until it beeps: stand it up on its long edge; roll it on, like a wheel, onto its short edge; lay it down flat again, parts up. A short beep after the first and after the second, **two rising tones after the third: the sensor is good in every direction.** No beep after a turn, or only a short one after the third: begin again at step 2.
4. **Three long low tones,** whenever they come: the sensor is bad. Do it once more from step 2, a little slower. If they come again, do not build this board in. It is one chip, U6 in the picture `device/build/draft/board-top.png`, near the edge "LEFT LEG" (ST LSM6DSV16X, about 3 dollars): somebody with hot air can change it, or the factory gives you another board. Then begin again at step 2. Two equal low tones: the table shook, once more.
5. For the person who knows electronics: with everything switched off, an ammeter in the wire of the battery. Below 0.15 mA is good: at most 13 percent of the battery in three months. More: a part leaks, put the board aside.
6. For them too, on the first board only: switched on, nothing plugged in, hold plus and minus of a leg's socket together with a short wire for a second, twenty times. Each time the 12 volts must come back by themselves within five seconds.

Then the next section, then the servos.

## Before you plug in the first servo

Take a multimeter, set to 20 V, direct current. Battery in, no servo plugged in; whether the computer is on the board does not matter. Press the button once.

1. Lay the board on the table with the parts up and the edge "LEFT LEG" away from you. Each servo socket has three contacts. **Plus is always the one in the middle, where the board says "+". Minus is the left one at both sockets of the left leg, the right one at both sockets of the right leg, and at the neck the one farther from you** (seen from behind, its solder joint is square). The third is data.
2. Black tip on minus, red tip on the middle: **10 to 12.6 V, without a minus sign in front**. Then the red tip on the third contact: about 3.3 V. Do this at all five sockets. If there is a minus sign, or nothing, plug nothing in.
3. Now the cable: plug it into the board only and measure the same at its other end. The servo has its plus in the middle as well, so a cable made the wrong way round cannot exchange plus and minus. It exchanges minus and data, and you see it here: the 3.3 V are on the wrong side.
4. Hold the button for three seconds, wait until everything is dark, then plug in the servos: 1 to 5 on the two sockets of the left leg, 6 to 10 on the two of the right leg, 11 to 14 on the one for the neck.

## How to use it

- **Press once:** on; the beeps say how full the battery is. **Press again:** within 0.1 seconds all joints are limp, the computer runs on. **And again:** it slowly takes up the pose that the program wants.
- **Hold for 3 seconds:** the joints go limp, the computer is told, ten seconds later everything is off.
- **Before its very first walk** let it stand still for three seconds, until it gives a short high tone. After the test on the table, or after LEVEL, it knows its sensor already and gives none.
- **Battery low:** two beeps every ten seconds, and the computer is told. About a quarter of an hour of walking later it switches itself off in the same orderly way. A full battery lasts for a good hour of walking.
- **Charging:** plug it in, switched on or off. Green alone: right charger, it charges or is full. Green and red: see above. No light: plus and minus are exchanged in its plug; nothing breaks. A battery that has switched itself off wakes up at the charger, inside the duck.
- **In the cupboard:** charge it first. In three months the board takes about 7 percent, in a warm cupboard more; the battery loses a little by itself.
- **A worn cable in a leg:** that leg goes dead, everything else goes on. Switch off, change the cable, switch on.

## What you still have to do and to buy

1. **Order the boards** when the long run has ended without a complaint: `order.md` in its `device/build/fab` says step by step what to upload, what to choose and what to look at before you pay.
2. **Somebody who knows electronics** writes the program into each board once: the file in `device/build/fab/firmware` of the long run, with an ST-Link, a tool for a few dollars, at the small round spots marked TP on the back (PA13, PA14, PG10 of the controller, 3.3 V, ground).
3. **Solder on the socket with 40 contacts for the computer** (Adafruit 2222, one for each board); the factory does not. Hold the computer against it first.
4. **Raspberry Pi Zero 2 WH**, the one with pins. It lies face down, its own sockets towards the left leg. **The wrong way round destroys it.** Two spacers M2.5, 11 mm high, hold its other side. Touch bare metal before you take it: these 40 contacts are not protected against sparks.
5. **On the computer:** add the lines of `device/pi/config.txt` and copy `device/pi/duck_senses.py` anew, it has changed: its `feel` is what your `program.py` asks for, and `wait_until_measured()` before the first step waits until the board knows its sensor, and refuses to walk if the sensor is broken. Do not feed the computer over USB at the same time.
6. **Cables:** five servo cables 5264-3P (each leg two, **use both**, two or three servos on each; one for the neck); **an extension for the charger, socket and plug 5.5 x 2.1 mm, no longer than 1.5 m, for 2 A or more**, its socket in the left side of the body; a button with a plug XH 2P; a loudspeaker of 8 ohm with a plug PH 2P; four screws M3.
7. **Into the belly:** parts ahead, the edge "RIGHT LEG" up; "UP ^" is printed there. Then stand the duck on a level floor and press LEVEL: two rising tones.

## How it walks on this board

Your finished program and your body, on the simulated board. The program knew which way is up and how fast it turns only from what the board told. "Sensor": what I made it wrong by, about and along every axis; 12 mg, the usual error for "up", is 0.7 degrees.

| | sensor | LEVEL | way in 7 s | turned | fell | answers missed | "up" wrong at most | in the middle |
|---|---|---|---|---|---|---|---|---|
| ahead, the usual error | 1°/s, 12 mg | never | 0.69 m | 4° to the right | no | 0 / 5600 | 1.5° | 0.8° |
| ahead | 2°/s, 12 mg | never | 0.76 m | 5° to the left | no | 0 / 5600 | 1.4° | 0.7° |
| ahead | 2°/s, 12 mg | pressed | 0.73 m | 1° to the left | no | 0 / 5600 | 1.3° | 0.4° |
| ahead | 10°/s, 12 mg | never | 0.71 m | 12° to the left | no | 0 / 5600 | 1.8° | 0.8° |
| ahead | 10°/s, 36 mg | pressed | 0.76 m | 1° to the left | no | 0 / 5600 | 1.4° | 0.7° |
| turns to the right on the spot | 2°/s, 12 mg | never | 0.00 m | 186° to the right | no | 0 / 5600 | 1.7° | 0.9° |

5 volts for the computer: 4.99–5.01. Battery 11.7 V at the lowest, legs and neck 11.5 V. In none of them did it lean by more than 13 degrees. That it drifts a few degrees to one side is its gait: of the sensor's error 0.2 degrees a second are left, about one degree in seven seconds.
To repeat it, with the Python in which `duck2/on_board.py` runs: `export PYTHON=../python`, then

    device/walk/walk.sh ahead 1
    SENSOR="2 12" device/walk/walk.sh fault2 1
    SENSOR="2 12" device/walk/walk.sh fault2_level 1 LEVEL
    SENSOR="10 12" device/walk/walk.sh fault10 1
    SENSOR="10 36" device/walk/walk.sh fault10_level 1 LEVEL
    SENSOR="2 12" device/walk/walk.sh right 1 --ahead 0 --turn -0.5

Not walked with the new program: turning to the left, a nearly empty battery, a whole minute (you had that with the old one). The two walks ahead with 2°/s ran on the program just before its last small change; on three recorded walks that change makes no difference.

## Where I decided for you, and what nobody has tried

- Your wish has seven blocked servos, which take 19 A, and a battery that cuts everything off above 15 A. Both at once cannot be had. So each leg and the neck have a breaker of their own, and a blocked leg goes limp for a moment. If all together ever want more than 12 A, the board lets go of the leg that takes most.
- What LEVEL finds askew I count half as an error of the sensor and half as the way the board is built in; nobody can tell the two apart from one pose, and so a mistake is never larger than half of it. LEVEL puts right up to three times the usual error of "up" (36 mg, 2 degrees along each axis). A sensor that is wrong by more than 45 mg or 10 degrees a second is called bad by the test on the table.
- Pins of the computer: 8 and 10 the servos, as in your program; 21, 23, 24 up, turning and volts; 11 "I am switching off", 15 "battery low"; 7, 12, 35, 40 the loudspeaker. Battery low is 10.35 V, switching off 9.6 V.
- The long run attacks the board with this program 542 times and more; it has not ended yet. I have played all sixteen stories that I have made of your three letters (the scenarios in `device/hw/main.nhl`); all sixteen came out right.
- All of this is calculated; no board exists yet. Not tried at all: a real sensor, a real Raspberry Pi with `duck_senses.py`, the sound of the loudspeaker, radio beside the board, how worn wires really touch, and a real battery whose protection has opened.
