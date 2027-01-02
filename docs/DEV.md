# A device that runs while it is written

`nihilo dev` builds the device or the machine of the directory, simulates it in full and goes on doing so while somebody works on it. Whatever is saved is checked,
built and running again at once, where it was before. It opens a door to all this: a page for people and a WebSocket for programs, at one address, for as many as come. They look at the
device, press its buttons, read its terminals and tell it what to do.

    nihilo dev                # time goes by the clock
    nihilo dev --steps        # time goes on when the brain has answered
    nihilo dev --bare         # no page: for brains alone, and for a small computer
    nihilo dev --ports        # its serial cables are ports of this computer as well
    nihilo --json dev         # one JSON object on each line of standard output, for a program that has started it

It prints the address, `http://127.0.0.1:PORT/WORD/`. A browser that opens it gets the page. A program takes `ws://127.0.0.1:PORT/WORD/wire`;
`build/dev/wire` holds that, and only the user who started it can read the file (on Windows whoever can read the directory). It ends when it is interrupted, or after `--for SECONDS`.

It judges nothing. `nihilo sim`, `redteam` and `fab` say whether something is right.

## What happens when something is saved

Every file of the project counts, but for `build`, `__pycache__`, `nihilo.lock`, what begins with a dot or ends with `.log`, and, except on Windows, whatever file `nihilo dev` itself writes to, and with `NIHILO_REGISTRY` the packages there. Each time is a *round* with a number, the first one is the
start. If something is saved while a round goes on, that one ends where it is and the next begins.

1. The source is **checked**. With a mistake in it the round ends here, and the last device that worked goes on.
2. Firmware and simulator are **built**. Other values of parts need no building at all.
3. The **new device gets everything that the old one got**, at the same simulated times: what was set, touched, and sent to its terminals. A scenario that is played begins again as it is in the source now. Then it takes over, at the second at which the old one was. Time
   stands meanwhile, and `redoing` tells how far it is and what it says. By the clock nobody waits longer than some 4 s for that: if it would take more, long pauses between what was done become shorter, down to 0.1 s, but none within the scenario,
   and it takes over at an earlier second. If that is not enough, only the last value of everything is set. By steps nothing is shortened, and it takes the time that it takes.
   What the new device has no place for is told, and left out. Values that were varied and snapshots are gone: the source counts.
4. The **page** is drawn: first the parts in their places, then with the tracks of the board. It moves by the wire. That of a machine has a small and quick simulation of its own as well, and one can choose.
   All that is done in the background, on Linux at a lower priority than the rest.

A device whose circuit, firmware and surroundings are as they were is not begun anew: a comment, a case, the outline of the board, a limit, a price or a sentence only change what is drawn and told.

## Asking it

`nihilo dev` in a directory where one runs already starts nothing. It asks that one what there is to say, prints at most forty lines and ends, with 0 if what was saved last runs and with 1 if it does not. That
is how a program without eyes works with it: start one in the background, and type the same after each time something was saved.

    round 7 runs, at 12.4 s by the clock
    term has said:
      tip 0 touched
    lamps: dled 0.42 mA
    set: touch.pressed 1

- The one that runs looks at the files before it answers, at every byte of them, and waits until the last round runs or cannot. Whatever was saved before the question counts.
- First comes what `nihilo check` or the compiler of the firmware has to say, in the same words; then what had been done to the last device and has no place in this one; what each terminal has said since
  somebody asked last, or, if the device is another one since, from its start on; what parts have to say; and what one sees, hears and feels from outside, by the names of `things`: lamps, displays, sounders,
  joints, what is warm, and what stands otherwise than at the start. Of anything long the end is there, and how much is missing. Lamps are the mean of the last tenth of a second; by steps nobody knows that before
  time has gone on.
- `build/dev/now.json` has the same in full, and is replaced as a whole after each round. `nihilo --json dev` prints it. `check` and `failed` have `diagnostics` and their `text`, `round` is what was saved last and
  `running` what runs, `null` or not there if nothing does; `heard` has the `text` of each terminal and how many bytes before it were `cut`; `not_heeded` the switches that the question had and that one has not.
- Another switch, such as `--steps`, changes nothing about the one that runs, and the answer says so. End that one first.
- If the one before was killed nobody waits for it: this one takes its place.

## Notes and a picture

On the page one clicks at a part, a joint or a surface and says something about it: "this is too high". It stands in `build/dev/notes.json` for whoever works on the source, a list of notes
with their `number`, the `text`, what it is `about` by its name in the source or a word such as `lid`, `from`, the file and line where that is said, and the place that was clicked at, `at_mm` in
the axes of the board or link `on`. Whoever has done what a note asks for takes it out of the file, or drops it on the page. What a package has brought is named by its file in the package.

`build/dev/now.png` is a picture of what the page shows at first, drawn without a browser each time the page is drawn: the same source gives the same bytes. Displays and lamps are dark on it, and
every joint stands where it is at the start.

## Who gets in

Whoever knows the word, 32 characters made anew each time. Only this computer is listened to; `--lan` lets the others of the network in, who
need the word as well. Nothing is encrypted, so whoever can listen to that network can read the word: use `--lan` only where you trust it.

The address has to be the number of the computer, or `localhost`, and a page of another site is refused by its origin even if it knows the word. A
page that was opened as a file gets in with the word.

If the connection of a page breaks, as that of a phone does which nobody looks at, the page says so and connects again by itself, then fetches what has changed. Only `nihilo dev` started anew has another address.

## Two kinds of time

By the clock nobody waits. The simulation keeps pace with the clock on the wall. If this computer is too slow for that, it falls behind and says so
(`pace`), it never leaves anything out. Two runs are never the same to the bit.

By steps the simulation stands still until the one who commands asks for a step, and goes on for exactly that long. The same requests of that one give
the same answers each time, however slow it is, as with `nihilo step`, as long as nobody else does something to the device.

## What goes over the wire

Text is JSON, one object in a message: requests in, one answer for each, and lines that nobody has asked for if somebody listens. The first message comes
by itself. It is the first line of `nihilo step` (`nihilo explain step`), with the names of everything, and has besides what follows. If no device has worked yet, `name` is `null`
and there are no names.

| | |
|---|---|
| `clock` | `"wall"` or `"steps"` |
| `you` | the number of this guest |
| `commands` | the number of the guest who commands, or `null`; 0 is whoever writes to one of the `ports` |
| `ports` | with `--ports`: where the port of each terminal is, else `null` |
| `rate` | by the clock: simulated seconds for each of its seconds, as `rate` below has set it; else `null` |
| `can` | which of `play`, `rate` and `go` it understands; `go` only for a machine whose source has `commands` |
| `world` | what has been done to the device and still is: the last `set`, `load`, `block` and `push` of each name. What is not in it is as at the start |
| `plays` | the `scenario` that is being played, and `until` when, or `null` |
| `seconds` | the simulated time |
| `round`, `stale` | the round that the running device is of, and whether something newer has been saved |
| `old` | whether what `runs` and whether the `page` is of other files than those that are there now. Who takes a change back has the ones from before it again, and neither is old |
| `check` | what the last check said, as below, or `null` |
| `page` | the round that the page is of, or `null` |
| `real` | the board on the cable or in the network, see "A real board", or `null` |

`protocol` is the number of these messages, 1. It stays as long as whoever understands them today goes on understanding them: new fields, new lines `told`, new kinds of `things` and new requests come
without another number, so leave alone what you do not know. Whoever is careful puts `"protocol": 1` into its first request: if `nihilo dev` speaks another one by then, the answer is an
error that says so, and nothing has been done. The page does the same the other way round.

All requests of `nihilo step` are understood. An `id` of any kind in a request stands in its answer. What cannot be done is answered with `{"error": [..]}`,
nothing has changed then, and the next request is welcome.

`step` means a little more here. Its answer has what this guest has not heard yet, since its last `step`, and nothing before its first.

- By the clock what it says happens at once, and it is answered when `seconds` have passed *since the answer before*. A brain that asks for 0.02 again and again is
  answered 50 times a second, however long it thinks in between, and at once if it is late. Another request of the same guest ends the wait: the answer to
  `step` comes early, and the new request is done at once.
- By steps time goes on by `seconds`, and only for who commands. Requests are done one after the other.

What a guest does not fetch is kept up to 1 MiB of all terminals together and 1000 lines of `log`; `lost` in an answer says how many bytes had to go.

These are only here:

| Request | What it does |
|---|---|
| `{"do":"listen"}` | from now on this guest is told without asking, see below |
| `{"do":"rows","of":["volts hub/V5","angle pivot"],"every":0.01}` | from now on a row of numbers every 0.01 simulated seconds, at the least every 0.005. With `"now":true` there is one more at once, and after each `back`, which says what is now, also if time stands still. The answer has the number of these `rows` and what stands in their `columns` |
| `{"do":"shows","of":["oled"],"every":0.05}` | from now on a picture of a display, or of a lamp with a chip of its own, whenever it shows something else, looked at every 0.05 simulated seconds at the least. The first one comes at once. The answer has a number as that of `rows` |
| `{"do":"sees","of":["eye"],"mode":1,"one_in":5}` | from now on every fifth picture of a camera, see "Cameras". Without `mode` it is its first one, without `one_in` every picture; `"light":50` is another light, lx, and `"noise":false` and `"exposure":false` leave these out. The answer has a number as that of `rows` |
| `{"do":"stop","rows":1}` | no more of these rows or pictures |
| `{"do":"take"}`, `{"do":"give"}` | take the command, and give it back |
| `{"do":"restart"}` | the device begins anew at 0 s, and nothing has been done to it. There is one device for all: whoever looks on is back at 0 s, too, and so it is with `back` and `play` |
| `{"do":"play","scenario":"squat"}` | it begins anew and plays this one of `scenarios`, as `nihilo sim` does but without judging: what it expects is not looked at. Meanwhile everybody may do as always. When it is over time goes on. `null` is `restart` |
| `{"do":"rate","rate":0.25}` | by the clock: so many simulated seconds for each of its seconds, up to 100, if this computer can. 0 halts it: what is done then is done at once, and the device notices when time goes on |
| `{"do":"now"}` | what `build/dev/now.json` has, see "Asking it", once everything runs that was saved before this request, or cannot run |
| `{"do":"arrange","text":"tabs = [\"run\"]"}` | writes this as `view.toml` beside `nihilo.toml`, which says how the page is arranged (`nihilo explain T021`). Not with `--lan`: only who sits at the source changes it |
| `{"do":"notes","add":{"text":"this is too high","about":"hub/sw","from":"hub/hw/main.nhl:50"}}` | writes down what somebody says about something, see "Notes". `"drop":3` takes the note with that number away, and without both the answer just has all `notes` |
| `{"do":"page","blocks":["scene"]}` | what the page is drawn from, the object in its `<script id="data">`: these blocks of it, or all without `blocks`. It is in `page`, and `round` says which it is of |

## Rows

A row is a binary message, everything with the least byte first:

| Byte | |
|---|---|
| 0 | 1: a row of numbers; 2: a picture of a display, see below; 3: one of a camera, see "Cameras". Leave alone what begins with something else |
| 1 | 0 |
| 2, 3 | which rows, whole number |
| 4 to 7 | how many numbers |
| 8 to 15 | simulated seconds, 64 bit floating point |
| 16 .. | the numbers, 32 bit floating point |

They stand in the order in which `of` asks for them, called as after `expect`, in SI units and temperatures in °C:

| `of` | |
|---|---|
| `volts NET` | |
| `temperature PART` | of a part whose model tells it |
| `current PART` | A through its first element, or into the supply pin of a chip: the mean since the row before |
| `light LAMP` | the same of a light-emitting diode: as an eye sees one that flickers |
| `sound SOUNDER` | Hz of the tone that its pins make, or 0 |
| `angle`, `speed`, `torque JOINT` | rad, rad/s, and N m of the gear; of a slide `position`, `speed` and `force` |
| `height`, `tilt`, `ahead`, `aside` | of the base of a machine that nothing holds |
| `real NUMBER` | what the board on the cable has said last, by the name that its program gives it, such as `real volts V3V3`; NaN as long as nobody says it, see "A real board" |
| `base` | seven numbers: where it is, `x`, `y`, `z`, and how it is turned as a quaternion, `w`, `x`, `y`, `z` |
| `place THING` | the same seven of something `loose` in the `scene`; its `height`, `tilt`, `ahead` and `aside` stand behind its name, as `height cup` |

A picture has 2 in byte 0, the bytes of a pixel in byte 1, 1 for grey or 3 for red, green and blue, in bytes 2 and 3 which `shows` it is of, in 4 to 7 its place in `of`, in 8 to 15 the simulated seconds,
in 16 and 17 its width and in 18 and 19 its height; then come its rows from the top down, each from left to right.

The bodies are at most half a millisecond older than the row. What is not known, or not yet, is no number (NaN). Whoever is too slow
for its rows misses some of them; text never gets lost. Nobody is put out for thinking long, only whoever leaves more than 256 messages of text lying: who then
reads on within a minute finds them all, and behind them the end of the connection with the code 1013 and why. Read while you think, in another thread: some libraries hang
up by themselves if nobody reads, the `websockets` of Python after 20 to 40 s, unless it was told `ping_interval=None`.

## Cameras

A camera is a part with a `lens`, see [PACKAGES.md](PACKAGES.md), in a device that sits on a link of a machine. `cameras` of the first message has them, each by the name of its device, or
as `UNIT/PART` if that has several:

    "cameras": {"eye": {"on": "head", "late": 0.06, "light": 300, "modes": [{"size": [1920, 1080], "rate": 50, "focus": 1478.3}]}}

`on` is the link that carries it, `late` the seconds that a picture takes to whoever looks (`late 60ms` of the device in the source, else 0), `light` the lx on what it looks at (`light 300lx` of the scene, or `null` if its package does not know what light does to it), `rate` its pictures a second, and `focus` the pixels from the middle of the picture to what is seen at 45 degrees beside it: what is `x` to the right, `y` up and `z`
ahead of the glass is `focus * x / z` to the right of the middle and `focus * y / z` above it. The angle of the lens across the picture gives that number, and pixels are square.

A picture is a binary message as those of `shows`, with 3 in byte 0: red, green and blue of each pixel, as a screen wants them. It has megabytes, more than many
programs take without being told: `connect(at, max_size=None)` with the `websockets` of Python. The first one is taken at once, the others at whole multiples of
`one_in / rate` simulated seconds, and each comes `late` after that; bytes 8 to 15 say when it was taken. They show the scene of the page, bodies, boards and what stands in the
`scene` of the machine, where the bodies are then, and each is drawn on the processor of this computer:

- They are as bright as its exposure makes them: it looks longer, until its next picture at the longest, and then amplifies, until a picture has 16 % of full light in the mean, as the software of the Raspberry Pi does. Before the bright page of the lever, at
  100 pictures a second, that is 10 ms and a gain of 1.2 in 300 lx, and something white scatters by 2 % of its brightness; in 20 lx no more gain than 16 is left, and it scatters by 9 %. The noise of a picture is that of its camera and its time: the same run has the same.
  `"noise": false` and `"exposure": false` in the request take away either, and with both a picture is as the page has it.
- By steps none is left out. Pictures come before the answer to the `step` in which they arrive, and time stands still while they are drawn, while somebody has not fetched them, and after something has
  been saved until its scene is there. But nobody waits for ever: who lets all four lie that are on the way, and for 5 s takes nothing of them, gets no more, and is told `ended` even if they do not listen; `sees` asks anew. The same source and the same steps give the same bytes; a board whose tracks have been found in the meantime looks different from one without.
- By the clock the machine goes on and answers while a picture is drawn. What the same cameras take before it is done is left out, and who has not fetched the last four pictures misses the next; the time in each
  tells which. Drawing takes processors from the simulation, and `pace` tells how much: ask for a smaller mode or fewer of them. After something has been saved that changes the machine, pictures begin again when its page is drawn; a program of yours beside it stops none.

With `--bare` there are no pictures. If the machine that runs has no page, a listener is told `ended`.

A person sees the same under "Camera" on the page, among what is running: whoever opens it asks for the smallest mode of that camera, five pictures a
second, and whoever closes it asks for no more.

## Programs that only know of ports

    nihilo dev --ports

A program such as LeRobot opens a serial port and knows nothing of a wire. With `--ports` each serial cable of the simulated device that ends at a computer is one, as with `nihilo sim --live`:
`build/live/term` for the terminal `term`, a pseudo terminal on Linux and macOS; Windows has none, and the file there holds a port of TCP. People look at the page while that program moves the machine.

- All that write to ports together count as one more guest, number 0, who commands from the first byte on until nothing has been written for a second. While somebody else commands, a click on the page
  is enough for that, what is written goes nowhere, and a line `ports` with `refused` and `who` says so once. It is not kept for later.
- The cable stays plugged in when something is saved: the new device has got all bytes that the old one got, and what is written while it takes over is lost.
- Another rate than that of the source is told of, as nothing would be understood at a real one. By steps there are no ports, for whoever opens one goes by the clock. The names go when `nihilo dev` ends by itself.

## A real board

    nihilo dev --device /dev/ttyACM0       # or COM3; --baud 921600 if its firmware does not say 115200

The board stands beside the simulated device, which runs on as always. **As long as nobody holds the button of the page it is only looked at**: all that goes to it is the question who is there. Its firmware has to use
[firmware/live](../registry/firmware/live/live.h), which says some numbers with the names that they have here, `volts V3V3` or `angle pivot`, and whatever else people are to read. No real board has done so yet
(docs/STATUS.md). [examples/truth/rp2040-live](../examples/truth/rp2040-live/README.md) is made for the first one: a small board from a shop, no soldering, and nothing that moves.
[examples/truth/rp2040-servo](../examples/truth/rp2040-servo/README.md) is for what comes after it: a ring of lights, and then the first thing that moves, a small servo.

**A program for the RAM through that very cable.** `nihilo dev --device COM5 --load` first hands the program of the source to the boot loader that ST has put into its chips (application note AN3155), waits up
to a minute for somebody to press the reset of the board, asks which chip it is, writes the program into the RAM, reads it back and starts it. Of the commands of that boot loader it knows those five things
and none that erases, writes a flash or changes a protection. It needs `memory = "ram"` in `nihilo.toml` and a package that names the boot loader; so far that is the STM32F103, see
[examples/truth/stm32f103-live](../examples/truth/stm32f103-live/README.md). With the supply the program is gone.

- `rows` has its numbers beside the simulated ones: `{"do":"rows","of":["volts V3V3","real volts V3V3"],"every":0.01}`. Each row has what the board said last. The two part in time, for nobody tells the
  simulation what happens to the board.
- `real` in the first message, and a line `real` for whoever listens each time something about it changes, has `is`: `closed` if the port cannot be used, with the `error`; `silent` if nobody says who is there;
  `stranger` if it speaks another version; `here`. Then there are the `channels` with `name` and `unit`, the last `values`, the `seconds` of the board's own clock that they are of, and their `age`. The
  line comes only when something changes, not for each number.
- `real-says` has the last `values`, in the order of `channels`, and their `seconds`, at most 20 times a second by the clock on the wall: the board does not wait for a slow simulation, but `rows` go by simulated
  seconds.
- `right` is `true` if the board runs just the program that the source makes now: it says a sum over itself. Save another source, and it is `false` until the board has that one. Its numbers come all the same.
- `real-heard` has text for people from the board, `heard`, bytes in hexadecimal.
- `now` and a second `nihilo dev` have the same with what the simulation has for each number, `simulated`: `the board on COM3: it runs the program of this source: volts V3V3 3.29 V (simulated 3.3)`.
- Whoever pulls the cable gets `closed`, and NaN in the rows. The port is tried again each second. **Some boards start anew whenever a program opens their port**, as with every serial monitor: mind that where something
  can move.
- What a board says is what its program believes; nobody has measured it. A sensor that is mounted wrong agrees with itself.
- `record` is the file into which all of it goes, see below.

**Orders.** `{"do":"order","numbers":{"speed left":1.5,"speed right":-1.5}}` sends up to 12 numbers to the board by their names, which get to its program at one moment, `live_told()`.
`{"do":"order","send":"31"}` sends up to 64 bytes in hexadecimal instead, words that only this program knows, `live_get()`. Either goes out only if three things hold at that moment:

1. A person holds the button on the page, on the computer that has the cable. No program can press it: the page gets a word for it that is not in `build/dev/wire` nor in any message, and none that comes from another
   computer gets it. That keeps mistakes away, not a program of this computer that means to deceive: it could play the page.
2. The guest commands, see "Who commands". If it says nothing for a second it does so no longer, and the button has to be pressed once more, too.
3. The board answers, and runs the program of this source.

The program says which numbers it takes, `takes` of `live_setup`: `real` has a list `takes` of them with `name`, `unit`, `least` and `most`, which may change while it runs, and `hears`, whether it takes words. No other name and
no number beyond its limits is sent, and then none of the others in that order either. The board looks at each of them once more before its program gets it.

If one of them does not hold the answer is `T019` with the reason, and nothing is kept for later. Else it has the number of the `order`, and a line `real-order` tells whoever listens whether the board has `taken`
it, and if not the `error` with the reason, which the page shows. An answer is waited for up to a second, and meanwhile the order is said again every 0.2 s as long as the button is held, for something on the line may have spoiled it: the board does one that comes twice once. If none comes, or the cable is pulled or the board starts anew before it, `taken` is `null`: the order may have been taken or not. The next order goes out only after that. `button` in `real` says how it stands: `free`, `pressed` as long as the board has not answered that it knows, `held` when it has, and `unanswered` when it has not for a second, and then nobody knows; `held` is `true` for the third of them alone. `stopped` says that a sign of it came too late and the board has stopped by itself; it is
`false` again once the button has been pressed anew.

When one of the three ends, the board is told so at once: `live_ordered()` is false from then on, and its firmware does what it does without orders, which it has to do by itself. If the page, this program or the computer hangs, the last sign is
missing: the page is waited for 0.25 s, this program 0.3 s by the board, unless its source says otherwise. **After that, and after a reset, a board that has lost its supply, a pulled cable or a broken connection of the page, the button has to be let go and pressed once more**, also if the finger has stayed where it was. The next sign of a press that counts no more is refused with `T019`, and the page says so. That holds for a single
late sign, too, whatever held it up: the board says that it has stopped by itself, the page shows it, and an order is refused with `T019` until then. If this program has let go first, for the signs of the page were missing and not the cable, the page says that the button counts as let go instead. What had been ordered before is not done again. The simulated device gets nothing of all this. **This is no emergency stop**: a machine that can hurt somebody has one with a wire of its own, which works when everything here has failed.

**The record.** From the moment a board has said who it is, all that it says and all that goes to it is written to `build/dev/real/1.jsonl`, the next time to `2.jsonl`, whatever its program is. Then

    nihilo compare build/dev/real/1.jsonl            # and the name of a scenario, if the bench has to do something

starts a simulated board, sends it the same bytes when its own clock is where that of the real one was, and compares every number by its name. How much each may differ says `tolerances.txt` beside
`nihilo.toml`, a line such as `volts* 1%` or `angle pivot 0.02`; without one nothing may.

- When an order got to the board is known to a few hundredths of a second only. So a number counts as the same if the simulated board says it, within the tolerance, at most 0.05 s earlier or later.
  The record has the answers of the board among its numbers, in their order: what it has answered before a number it has done before that number, and so does the simulated one. Letting go of the button
  has no answer. If an order and the end of it lie between the same two numbers, or if the button is let go a few milliseconds before one, the two boards may differ in that one.
- Where the board has stopped by itself, for a sign of the button came too late, the simulated one is made to stop at the same moment: what the computer sent then gets there only afterwards. It is taken that the
  board waits 0.3 s, as `firmware/live` does if its program says nothing else. If the two still stop a different number of times there is a warning.
- Each start of the board in the record is compared with a start of the simulated one. If the record begins while the board has been running already, there is a warning: what had been done to it before is in no
  record. Reset it while `nihilo dev` runs, and the record has all. A machine always begins in the pose of its source, or of the scenario.
- Both sides are what the *program* believes. That they agree says that the model of the device is right as far as its own sensors can see, and no more.
- Text for people is written down, and not compared.
- Each line of the record is one of JSON with `at`, seconds of this computer, and one of `here` (`program`, the sum that the board says over itself, `right`, `starts` and the names and units of its numbers),
  `row` (`seconds` of the clock of the board, `values`), `sent`, `order` (`send`, with `numbers` if it had names), `text` (bytes in hexadecimal), `stopped`, `restarted` and `gone`. The first line says what it is. After 512 MiB no more is written, and that is said.

**Without a cable.** `nihilo dev --device 192.168.3.112:3333` looks at a board that waits in the same network for a connection of TCP. The frames are those of the cable, and so are the numbers on the page, the
record and `nihilo compare`. Three things are different:

- **It is only looked at.** There is no button, and an order is answered with `T019`. The board refuses too: its program sets `look_only` of `firmware/live`, whoever may be at the other end.
- **Everybody in the network can read what it says**, for nothing is encrypted, and everybody can connect. One computer at a time: a second one is turned away, and `error` of `real` says so. A computer that
  says nothing for 3 s loses its place; `nihilo dev` says a byte every second.
- The connection is opened anew when nothing has come for 5 s, and tried again each second when it is gone. `far` in `real` is `true`, and `look_only`.

[radio/esp-at/test/live](../registry/radio/esp-at/test/live/main.c) is such a program: a controller, and beside it a module with Espressif's AT firmware. To try it without a board:

    cd registry/radio/esp-at/test/live
    nihilo sim alone --live                     # says: `pc` is a computer in the network of the device .. --device socket://127.0.0.1:40123
    nihilo dev --device socket://127.0.0.1:40123    # in another terminal, with that number

`pc` is a `WlanDoor` of `world/wlan`, a computer in the simulated network that calls the device. Its port is one of 127.0.0.1, which no other computer reaches. `set pc.delay 100ms` at the terminal `control` makes the
network slow, and `set pc.held 1` holds everything up until `set pc.held 0`. That is what a radio does to numbers; how often a real one does it nobody knows from here. The model of the AT firmware follows its guide
and has never been compared with a module, and no real board has been reached through any network ([LIMITS.md](LIMITS.md)).

*A bare ESP32-C3 with ESP-IDF*: described only, **neither built nor tried**, and the simulation has no radio to try it with. `live.c` and `live.h` are plain C and need of `hal.h` only `hal_millis()` and `hal_micros()`, which
a header of that name can take from `esp_timer_get_time()`. The program joins the network, switches the saving of power off with `esp_wifi_set_ps(WIFI_PS_NONE)`, or numbers wait for the next beacon, listens on a port, and
accepts one connection. What `recv` brings goes to `live_byte()`, `put` hands to `send`, and `look_only` is set after `live_begin()`. Such a program has no sum of a source of Nihilo: `nihilo dev` says that it runs another
program, and shows its numbers all the same.

## What a listener is told

Lines that no request belongs to; `told` says what about:

| `told` | |
|---|---|
| `heard` | `heard` and `log` as in the answer to `step`, at most 20 times a second |
| `commands` | `who` commands now, or `null`, and who did `before` |
| `ports` | the `ports` that a device that has just taken over has, if they are others, or an `error`; or what was written to a port goes nowhere, `refused`, since guest `who` commands; or `text` about a rate |
| `notes` | somebody has left a note or taken one away: all `notes` that there are now |
| `pace` | by the clock, once a second: simulated seconds for each second of the clock, as many as `rate` says if it keeps up |
| `rate` | `who` has set another one |
| `did` | `who` has done something to the device, `null` for a scenario: `set`, `place`, `load`, `block`, `push` as in the request, whatever there was of it. All that one has done within 50 ms, or by steps until the next answer, is in one line, and whoever did it hears it as well |
| `played` | the `scenario` is over |
| `back` | somebody has gone back to a snapshot or to the start; the time is an earlier one. With `world` and `plays` as in the first message, and so has `new` |
| `changed` | something was saved: `files`. Whatever is shown is old from here on, as `old` says: `runs` until `new` or `same`, `page` until a `page` that lacks nothing |
| `check` | the source is `ok` or not, with `diagnostics` as `nihilo check` has them (`subject` names parts and nets, `span` the place in the source), and `took`, in seconds |
| `failed` | something could not be done at this `step`, `"build"`, `"run"` or `"page"`, with `diagnostics`. After `"run"` nothing runs until something else is saved |
| `new` | another device has taken over: `hello`, its first line of `nihilo step` and what it `can`; `seconds`, and where the old one `was`; what was `left_out`; `took`, from saving to now. `heard` and `log` are what it has said since *its* start |
| `redoing` | the new device is on its way there: it is at `seconds` and goes on `until`, and has `heard` this so far |
| `same` | what was saved makes no difference to what runs, which goes on. `hello` has what is told about it now |
| `real`, `real-says`, `real-heard`, `real-order` | something about the board on the cable, and what it says to people, see "A real board" |
| `ended` | these `rows` come no more, for the new device has not what they were about or, by steps, nobody has fetched their pictures, and `why`. The others go on |
| `page` | the page has changed: `has`, the blocks that have something else in them than before, and `lacks`, what is still to come: `layout`, the tracks of the board. A block that is not there yet is in neither and `null`: what it held before is old, and nothing better is known. `module` in `has`, which only a machine has, says that the simulation of the page is another one: its bytes, a module of WebAssembly, are at the address of the page with `module` behind it |

`changed`, `check`, `failed`, `redoing`, `new`, `same` and `page` have the number of their `round`. With `--json` they stand on standard output as well.

## Who commands

One at a time tells the device what to do: bytes into its terminals (`send`, `go`), a step by steps, `keep`, `back`, `restart`, `play`, `rate`, `vary` and `counts`. The first who does it commands, and
the others are refused, with the number of who does. `take` takes the command from whoever has it.

By the clock, whoever commands and says nothing for one second commands no more; whoever waits for the answer to a `step` is not silent. By steps nobody is in a hurry. Who leaves
does not command either. Nothing is sent to the device in the name of who fell silent: its own firmware has to notice, as it has to with a cable that is pulled.

What the world does everybody may do at any time, and nobody has to ask who commands: `set` presses buttons, pulls plugs and hits the emergency stop, `touch` pushes and holds.
So a stop always gets through.

## A whole program

It holds the button of `examples/lever` for a while and prints what its hub says and where its pivot stands. It needs the package `websockets`. Start
`nihilo dev --bare` in that directory, and this in another terminal in the same directory.

```python
import json
import struct

from websockets.sync.client import connect

with connect(open("build/dev/wire").read()) as wire:
    names = json.loads(wire.recv())
    print(names["name"], names["clock"], names["terminals"])

    def ask(**request):
        wire.send(json.dumps(request))
        while True:
            message = wire.recv()
            if isinstance(message, bytes):
                kind, _, rows, count, seconds = struct.unpack_from("<BBHId", message)
                print(f"{seconds:.2f} s", *(f"{x:.3f}" for x in struct.unpack_from(f"<{count}f", message, 16)))
            elif "error" in (said := json.loads(message)):
                raise SystemExit(said["error"][0]["message"])
            else:
                return said

    print(ask(do="rows", of=["angle pivot", "speed pivot"], every=0.1)["columns"])
    for pressed in [0, 1, 0]:
        said = ask(do="step", seconds=0.3, set={"tip/touch.pressed": pressed})
        print(bytes.fromhex(said["heard"].get("hub/term", "")).decode())
```

`python/nihilo_gym` in the repository of Nihilo has all this as a class: `Live()` has the same calls as `Simulation`, which starts `nihilo step`. So a brain that has learnt with the one walks with the other,
while people look on.

## A program that looks

`examples/brain/look` is a camera on a bus servo before a table with a cup. Start `nihilo dev` in that directory and this program, `look.py`, beside it: the camera turns until the cup is in the
middle of its picture. Move `cup` in `hw/main.nhl` to `at 420mm -100mm 60mm` and save: it has lost the cup, turns back towards the middle, and finds it.

```python
"""Turns the camera towards whatever stands on the table: `nihilo dev` runs in this directory, and this beside it."""

import json
import math
import struct

from websockets.sync.client import connect


def goal(angle):
    """For a bus servo of Feetech with the number 1, from register 40 on: motor on, acceleration, and where to in 4096 steps a turn."""
    body = struct.pack("<BBBBBBH", 1, 7, 3, 40, 1, 50, round(2048 + angle / math.tau * 4096))
    packet = b"\xff\xff" + body + bytes([~sum(body) & 255])
    # `hub` of the bench reads digits from its terminal and puts them on the wire of the servo, and a step wants the bytes of a terminal as digits, too.
    return packet.hex().encode().hex()


# A picture has megabytes, more than `websockets` takes without being told.
with connect(open("build/dev/wire").read(), max_size=None) as wire:
    focus = json.loads(wire.recv())["cameras"]["eye"]["modes"][1]["focus"]
    wire.send(json.dumps({"do": "sees", "of": ["eye"], "mode": 1, "one_in": 40}))
    wire.recv()
    angle, picture = 0.0, None
    while True:
        wire.send(json.dumps({"do": "step", "seconds": 0.4, "set": {"bench/source.volts": 12}, "send": {"bench/hub": goal(angle)}}))
        while isinstance(said := wire.recv(), bytes):
            picture = said
        if "error" in json.loads(said):
            raise SystemExit(said)
        if not picture:
            continue
        width, height = struct.unpack_from("<HH", picture, 16)
        # One row of pixels, a little above the middle; the first of three bytes is red. Behind the table it is bright: how bright hangs on the exposure.
        row = picture[20 + 3 * width * (height // 2 - 20) :][: 3 * width : 3]
        dark = [x for x, red in enumerate(row) if red < 0.75 * max(row)]
        if dark:
            # What is right of the middle is to the right, and that is less. Half of the way: the picture may be from before the last turn.
            angle -= math.atan((sum(dark) / len(dark) - width / 2) / focus) / 2
        else:
            # Back towards the middle, from where one sees the whole table.
            angle /= 2
        print(f"{'there it is' if dark else 'nothing there'}, camera to {math.degrees(angle):.1f} degrees", flush=True)
```

It finds the cup because nothing else in this scene stands before the bright background; a real room needs a real eye, such as a network that has learnt what a cup is. All else stays: the
time and the size of a picture, `focus` that makes degrees out of pixels, and orders that go back.
