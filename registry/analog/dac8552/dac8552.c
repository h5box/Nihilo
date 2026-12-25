/* TI DAC8552, after SLAS430A.
 *
 * An amplifier takes its current from the supply and never gets above it; the element of a regulator does
 * that, and here it follows the code. What it sinks runs through a diode of next to no voltage into a source
 * at the same voltage. Left out: the 8 us until an output is there. */
#include "nh_model.h"
#include <string.h>

#define LOOK (200 * NH_US)
#define ASTRAY 0.05  /* V: at 20 mA the resistance of the output makes less than half of that */
#define RAISED 0.023 /* V: what 20 mA into the output make of its diode and 1 ohm */

typedef struct setting {
    uint16_t code;
    uint8_t off; /* 0: on, 1: 1 kohm, 2: 100 kohm, 3: open */
} setting;

typedef struct chip {
    setting written[2], shown[2]; /* data buffers and what is loaded */
    double reference;
    uint32_t shift;
    uint8_t bits;            /* since SYNC went low */
    uint8_t high[2], low[2]; /* how often in a row an output was off by too much */
    bool told, told_fast;
} chip;

static const struct {
    int pin, volts, floor, sink, ground;
} channels[2] = {{PIN_VOUTA, ELEM_AMPLIFIERA_VOLTS, ELEM_FLOORA_VOLTS, ELEM_FLOORA_OHMS, ELEM_GROUNDA_OHMS},
                 {PIN_VOUTB, ELEM_AMPLIFIERB_VOLTS, ELEM_FLOORB_VOLTS, ELEM_FLOORB_OHMS, ELEM_GROUNDB_OHMS}};

static double target(nh_part *p, const chip *c, int i) {
    double v = c->reference * c->shown[i].code / 65536 + nh_stimulus(p, STIM_OFFSET);
    double supply = nh_volts(p, PIN_VDD);
    return v < 0 ? 0 : v > supply ? supply : v;
}

static void show(nh_part *p, chip *c) {
    static const double GROUND[4] = {1e9, 1e3, 100e3, 1e9};
    int on = 0;
    for (int i = 0; i < 2; i++) {
        uint8_t off = c->shown[i].off;
        nh_tune(p, channels[i].volts, off ? 0 : target(p, c, i));
        nh_tune(p, channels[i].floor, off ? 0 : target(p, c, i));
        nh_tune(p, channels[i].sink, off ? 1e9 : 1);
        nh_tune(p, channels[i].ground, GROUND[off]);
        on += !off;
        c->high[i] = c->low[i] = 0;
    }
    /* Typical: 310 uA at 3 V, 340 uA at 5 V, both on; the share of one is not stated. */
    bool strong = nh_volts(p, PIN_VDD) >= 3.6;
    nh_load(p, PIN_VDD, on ? (strong ? 340e-6 : 310e-6) * on / 2 : strong ? 0.7e-6 : 0.4e-6);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    memset(c, 0, sizeof *c);
    if (!on) {
        for (int i = 0; i < 2; i++) {
            nh_tune(p, channels[i].volts, 0);
            nh_tune(p, channels[i].sink, 1e9);
            nh_tune(p, channels[i].ground, 1e9);
        }
        nh_wake_at(p, NH_NEVER);
        return;
    }
    c->bits = 24; /* nothing counts before SYNC falls */
    c->reference = nh_volts(p, PIN_VREF);
    show(p, c);
    nh_wake_at(p, nh_now(p) + LOOK);
}

static uint8_t count(uint8_t n, bool more) {
    return more ? (uint8_t)(n + (n < 3)) : 0;
}

/* The outputs follow the reference, and somebody may hold them. */
static void wake(nh_part *p, void *state) {
    chip *c = state;
    double now = nh_volts(p, PIN_VREF), by = now - c->reference;
    if (by > 1e-4 || by < -1e-4) {
        c->reference = now;
        if (now > nh_volts(p, PIN_VDD) + 0.01 && !c->told) {
            nh_fault(p, "VREF is at %.2f V, above the supply: the outputs do not reach it", now);
            c->told = true;
        }
        show(p, c);
    }
    for (int i = 0; i < 2; i++) {
        double off = c->shown[i].off ? 0 : nh_volts(p, channels[i].pin) - target(p, c, i);
        c->high[i] = count(c->high[i], off > RAISED);
        c->low[i] = count(c->low[i], off < -ASTRAY);
        if (c->high[i] == 2)
            nh_fault(p, "output %c takes all it can and is still held above what the code says", 'A' + i);
        if (c->low[i] == 2)
            nh_fault(p, "output %c gives all it can: its voltage is lower than the code says", 'A' + i);
    }
    nh_wake_at(p, nh_now(p) + LOOK);
}

/* Table 1. */
static void execute(nh_part *p, chip *c) {
    uint32_t w = c->shift;
    if (w >> 22 & 3) {
        nh_fault(p, "the first two bits of a command have to be 0; this one is %06x", (unsigned)w);
        return;
    }
    setting *s = &c->written[w >> 18 & 1];
    s->off = w >> 16 & 3;
    if (!s->off)
        s->code = (uint16_t)w;
    for (int i = 0; i < 2; i++)
        if (w >> (20 + i) & 1)
            c->shown[i] = c->written[i];
    show(p, c);
}

static void take(nh_part *p, chip *c, uint32_t in, int bits) {
    if (c->bits >= 24)
        return; /* locked until SYNC falls again */
    c->shift = (c->shift << bits | in) & 0xffffff;
    c->bits = (uint8_t)(c->bits + bits);
    if (c->bits >= 24)
        execute(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_SYNC)
        c->bits = high ? 24 : 0;
    else if (pin == PIN_SCLK && !high && !nh_level(p, PIN_SYNC))
        take(p, c, nh_level(p, PIN_DIN), 1);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    chip *c = state;
    uint32_t bit = nh_when_of(p, port).bit_ps;
    if (bit && bit < 47 * NH_NS && nh_volts(p, PIN_VDD) < 3.5 && !c->told_fast) {
        c->told_fast = true;
        nh_fault(p, "SCLK has %.1f MHz: up to 3.6 V at VDD 20 MHz are allowed", 1e6 / bit);
    }
    if (bits) {
        take(p, c, in, bits);
        return 0;
    }
    c->bits = 0;
    /* It takes bits at the falling edge, wherever the clock rests. */
    nh_listen(p, port, &(nh_msg){.flags = nh_level(p, PIN_SCLK) ? NH_CPOL : NH_CPHA});
    return 0;
}

const nh_model dac8552 = {
    .name = "dac8552",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
};
