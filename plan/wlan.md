# A real device beside the simulated one, without a cable

Asked for on 28 December. **Looking is built, see docs/DEV.md, "Without a cable"; moving waits until a radio has been measured.** No real board and no real radio was part of it.

**What there is.** The simulated ESP32-C3 has no radio: what Espressif's own software sends with is a closed library on
registers that nobody describes. What the simulation has is `radio/esp-at`, the same module with Espressif's AT firmware beside a
controller, and `world/wlan`. So the test device is a controller with `firmware/live` and that module. The library is
plain C and will also do inside a program of ESP-IDF on a bare ESP32-C3, but no simulation of ours can show that.

**Looking (step 1).** The frames stay as they are, over TCP. No WebSocket: `nihilo dev` talks to the device, not the browser.
The device listens, and `nihilo dev --device HOST:PORT` connects; whoever comes second is refused. It took three things:
`AT+CIPSERVER` in the model and driver of the module, a door from `world/wlan` to a port of this computer (127.0.0.1 only),
and TCP in `port.rs`. Orders are refused at both ends: by `nihilo dev`, which says why, and by the library, which is told
that it lies in a network. Everybody in the network can read the numbers; docs/DEV.md has to say so.

**Does 0.3 s hold?** A sign goes out every 100 ms, so over TCP, which keeps the order, one that is more than 200 ms late stops the machine.

| Known | Number | From |
|---|---|---|
| a round trip in a large campus network | median 3 ms, 90 % within 20 ms, 99 % within 250 ms | WiFiSeer, MobiSys 2016, abstract |
| how long an access point waits for the air, in an experiment | more than 200 ms once in 10,000 times | arXiv 2603.16119, introduction |
| a segment that is lost for good, under Linux | at least 200 ms until it is sent again, if nothing else notices | Google, "A Brief Look at Tuning TCP Retransmission Behaviour" |
| a station that saves power, which is the default of ESP-IDF | waits for the beacon it wakes at; on that campus there is one each 100 ms | ESP-IDF, "Wi-Fi Performance and Power Save"; WiFiSeer 2.1 |

On that campus about one sign in a hundred would be too late: up to six false stops a minute, fewer if the late ones come together.
A quiet home should be much better, but none of these sources says how much. So: no saving of power, signs by UDP, where a
late one does not hold up the next, and **the 0.3 s stay**. If it stops too often, the answer is a cable, not a longer time.

**Moving (step 2, later).** Hand on the button and 0.3 s as over the cable, and besides:
- The key is 128 random bits, made by `nihilo dev` and given to the device **once, over the cable**. A short word would not do:
  who listens to one greeting can try all of them at home. It lies in the settings of the user and in the flash of the device, never in a source, a record, a
  log or on the page.
- Each side sends a random number; HMAC-SHA-256 of both gives a key for this connection. Every sign and order carries a counter and an HMAC. What is
  old, repeated or changed does not count. The key itself never travels.
- One computer at a time; another is let in only when the first has been silent for 0.3 s, and then nobody holds the button.
- HMAC is compared with the examples of RFC 4231, replay and forgery are tests of their own.

A machine that falls when it stops, like the duck, does not belong on a radio in either step.

**What only a real board tells:** how often a radio is late in a real room, with other devices in it; whether the AT firmware answers as its guide
says, for the model has never been compared with one; whether a motor beside the antenna disturbs it. The door gets two
settings, a delay and a hold-up, so that the simulation shows what happens at 200, 250 and 300 ms, but not how often that is. With the button and the board on the cable, `crates/nihilo/tests/port.rs`: a hold-up of
200 ms never stops it, one of 300 ms always, and 250 ms does or does not, depending on when it begins.

**Order.** Looking by radio: there. Then `stm32g4-live`, the like of `rp2040-live` for a NUCLEO-G431RB: all our joints run on that chip, and no
real one has run a line of ours. In its RAM only, so that what the board came with stays; the package has no `ram-script` yet; it waits for a board. Then a program that counts late signs on a real radio, once somebody has agreed to connect one. Then moving, if those numbers allow it.
