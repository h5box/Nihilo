/* WS2812B-V6 against the limits of its datasheet, V1.5 page 4: a 0 is high for
 * 220 to 380 ns, a 1 for 580 to 1000 ns, low lasts 580 to 1000 ns, a bit at
 * least 1.25 us, a reset more than 280 us. */
#include "bench.h"

#include <stdio.h>
#include <string.h>

extern const nh_model ws2812b;

static bench *powered(void) {
    bench *b = bench_new(&ws2812b, 4);
    bench_volts(b, PIN_VDD, 5);
    bench_wire(b, PIN_DIN, NH_LOW);
    bench_power(b, true);
    bench_run(b, NH_MS);
    return b;
}

static void pulse(bench *b, unsigned high_ns, unsigned low_ns) {
    bench_wire(b, PIN_DIN, NH_HIGH);
    bench_run(b, bench_now(b) + high_ns * NH_NS);
    bench_wire(b, PIN_DIN, NH_LOW);
    bench_run(b, bench_now(b) + low_ns * NH_NS);
}

/* The timing suggested by the facts: inside all limits. */
static void send(bench *b, uint32_t grb) {
    for (int bit = 23; bit >= 0; bit--)
        pulse(b, grb >> bit & 1 ? 650 : 350, grb >> bit & 1 ? 650 : 950);
}

static void reset(bench *b) {
    bench_run(b, bench_now(b) + 300 * NH_US);
}

static uint32_t rgb(bench *b) {
    nh_frame f = bench_frame(b);
    CHECK(f.width == 1 && f.height == 1 && f.rgb);
    return (uint32_t)f.pixels[0] << 16 | (uint32_t)f.pixels[1] << 8 | f.pixels[2];
}

/* Order on the wire: green, red, blue, highest bit first. */
static void shows_a_colour_after_the_reset(void) {
    bench *b = powered();
    CHECK(rgb(b) == 0);
    send(b, 0x80ff01);
    CHECK(rgb(b) == 0);
    reset(b);
    CHECK(rgb(b) == 0xff8001);
    send(b, 0x000000);
    CHECK(rgb(b) == 0xff8001);
    reset(b);
    CHECK(rgb(b) == 0);
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

/* Page 4, brightness over supply: 712, 315 and 220 mcd of green, red and blue at
 * 3.3 V, not more above, and less below. */
static void gets_weaker_below_its_supply(void) {
    static const struct {
        double volts, green, red, blue;
    } curve[] = {{2.9, 585, 300, 163}, {3.0, 585, 300, 163},    {3.1, 617, 308, 185}, {3.15, 649.5, 311.5, 195},
                 {3.2, 682, 315, 205}, {3.29, 709, 315, 218.5}, {3.3, 712, 315, 220}, {5.3, 712, 315, 220}};
    for (int i = 0; i < 8; i++) {
        bench *b = powered();
        bench_volts(b, PIN_VDD, curve[i].volts);
        send(b, 0xc8c8c8);
        reset(b);
        uint8_t *shown = bench_frame(b).pixels;
        CHECK_NEAR(shown[0], 200 * curve[i].red / 315, 0.51);
        CHECK_NEAR(shown[1], 200 * curve[i].green / 712, 0.51);
        CHECK_NEAR(shown[2], 200 * curve[i].blue / 220, 0.51);
        send(b, 0xffffff);
        reset(b);
        CHECK((strstr(bench_log(b), "at least 3.3 V") != NULL) == (curve[i].volts < 3.3));
        CHECK(strlen(bench_log(b)) < 100 && bench_faults(b) == 0); /* once */
        bench_free(b);
    }
}

/* 12 mA per colour at full brightness, 1 uA for the chip. */
static void draws_current_per_colour(void) {
    static const struct {
        uint32_t grb;
        double amps;
    } cases[] = {
        {0, 1e-6},           {0xff0000, 12.001e-3}, {0x00ff00, 12.001e-3}, {0x0000ff, 12.001e-3}, {0xffffff, 36.001e-3},
        {0x330000, 2.401e-3}};
    bench *b = powered();
    CHECK_NEAR(bench_load(b, PIN_VDD), 1e-6, 1e-12);
    for (int i = 0; i < 6; i++) {
        send(b, cases[i].grb);
        reset(b);
        CHECK_NEAR(bench_load(b, PIN_VDD), cases[i].amps, 1e-9);
    }
    bench_power(b, false);
    CHECK(bench_load(b, PIN_VDD) == 0);
    bench_power(b, true);
    CHECK(rgb(b) == 0);
    bench_free(b);
}

/* The colour changes 280 us after the last falling edge. */
static void waits_for_the_whole_reset(void) {
    bench *b = powered();
    send(b, 0x112233);
    nh_time fall = bench_now(b) - (0x112233 & 1 ? 650 : 950) * NH_NS;
    bench_run(b, fall + 280 * NH_US - NH_NS);
    CHECK(rgb(b) == 0);
    bench_run(b, fall + 280 * NH_US + NH_NS);
    CHECK(rgb(b) == 0x221133);
    bench_free(b);
}

/* What comes too early belongs to the lights behind this one. */
static void a_frame_after_a_short_reset_is_lost(void) {
    for (int good = 0; good < 2; good++) {
        bench *b = powered();
        send(b, 0x111111);
        bench_run(b, bench_now(b) + (good ? 280 : 278) * NH_US);
        send(b, 0x222222);
        reset(b);
        CHECK(rgb(b) == (good ? 0x222222u : 0x111111u));
        CHECK((strstr(bench_log(b), "too short for a reset (280 us)") == NULL) == good);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

enum { GOOD = 0, ODD_PULSE = 1, LONG_PULSE = 2, SHORT_PAUSE = 4, LONG_PAUSE = 8, SHORT_BIT = 16 };

/* What the model has to say about two bits of a frame with these times. */
static int complaints(unsigned high, unsigned low) {
    static const char *const kinds[] = {"FAULT DIN is high for %u ns: 220 to 380 is a 0, 580 to 1000 a 1",
                                        " DIN is high for %u ns, a bit at most for 1000",
                                        "FAULT DIN is low for %u ns between two bits, it has to be for 580",
                                        " DIN is low for %.1f us within a frame",
                                        "FAULT a bit takes %u ns, and at least 1250 are needed"};
    char lines[5][100];
    snprintf(lines[0], 100, kinds[0], high);
    snprintf(lines[1], 100, kinds[1], high);
    snprintf(lines[2], 100, kinds[2], low);
    snprintf(lines[3], 100, kinds[3], low * 1e-3);
    snprintf(lines[4], 100, kinds[4], high + low);
    bench *b = powered();
    for (int i = 0; i < 24; i++)
        pulse(b, i == 10 || i == 11 ? high : 350, i == 10 || i == 11 ? low : 950);
    reset(b);
    int found = 0, count = 0, said = 0;
    for (int i = 0; i < 5; i++)
        if (strstr(bench_log(b), lines[i])) {
            found |= 1 << i;
            count++;
        }
    for (const char *c = bench_log(b); *c; c++)
        said += *c == '\n';
    CHECK(said == count); /* nothing else, and nothing twice */
    bench_free(b);
    return found;
}

static void complains_one_step_outside_of_the_limits(void) {
    CHECK(complaints(250, 1000) == GOOD);
    CHECK(complaints(220, 1000) == SHORT_BIT); /* the shortest 0 needs a longer low than allowed */
    CHECK(complaints(219, 1000) == (ODD_PULSE | SHORT_BIT));
    CHECK(complaints(380, 1000) == GOOD);
    CHECK(complaints(381, 1000) == ODD_PULSE);
    CHECK(complaints(579, 1000) == ODD_PULSE);
    CHECK(complaints(580, 1000) == GOOD);
    CHECK(complaints(1000, 580) == GOOD);
    CHECK(complaints(1001, 580) == LONG_PULSE);
    CHECK(complaints(1000, 579) == SHORT_PAUSE);
    CHECK(complaints(350, 1001) == LONG_PAUSE);
    CHECK(complaints(650, 600) == GOOD);
    CHECK(complaints(650, 599) == SHORT_BIT);
}

/* A processor clock does not divide into whole picoseconds. */
static void forgives_rounding(void) {
    bench *b = powered();
    for (int i = 0; i < 24; i++) {
        nh_time start = bench_now(b);
        bench_wire(b, PIN_DIN, NH_HIGH);
        bench_run(b, start + 380 * NH_NS + 1);
        bench_wire(b, PIN_DIN, NH_LOW);
        bench_run(b, start + 1250 * NH_NS - 1);
    }
    reset(b);
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

/* The decision lies in the middle of the gap, at 480 ns. */
static void decides_what_the_datasheet_leaves_open(void) {
    for (int one = 0; one < 2; one++) {
        bench *b = powered();
        for (int i = 0; i < 24; i++)
            pulse(b, one ? 481 : 479, 900);
        reset(b);
        CHECK(rgb(b) == (one ? 0xffffffu : 0));
        CHECK(bench_faults(b) == 1); /* once, not 24 times */
        bench_free(b);
    }
}

static void keeps_its_colour_when_a_frame_is_cut_off(void) {
    bench *b = powered();
    send(b, 0x445566);
    reset(b);
    for (int i = 0; i < 23; i++)
        pulse(b, 650, 650);
    reset(b);
    CHECK(rgb(b) == 0x554466);
    CHECK(strstr(bench_log(b), "only 23 of 24 bits") != NULL && bench_faults(b) == 0);
    send(b, 0x010203); /* and starts anew */
    reset(b);
    CHECK(rgb(b) == 0x020103);
    bench_free(b);
}

/* Repeats what a pin did at the input of the next part. */
static void replay(const bench *from, int pin, bench *to, nh_time until) {
    const bench_edge *e;
    for (int i = 0, n = bench_edges(from, &e); i < n; i++) {
        if (e[i].pin != pin || e[i].at < bench_now(to))
            continue;
        bench_run(to, e[i].at);
        bench_wire(to, PIN_DIN, e[i].high ? NH_HIGH : NH_LOW);
    }
    bench_run(to, until);
}

/* Three in a row, the first fed with pulses at the edge of the limits. */
static void a_chain_shares_the_bits(void) {
    static const uint32_t colours[] = {0x123456, 0xffff00, 0x0055aa, 0x777777};
    bench *b[3] = {powered(), powered(), powered()};
    for (int i = 0; i < 4 * 24; i++) {
        bool one = colours[i / 24] >> (23 - i % 24) & 1;
        pulse(b[0], one ? 580 : 380, one ? 670 : 870);
    }
    reset(b[0]);
    for (int i = 1; i < 3; i++)
        replay(b[i - 1], PIN_DOUT, b[i], bench_now(b[0]) + 10 * NH_US);
    CHECK(rgb(b[0]) == 0x341256);
    CHECK(rgb(b[1]) == 0xffff00);
    CHECK(rgb(b[2]) == 0x5500aa);
    for (int i = 0; i < 3; i++) {
        CHECK(bench_log(b[i])[0] == 0); /* clean pulses all the way down */
        bench_free(b[i]);
    }
}

/* DOUT rises at most 300 ns after DIN, and only from the 25th bit on. */
static void passes_on_in_time(void) {
    bench *b = powered();
    send(b, 0xffffff);
    CHECK(bench_level(b, PIN_DOUT) == false);
    const bench_edge *e;
    int before = bench_edges(b, &e);
    for (int i = 0; i < before; i++)
        CHECK(e[i].pin != PIN_DOUT);
    nh_time start = bench_now(b);
    pulse(b, 650, 650);
    int n = bench_edges(b, &e), rises = 0;
    for (int i = before; i < n; i++)
        if (e[i].pin == PIN_DOUT && e[i].high) {
            CHECK(e[i].at > start && e[i].at <= start + 300 * NH_NS);
            rises++;
        }
    CHECK(rises == 1);
    bench_free(b);
}

/* A pulse in the shadow of the last one: a fault, and no hang. */
static void survives_a_storm_of_edges(void) {
    bench *b = powered();
    for (int i = 0; i < 1000; i++)
        pulse(b, 50, 50);
    CHECK(bench_faults(b) == 2);
    CHECK(strstr(bench_log(b), "high for 50 ns") != NULL && strstr(bench_log(b), "low for 50 ns") != NULL);
    reset(b);
    send(b, 0x0a0b0c);
    reset(b);
    CHECK(rgb(b) == 0x0b0a0c);
    bench_free(b);
}

/* Whatever comes in, DOUT gives a whole 0 or a whole 1 or nothing. */
static void sends_only_whole_pulses(void) {
    bench *b = powered();
    unsigned noise = 1;
    send(b, 0x000000);
    for (int i = 0; i < 5000; i++) {
        noise = noise * 1103515245 + 12345;
        pulse(b, 20 + (noise >> 16) % 900, 20 + (noise >> 8) % 900);
    }
    const bench_edge *e;
    nh_time rise = 0;
    int pulses = 0;
    for (int i = 0, n = bench_edges(b, &e); i < n; i++) {
        if (e[i].pin != PIN_DOUT)
            continue;
        if (e[i].high)
            rise = e[i].at;
        else {
            CHECK(e[i].at - rise == 350 * NH_NS || e[i].at - rise == 650 * NH_NS);
            pulses++;
        }
    }
    CHECK(pulses > 2000);
    bench_free(b);
}

/* The line is high when the light gets its supply, and stays so for a while. */
static void starts_with_a_high_line(void) {
    bench *b = bench_new(&ws2812b, 4);
    bench_volts(b, PIN_VDD, 5);
    bench_wire(b, PIN_DIN, NH_HIGH);
    bench_power(b, true);
    bench_run(b, NH_MS);
    bench_wire(b, PIN_DIN, NH_LOW);
    reset(b);
    CHECK(rgb(b) == 0 && bench_faults(b) == 0);
    send(b, 0x010203);
    reset(b);
    CHECK(rgb(b) == 0x020103);
    bench_free(b);
}

int main(void) {
    shows_a_colour_after_the_reset();
    gets_weaker_below_its_supply();
    draws_current_per_colour();
    waits_for_the_whole_reset();
    a_frame_after_a_short_reset_is_lost();
    complains_one_step_outside_of_the_limits();
    forgives_rounding();
    decides_what_the_datasheet_leaves_open();
    keeps_its_colour_when_a_frame_is_cut_off();
    a_chain_shares_the_bits();
    passes_on_in_time();
    survives_a_storm_of_edges();
    sends_only_whole_pulses();
    starts_with_a_high_line();
    return 0;
}
