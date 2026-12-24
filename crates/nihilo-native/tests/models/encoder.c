/* EC11E18 against Alps Alpine's catalogue: 18 pulses in 36 detents, A stable in the detents
 * and ahead of B when turned clockwise, chatter of up to 3 ms; and its driver. */
#include "bench.h"
#include "encoder_drv.h"

#include <math.h>

extern const nh_model ec11e;

enum { PIN_OF_A = 3, PIN_OF_B = 4 };
static bench *B;
static uint32_t noise = 1;

uint32_t hal_millis(void) {
    return (uint32_t)(bench_now(B) / NH_MS);
}
void hal_pin_mode(hal_pin pin, hal_mode mode) {
    CHECK((pin == PIN_OF_A || pin == PIN_OF_B) && mode == HAL_IN_PULLUP);
}
static bool closed(int element) {
    return bench_tuned(B, element) == 1;
}
bool hal_pin_read(hal_pin pin) {
    return !closed(pin == PIN_OF_A ? ELEM_A_CLOSED : ELEM_B_CLOSED);
}
static uint32_t below(uint32_t n) {
    noise = noise * 1103515245 + 12345;
    return (noise >> 16) % n;
}

static void knob(double chatter, double turned) {
    B = bench_new(&ec11e, 7);
    bench_stimulus(B, STIM_TURNED, turned);
    bench_stimulus(B, STIM_PRESSED, 0);
    bench_stimulus(B, STIM_CHATTER, chatter);
    bench_stimulus(B, STIM_BOUNCE, 0.010);
    bench_power(B, true);
}
static void pass_ms(double ms) {
    bench_run(B, bench_now(B) + (nh_time)(ms * NH_MS));
}

/* The two waves without chatter, over two turns. */
static void has_the_waves_of_the_drawing(void) {
    for (int way = -1; way < 2; way += 2) {
        knob(0, 0);
        bench_stimulus(B, STIM_TURNED, way * 72);
        bool a = closed(ELEM_A_CLOSED);
        CHECK(!a);
        int changes = 0;
        double last = 0;
        while (bench_now(B) < 3 * NH_S) {
            pass_ms(0.05);
            if (closed(ELEM_A_CLOSED) == a)
                continue;
            a = !a;
            changes++;
            /* clockwise B follows later, the other way round it is ahead */
            CHECK(closed(ELEM_B_CLOSED) == (way > 0 ? !a : a));
            double now = (double)bench_now(B) / NH_MS;
            CHECK(changes == 1 || fabs(now - last - 1000 / 36.0) < 0.2);
            last = now;
        }
        CHECK(changes == 72);
        bench_free(B);
    }
}

/* In a detent B may be open or closed, and it is both. */
static void does_not_tell_b_in_a_detent(void) {
    knob(0.003, 0);
    int joined = 0;
    for (int i = 1; i <= 100; i++) {
        bench_stimulus(B, STIM_TURNED, i);
        pass_ms(40);
        CHECK(closed(ELEM_A_CLOSED) == i % 2);
        joined += closed(ELEM_B_CLOSED);
    }
    CHECK(joined > 25 && joined < 75);
    bench_free(B);
}

static void the_driver_counts_every_detent(void) {
    knob(0.003, 0);
    encoder_state e;
    encoder_init(&e, PIN_OF_A, PIN_OF_B);
    int counted = 0, wanted = 0;
    for (int i = 0; i < 300; i++) {
        wanted += (int)below(9) - 4;
        bench_stimulus(B, STIM_TURNED, wanted);
        /* sometimes it is turned on before it has arrived */
        nh_time end = bench_now(B) + (below(4) ? 200 : 20) * NH_MS;
        while (bench_now(B) < end) {
            counted += encoder_turned(&e);
            pass_ms(0.5 + below(4500) * 1e-3);
        }
    }
    for (int i = 0; i < 100; i++, pass_ms(5))
        counted += encoder_turned(&e);
    CHECK(counted == wanted);
    /* Nobody touches it. */
    for (int i = 0; i < 1000; i++, pass_ms(5))
        CHECK(encoder_turned(&e) == 0);
    bench_free(B);
}

static void has_a_button(void) {
    knob(0.003, 0);
    bench_stimulus(B, STIM_PRESSED, 1);
    CHECK(closed(ELEM_BUTTON_CLOSED));
    pass_ms(10.1);
    CHECK(closed(ELEM_BUTTON_CLOSED));
    bench_stimulus(B, STIM_PRESSED, 0);
    pass_ms(10.1);
    CHECK(!closed(ELEM_BUTTON_CLOSED) && !closed(ELEM_A_CLOSED));
    bench_free(B);
}

int main(void) {
    has_the_waves_of_the_drawing();
    does_not_tell_b_in_a_detent();
    the_driver_counts_every_detent();
    has_a_button();
    return 0;
}
