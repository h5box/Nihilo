/* Maxim MAX7219, after 19-4452 Rev 4. A digit is a switch to ground, a segment a current source from the
 * supply; one digit after the other is lit for 1/32 to 31/32 of its time.
 *
 * The bits come as edges at CLK, or as words at the port. A chain through DOUT works with edges only.
 *
 * Left out: the first scan after shutdown comes at once, and the current does not depend on the voltage of
 * the LEDs: table 11 is read for 2 V. */
#include "nh_math.h"
#include "nh_model.h"
#include <math.h>
#include <string.h>

#define SCANS 800 /* of eight digits in a second, typical */
#define DIGIT_TIME (NH_S / (8 * SCANS))
#define RUNNING 8e-3
#define RESTING 150e-6
#define PROBE 3e3 /* as in package.nhl */
enum { DECODE = 9, INTENSITY, SCAN_LIMIT, ON, TEST = 15 };

static const int digits[8] = {PIN_DIG0, PIN_DIG1, PIN_DIG2, PIN_DIG3, PIN_DIG4, PIN_DIG5, PIN_DIG6, PIN_DIG7};
/* In the order of the bits: D7 is the point, D6 is A and D0 is G. */
static const int lows[8] = {ELEM_G_LOW_CLOSED, ELEM_F_LOW_CLOSED, ELEM_E_LOW_CLOSED, ELEM_D_LOW_CLOSED,
                            ELEM_C_LOW_CLOSED, ELEM_B_LOW_CLOSED, ELEM_A_LOW_CLOSED, ELEM_DP_LOW_CLOSED};
static const int sources[8] = {ELEM_G_AMPS, ELEM_F_AMPS, ELEM_E_AMPS, ELEM_D_AMPS,
                               ELEM_C_AMPS, ELEM_B_AMPS, ELEM_A_AMPS, ELEM_DP_AMPS};
/* Table 5, bits as above: 0 to 9, dash, E, H, L, P, blank. */
static const uint8_t font[16] = {0x7e, 0x30, 0x6d, 0x79, 0x33, 0x5b, 0x5f, 0x70,
                                 0x7f, 0x7b, 0x01, 0x4f, 0x37, 0x0e, 0x67, 0x00};

typedef struct chip {
    uint8_t reg[16];
    uint16_t shift;
    uint8_t digit;
    bool lit, scanning, next, told;
    nh_time begins; /* of the digit that is on */
} chip;

/* Table 11 for LEDs of 2.0 V, between its lines a straight one on paper with two logarithmic scales. */
static double peak(nh_part *p) {
    static const double ohms[] = {11.8e3, 17.1e3, 28.0e3, 63.7e3}, amps[] = {40e-3, 30e-3, 20e-3, 10e-3};
    double at = nh_volts(p, PIN_ISET);
    if (at < 1e-3)
        return 0; /* nothing is connected */
    double r = PROBE * (nh_volts(p, PIN_VCC) / at - 1);
    if (r < 1)
        r = 1;
    int i = r < ohms[1] ? 0 : r < ohms[2] ? 1 : 2;
    return amps[i] * nh_pow(amps[i + 1] / amps[i], nh_log(r / ohms[i]) / nh_log(ohms[i + 1] / ohms[i]));
}

static void light(nh_part *p, chip *c, bool on) {
    bool test = c->reg[TEST] & 1;
    uint8_t what = c->reg[1 + c->digit];
    if (c->reg[DECODE] >> c->digit & 1)
        what = (uint8_t)(font[what & 15] | (what & 0x80));
    if (test)
        what = 0xff;
    if (!on)
        what = 0;
    double amps = what ? peak(p) : 0;
    if (what && !test) {
        /* Table 9. The third of it is what the current of the same resistor varies by, 30 to 45 mA. */
        int count = (c->reg[SCAN_LIMIT] & 7) + 1;
        if (count < 4 && amps > count * 10e-3 * 1.33 && !c->told) {
            nh_fault(
                p, "%.0f mA for each segment and %d digits in turn: the most is %d mA, take a larger resistor at ISET",
                amps * 1e3, count, count * 10);
            c->told = true;
        }
    }
    for (int i = 0; i < 8; i++) {
        nh_drive(p, digits[i], on && i == c->digit ? NH_LOW : NH_HIGH);
        nh_tune(p, lows[i], !(what >> i & 1));
        nh_tune(p, sources[i], what >> i & 1 ? amps : 0);
    }
    c->lit = on;
}

static void begin(nh_part *p, chip *c) {
    int share = c->reg[TEST] & 1 ? 31 : 2 * (c->reg[INTENSITY] & 15) + 1;
    c->begins = nh_now(p);
    light(p, c, true);
    nh_wake_at(p, c->begins + DIGIT_TIME * share / 32);
}

/* Shut down or awake, after a register has changed. */
static void settle(nh_part *p, chip *c) {
    bool scanning = (c->reg[ON] | c->reg[TEST]) & 1;
    if (scanning == c->scanning)
        return;
    c->scanning = scanning;
    nh_load(p, PIN_VCC, scanning ? RUNNING : RESTING);
    c->digit = 0;
    if (scanning) {
        begin(p, c);
    } else {
        light(p, c, false);
        nh_wake_at(p, NH_NEVER);
    }
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    memset(c, 0, sizeof *c);
    if (!on)
        return;
    nh_load(p, PIN_VCC, RESTING);
    nh_drive(p, PIN_DOUT, NH_LOW);
    light(p, c, false);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->lit) {
        light(p, c, false);
        nh_wake_at(p, c->begins + DIGIT_TIME);
        return;
    }
    int last = c->reg[TEST] & 1 ? 7 : c->reg[SCAN_LIMIT] & 7;
    c->digit = c->digit < last ? c->digit + 1 : 0;
    begin(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_CLK) {
        if (high) {
            c->next = c->shift >> 15;
            c->shift = (uint16_t)(c->shift << 1 | nh_level(p, PIN_DIN));
        } else {
            nh_drive(p, PIN_DOUT, c->next ? NH_HIGH : NH_LOW);
        }
    } else if (pin == PIN_LOAD && high) {
        int at = c->shift >> 8 & 15;
        if (at && at != 13 && at != 14)
            c->reg[at] = (uint8_t)c->shift;
        settle(p, c);
    }
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    chip *c = state;
    if (bits) {
        c->shift = (uint16_t)(c->shift << bits | in);
        return 0;
    }
    /* It takes bits at the rising edge, wherever the clock rests. */
    nh_listen(p, port, &(nh_msg){.flags = nh_level(p, PIN_CLK) ? NH_CPOL | NH_CPHA : 0});
    return 0;
}

const nh_model max7219 = {
    .name = "max7219",
    .state_size = sizeof(chip),
    .power = power,
    .edge = edge,
    .wake = wake,
    .spi = spi,
};
