/* A relay against its datasheet: HF2150-1A-24DE of Hongfa, or SRD-05VDC-SL-C of Songle. */
#include "bench.h"

#include <string.h>

#ifdef CHANGES_OVER
extern const nh_model srd;
#define MODEL srd
enum { PINS = 5 };
static const double RATED = 5, PICK_UP = 3.75, DROP_OUT = 0.5, MOST = 6.5, OPERATE = 10, RELEASE = 10, AMPS = 10,
                    OHMS = 0.1;
#else
extern const nh_model hf2150;
#define MODEL hf2150
enum { PINS = 4 };
static const double RATED = 24, PICK_UP = 18, DROP_OUT = 2.4, MOST = 31.2, OPERATE = 15, RELEASE = 10, AMPS = 20,
                    OHMS = 0.001;
#endif

static void wait_ms(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}
static bool no(const bench *b) {
    return bench_tuned(b, ELEM_NO_CLOSED) == 1;
}
static bench *rest(void) {
    bench *b = bench_new(&MODEL, PINS);
    for (int pin = 0; pin < PINS; pin++)
        bench_volts(b, pin, 0);
    bench_power(b, true);
    wait_ms(b, 5);
    CHECK(!no(b));
    return b;
}
static void coil(bench *b, double volts) {
    /* from one end or the other: a coil has no polarity */
    bench_volts(b, volts < 0 ? PIN_COIL2 : PIN_COIL1, volts < 0 ? -volts : volts);
    bench_volts(b, volts < 0 ? PIN_COIL1 : PIN_COIL2, 0);
}
static bench *held(void) {
    bench *b = rest();
    coil(b, RATED);
    wait_ms(b, OPERATE + 1);
    CHECK(no(b));
    return b;
}

static void moves_within_its_times(void) {
    for (int sign = -1; sign < 2; sign += 2) {
        bench *b = rest();
        coil(b, sign * RATED);
        wait_ms(b, OPERATE - 0.5);
        CHECK(!no(b));
        wait_ms(b, 1);
        CHECK(no(b));
        coil(b, 0);
        wait_ms(b, RELEASE / 2 - 0.5);
        CHECK(no(b));
        wait_ms(b, RELEASE / 2 + 1);
        CHECK(!no(b) && bench_faults(b) == 0);
        bench_free(b);
    }
}

static void starts_and_stops_at_the_worst_voltage(void) {
    bench *b = rest();
    coil(b, PICK_UP * 0.99);
    wait_ms(b, 100);
    CHECK(!no(b));
    coil(b, PICK_UP * 1.01);
    wait_ms(b, OPERATE + 1);
    CHECK(no(b));
    coil(b, DROP_OUT * 1.01); /* a coil that is switched off by halves */
    wait_ms(b, 100);
    CHECK(no(b));
    coil(b, DROP_OUT * 0.99);
    wait_ms(b, RELEASE + 1);
    CHECK(!no(b));
    /* A pulse that is too short does nothing. */
    coil(b, RATED);
    wait_ms(b, OPERATE * 0.4);
    coil(b, 0);
    wait_ms(b, 100);
    CHECK(!no(b) && bench_faults(b) == 0);
    coil(b, MOST * 1.05);
    wait_ms(b, 1);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "at the coil"));
    bench_free(b);
}

#ifdef CHANGES_OVER
/* The contact that is tried. Nothing hangs at the other one, so it has the volts of COM. */
static int tried = PIN_NO;
#endif
static void contact(bench *b, double volts) {
    bench_volts(b, PIN_COM, volts);
#ifdef CHANGES_OVER
    bench_volts(b, tried == PIN_NO ? PIN_NC : PIN_NO, volts);
#endif
}

/* So many amperes through a closed contact, whatever its ohms become of them: a supply of fixed volts would give ever
 * more. */
static void carry(bench *b, int ohms, double amps, double ms) {
    for (double t = 0; t < ms; t += 0.25) {
        contact(b, amps * bench_tuned(b, ohms));
        wait_ms(b, 0.25);
    }
}

static void complains_about_the_load(void) {
    /* Its own current for good, and a surge of a millisecond. */
    bench *b = held();
    CHECK(bench_tuned(b, ELEM_NO_RON) == OHMS);
    carry(b, ELEM_NO_RON, AMPS * 0.99, 500);
    carry(b, ELEM_NO_RON, AMPS * 0.5, 500);
    carry(b, ELEM_NO_RON, AMPS * 5, 1);
    contact(b, 0);
    wait_ms(b, 50);
    CHECK(bench_faults(b) == 0);
    carry(b, ELEM_NO_RON, AMPS * 1.05, 1000);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "through the contact"));
    bench_free(b);

    static const struct {
        double share, volts;
        const char *says;
    } ROWS[] = {{0.9, 29, 0}, {0.9, 36, "the arc may stay"}, {0.001, 36, 0}, {1.5, 24, "can break"}};
    for (int i = 0; i < 4; i++) {
        b = held();
        coil(b, 0);
        for (int step = 0; no(b); step++) {
            CHECK(step < 200);
            carry(b, ELEM_NO_RON, ROWS[i].share * AMPS, 0.25);
            /* the current that it breaks comes at the last moment */
        }
        contact(b, ROWS[i].volts);
        /* An arc that goes out by itself is gone within 10 ms. Before that nobody can say that it stays. */
        wait_ms(b, 9);
        CHECK((bench_faults(b) > 0) == (ROWS[i].share > 1));
        wait_ms(b, 2);
        CHECK((bench_faults(b) > 0) == (ROWS[i].says != 0));
        CHECK(!ROWS[i].says || strstr(bench_log(b), ROWS[i].says));
        bench_free(b);
    }

    /* One that went out leaves the volts of the supply, and the contact bears those. */
    b = held();
    coil(b, 0);
    for (int step = 0; no(b); step++) {
        CHECK(step < 200);
        carry(b, ELEM_NO_RON, 0.9 * AMPS, 0.25);
    }
    contact(b, 36);
    wait_ms(b, 5);
    contact(b, 24);
    wait_ms(b, 50);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

#ifdef CHANGES_OVER
static bool nc(const bench *b) {
    return bench_tuned(b, ELEM_NC_CLOSED) == 1;
}
/* The contact that is closed without current bears no more than the other one: the sheet has one line for both. */
static void judges_the_resting_contact_as_well(void) {
    tried = PIN_NC;
    bench *b = rest();
    carry(b, ELEM_NC_RON, AMPS * 0.99, 1000);
    CHECK(nc(b) && bench_faults(b) == 0);
    carry(b, ELEM_NC_RON, AMPS * 1.05, 1000);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "through the contact to NC"));
    bench_free(b);
    static const struct {
        double share, volts;
        const char *says;
    } ROWS[] = {{0.9, 29, 0}, {0.9, 36, "the arc may stay"}, {0.001, 36, 0}, {1.5, 24, "can break"}};
    for (int i = 0; i < 4; i++) {
        b = rest();
        coil(b, RATED);
        for (int step = 0; nc(b); step++) {
            CHECK(step < 200);
            carry(b, ELEM_NC_RON, ROWS[i].share * AMPS, 0.25);
        }
        contact(b, ROWS[i].volts);
        /* An arc that goes out by itself is gone within 10 ms. Before that nobody can say that it stays. */
        wait_ms(b, 9);
        CHECK((bench_faults(b) > 0) == (ROWS[i].share > 1));
        wait_ms(b, 2);
        CHECK((bench_faults(b) > 0) == (ROWS[i].says != 0));
        CHECK(!ROWS[i].says || strstr(bench_log(b), ROWS[i].says));
        bench_free(b);
    }
}
static void never_joins_all_three(void) {
    tried = PIN_NO;
    bench *b = rest();
    CHECK(bench_tuned(b, ELEM_NC_CLOSED) == 1);
    for (int i = 0; i < 6; i++) {
        coil(b, i % 2 ? 0 : RATED);
        int open = 0;
        for (int step = 0; step < 200; step++) {
            wait_ms(b, 0.1);
            bool nc = bench_tuned(b, ELEM_NC_CLOSED) == 1;
            CHECK(!(nc && no(b)));
            open += !nc && !no(b);
        }
        CHECK(open > 10);
        CHECK(no(b) == (i % 2 == 0) && (bench_tuned(b, ELEM_NC_CLOSED) == 1) == (i % 2 == 1));
    }
    bench_free(b);
}
#endif

int main(void) {
    moves_within_its_times();
    starts_and_stops_at_the_worst_voltage();
    complains_about_the_load();
#ifdef CHANGES_OVER
    judges_the_resting_contact_as_well();
    never_joins_all_three();
#endif
    return 0;
}
