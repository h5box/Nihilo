/* The first life ends in tick(), which never returns: the timer still asks for its interrupt when the watchdog bites.
 */
#include "say.h"

#include "hal_timer.h"

static volatile uint32_t beats;

static void tick(void *context) {
    if (context) {
        for (;;) {
        }
    }
    beats++;
}

int main(void) {
    say_begin();
    bool again = hal_reset_reason() == HAL_RESET_WATCHDOG;
    say("start");
    say_number(hal_reset_reason());
    say("\n");
    if (!again)
        hal_watchdog_start(50);
    hal_every(100, tick, again ? NULL : (void *)&beats);
    /* The first beat comes after one period, and not from the life before. */
    hal_delay_us(5000);
    say_within("early", beats, 0, 0);
    hal_delay_us(50000);
    say_within("beats", beats, 5, 5);
    rest();
}
