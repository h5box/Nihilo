/* The touch key TTP223-BA6-TD against the table of its four modes, page 3 of its sheet, the
 * 60 ms of page 5 and the 6 s of a longest touch. */
#include "bench.h"

extern const nh_model ttp223;

static bench *supplied(bool as_switch, bool low) {
    bench *b = bench_new(&ttp223, 6);
    bench_stimulus(b, STIM_PRESSED, 0);
    bench_stimulus(b, STIM_RESPONSE, 0.060);
    bench_volts(b, PIN_VDD, 3.3);
    bench_wire(b, PIN_STG, as_switch ? NH_HIGH : NH_LOW);
    bench_wire(b, PIN_SLH, low ? NH_HIGH : NH_LOW);
    bench_power(b, true);
    return b;
}
static void pass(bench *b, unsigned ms) {
    bench_run(b, bench_now(b) + ms * NH_MS);
}
static bool out(const bench *b) {
    return bench_drives(b, PIN_OUT) == NH_HIGH;
}
static void press(bench *b, bool finger) {
    bench_stimulus(b, STIM_PRESSED, finger);
}

static void does_what_the_table_says(void) {
    for (int mode = 0; mode < 4; mode++) {
        bool as_switch = mode & 2, low = mode & 1;
        bench *b = supplied(as_switch, low);
        CHECK(out(b) == low); /* at power-on */
        pass(b, 1000);
        CHECK(out(b) == low);
        bool on = false;
        for (int touch = 0; touch < 3; touch++) {
            press(b, true);
            pass(b, 59);
            CHECK(out(b) == (on != low));
            pass(b, 2);
            on = !on;
            CHECK(out(b) == (on != low));
            pass(b, 300);
            press(b, false);
            pass(b, 59);
            CHECK(out(b) == (on != low));
            pass(b, 2);
            on = as_switch && on;
            CHECK(out(b) == (on != low));
            pass(b, 300);
        }
        bench_free(b);
    }
}

static void a_touch_ends_after_6_seconds(void) {
    bench *b = supplied(false, false);
    pass(b, 1000);
    press(b, true);
    pass(b, 6059);
    CHECK(out(b));
    pass(b, 3);
    CHECK(!out(b));
    pass(b, 10000);
    CHECK(!out(b));
    press(b, false);
    pass(b, 100);
    CHECK(!out(b));
    press(b, true);
    pass(b, 100);
    CHECK(out(b));
    bench_free(b);
}

static void overlooks_what_is_too_short(void) {
    bench *b = supplied(false, false);
    pass(b, 1000);
    press(b, true);
    pass(b, 30);
    press(b, false);
    pass(b, 500);
    CHECK(!out(b));
    /* A finger lifted for a moment has not let go. */
    press(b, true);
    pass(b, 500);
    press(b, false);
    pass(b, 30);
    press(b, true);
    pass(b, 500);
    CHECK(out(b));
    bench_free(b);
}

static void a_finger_that_is_there_at_the_start_is_no_touch(void) {
    bench *b = supplied(true, false);
    press(b, true);
    pass(b, 2000);
    CHECK(!out(b));
    press(b, false);
    pass(b, 200);
    CHECK(!out(b));
    press(b, true);
    pass(b, 100);
    CHECK(out(b));
    bench_free(b);
}

int main(void) {
    does_what_the_table_says();
    a_touch_ends_after_6_seconds();
    overlooks_what_is_too_short();
    a_finger_that_is_there_at_the_start_is_no_touch();
    return 0;
}
