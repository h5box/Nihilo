/* The TSC2046 and its driver against SBAS265G, January 2008, and the voltages that two foils of 300 and 600 ohm
 * have by Ohm's law. */
#include "pins.h"
#include "tsc2046_drv.h"

#include <math.h>
#include <string.h>

extern const nh_model tsc2046_model;

#define ACROSS 300.0
#define ALONG 600.0
#define VCC 3.3

static double px, py, finger; /* 0: nobody touches it */

/* Kirchhoff for the four wires and the two places under the finger, by relaxation. */
static void settle(bench *b) {
    static const int CLOSED[] = {ELEM_XP_CLOSED, ELEM_YP_CLOSED, ELEM_XN_CLOSED, ELEM_YN_CLOSED, ELEM_PEN_CLOSED};
    bool on[5];
    for (int i = 0; i < 5; i++)
        on[i] = bench_tuned(b, CLOSED[i]) > 0;
    enum { XP, YP, XN, YN, X, Y, NODES };
    double v[NODES] = {0}, g[NODES][NODES] = {{0}}, own[NODES] = {0}, in[NODES] = {0};
    g[X][XP] = g[XP][X] = 1 / ((1 - px) * ACROSS);
    g[X][XN] = g[XN][X] = 1 / (px * ACROSS);
    g[Y][YP] = g[YP][Y] = 1 / ((1 - py) * ALONG);
    g[Y][YN] = g[YN][Y] = 1 / (py * ALONG);
    g[X][Y] = g[Y][X] = finger > 0 ? 1 / finger : 1e-9;
    own[XP] = (on[0] ? 1 / 5.0 : 1e-9) + (on[4] ? 1 / 50e3 : 0);
    in[XP] = VCC * ((on[0] ? 1 / 5.0 : 0) + (on[4] ? 1 / 50e3 : 0));
    own[YP] = on[1] ? 1 / 5.0 : 1e-9;
    in[YP] = on[1] ? VCC / 5.0 : 0;
    own[XN] = on[2] ? 1 / 6.0 : 1e-9;
    own[YN] = on[3] ? 1 / 6.0 : 1e-9;
    /* Gauss. */
    double a[NODES][NODES + 1];
    for (int i = 0; i < NODES; i++) {
        double sum = own[i];
        for (int j = 0; j < NODES; j++) {
            a[i][j] = -g[i][j];
            sum += g[i][j];
        }
        a[i][i] = sum;
        a[i][NODES] = in[i];
    }
    for (int i = 0; i < NODES; i++)
        for (int k = 0; k < NODES; k++) {
            if (k == i)
                continue;
            double f = a[k][i] / a[i][i];
            for (int j = i; j <= NODES; j++)
                a[k][j] -= f * a[i][j];
        }
    for (int i = 0; i < NODES; i++)
        v[i] = a[i][NODES] / a[i][i];
    bench_volts(b, PIN_XP, v[XP]);
    bench_volts(b, PIN_YP, v[YP]);
    bench_volts(b, PIN_XN, v[XN]);
    bench_volts(b, PIN_YN, v[YN]);
}

static bench *chip(void) {
    bench *b = bench_new(&tsc2046_model, 17);
    px = py = 0.5;
    finger = 0;
    bench_stimulus(b, STIM_OFFSET, 0);
    bench_stimulus(b, STIM_INNER, 2.5);
    bench_stimulus(b, STIM_TEMPERATURE, 25);
    bench_volts(b, PIN_VCC, VCC);
    bench_volts(b, PIN_IOVDD, VCC);
    bench_volts(b, PIN_VREF, 2.5);
    bench_volts(b, PIN_VBAT, 5.0);
    bench_volts(b, PIN_AUX, 1.25);
    bench_wire(b, PIN_CS, NH_HIGH);
    bench_wire(b, PIN_DCLK, NH_LOW);
    bench_wire(b, PIN_DIN, NH_LOW);
    settle(b);
    bench_power(b, true);
    settle(b);
    return b;
}

/* Figure 9. */
static unsigned swap(bench *b, unsigned out) {
    unsigned in = 0;
    for (int i = 7; i >= 0; i--) {
        bench_wire(b, PIN_DIN, out >> i & 1 ? NH_HIGH : NH_LOW);
        CHECK(bench_drives(b, PIN_DOUT) != NH_Z);
        in = in << 1 | (bench_drives(b, PIN_DOUT) == NH_HIGH);
        bench_wire(b, PIN_DCLK, NH_HIGH);
        settle(b);
        bench_wire(b, PIN_DCLK, NH_LOW);
        settle(b);
    }
    return in;
}
/* The 16 bits that follow a control byte. */
static unsigned ask(bench *b, unsigned control) {
    bench_wire(b, PIN_CS, NH_LOW);
    CHECK(swap(b, control) == 0);
    CHECK(bench_drives(b, PIN_BUSY) == NH_HIGH);
    unsigned in = swap(b, 0) << 8;
    CHECK(bench_drives(b, PIN_BUSY) == NH_LOW);
    in |= swap(b, 0);
    bench_wire(b, PIN_CS, NH_HIGH);
    settle(b);
    CHECK(bench_drives(b, PIN_DOUT) == NH_Z && bench_drives(b, PIN_BUSY) == NH_Z);
    CHECK((in & 0x8007) == 0);
    return in >> 3;
}

/* Table 2 and equation 3. */
static void the_foils(void) {
    static const double AT[][3] = {{0.1, 0.9, 500}, {0.5, 0.5, 100}, {0.9, 0.2, 2000}, {0.3, 0.7, 1000}};
    bench *b = chip();
    for (int i = 0; i < 4; i++) {
        px = AT[i][0];
        py = AT[i][1];
        finger = AT[i][2];
        unsigned y = ask(b, 0x90), z1 = ask(b, 0xb0), z2 = ask(b, 0xc0), x = ask(b, 0xd0);
        CHECK_NEAR(x / 4096.0, px, 1.0 / 4096);
        CHECK_NEAR(y / 4096.0, py, 1.0 / 4096);
        /* From Y+ to X-: what the finger and the foils leave, without the switches. */
        double all = (1 - py) * ALONG + finger + px * ACROSS;
        CHECK_NEAR(z1 / 4096.0, px * ACROSS / all, 1.0 / 4096);
        CHECK_NEAR(z2 / 4096.0, (px * ACROSS + finger) / all, 1.0 / 4096);
        CHECK_NEAR(ACROSS * x / 4096 * ((double)z2 / z1 - 1), finger, 0.02 * finger + 3);
        /* 8 bits. */
        CHECK(ask(b, 0xd8) == (x & 0xff0));
    }
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* Table 1, figure 7 and equation 2. */
static void against_the_reference(void) {
    bench *b = chip();
    CHECK(!(bench_tuned(b, ELEM_REFERENCE_CLOSED) > 0));
    CHECK_NEAR(ask(b, 0xa7), 5.0 / 4 / 2.5 * 4096, 1);
    CHECK(bench_tuned(b, ELEM_REFERENCE_CLOSED) > 0);
    CHECK(!(bench_tuned(b, ELEM_BATTERY_CLOSED) > 0));
    CHECK_NEAR(ask(b, 0xe7), 2048, 1);
    static const double AT[] = {-40, 0, 25, 85};
    for (int i = 0; i < 4; i++) {
        bench_stimulus(b, STIM_TEMPERATURE, AT[i]);
        double few = ask(b, 0x87) * 2500.0 / 4096, many = ask(b, 0xf7) * 2500.0 / 4096;
        CHECK_NEAR(few, 600 - 2.1 * (AT[i] - 25), 0.7);
        CHECK_NEAR(2.573 * (many - few) - 273, AT[i], 1.8);
        /* The same from the constants of nature: 91 times the current. */
        CHECK_NEAR(many - few, 1.3807e-23 / 1.6022e-19 * (AT[i] + 273.15) * log(91) * 1e3, 0.8);
    }
    /* The power of table 5. */
    CHECK_NEAR(bench_load(b, PIN_VCC), 780e-6, 280e-6);
    ask(b, 0x90);
    CHECK(!(bench_tuned(b, ELEM_REFERENCE_CLOSED) > 0));
    CHECK(bench_load(b, PIN_VCC) <= 3e-6);
    CHECK(bench_faults(b) == 0);
    /* Without a reference. */
    bench_volts(b, PIN_VREF, 0);
    ask(b, 0xe4);
    CHECK(bench_faults(b) == 1);
    bench_free(b);
}

/* Table 5 and what page 16 says of PENIRQ. */
static void the_pen(void) {
    bench *b = chip();
    finger = 2000;
    settle(b);
    bench_run(b, bench_now(b) + NH_MS);
    /* Nobody has asked for it yet. */
    CHECK(bench_drives(b, PIN_PENIRQ) == NH_HIGH);
    ask(b, 0x90);
    bench_run(b, bench_now(b) + NH_MS);
    CHECK(bench_drives(b, PIN_PENIRQ) == NH_LOW);
    finger = 0;
    settle(b);
    bench_run(b, bench_now(b) + NH_MS);
    CHECK(bench_drives(b, PIN_PENIRQ) == NH_HIGH);
    /* 21 kohm are still seen, 36 kohm are not. */
    finger = 20e3;
    settle(b);
    bench_run(b, bench_now(b) + NH_MS);
    CHECK(bench_drives(b, PIN_PENIRQ) == NH_LOW);
    finger = 36e3;
    settle(b);
    bench_run(b, bench_now(b) + NH_MS);
    CHECK(bench_drives(b, PIN_PENIRQ) == NH_HIGH);
    /* Low while a foil is measured, high while anything else is, and with PD0 it sees nothing. */
    bench_wire(b, PIN_CS, NH_LOW);
    swap(b, 0xd0);
    CHECK(bench_drives(b, PIN_PENIRQ) == NH_LOW);
    swap(b, 0);
    swap(b, 0xe7);
    CHECK(bench_drives(b, PIN_PENIRQ) == NH_HIGH);
    bench_wire(b, PIN_CS, NH_HIGH);
    finger = 500;
    settle(b);
    bench_run(b, bench_now(b) + NH_MS);
    CHECK(bench_drives(b, PIN_PENIRQ) == NH_HIGH);
    bench_free(b);
}

/* 16 clocks for each conversion, and stopped in the middle. */
static void without_a_pause(void) {
    bench *b = chip();
    px = 0.25;
    py = 0.75;
    finger = 500;
    settle(b);
    bench_wire(b, PIN_CS, NH_LOW);
    swap(b, 0xd1);
    unsigned x = swap(b, 0) << 8, y;
    x |= swap(b, 0x91);
    y = swap(b, 0) << 8;
    y |= swap(b, 0xd0);
    CHECK_NEAR(x >> 3, 1024, 1);
    CHECK_NEAR(y >> 3, 3072, 1);
    swap(b, 0);
    bench_wire(b, PIN_CS, NH_HIGH);
    settle(b);
    CHECK(!(bench_tuned(b, ELEM_XP_CLOSED) > 0));
    CHECK_NEAR(ask(b, 0x90), 3072, 1);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* What it does with a finger is tested where there is a circuit, in the package. */
static void the_driver(void) {
    bench *b = chip();
    tsc2046 t;
    int32_t v;
    pins_of(b, 0, 0);
    CHECK(tsc2046_init(&t, PIN_CS, PIN_DCLK, PIN_DIN, PIN_DOUT) == HAL_OK);
    CHECK(tsc2046_battery_mv(&t, &v) == HAL_OK);
    CHECK_NEAR(v, 5000, 5);
    CHECK(tsc2046_aux_mv(&t, &v) == HAL_OK);
    CHECK_NEAR(v, 1250, 2);
    bench_stimulus(b, STIM_TEMPERATURE, 60);
    CHECK(tsc2046_decidegrees(&t, &v) == HAL_OK);
    CHECK_NEAR(v, 600, 20);
    CHECK(!(bench_tuned(b, ELEM_REFERENCE_CLOSED) > 0));
    CHECK(bench_tuned(b, ELEM_PEN_CLOSED) > 0);
    bench_free(b);
    b = chip();
    pins_of(b, 0, 0);
    bench_power(b, false);
    CHECK(tsc2046_init(&t, PIN_CS, PIN_DCLK, PIN_DIN, PIN_DOUT) == HAL_ENACK);
    bench_free(b);
}

int main(void) {
    the_foils();
    against_the_reference();
    the_pen();
    without_a_pause();
    the_driver();
    return 0;
}
