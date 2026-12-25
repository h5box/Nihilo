# Your honey scale

**Version 1.1.1, 25 December 2026. Please do not use the older drawings and files any more.** (In Chinese: `HANDOVER.md`, the same
content.)

**What you get.** A flat box, 58 x 88 x 29.4 mm with its button and without the plate, a round one of 76 mm on top; your weighing bar
lies inside. In front of the jar are a display with digits 1 cm high, a button, a green and a red lamp; the USB-C socket is on the
left. **Nobody has built one yet.** Everything here was calculated, or tried out in a simulation that runs the real program.

**How to use it**

1. Plug it into a phone charger. Both lamps light up for a moment, so that you see that they work.
2. *Once:* hold the button for 3 seconds, then do what the display says: clear the plate, press; put a weight of 500 g, 1 kg or
   2 kg on it, press. "500 g IS SAVED" (it has to name the weight that you put on) stays saved without power. The scale is only as
   right as that weight. **It has to be exactly one of these three, and hands, sleeves and the cable have to stay off it:** the scale
   does not always notice a wrong one, even if it is a quarter off, and saves it. With a hand that rests on it quietly with 60 g,
   500 g read 446 g from then on.
3. *Each jar:* empty jar on the plate, press: 0 g. Let the honey run. Green: 500 to 505 g. Red: more than 505 g. Press for *every*
   jar: that is what keeps it right on a cold morning.

| Instead of a number it says | because |
|---|---|
| WIRE BROKEN: GREEN, or WHITE, or RED, BLACK | that wire of the bar is off; right after soldering, it may be in the wrong hole |
| HANDS OFF! | somebody leans on the plate, or holds up the jar; or something was just put on it and has not come to rest: wait two seconds |
| TOO HEAVY | more than 3 kg are on the bar |
| WRONG WEIGHT: USE 500 g, 1 OR 2 kg | what was put on for calibrating is none of the three: put the right one on, press again |
| JAR ON THE PLATE, THEN PRESS BUTTON | nothing is set to zero yet, or the jar was taken off: empty jar on, press |
| FAULT CONVERTER CHIP, or FAULT MEMORY CHIP | a chip on the board does not answer: pull the plug and put it back; if it says so again, this board is bad |

**What has changed**

- *The screw holes of the plate.* In the drawings of version 1.1.0 the two holes went through the disc only; the post below it was
  solid, the screws could not reach the bar, and nobody could have put it together: my mistake, found by the one who looked it
  over. Now they go all the way. From now on the program puts bar, cradle, plate and screws together on paper every time; I have
  looked at all other screws, too, and they are right.
- *The box is 0.6 mm higher.* Some bare contacts for testing on the lower side of the board lie above the aluminium bar. There were
  0.5 mm between them, now there are 1.1.
- *A jar that is lifted slowly.* I had said that a jar has its number again when it is put back, and that the number comes back every
  time when a hand goes away. It was not so for a jar lifted slowly (in about a second) or a slow pull upwards: by my calculation
  the number was lost about once in five times. Now it still is, two or three times in a thousand.
- *After 25 days on the charger without weighing* the button brought no number until the plug was pulled. *A bar of 350 ohm* always read
  WIRE BROKEN. Both are cured.

**What it costs.** 7.81 dollars apiece for thirty, without the bar, freight, customs, tax and your work. The prices of the lamps
and of the screws for the bar are my estimates; of printing, only the plastic is counted. Freight and a first trial lot add about 4 dollars
apiece by my rough reckoning: that just stays within your 12; customs and tax may not.

**What you still have to do or buy**

- *Look at your bars first.* I took the common kind, 80 x 12.7 x 12.7 mm, with holes M4 at 5 and 20 mm from the free end and M5 at
  60 and 75 mm. For another kind cradle and plate have to be drawn anew. Between red and black you will find 1000 ohm as a rule;
  anything from 350 to 1500 ohm works.
- *Order.* `device/build/fab/order.md` leads you through it step by step and lists what to buy besides. It counts the bar twice: you
  need one a scale. The screws M4 and M5 stand in two of its lists: buy them once. **Let five be made first and try one.** They come
  to about 69 dollars without printing and freight. About 40 of that is set-up, which you pay again with the rest, but no mistake
  is made thirty times.
- *Program* each board: one WCH-LinkE programmer for all (about 7 euros), and somebody who can handle it.
- *Print* in PETG, about 100 g a scale, from `device/build/fab/mechanics/`: `base`, `lid` (upside down), `button-SW1`, and in
  `solids` `Cradle` and `Plate`. None needs supports: the 3 mm2 that the program mentions are the slopes of the countersunk holes.
- *Solder* the display, the two lamps (longer leg at the "+") and the four wires, which come through their holes from below. The
  colours stand beside the holes; should your paper say otherwise: RED is E+, BLACK E-, GREEN S+, WHITE S-. (Red and
  black changed over, or green and white, weigh as well.) **Pull the plug
  and touch a radiator first**, and keep 5 volts away from the red wire: they would harm the display.
- *Put together:* first stick 30 mm of insulating tape on the upper side of the bar, at the end with the M5 holes: the bare contacts
  of the board lie above it. The bar on the cradle, from below, with 2 countersunk screws M5 x 12; both into the base, the board on
  top, the button pin into the lid, the lid on, 4 screws M2.5 x 25 from below; the plate on the bar, from above, with 2 countersunk
  M4 x 25.
- Stick clear film over the window of the display, against honey. Keep the cable off the plate.
- **Try each finished scale**, once on a cold morning and once on a warm day: calibrate (the first time only), pull the plug, plug
  in again; do both lamps light up? Press, put 500 g on: within three seconds it has to read 499 to 501 g and stay there. If it is
  further off, calibrate again with nothing touching the plate; if it still is, compare with another weight; only then change the
  bar. (The test jig in `device/build/fab/test/` finds less than half of the mistakes that can happen at soldering; do without
  it.)

**Where I decided for you**

- The green light goes out when the red one comes on. After plugging in there is no number until you press.
- A jar that you lift off and put back has its number again, as long as you have not pressed, and have not put in more than 20 g
  or taken out more than 100 g meanwhile. If the number is lost, press with nothing on the plate and put the jar on: it shows jar and
  honey together; take off what an empty jar weighs.
- The plate sits a little to the back, so that the display stays free. Stand the jar in its middle.

**What it cannot do**

- *Know every hand.* It knows one by its wavering, by 2 to 4 percent of what it presses with. An arm that rests on the plate quietly, a
  light hand (less than 50 g), and one that comes down slowly (100 g in more than a third of a second) are weighed, and you read a
  number. When the hand goes away the number is right again by itself.
- On a table that shakes slowly, by more than 1 g on the plate, it takes no zero, and a weight that is set on stays at HANDS OFF!:
  stand it on a firm one.
- Honey that runs too fast, more than about 250 g in a second, is taken for a hand.
- More than 4.5 kg on the plate, a heavy hand is enough, can bend the bar for good: then calibrate again, or change it.

**What has been played, and what nobody has tried**

- Every step of "How to use it", every line of the table but the two FAULTs, and the trial of a finished scale is played by a scenario,
  with the very program that goes into the scale; the number is held against the true weight all the time, and more than 2 g off
  is a failure. Plugging in, both lamps, calibrating, the first jar: `first-jar`; 1 kg, 2 kg, a wrong weight, calibrating again:
  `other-weights`; saved without power: `power-cut`, the plug pulled while it saves: `cut-while-saving`; every gram, green and red:
  `fill`; the next jar, a jar lifted and put back: `next-jar`; lifted slowly, held halfway, pulled at: `slow-lift`; when the number is
  lost: `lost-count`; 10 and 30 degrees: `cold-and-hot`; a bar of 350 ohm: `strong-bar`; wires off: `red-`, `green-`, `white-`,
  `black-wire-off`; a hand on the plate: `leaning`, `leant-on`; the jar set on, then honey: `jar-then-honey`; the trial of a finished
  scale: `try-out`.
- The two FAULTs were tried apart from that: a chip that does not answer in the simulation brings them up; the one about the converter takes
  ten seconds to be written. A hand on the plate, a weight set on, running honey, a jar lifted slowly and one that is pulled at were
  calculated for thirty thousand random cases each.
- *Your bars* nobody has tried. By my calculation a normal one stays within about 1 g at half a kilo, but the data sheet of such a bar
  allows it more than your 2 grams if everything goes wrong at once. That is why each scale has to be tried.
- What the simulation cannot play, and nobody has tried: soldering it, whether the printed parts fit, and how long they last; a jar that
  does not stand in the middle; a table that is not even, or that shakes (what stands above is calculated); honey that runs into
  the box.
- Two remarks of the program remain, for whoever knows electronics. A spark from your hand into the contacts of the USB socket, in dry
  winter air: whether two small resistors behind them survive it, nobody has tried. If they do not, a cable with USB-C at both ends
  brings no current any more, one with the old flat plug (USB-A) at the other end still does. And if the program in the scale ran
  wild just while the button is pressed, more current would flow through the button than it is made for: that harms the button
  and that chip, nothing else.
