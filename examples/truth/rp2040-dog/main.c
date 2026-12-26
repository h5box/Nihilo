/* Does the watchdog of an RP2040 bite? Its time was seen to stand still after a start from the RAM, whatever was tried
 * (dog_wakes_ in ../records/rp2040-exact-2-silicon-b2.txt). This program lies in the RAM too and lets itself be reset:
 * the upper scratch registers of the watchdog tell the ROM to begin it anew, DS 2.8.1.1, as they did when the ROM
 * began it the first time. What it has found stays in a part of the RAM that nobody clears, and in the end the
 * computer hears it at a serial port over USB, again every two seconds. Half a minute later the chip is the drive
 * RPI-RP2 again.
 *
 * It writes no flash, leaves the core voltage alone, stays at 125 MHz and drives no pin. */
#include <stdbool.h>
#include <stdint.h>

#include "board.h"
#include "hal.h"
#include "hal_usb.h"
#include "rp2040.h"

#define REG(address) (*(volatile uint32_t *)(address))
#define SET(address) REG((address) + 0x2000)
#define CLEAR(address) REG((address) + 0x3000)
#define ON BIT(30)
#define TRIGGER BIT(31)

/* Each may end with a reset; the next life goes on with the one after it. */
enum { BY_HAND, FED, HUNGRY, NO_MORE };
static const char *const stages[] = {"by_hand", "fed", "hungry"};

/* From one life to the next */
static struct {
    uint32_t magic, lives, stage, waited_us, length;
    char text[4096];
} kept __attribute__((section(".noinit")));
#define KEPT 0x646f6721u

static void put(const char *s) {
    for (; *s && kept.length < sizeof kept.text; s++)
        kept.text[kept.length++] = *s;
}
static void say(const char *group, const char *name, uint32_t value) {
    char digits[14];
    int at = sizeof digits - 1;
    digits[at--] = 0;
    digits[at--] = '\n';
    digits[at] = '\r';
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    put(group);
    put(name);
    put(" ");
    put(digits + at);
}
static void say_life(const char *name, uint32_t value) {
    char group[] = "life_0_";
    group[5] = (char)('0' + kept.lives);
    say(group, name, value);
}

/* ------------------------------------------------------------- the next life */

/* What the ROM looks at after a reset that was none of the supply. It clears the first of them itself. */
static void comes_back(void) {
    extern const uint32_t _estack[];
    extern void rp2040_ram_start(void);
    uint32_t entry = (uint32_t)rp2040_ram_start | 1, stack = (uint32_t)_estack;
    REG(WATCHDOG_SCRATCH(4)) = 0xb007c0d3;
    REG(WATCHDOG_SCRATCH(5)) = entry ^ (0u - 0xb007c0d3u);
    REG(WATCHDOG_SCRATCH(6)) = stack;
    REG(WATCHDOG_SCRATCH(7)) = entry;
}

static void off(void) {
    CLEAR(WATCHDOG_CTRL) = ON;
}

/* Until a reset or the end, noting how far it came */
static void waits_ms(uint32_t ms, bool feeds) {
    for (uint32_t began = hal_micros(); kept.waited_us < ms * 1000;) {
        kept.waited_us = hal_micros() - began;
        if (feeds)
            hal_watchdog_feed();
    }
}

static void looks(void) {
    say_life("reason", REG(WATCHDOG_REASON));
    say_life("ctrl", REG(WATCHDOG_CTRL));
    say_life("psm_wdsel", REG(PSM_WDSEL));
    say_life("scratch4", REG(WATCHDOG_SCRATCH(4)));
    /* Two for each microsecond, if it runs; from 2 s on it is far from its end */
    REG(WATCHDOG_LOAD) = 4000000;
    SET(WATCHDOG_CTRL) = ON;
    uint32_t loaded = REG(WATCHDOG_CTRL) & 0xffffff;
    hal_delay_us(1000);
    uint32_t later = REG(WATCHDOG_CTRL) & 0xffffff;
    off();
    say_life("loaded", loaded);
    say_life("counts_in_1_ms", loaded - later);
}

static void tries(uint32_t stage) {
    comes_back();
    kept.waited_us = 0;
    if (stage == BY_HAND) {
        REG(PSM_WDSEL) = 0x1ffff & ~3u; /* all but the two oscillators, as hal_watchdog_start() */
        SET(WATCHDOG_CTRL) = TRIGGER;
        waits_ms(100, false);
    } else {
        hal_watchdog_start(200);
        waits_ms(stage == FED ? 1000 : 2000, stage == FED);
    }
    off();
    REG(WATCHDOG_SCRATCH(4)) = 0;
}

/* --------------------------------------------------------------- the result */

static _Noreturn void leaves(void) {
    io_rom_call(io_rom_find("UB"), 0, 0, 0, 0);
    for (;;)
        hal_idle();
}

static _Noreturn void show(void) {
    enum { SHOWN_MS = 30000, EACH_MS = 2000 };
    off();
    REG(WATCHDOG_SCRATCH(4)) = 0; /* from here on a reset is an ordinary one, */
    kept.magic = 0;               /* and the next copy of this program begins at its beginning */
    hal_usb_init(BOARD_HOST);
    for (uint32_t began = hal_millis(); hal_millis() - began < SHOWN_MS; hal_sleep_ms(EACH_MS))
        hal_usb_write(BOARD_HOST, kept.text, kept.length);
    leaves();
}

/* Nothing to show without interrupts, but the board is ready for the next program. */
void HardFault_Handler(void);
void HardFault_Handler(void) {
    off();
    REG(WATCHDOG_SCRATCH(4)) = 0;
    kept.magic = 0;
    leaves();
}

int main(void) {
    hal_init();
    off();
    if (kept.magic != KEPT) {
        kept.magic = KEPT;
        kept.lives = kept.stage = kept.length = 0;
        put("# An RP2040 has let its watchdog bite: https://github.com/h5box/nihilo, examples/truth/rp2040-dog\r\n");
    } else if (kept.stage < NO_MORE) {
        say(stages[kept.stage], "_bites", 1);
        say(stages[kept.stage], "_after_us", kept.waited_us);
        kept.stage++;
    }
    kept.lives++;
    looks();
    if (kept.lives > NO_MORE + 1) {
        put("# more lives than questions\r\n");
        show();
    }
    for (; kept.stage < NO_MORE; kept.stage++) {
        tries(kept.stage);
        say(stages[kept.stage], "_bites", 0);
        say(stages[kept.stage], "_after_us", kept.waited_us);
    }
    say("", "dog_done", 1);
    show();
}
