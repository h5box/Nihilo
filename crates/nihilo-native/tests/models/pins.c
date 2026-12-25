#include "pins.h"

#include <string.h>

static struct {
    bench *b;
    double fast, hurry_ms;
    bool open_drain[64];
} P;

void pins_of(bench *b, double fast, double hurry_ms) {
    P.b = b;
    P.fast = fast;
    P.hurry_ms = hurry_ms;
    memset(P.open_drain, 0, sizeof P.open_drain);
}
static void pass(double us) {
    bench_run(P.b, bench_now(P.b) + (nh_time)(us * (1 - P.fast) * (double)NH_US));
}
void hal_pin_mode(hal_pin pin, hal_mode mode) {
    CHECK(mode != HAL_ANALOG && pin < 64);
    P.open_drain[pin] = mode == HAL_OUT_OPEN_DRAIN;
    if (mode != HAL_OUT && mode != HAL_OUT_OPEN_DRAIN)
        bench_wire(P.b, pin, NH_Z);
}
void hal_pin_write(hal_pin pin, bool high) {
    bench_wire(P.b, pin, !high ? NH_LOW : P.open_drain[pin] ? NH_Z : NH_HIGH);
}
bool hal_pin_read(hal_pin pin) {
    return bench_drives(P.b, pin) != NH_LOW;
}
void hal_delay_us(uint32_t us) {
    pass(us);
}
void hal_sleep_ms(uint32_t ms) {
    pass((ms - P.hurry_ms) * 1e3);
}
/* Whoever waits for something in a loop needs some time for each look. */
uint32_t hal_millis(void) {
    pass(1);
    return (uint32_t)((double)bench_now(P.b) / (1 - P.fast) / (double)NH_MS);
}
