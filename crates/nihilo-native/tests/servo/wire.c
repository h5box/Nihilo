/* The model of the servo on its wire, bit by bit. The program has the names of a servo with the
 * number 3. */
#include "bench.h"

#include <string.h>

extern const nh_model sts3215;

static bench *servo(void) {
    bench *b = bench_new(&sts3215, 3);
#define SET(name) bench_param(b, PARAM_##name, START_##name)
    SET(VOLTS_MAX), SET(OHMS), SET(KT), SET(INERTIA), SET(VISCOUS), SET(FRICTION), SET(BY_MOTOR), SET(BY_LOAD),
        SET(STILL), SET(STILL_BY_MOTOR), SET(STILL_BY_LOAD), SET(STILL_BY_MOTOR2), SET(STILL_BY_LOAD2), SET(SLOW),
        SET(STEEP), SET(GEAR), SET(GAIN), SET(SPEED);
    SET(IDLE), SET(ID), SET(ANGLE);
    bench_stimulus(b, STIM_TORQUE, 0);
    bench_stimulus(b, STIM_INERTIA, 0);
    bench_stimulus(b, STIM_LOW, -36000);
    bench_stimulus(b, STIM_HIGH, 36000);
    bench_stimulus(b, STIM_TEMPERATURE, 25);
    bench_volts(b, PIN_VCC, 12);
    bench_wire(b, PIN_SIGNAL, NH_HIGH);
    bench_power(b, true);
    bench_run(b, NH_MS / 2);
    return b;
}

/* Bits `slow` times as long as 1 us. Lets the wire go in the end, with a pull-up on it. */
static nh_time ask(bench *b, const char *packet, int n, double slow) {
    nh_time start = bench_now(b);
    bench_pull_up(b, PIN_SIGNAL);
    for (int i = 0; i < 10 * n; i++) {
        unsigned frame = (unsigned)(uint8_t)packet[i / 10] << 1 | 1u << 9;
        bench_wire(b, PIN_SIGNAL, frame >> i % 10 & 1 ? NH_HIGH : NH_LOW);
        bench_run(b, start + (nh_time)((i + 1) * slow * NH_US));
    }
    bench_wire(b, PIN_SIGNAL, NH_Z);
    return bench_now(b);
}

/* What the servo says from `start` on, looked at in the middle of each bit. */
static int listen(bench *b, nh_time start, uint8_t *bytes, int most) {
    for (int n = 0; n < most; n++) {
        unsigned frame = 0;
        for (int bit = 0; bit < 10; bit++) {
            bench_run(b, start + (nh_time)((n * 10 + bit) * NH_US + NH_US / 2));
            frame |= (unsigned)bench_level(b, PIN_SIGNAL) << bit;
        }
        if (frame & 1)
            return n;
        CHECK(frame >> 9 == 1);
        bytes[n] = (uint8_t)(frame >> 1);
    }
    return most;
}

/* It leaves the factory with 500 us between question and answer. */
static void answers_after_its_delay(double slow, bool hears) {
    bench *b = servo();
    nh_time end = ask(b, "\xff\xff\x03\x02\x01\xf9", 6, slow);
    uint8_t got[16];
    bench_run(b, end + 498 * NH_US);
    CHECK(bench_drives(b, PIN_SIGNAL) == NH_Z);
    int n = listen(b, end + 500 * NH_US, got, 16);
    CHECK(n == (hears ? 6 : 0));
    CHECK(!hears || !memcmp(got, "\xff\xff\x03\x02\x00\xfa", 6));
    CHECK(bench_drives(b, PIN_SIGNAL) == NH_Z);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void moves_and_draws_current(void) {
    bench *b = servo();
    CHECK_NEAR(bench_load(b, PIN_VCC), 0.03, 1e-9);
    ask(b, "\xff\xff\x03\x04\x03\x55\xfe\xa2", 8, 1); /* as fast as it can */
    bench_run(b, bench_now(b) + NH_MS);
    ask(b, "\xff\xff\x03\x05\x03\x2a\x00\x0c\xbe", 9, 1); /* goal 3072 */
    bench_run(b, bench_now(b) +
                     100 * NH_MS); /* 39 rad/s2 for 0.028 kg m2 and the friction: 0.6 A in the winding, at some 70 % */
    CHECK_NEAR(bench_load(b, PIN_VCC), 0.45, 0.1);
    bench_run(b, bench_now(b) + 1000 * NH_MS);
    CHECK(bench_load(b, PIN_VCC) < 0.2);
    nh_time end = ask(b, "\xff\xff\x03\x04\x02\x38\x02\xbc", 8, 1);
    uint8_t got[16];
    CHECK(listen(b, end + 500 * NH_US, got, 16) == 8);
    CHECK_NEAR(got[5] | got[6] << 8, 3072, 6);
    bench_free(b);
}

static void says_what_it_leaves_out(void) {
    bench *b = servo();
    ask(b, "\xff\xff\x03\x04\x03\x17\x05\xd9", 8, 1); /* integral part 5 */
    CHECK(strstr(bench_log(b), "integral part") != NULL && bench_faults(b) == 0);
    bench_free(b);
}

static void falls_silent_without_supply(void) {
    bench *b = servo();
    nh_time end = ask(b, "\xff\xff\x03\x02\x01\xf9", 6, 1);
    bench_run(b, end + 505 * NH_US);
    CHECK(bench_drives(b, PIN_SIGNAL) != NH_Z); /* in the middle of its answer */
    bench_volts(b, PIN_VCC, 3);
    bench_run(b, bench_now(b) + NH_MS);
    CHECK(bench_drives(b, PIN_SIGNAL) == NH_Z && bench_load(b, PIN_VCC) == 0);
    bench_free(b);
}

/* The red team chooses both for itself. */
static void stops_may_be_exchanged(void) {
    bench *b = servo();
    bench_stimulus(b, STIM_LOW, 90);
    bench_stimulus(b, STIM_HIGH, -90);
    bench_run(b, bench_now(b) + 2 * NH_MS);
    bench_free(b);
}

int main(void) {
    stops_may_be_exchanged();
    answers_after_its_delay(1, true);
    answers_after_its_delay(1.03, true);
    answers_after_its_delay(0.97, true);
    answers_after_its_delay(1.12, false); /* another speed of the wire */
    moves_and_draws_current();
    says_what_it_leaves_out();
    falls_silent_without_supply();
    return 0;
}
