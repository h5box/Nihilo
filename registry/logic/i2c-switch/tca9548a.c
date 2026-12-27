/* TI TCA9548A, after SCPS207H.
 *
 * The register and its address. Between SDA and SD0, SCL and SC0 .. lies a transistor each, in
 * `model`; `gate0` to `gate7` put the gates of a channel at the supply. */
#include "nh_model.h"

enum { CHANNELS = 8 };

#define VTO(w)                                                                                                         \
    {                                                                                                                  \
        ELEM_##w##0_VTO, ELEM_##w##1_VTO, ELEM_##w##2_VTO, ELEM_##w##3_VTO, ELEM_##w##4_VTO, ELEM_##w##5_VTO,          \
            ELEM_##w##6_VTO, ELEM_##w##7_VTO                                                                           \
    }

static const int thresholds[2][CHANNELS] = {VTO(SD), VTO(SC)};
static const int clocks[CHANNELS] = {PIN_SC0, PIN_SC1, PIN_SC2, PIN_SC3, PIN_SC4, PIN_SC5, PIN_SC6, PIN_SC7};
static const int gates[CHANNELS] = {ELEM_GATE0_CLOSED, ELEM_GATE1_CLOSED, ELEM_GATE2_CLOSED, ELEM_GATE3_CLOSED,
                                    ELEM_GATE4_CLOSED, ELEM_GATE5_CLOSED, ELEM_GATE6_CLOSED, ELEM_GATE7_CLOSED};

typedef struct i2c_switch {
    bool told;
    uint8_t chosen, coming; /* a bit for each channel; what is written counts from the STOP on */
} i2c_switch;

/* From the typical voltage that comes through at 1.8, 2.5, 3.3 and 5 V, with 0.06 V for the 100 uA at which
 * it is measured. */
static double threshold(double supply) {
    static const double at[4] = {1.8, 2.5, 3.3, 5}, passed[4] = {1.1, 1.5, 1.9, 3.6};
    int i = supply < at[1] ? 0 : supply < at[2] ? 1 : 2;
    return supply - 0.06 - (passed[i] + (supply - at[i]) * (passed[i + 1] - passed[i]) / (at[i + 1] - at[i]));
}

static void choose(nh_part *p, i2c_switch *s, uint8_t channels) {
    for (int i = 0; i < CHANNELS; i++) {
        if (!((channels ^ s->chosen) >> i & 1))
            continue;
        for (int k = 0; k < 2 && channels >> i & 1; k++)
            nh_tune(p, thresholds[k][i], threshold(nh_volts(p, PIN_VCC)));
        nh_tune(p, gates[i], channels >> i & 1);
    }
    s->chosen = channels;
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    if (nh_level(p, PIN_A0) || nh_level(p, PIN_A1) || nh_level(p, PIN_A2))
        nh_fault(p, "an address pin is high: this part is described with the address 0x70, all three low");
    nh_load(p, PIN_VCC, 0.2e-6);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    i2c_switch *s = state;
    if (pin == PIN_RESET && !high) {
        s->coming = 0;
        choose(p, s, 0);
    }
    if (pin != PIN_SDA || high || !nh_level(p, PIN_SCL))
        return;
    /* A START. SCL is still high, and so has to be that of every branch. */
    for (int i = 0; i < CHANNELS && !s->told; i++)
        if (s->chosen >> i & 1 && !nh_level(p, clocks[i])) {
            s->told = true;
            nh_fault(p, "SC%d rests at %.1f V: this branch needs pull-ups of its own, for no more comes through", i,
                     nh_volts(p, clocks[i]));
        }
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    i2c_switch *s = state;
    (void)port, (void)read;
    return nh_level(p, PIN_RESET);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)p, (void)port;
    ((i2c_switch *)state)->coming = byte;
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)p, (void)port;
    return ((i2c_switch *)state)->coming;
}

static void i2c_stop(nh_part *p, void *state, int port) {
    i2c_switch *s = state;
    (void)port;
    choose(p, s, s->coming);
}

const nh_model tca9548a = {
    .name = "tca9548a",
    .state_size = sizeof(i2c_switch),
    .power = power,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
