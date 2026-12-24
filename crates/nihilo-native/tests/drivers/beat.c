#include "say.h"

#include "hal_timer.h"

static volatile uint32_t beats;

static void tick(void *context) {
    hal_pin_write(*(const hal_pin *)context, ++beats & 1);
}

static void until(uint32_t ms) {
    while (hal_millis() < ms) {
        hal_idle();
    }
}

int main(void) {
    static hal_pin pin;
    pin = BOARD_BEAT;
    say_begin();
    hal_pin_mode(pin, HAL_OUT);
    say("start");
    say_number(hal_every(5000, tick, &pin));
    say("\n");
    uint32_t ms = hal_millis(), before = beats;
    until(ms + 50);
    say_within("beats", beats - before, 240, 260);
    hal_every(1000, tick, &pin);
    until(120);
    say("stopped");
    say_number(hal_every(0, tick, &pin));
    before = beats;
    hal_sleep_ms(10);
    say_within("", beats - before, 0, 0);
    say("impossible");
    say_number(hal_every(0xffffffff, tick, &pin));
    say("\n");
    uint32_t began = hal_cycles();
    hal_delay_us(1000);
    uint32_t cycles = hal_cycles() - began, wanted = hal_cycles_hertz() / 1000;
    say_within("cycles", cycles, wanted, wanted + wanted / 50);
    say("done\n");
    rest();
}
