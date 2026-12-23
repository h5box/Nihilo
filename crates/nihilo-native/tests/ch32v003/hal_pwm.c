/* hal_pwm_set(): frequency, duty and polarity on every output the package offers, and changes
 * without a broken pulse. */
#include "calls.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

#define HERTZ 48e6

typedef struct output {
    int pin, timer, channel, complementary;
} output;

static const output buzz = {PIN_PD2, 1, 1, 0}, other = {PIN_PC3, 1, 3, 0}, slow = {PIN_PD4, 2, 1, 0};

static void order_pwm(output o, uint32_t hertz, uint32_t permille) {
    order(CALL_PWM_SET, pin_code(o.pin), (uint32_t)((o.timer - 1) << 8 | o.channel << 4 | o.complementary), hertz,
          permille);
}
static void pwm(output o, uint32_t hertz, uint32_t permille) {
    order_pwm(o, hertz, permille);
    CHECK(run_until(is_done, 10 * NH_MS));
    run_for(NH_US);
}

/* The steps the timer has for a period, and the length of one in cycles: 16 bits each. */
static double steps_of(double hertz) {
    double cycles = HERTZ / hertz;
    return cycles / (floor(cycles / 65536) + 1);
}

/* The period from one rise to the next is as asked for, to within a step of the timer. */
static bool fits(nh_time rise, nh_time fall, nh_time next, double hertz, double duty) {
    double steps = steps_of(hertz), period = (double)(next - rise) * 1e-12 * hertz;
    double high = (double)(fall - rise) / (double)(next - rise);
    return fabs(period - 1) <= 1 / steps && fabs(high - duty) <= 0.51 / steps + 1e-6;
}

static void shows(int pin, uint32_t hertz, uint32_t permille) {
    nh_time from = bench_now(b), period = NH_S / hertz;
    run_for(4 * period + 2 * NH_MS);
    nh_time rise = edge_of(pin, true, from + period, 0), next = edge_of(pin, true, rise + 1, 0);
    CHECK(next != NH_NEVER);
    CHECK(fits(rise, edge_of(pin, false, rise, 0), next, hertz, permille / 1000.0));
}

/* ---------------------------------------------------------------------- outputs */

static int pin_named(const char *name) {
    static const char *const names[] = {[PIN_PA1] = "PA1", [PIN_PA2] = "PA2", [PIN_PC0] = "PC0", [PIN_PC1] = "PC1",
                                        [PIN_PC2] = "PC2", [PIN_PC3] = "PC3", [PIN_PC4] = "PC4", [PIN_PC5] = "PC5",
                                        [PIN_PC6] = "PC6", [PIN_PC7] = "PC7", [PIN_PD0] = "PD0", [PIN_PD2] = "PD2",
                                        [PIN_PD3] = "PD3", [PIN_PD4] = "PD4", [PIN_PD5] = "PD5", [PIN_PD6] = "PD6"};
    for (int i = 0; i < (int)(sizeof names / sizeof *names); i++)
        if (names[i] && !strcmp(names[i], name))
            return i;
    CHECK(!"a pin of the package");
    return 0;
}

/* Each line of package.nhl gives a signal on its pin, high for the duty, and on no other. The
 * model has the remapping from RM tables 7-8 and 7-9. */
TEST(every_output) {
    char line[256], pin[8];
    int lines = 0;
    FILE *f = fopen(package, "r");
    CHECK(f);
    while (fgets(line, sizeof line, f)) {
        output o = {0};
        int remap, n = sscanf(line, " map %7s TIM%d channel %d { remap TIM%*d %d; attr complementary %d", pin, &o.timer,
                              &o.channel, &remap, &o.complementary);
        if (n < 4)
            continue;
        o.pin = pin_named(pin);
        board_on(firmware[remap]);
        nh_time from = bench_now(b);
        pwm(o, 1000, 250);
        shows(o.pin, 1000, 250);
        for (int i = 0; i < 20; i++)
            CHECK(i == o.pin || edges_of(i, from, NH_NEVER) == 0);
        pwm(o, 1000, 0); /* the inactive level, also of a complementary output */
        run_for(2 * NH_MS);
        CHECK(bench_drives(b, o.pin) == NH_LOW);
        rig_end();
        lines++;
    }
    fclose(f);
    CHECK(lines == 39);
}

TEST(range) {
    /* The slower comes after the faster, whose period must end first. */
    static const uint32_t rates[] = {12000000, 3000000, 1000000, 333333, 100000, 20000, 4000, 2700,
                                     1000,     733,     732,     440,    50,     7,     1};
    static const uint32_t duties[] = {1, 100, 333, 500, 900, 999};
    board_on(firmware[0]);
    for (unsigned r = 0; r < sizeof rates / sizeof *rates; r++)
        for (unsigned d = 0; d < sizeof duties / sizeof *duties; d++) {
            double high = steps_of(rates[r]) * duties[d] / 1000;
            if (high < 1 || high > steps_of(rates[r]) - 1 || (rates[r] < 50 && d != 1))
                continue; /* it would be always low or high */
            pwm(buzz, rates[r], duties[d]);
            shows(buzz.pin, rates[r], duties[d]);
        }
    /* What is out of reach becomes the nearest that is possible. */
    pwm(buzz, 48000000, 500);
    run_for(NH_S);
    shows(buzz.pin, 24000000, 500);
}

/* It is as exact as the oscillator. */
TEST(clock_error) {
    for (int e = -1; e <= 1; e += 2) {
        rig_new(firmware[0]);
        bench_stimulus(b, STIM_CLOCK_ERROR, 0.022 * e);
        bench_power(b, true);
        reaches("main");
        pwm(buzz, 2700, 500);
        run_for(10 * NH_MS);
        nh_time period = edge_of(buzz.pin, true, 0, 9) - edge_of(buzz.pin, true, 0, 8);
        CHECK_TIME(period, NH_S / 2700 / (1 + 0.022 * e), 30 * NH_NS);
        rig_end();
    }
}

/* ---------------------------------------------------------------------- changes */

static void quiet(output o, bool level) {
    run_for(2 * NH_MS); /* the running period ends */
    nh_time from = bench_now(b);
    run_for(20 * NH_MS);
    CHECK(edges_of(o.pin, from, NH_NEVER) == 0 && bench_drives(b, o.pin) == (level ? NH_HIGH : NH_LOW));
}

TEST(parked) {
    board_on(firmware[0]);
    pwm(buzz, 0, 500); /* parked before it has ever run */
    quiet(buzz, false);
    CHECK(edges_of(buzz.pin, 0, NH_NEVER) == 0);
    pwm(buzz, 2700, 500);
    shows(buzz.pin, 2700, 500);
    pwm(buzz, 0, 500);
    quiet(buzz, false);
    pwm(buzz, 2700, 0);
    quiet(buzz, false);
    pwm(buzz, 2700, 1000);
    quiet(buzz, true);
    pwm(buzz, 2700, 5000);
    quiet(buzz, true);
    pwm(buzz, 0, 0);
    quiet(buzz, false);
}

/* Two outputs of a timer share the frequency of the latest call, and each keeps its duty. The
 * other timer has nothing to do with it. */
TEST(neighbours) {
    board_on(firmware[0]);
    pwm(buzz, 1000, 250);
    pwm(slow, 440, 700);
    pwm(other, 4000, 600);
    shows(buzz.pin, 4000, 250);
    shows(other.pin, 4000, 600);
    shows(slow.pin, 440, 700);
    pwm(other, 0, 0); /* parking one does not disturb the other */
    quiet(other, false);
    shows(buzz.pin, 4000, 250);
    pwm(buzz, 100, 250);
    quiet(other, false);
    shows(buzz.pin, 100, 250);
    shows(slow.pin, 440, 700);
}

enum { CHANGES = 400 };
typedef struct change {
    nh_time begun, over;
    uint32_t hertz, duty[2];
} change;
static change list[CHANGES + 1];

/* Every period is one that has been asked for: the latest when it began, or, while a call is
 * under way, the one before. */
static void check_periods(int pin, int which) {
    int now = 0, seen = 0;
    for (nh_time rise = edge_of(pin, true, 0, 0); rise != NH_NEVER;) {
        nh_time fall = edge_of(pin, false, rise, 0), next = edge_of(pin, true, rise + 1, 0);
        if (next == NH_NEVER)
            break;
        while (now < CHANGES && list[now + 1].over <= rise)
            now++;
        const change *c = &list[now];
        bool ok = c->hertz && fits(rise, fall, next, c->hertz, c->duty[which] / 1000.0);
        if (!ok && now < CHANGES && c[1].begun <= rise)
            ok = fits(rise, fall, next, c[1].hertz, c[1].duty[which] / 1000.0);
        CHECK(ok);
        rise = next;
        seen++;
    }
    CHECK(seen > 2 * CHANGES);
}

TEST(no_broken_pulse) {
    board_on(firmware[0]);
    uint32_t seed = 1;
    list[0] = (change){0};
    for (int i = 1; i <= CHANGES; i++) {
        int which = i > 1 && random_below(&seed, 2);
        list[i] = list[i - 1];
        list[i].hertz = 400 + random_below(&seed, 20000);
        list[i].duty[which] = 1 + random_below(&seed, 999);
        if (i == 1)
            list[i].duty[1] = 0;
        list[i].begun = bench_now(b);
        order_pwm(which ? other : buzz, list[i].hertz, list[i].duty[which]);
        CHECK(run_until(is_done, 10 * NH_MS));
        list[i].over = bench_now(b);
        run_for(random_below(&seed, 6000) * NH_US);
    }
    check_periods(buzz.pin, 0);
    check_periods(other.pin, 1);
}

/* The first pulse comes at once, and it is a whole one. */
TEST(start) {
    board_on(firmware[0]);
    order_pwm(buzz, 100, 500);
    nh_time from = reaches("hal_pwm_set");
    CHECK(run_until(is_done, NH_MS));
    CHECK(bench_now(b) - from < 200 * NH_US && edge_of(buzz.pin, true, 0, 0) <= bench_now(b));
    shows(buzz.pin, 100, 500);
    nh_time rise = edge_of(buzz.pin, true, 0, 0);
    CHECK_TIME(edge_of(buzz.pin, false, 0, 0) - rise, 5 * NH_MS, NH_US);
}

/* The model wakes up for the edges and for the milliseconds of the program, not for cycles. */
TEST(wake_ups) {
    board_on(firmware[0]);
    pwm(buzz, 20000, 500);
    int before = rig_wakes();
    run_for(100 * NH_MS);
    int wakes = rig_wakes() - before;
    CHECK(wakes >= 4000 && wakes < 4400);
}

int main(int argc, char **argv) {
    calls_begin(argc, argv);
    CHECK(firmware[3] && package);
    RUN(every_output);
    RUN(range);
    RUN(clock_error);
    RUN(neighbours);
    RUN(wake_ups);
    for (int lag = 0; lag < 2; lag++) {
        rig_lag(lag);
        RUN(parked);
        RUN(start);
        RUN(no_broken_pulse);
    }
    puts("ok");
}
