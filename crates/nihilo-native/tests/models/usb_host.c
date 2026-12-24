/* The USB-C source with a device made of resistors. Limits from the USB Type-C
 * specification R2.5: tables 4-27 to 4-29, 4-32, 4-34 and 4-38. */
#include "bench.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

extern const nh_model usb_host;

/* What hangs at the other end of the cable, in ohms; INFINITY: nothing. */
typedef struct device {
    double cc1, cc2, load;
    double volts; /* held on VBUS from elsewhere */
    bool joined;  /* CC1 and CC2 lie on one resistor, `cc1` */
} device;

static const device GOOD = {5100, 5100, 50, 0, false};

/* Rows of offers.csv. */
static const struct offer {
    double amps, rp, cc_least, cc_most, device_least, device_most;
} OFFERS[] = {{0.5, 56e3, 0.2, 1.6, 0.3, 0.7}, {1.5, 22e3, 0.5, 1.6, 0.7, 1.3}, {3, 10e3, 0.8, 2.6, 1.3, 2.2}};
static const struct offer *offer = &OFFERS[1];

static bool closed(const bench *b, int element_param) {
    return bench_tuned(b, element_param) == 1;
}
static bool powered(const bench *b) {
    return closed(b, ELEM_GATE_CLOSED);
}

static double divided(double volts, double above, double below) {
    return isinf(below) ? volts : volts * below / (above + below);
}

static double beside(double a, double b) {
    if (isinf(a) || isinf(b))
        return isinf(a) ? b : a;
    return a == 0 || b == 0 ? 0 : 1 / (1 / a + 1 / b);
}

/* The circuit of the package around the model. */
static void solve(bench *b, const device *d, double volts) {
    double chip1 = closed(b, ELEM_MARKED1_CLOSED) ? 1000 : INFINITY;
    double chip2 = closed(b, ELEM_MARKED2_CLOSED) ? 1000 : INFINITY;
    double cc1 = beside(d->cc1, chip1), cc2 = beside(d->cc2, chip2);
    if (d->joined) {
        cc1 = beside(cc1, chip2);
        double volts_there =
            closed(b, ELEM_SIDE1_CLOSED) || closed(b, ELEM_SIDE2_CLOSED) ? divided(5, offer->rp, cc1) : 0;
        bench_volts(b, PIN_CC1, volts_there);
        bench_volts(b, PIN_CC2, volts_there);
        bench_volts(b, PIN_VBUS, powered(b) ? divided(volts, 0.2, d->load) : d->volts);
        return;
    }
    bench_volts(b, PIN_CC1, closed(b, ELEM_SIDE1_CLOSED) ? divided(5, offer->rp, cc1) : 0);
    bench_volts(b, PIN_CC2, closed(b, ELEM_SIDE2_CLOSED) ? divided(5, offer->rp, cc2) : 0);
    bench_volts(b, PIN_VBUS, powered(b) ? divided(volts, 0.2, d->load) : d->volts);
}

static bench *source(bool connected, bool flipped) {
    bench *b = bench_new(&usb_host, 4);
    bench_param(b, PARAM_OFFERS, offer->amps);
    bench_param(b, PARAM_RP, offer->rp);
    bench_param(b, PARAM_CC_LEAST, offer->cc_least);
    bench_param(b, PARAM_CC_MOST, offer->cc_most);
    bench_param(b, PARAM_DEVICE_LEAST, offer->device_least);
    bench_param(b, PARAM_DEVICE_MOST, offer->device_most);
    bench_stimulus(b, STIM_VOLTS, 5);
    bench_stimulus(b, STIM_CONNECTED, connected);
    bench_stimulus(b, STIM_FLIPPED, flipped);
    bench_power(b, true);
    return b;
}

/* Runs until `t` or until VBUS changes; returns the time. */
static nh_time run(bench *b, const device *d, nh_time t) {
    bool before = powered(b);
    while (bench_now(b) < t && powered(b) == before) {
        solve(b, d, 5);
        bench_run(b, bench_now(b) + NH_MS);
    }
    return bench_now(b);
}

static void switches_on_when_a_device_is_there_for_100_to_200_ms(void) {
    for (int flipped = 0; flipped < 2; flipped++) {
        bench *b = source(true, flipped);
        CHECK(closed(b, ELEM_SIDE1_CLOSED) == !flipped && closed(b, ELEM_SIDE2_CLOSED) == flipped);
        CHECK(!powered(b));
        nh_time on = run(b, &GOOD, NH_S);
        CHECK(powered(b) && on >= 100 * NH_MS && on <= 200 * NH_MS);
        run(b, &GOOD, 3 * NH_S);
        CHECK(powered(b) && bench_log(b)[0] == 0);
        bench_free(b);
    }
}

/* 5.1 kohm with 20 % tolerance are a device, 800 to 1200 ohm are a cable. */
static void knows_a_device_from_a_cable(void) {
    static const struct {
        double ohms;
        const char *said;
    } cases[] = {{5100, ""},
                 {4080, ""},
                 {6120, ""},
                 {800, "something else"},
                 {1200, "something else"},
                 {0, "something else"},
                 {126000, "no device"},
                 {INFINITY, "no device: 5.00 V on CC1"}};
    for (int i = 0; i < 8; i++) {
        bench *b = source(true, false);
        device d = {cases[i].ohms, 5100, 50, 0, false};
        run(b, &d, 2 * NH_S);
        CHECK(powered(b) == (cases[i].said[0] == 0));
        run(b, &d, 5 * NH_S);
        CHECK(strstr(bench_log(b), cases[i].said) != NULL);
        const char *line = strchr(bench_log(b), '\n');
        CHECK((line == NULL) == powered(b) && (line == NULL || line[1] == 0)); /* said once */
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

/* Table 4-38: 0.713 to 1.32 V with a device, up to 0.299 V with a cable, and the
 * device has gone above 2.44 V at the latest. */
static void thresholds(void) {
    static const struct {
        double volts;
        bool on;
    } cases[] = {{0.299, false}, {0.713, true}, {1.32, true}, {2.44, false}};
    for (int i = 0; i < 4; i++) {
        bench *b = source(true, false);
        bench_volts(b, PIN_CC1, cases[i].volts);
        bench_volts(b, PIN_CC2, 0.94);
        for (int ms = 1; ms <= 1000; ms++) {
            bench_volts(b, PIN_VBUS, powered(b) ? 5 : 0);
            bench_run(b, (nh_time)ms * NH_MS);
        }
        CHECK(powered(b) == cases[i].on);
        bench_free(b);
    }
}

/* Only one resistor for both plugs is a common mistake; it works one way round. */
static void needs_a_resistor_on_the_side_that_is_used(void) {
    static const device half = {5100, INFINITY, 50, 0, false};
    for (int flipped = 0; flipped < 2; flipped++) {
        bench *b = source(true, flipped);
        run(b, &half, 2 * NH_S);
        CHECK(powered(b) == !flipped);
        CHECK((strstr(bench_log(b), "CC2") != NULL) == flipped);
        bench_free(b);
    }
}

static void counts_anew_when_the_contact_was_bad(void) {
    static const device none = {INFINITY, INFINITY, 50, 0, false};
    bench *b = source(true, false);
    run(b, &GOOD, 100 * NH_MS);
    run(b, &none, 106 * NH_MS);
    nh_time on = run(b, &GOOD, NH_S);
    CHECK(on >= 206 * NH_MS && on <= 306 * NH_MS);
    /* Pulled out: off within 20 ms. */
    run(b, &GOOD, NH_S);
    nh_time off = run(b, &none, 2 * NH_S);
    CHECK(!powered(b) && off > NH_S && off <= NH_S + 21 * NH_MS);
    bench_free(b);
}

static void switches_off_when_too_much_is_taken(void) {
    bench *b = source(true, false);
    device d = {5100, 5100, 5 / offer->amps - 0.2, 0, false}; /* what the source offers */
    nh_time on = run(b, &d, NH_S);
    run(b, &d, 2 * NH_S);
    CHECK(powered(b) && bench_faults(b) == 0);
    d.load = 5 / (offer->amps * 4 / 3) - 0.2; /* 2 A of 1.5 A */
    nh_time off = run(b, &d, 3 * NH_S);
    CHECK(!powered(b) && off > 2 * NH_S && off <= 2 * NH_S + 21 * NH_MS);
    char said[80];
    snprintf(said, sizeof said, "FAULT %.2f A taken from a source that offers %.1f A", offer->amps * 4 / 3,
             offer->amps);
    CHECK(strstr(bench_log(b), said) != NULL);
    /* It tries again, and again, but does not repeat itself. */
    nh_time again = run(b, &d, 4 * NH_S);
    CHECK(powered(b) && again - off >= 100 * NH_MS && again - off <= 200 * NH_MS);
    off = run(b, &d, 5 * NH_S);
    CHECK(!powered(b) && off - again > 6 * NH_MS); /* time to charge a capacitor */
    for (int i = 0; i < 6; i++)
        run(b, &d, bench_now(b) + NH_S);
    CHECK(bench_faults(b) == 1);
    d.load = 50;
    run(b, &d, bench_now(b) + NH_S);
    run(b, &d, bench_now(b) + NH_S);
    CHECK(powered(b) && on > 0);
    bench_free(b);
}

/* Capacitors being charged at the moment of one look. */
static void forgives_a_short_rush(void) {
    static const device rush = {5100, 5100, 0.1, 0, false};
    bench *b = source(true, false);
    run(b, &GOOD, NH_S);
    run(b, &GOOD, NH_S);
    solve(b, &rush, 5);
    bench_run(b, bench_now(b) + 5 * NH_MS);
    run(b, &GOOD, bench_now(b) + NH_S);
    CHECK(powered(b) && bench_log(b)[0] == 0);
    bench_free(b);
}

/* 5 V go away and come back, as if a computer slept: nothing is switched. */
static void a_dip_of_the_supply_is_not_its_business(void) {
    bench *b = source(true, false);
    run(b, &GOOD, NH_S);
    bench_stimulus(b, STIM_VOLTS, 0);
    solve(b, &GOOD, 0);
    bench_run(b, bench_now(b) + 300 * NH_MS);
    bench_volts(b, PIN_VBUS, 3); /* charged from elsewhere, above the source */
    bench_run(b, bench_now(b) + 300 * NH_MS);
    CHECK(powered(b));
    bench_stimulus(b, STIM_VOLTS, 5);
    run(b, &GOOD, 3 * NH_S);
    CHECK(powered(b) && bench_log(b)[0] == 0);
    bench_free(b);
}

static void follows_the_cable(void) {
    bench *b = source(false, false);
    run(b, &GOOD, 2 * NH_S);
    CHECK(!closed(b, ELEM_SIDE1_CLOSED) && !closed(b, ELEM_SIDE2_CLOSED) && !powered(b));
    CHECK(bench_log(b)[0] == 0);
    nh_time in = bench_now(b);
    bench_stimulus(b, STIM_CONNECTED, 1);
    nh_time on = run(b, &GOOD, 3 * NH_S);
    CHECK(powered(b) && on - in >= 100 * NH_MS && on - in <= 200 * NH_MS);
    /* Turned round, which means out and in again. */
    bench_stimulus(b, STIM_FLIPPED, 1);
    CHECK(!powered(b) && !closed(b, ELEM_SIDE1_CLOSED) && closed(b, ELEM_SIDE2_CLOSED));
    in = bench_now(b);
    on = run(b, &GOOD, 5 * NH_S);
    CHECK(powered(b) && on - in >= 100 * NH_MS && on - in <= 200 * NH_MS);
    bench_stimulus(b, STIM_CONNECTED, 0);
    CHECK(!powered(b) && !closed(b, ELEM_SIDE1_CLOSED) && !closed(b, ELEM_SIDE2_CLOSED));
    run(b, &GOOD, 6 * NH_S);
    CHECK(!powered(b) && bench_log(b)[0] == 0);
    bench_free(b);
}

/* A device with a battery and no diode: a source waits for 0.8 V (vSafe0V). */
static void waits_while_there_is_a_voltage_already(void) {
    device battery = {5100, 5100, 50, 3.9, false};
    bench *b = source(true, false);
    run(b, &battery, NH_S);
    battery.volts = 0.81;
    run(b, &battery, 2 * NH_S);
    CHECK(!powered(b));
    battery.volts = 0.79;
    run(b, &battery, 3 * NH_S);
    CHECK(powered(b) && bench_now(b) <= 2 * NH_S + 10 * NH_MS);
    /* Nothing but the device can have put it there. */
    const char *said = strstr(bench_log(b), "the device feeds VBUS from behind: 3.9 V though this source is not on");
    CHECK(said != NULL && strchr(said, '\n')[1] == 0 && bench_faults(b) == 1);
    bench_free(b);
}

/* One resistor for both contacts: the plain cable works both ways round, the one with a
 * chip not at all. The first boards of a well known computer had it. */
static void two_contacts_on_one_resistor(void) {
    device joined = GOOD;
    joined.joined = true;
    for (int i = 0; i < 8; i++) {
        bool flipped = i & 1, marked = i & 2, shared = i & 4;
        bench *b = source(true, flipped);
        bench_stimulus(b, STIM_MARKED, marked);
        CHECK(closed(b, ELEM_MARKED1_CLOSED) == (marked && flipped));
        CHECK(closed(b, ELEM_MARKED2_CLOSED) == (marked && !flipped));
        run(b, shared ? &joined : &GOOD, 2 * NH_S);
        CHECK(powered(b) == !(marked && shared));
        CHECK(bench_faults(b) == (marked && shared));
        CHECK((strstr(bench_log(b), "CC1 and CC2 of the socket are joined") != NULL) == (marked && shared));
        bench_free(b);
    }
}

/* What a device holds on VBUS before the source has ever been on comes from the device. */
static void blames_who_feeds_it_from_behind(void) {
    device fed = GOOD;
    fed.volts = 5.1;
    bench *b = source(true, false);
    for (int i = 0; i < 5; i++)
        run(b, &fed, bench_now(b) + NH_S);
    CHECK(!powered(b) && bench_faults(b) == 1 && strstr(bench_log(b), "feeds VBUS from behind: 5.1 V") != NULL);
    CHECK(strchr(bench_log(b), '\n')[1] == 0);
    bench_free(b);

    /* The second supply comes when the cable is in already. */
    b = source(true, false);
    run(b, &GOOD, NH_S);
    run(b, &GOOD, 2 * NH_S);
    CHECK(powered(b) && bench_faults(b) == 0);
    for (int ms = 0; ms < 100; ms++) {
        bench_volts(b, PIN_VBUS, 5.02);
        bench_run(b, bench_now(b) + NH_MS);
    }
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "against what the source gives") != NULL);
    bench_free(b);
}

/* The source itself starts anew while the capacitor of the device is still charged. */
static void a_source_that_starts_again_blames_nobody(void) {
    device d = GOOD;
    bench *b = source(true, false);
    run(b, &d, NH_S);
    run(b, &d, 2 * NH_S);
    bench_volts(b, PIN_VBUS, 4.9);
    bench_power(b, false);
    bench_run(b, bench_now(b) + 500 * NH_MS);
    bench_power(b, true);
    bench_volts(b, PIN_VBUS, 1);
    bench_run(b, bench_now(b) + 50 * NH_US);
    d.volts = 4.9;
    run(b, &d, bench_now(b) + NH_S);
    CHECK(!powered(b) && bench_faults(b) == 0 && strstr(bench_log(b), "still holds a charge") != NULL);
    d.volts = 0.5;
    run(b, &d, bench_now(b) + NH_S);
    CHECK(powered(b) && bench_faults(b) == 0);
    bench_free(b);
}

/* Pulled out and put back in while a large capacitor is still charged, and one behind a
 * coil that first gives a part of its charge back. */
static void a_charge_that_is_left_is_no_feeder(void) {
    device d = GOOD;
    bench *b = source(true, false);
    run(b, &d, NH_S);
    run(b, &d, 2 * NH_S);
    bench_stimulus(b, STIM_CONNECTED, 0);
    for (int ms = 0; ms < 3000; ms++) {
        if (ms == 300)
            bench_stimulus(b, STIM_CONNECTED, 1);
        d.volts = ms < 20 ? 2 : 4 * exp(-ms / 1000.0);
        if (!powered(b))
            solve(b, &d, 5);
        else
            bench_volts(b, PIN_VBUS, 4.98);
        bench_run(b, bench_now(b) + NH_MS);
    }
    CHECK(powered(b) && bench_faults(b) == 0);
    CHECK(strstr(bench_log(b), "still holds a charge") != NULL);
    bench_free(b);
}

int main(void) {
    for (int i = 0; i < 3; i++) {
        offer = &OFFERS[i];
        switches_on_when_a_device_is_there_for_100_to_200_ms();
        knows_a_device_from_a_cable();
        switches_off_when_too_much_is_taken();
    }
    offer = &OFFERS[1];
    thresholds();
    needs_a_resistor_on_the_side_that_is_used();
    counts_anew_when_the_contact_was_bad();
    forgives_a_short_rush();
    a_dip_of_the_supply_is_not_its_business();
    follows_the_cable();
    waits_while_there_is_a_voltage_already();
    two_contacts_on_one_resistor();
    blames_who_feeds_it_from_behind();
    a_charge_that_is_left_is_no_feeder();
    a_source_that_starts_again_blames_nobody();
    return 0;
}
