/* The contact of the push button, looked at every microsecond. */
#include "bench.h"

#include <math.h>

extern const nh_model button;

/* What the contact did after a movement of the finger. */
typedef struct bouncing {
    int changes;
    nh_time first, last; /* after the movement */
    bool closed;         /* in the end */
} bouncing;

static bench *released(double bounce) {
    bench *b = bench_new(&button, 2);
    bench_stimulus(b, STIM_PRESSED, 0);
    bench_stimulus(b, STIM_BOUNCE, bounce);
    bench_power(b, true);
    return b;
}

static bool closed(const bench *b) {
    double v = bench_tuned(b, ELEM_CONTACT_CLOSED);
    CHECK(v == 0 || v == 1);
    return v != 0;
}

static bouncing move(bench *b, bool press, nh_time watch) {
    bouncing r = {0};
    nh_time start = bench_now(b);
    bool was = closed(b);
    bench_stimulus(b, STIM_PRESSED, press);
    for (nh_time t = 0; t <= watch; t += NH_US) {
        bench_run(b, start + t);
        r.closed = closed(b);
        if (r.closed == was)
            continue;
        was = r.closed;
        if (r.changes++ == 0)
            r.first = t;
        r.last = t;
    }
    return r;
}

static void bounces_up_to_the_limit_and_not_longer(void) {
    bench *b = released(0.010);
    nh_time shortest = NH_S, longest = 0;
    int fewest = 1000, most = 0;
    for (int i = 0; i < 400; i++) {
        bool press = i % 2 == 0;
        bouncing r = move(b, press, 20 * NH_MS);
        CHECK(r.first == 0);
        CHECK(r.closed == press);
        CHECK(r.last <= 10 * NH_MS);
        shortest = r.last < shortest ? r.last : shortest;
        longest = r.last > longest ? r.last : longest;
        fewest = r.changes < fewest ? r.changes : fewest;
        most = r.changes > most ? r.changes : most;
    }
    CHECK(shortest >= 2 * NH_MS && shortest < 3 * NH_MS);
    CHECK(longest > 9500 * NH_US);
    CHECK(fewest == 3 && most == 9);
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

static void two_runs_are_the_same(void) {
    bench *b[2] = {released(0.010), released(0.010)};
    bool varies = false;
    nh_time earlier = 0;
    for (int i = 0; i < 20; i++) {
        bouncing x = move(b[0], i % 2 == 0, 15 * NH_MS), y = move(b[1], i % 2 == 0, 15 * NH_MS);
        CHECK(x.changes == y.changes && x.last == y.last);
        varies |= i > 0 && x.last != earlier;
        earlier = x.last;
    }
    CHECK(varies);
    bench_free(b[0]);
    bench_free(b[1]);
}

/* Released before it has come to rest. */
static void a_press_shorter_than_the_bounce(void) {
    bench *b = released(0.010);
    for (int i = 0; i < 100; i++) {
        bouncing down = move(b, true, (nh_time)(i + 1) * 20 * NH_US);
        CHECK(down.changes >= 1 && down.first == 0);
        bouncing up = move(b, false, 20 * NH_MS);
        CHECK(!up.closed && up.last <= 10 * NH_MS);
    }
    bench_free(b);
}

static void without_bounce_it_changes_once(void) {
    bench *b = released(0);
    for (int i = 0; i < 10; i++) {
        bouncing r = move(b, i % 2 == 0, 20 * NH_MS);
        CHECK(r.changes == 1 && r.first == 0);
    }
    bench_free(b);
}

static void half_a_press_is_a_press(void) {
    bench *b = released(0);
    bench_stimulus(b, STIM_PRESSED, 0.49);
    CHECK(!closed(b));
    bench_stimulus(b, STIM_PRESSED, 0.5);
    CHECK(closed(b));
    bench_stimulus(b, STIM_BOUNCE, 0.010); /* another knob */
    CHECK(closed(b));
    bench_free(b);
}

static void held_down_from_the_start(void) {
    bench *b = bench_new(&button, 2);
    bench_stimulus(b, STIM_PRESSED, 1);
    bench_stimulus(b, STIM_BOUNCE, 0.010);
    bench_power(b, true);
    CHECK(closed(b));
    bench_run(b, 20 * NH_MS);
    CHECK(closed(b));
    bench_free(b);
}

int main(void) {
    bounces_up_to_the_limit_and_not_longer();
    two_runs_are_the_same();
    a_press_shorter_than_the_bounce();
    without_bounce_it_changes_once();
    half_a_press_is_a_press();
    held_down_from_the_start();
    return 0;
}
