/* mad.c - firmware that has lost its mind, against which an emergency stop has to hold.
 *
 * Every pin does what `mad_does` says of it, and the program that looks on writes that from outside, as
 * a debugger does: a chip whose supply broke down under one of the patterns so goes on with the next one.
 * -DMAD_PINS lists the pins, `HAL_PIN(PA1), HAL_PIN(PA2)`. No watchdog runs, and nothing sleeps. */
#include "hal.h"

enum {
    OPEN,   /* an input, as after a reset */
    PULLED, /* an input with its pull-up */
    LOW,
    HIGH,
    TOGGLES,  /* at 25 kHz */
    OPPOSITE, /* at the same time the other way round */
    SLOW,     /* at 1 kHz, for runs that last seconds */
    SLOW_OPPOSITE,
};
enum { SLOWER = 25 };  /* half periods at 25 kHz in one at 1 kHz */
enum { HALF_US = 20 }; /* of a period at 25 kHz */
enum { SOME = 16 };    /* turns, a power of two: a small core cannot divide */

static const hal_pin pins[] = {MAD_PINS};
enum { PINS = sizeof pins / sizeof *pins };

volatile uint8_t mad_does[PINS];
/* Goes up with every turn: the core runs, and does what it was told. */
volatile uint32_t mad_turns;

int main(void) {
    uint8_t does[PINS] = {OPEN};
    /* What is left of a half period depends on the pins and on the core, so it is found by trying. Asking
     * for the time in every turn would take the smallest chip longer than a period. */
    int32_t pause = 0;
    uint32_t since = hal_micros();
    bool slow = false;
    int left = SLOWER;
    for (bool up = false;; up = !up) {
        if (--left == 0) {
            left = SLOWER;
            slow = !slow;
        }
        for (size_t i = 0; i < PINS; i++) {
            uint8_t now = mad_does[i];
            if (now == does[i] && now < TOGGLES) {
                continue;
            }
            if (now >= LOW) {
                hal_pin_write(pins[i], now == HIGH || (now == TOGGLES && up) || (now == OPPOSITE && !up) ||
                                           (now == SLOW && slow) || (now == SLOW_OPPOSITE && !slow));
            }
            if (now != does[i]) {
                /* The level first, or the pin would show the last one for a moment. */
                hal_pin_mode(pins[i], now == OPEN ? HAL_IN : now == PULLED ? HAL_IN_PULLUP : HAL_OUT);
                does[i] = now;
            }
        }
        if (++mad_turns % SOME == 0) {
            uint32_t now = hal_micros();
            pause += (int32_t)(SOME * HALF_US - (now - since)) / SOME;
            pause = pause < 0 ? 0 : pause > HALF_US ? HALF_US : pause;
            since = now;
        }
        hal_delay_us((uint32_t)pause);
    }
}
