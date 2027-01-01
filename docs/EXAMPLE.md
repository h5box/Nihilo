# A whole device to copy from

A button switches a light, and a serial port tells a computer. `nihilo init lamp`, then these two files in place of those that it made, and `nihilo sim` passes.

`hw/main.nhl`:

```
// Lamp: a button switches the light, and a serial port says so.

use mcu/ch32v003
use power/usb-c-3v3
use led/indicator
use switch/ts1187a
use connector/header
use diode/esd5z5v0
use world/usb-host
use world/terminal

device Lamp {
    brief "A light that a button switches"

    net VBUS 5V
    net V3V3 3.3V
    net GND ground

    usb: UsbPower
    usb.vbus -- VBUS
    usb.v3v3 -- V3V3
    usb.gnd -- GND

    mcu: Ch32v003
    mcu.VDD -- V3V3
    mcu.VSS -- GND

    mcu.out(light) -- rled: Res(1k) -- led: Led(green) -- GND      // BOARD_LIGHT in the firmware
    mcu.in(key) -- sw: Button -- GND                               // BOARD_KEY

    link: Header4                                                  // where the cable of the computer is plugged in
    mcu.uart(serial).tx -- rtx: Res(1.2k) -- link.P2               // BOARD_SERIAL; 5 V on the wrong contact stay harmless
    mcu.uart(serial).rx -- rrx: Res(4.7k) -- link.P3
    link.P1 -- GND
    link.P2 -- dtx: Esd5z5v0 -- GND                                // whoever plugs in may carry 8 kV
    link.P3 -- drx: Esd5z5v0 -- GND
    V3V3 -- rbleed: Res(3.3k) -- GND                               // with rrx: the cable must not feed the device

    harness {
        host: UsbHost
        host.cable -- usb.cable
        term: Terminal(115200baud)
        link.P2 -- term.RX
        link.P3 -- term.TX
        link.P1 -- term.GND
    }

    board {
        size 40mm x 30mm
        corner 2mm
        screws "M2.5" inset 3.5mm
        place usb.j edge bottom
        place link edge top
    }

    enclosure { wall 2mm }

    limits {
        quantity 10
        ambient 0C..40C
    }
}

scenario a-press for 3s {
    expect volts V3V3 3.2V..3.4V from 400ms
    expect term "ready" by 500ms
    expect current led ..10uA from 500ms to 1s
    at 1s press sw
    expect term "on 1" by 1.1s
    expect current led 0.5mA..3mA from 1.1s to 2s
    at 2s press sw
    expect term "off 2" by 2.1s
    expect current led ..10uA from 2.1s
}
```

`fw/main.c`:

```c
#include "board.h"
#include "button.h"
#include "hal.h"
#include "hal_text.h"

int main(void) {
    static button_state key;
    bool lit = false;
    int count = 0;
    hal_pin_mode(BOARD_LIGHT, HAL_OUT);
    button_init(&key, BOARD_KEY, HAL_IN_PULLUP);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, "ready\n");
    for (;;) {
        if (button_pressed(&key)) {
            lit = !lit;
            hal_pin_write(BOARD_LIGHT, lit);
            char room[32];
            hal_text t = HAL_TEXT(room);
            hal_text_add(&t, lit ? "on " : "off ");
            hal_text_add_number(&t, ++count, 0);
            hal_text_add(&t, "\n");
            hal_uart_puts(BOARD_SERIAL, t.text);
        }
        hal_sleep_ms(2);
    }
}
```

What people stumble over here:

- **Every wire needs `--` and a second end.** `mcu.uart(serial).tx -- ..` both wires the port and gives it the name `BOARD_SERIAL`; `nihilo explain board.h` lists the names of your own source.
- **There is no `printf`.** `hal_uart_puts()` sends a text, `hal_text.h` puts numbers into one. What the device has said stands below `term received` after `nihilo sim`, and on the page of `nihilo dev`.
- **A button bounces** for some milliseconds, here as on the bench. Who reads the pin itself counts one press several times; `button_pressed()` counts it once. The loop has to ask it every few milliseconds, so it never sleeps longer.
- **The cable of a computer feeds the device** through the protection of the RX pin while USB is unplugged: it holds the supply at some 2.5 V, and then a USB-C source does not switch on. `rrx` and `rbleed` prevent it.
- **The terminal needs a plug.** One that is wired to the pins of the controller works in the simulation, but the board that is built has only test points there.
- **A plain `Led` shines while current flows**, so a scenario says `expect current led`; `expect lit` is for displays and coloured lights.
- To wait: `hal_sleep_ms()`. To do something at a steady pace: compare `hal_millis()`, or `hal_every()` on the chips that have it.

`nihilo explain language` is the whole language, `nihilo explain hal` all functions.
