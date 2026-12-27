/* MAX31865, after its datasheet 19-6478.
 *
 * The converter takes what is at its inputs when a conversion begins, once, and has the result
 * after the longest time that the sheet allows. Left out: noise, and how its filter answers to
 * hum. What a write to the configuration does while a conversion runs is not published: here the
 * conversion ends without a result. */
#include "nh_model.h"

#define SPI_SCK PIN_SCLK
#define SPI_MOSI PIN_SDI
#define SPI_MISO PIN_SDO
#define SPI_CPHA 1
#define SPI_CPOL nh_level(p, PIN_SCLK)
#include "model/spi/spi.h"

#include <math.h>

enum { CONFIG, RTD_HIGH, RTD_LOW, HIGH_HIGH, HIGH_LOW, LOW_HIGH, LOW_LOW, FAULTS, REGISTERS };
enum { BIAS = 0x80, AUTO = 0x40, ONE_SHOT = 0x20, THREE_WIRES = 0x10, CYCLE = 0x0c, CLEAR = 0x02, HZ50 = 0x01 };
enum { CYCLE_AUTO = 0x04, CYCLE_FIRST = 0x08, CYCLE_SECOND = 0x0c };
enum { ABOVE = 0x80, BELOW = 0x40, REFERENCE_HIGH = 0x20, REFERENCE_LOW = 0x10, INPUT_LOW = 0x08, VOLTAGE = 0x04 };

#define BIAS_VOLTS 2.0
#define AMPS_IDLE 3e-3 /* the most, with the converter off and at work */
#define AMPS_BUSY 3.5e-3
/* Beyond that the switches at the inputs open. */
#define ABOVE_SUPPLY 0.1
#define BELOW_GROUND 0.4
#define STEP (100 * NH_US) /* of the search for faults */
#define SETTLE (210 * NH_US)
#define LOOKS NH_MS /* how often it looks whether an input is beyond its limits; the real one always does */

typedef enum { IDLE, SINGLE, FIRST, REPEATED, CLOSED, OPENED } phase;

typedef struct chip {
    spi_wire wire;
    uint8_t reg[REGISTERS];
    uint8_t address;
    bool addressed, fresh; /* the address of this transfer has come; a result nobody has read */
    bool configured;       /* the configuration was written in this transfer */
    bool noted;
    uint8_t wish; /* what was written to it */
    uint8_t phase;
    uint16_t taken; /* the result to come */
    nh_time due, look;
    bool apart, open; /* the switches at the inputs; the one from FORCEM while it searches for faults */
} chip;

static void drdy(nh_part *p, chip *c, bool fresh) {
    c->fresh = fresh;
    nh_drive(p, PIN_DRDY, fresh ? NH_LOW : NH_HIGH);
}

static void mark(chip *c, uint8_t fault) {
    c->reg[FAULTS] |= fault;
    if (fault)
        c->reg[RTD_LOW] |= 1;
}

static bool beyond(nh_part *p) {
    static const int PINS[] = {PIN_FORCEP, PIN_FORCE2, PIN_FORCEM, PIN_RTDINP, PIN_RTDINM};
    double top = nh_volts(p, PIN_VDD) + ABOVE_SUPPLY;
    for (unsigned i = 0; i < sizeof PINS / sizeof PINS[0]; i++) {
        double v = nh_volts(p, PINS[i]);
        if (v > top || v < -BELOW_GROUND)
            return true;
    }
    return false;
}

static void switches(nh_part *p, chip *c) {
    c->apart = beyond(p);
    nh_tune(p, ELEM_FORCE_CLOSED, !c->apart);
    nh_tune(p, ELEM_RETURN_CLOSED, !c->apart && !c->open);
}
static void let_go(nh_part *p, chip *c, bool open) {
    c->open = open;
    switches(p, c);
}
static void sleep_until_next(nh_part *p, const chip *c) {
    nh_wake_at(p, c->due < c->look ? c->due : c->look);
}

static uint16_t sample(nh_part *p, const chip *c) {
    double plus = nh_volts(p, PIN_RTDINP), in = plus - nh_volts(p, PIN_RTDINM);
    double reference = nh_volts(p, PIN_REFINP) - nh_volts(p, PIN_REFINM);
    if (c->reg[CONFIG] & THREE_WIRES)
        in -= nh_volts(p, PIN_FORCE2) - plus;
    if (reference < 1e-6)
        return in > 0 ? 0x7fff : 0;
    double code = floor(in / reference * 32768 + nh_stimulus(p, STIM_OFFSET) + 0.5);
    return (uint16_t)nh_converted(p, PIN_RTDINP, code < 0 ? 0 : code > 0x7fff ? 0x7fff : (uint32_t)code, 0x7fff);
}

static void set_bias(nh_part *p, const chip *c) {
    /* While it converts by itself the voltage is there, whatever the bit says. */
    nh_tune(p, ELEM_BIAS_CLOSED, (c->reg[CONFIG] & (BIAS | AUTO)) != 0);
}

static void go(nh_part *p, chip *c, uint8_t next, nh_time after) {
    c->phase = next;
    c->due = next == IDLE ? NH_NEVER : nh_now(p) + after;
    nh_load(p, PIN_VDD, next == IDLE ? AMPS_IDLE : AMPS_BUSY);
    sleep_until_next(p, c);
}

static void convert(nh_part *p, chip *c, uint8_t how) {
    bool hz50 = c->reg[CONFIG] & HZ50;
    nh_time single = hz50 ? 66 * NH_MS : 55 * NH_MS, repeated = hz50 ? 21 * NH_MS : 17600 * NH_US;
    c->taken = sample(p, c);
    go(p, c, how, how == REPEATED ? repeated : single);
}

static void finish(nh_part *p, chip *c) {
    uint16_t high = (uint16_t)(c->reg[HIGH_HIGH] << 8 | c->reg[HIGH_LOW]) >> 1;
    uint16_t low = (uint16_t)(c->reg[LOW_HIGH] << 8 | c->reg[LOW_LOW]) >> 1;
    if (beyond(p)) { /* no new results until that is over */
        mark(c, VOLTAGE);
        return;
    }
    c->reg[RTD_HIGH] = (uint8_t)(c->taken >> 7);
    c->reg[RTD_LOW] = (uint8_t)(c->taken << 1);
    mark(c, (c->taken >= high ? ABOVE : 0) | (c->taken <= low ? BELOW : 0));
    if (c->reg[FAULTS])
        c->reg[RTD_LOW] |= 1;
    drdy(p, c, true);
}

/* What was written to the configuration works when CS goes high. */
static void obey(nh_part *p, chip *c) {
    uint8_t wish = c->wish, cycle = wish & CYCLE;
    bool waits = (c->reg[CONFIG] & CYCLE) == CYCLE_FIRST;
    if (c->phase == REPEATED && (wish ^ c->reg[CONFIG]) & HZ50 && wish & AUTO)
        nh_fault(p, "the notch frequency was changed while it converts by itself, which the datasheet forbids");
    c->reg[CONFIG] = wish & (BIAS | AUTO | THREE_WIRES | HZ50);
    if (wish & CLEAR && !(wish & (ONE_SHOT | CYCLE))) {
        c->reg[FAULTS] = 0;
        c->reg[RTD_LOW] &= 0xfe;
    }
    set_bias(p, c);
    if (cycle != CYCLE_SECOND || !waits)
        let_go(p, c, false);
    if (cycle && wish & ONE_SHOT) {
        go(p, c, IDLE, 0); /* both are ignored */
    } else if (cycle) {
        c->reg[CONFIG] = (c->reg[CONFIG] & (uint8_t)~AUTO) | cycle;
        if (cycle == CYCLE_SECOND && waits)
            go(p, c, OPENED, STEP);
        else
            go(p, c, CLOSED, 2 * STEP);
    } else if (wish & AUTO) {
        if (c->phase != FIRST && c->phase != REPEATED)
            convert(p, c, FIRST);
    } else if (wish & ONE_SHOT) {
        if (!(wish & BIAS) && !c->noted)
            nh_note(p, "a conversion without the voltage at BIAS measures nothing");
        c->noted = true;
        convert(p, c, SINGLE);
    } else {
        go(p, c, IDLE, 0);
    }
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    double limit = 0.85 * BIAS_VOLTS;
    if (nh_now(p) >= c->look) {
        c->look = nh_now(p) + LOOKS;
        if (beyond(p) != c->apart)
            switches(p, c);
    }
    if (nh_now(p) < c->due) {
        sleep_until_next(p, c);
        return;
    }
    switch ((phase)c->phase) {
    case SINGLE:
        finish(p, c);
        go(p, c, IDLE, 0);
        break;
    case FIRST:
    case REPEATED:
        finish(p, c);
        convert(p, c, REPEATED);
        break;
    case CLOSED:
        mark(c, nh_volts(p, PIN_REFINM) > limit ? REFERENCE_HIGH : 0);
        let_go(p, c, true);
        if ((c->reg[CONFIG] & CYCLE) == CYCLE_FIRST)
            go(p, c, IDLE, 0); /* it waits for the second half */
        else
            go(p, c, OPENED, STEP + SETTLE);
        break;
    case OPENED:
        mark(c,
             (nh_volts(p, PIN_REFINM) < limit ? REFERENCE_LOW : 0) | (nh_volts(p, PIN_RTDINM) < limit ? INPUT_LOW : 0));
        let_go(p, c, false);
        c->reg[CONFIG] &= (uint8_t)~CYCLE;
        go(p, c, IDLE, 0);
        break;
    case IDLE:
        break;
    }
}

static uint8_t peek(const chip *c) {
    uint8_t a = c->address & 0x7f;
    return a < REGISTERS ? c->reg[a] : 0xff;
}

static void put(nh_part *p, chip *c, uint8_t value) {
    uint8_t a = c->address & 0x7f;
    if (a == CONFIG) {
        c->wish = value;
        c->configured = true;
    } else if (a >= HIGH_HIGH && a <= LOW_LOW) {
        c->reg[a] = value;
    } else {
        nh_note(p, "write to register 0x%02x, which can only be read", a);
    }
}

static uint32_t spi_word(nh_part *p, void *state, uint32_t in, int bits) {
    chip *c = state;
    if (!bits) {
        c->addressed = c->configured = false;
        return SPI_SILENT;
    }
    if (!c->addressed) {
        c->addressed = true;
        c->address = (uint8_t)in;
    } else {
        uint8_t a = c->address & 0x7f;
        if (c->address & 0x80)
            put(p, c, (uint8_t)in);
        else if (a == RTD_HIGH || a == RTD_LOW)
            drdy(p, c, false);
        c->address = (c->address & 0x80) | ((a + 1) & 0x7f);
    }
    return c->address & 0x80 ? SPI_SILENT : peek(c);
}

static void spi_over(nh_part *p, void *state, bool whole) {
    chip *c = state;
    if (!whole)
        nh_note(p, "CS went high within a byte, which is lost");
    if (c->configured)
        obey(p, c);
    c->configured = false;
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on) {
        nh_tune(p, ELEM_FORCE_CLOSED, 0);
        nh_tune(p, ELEM_RETURN_CLOSED, 0);
        return;
    }
    c->look = nh_now(p) + LOOKS;
    let_go(p, c, false);
    c->reg[HIGH_HIGH] = c->reg[HIGH_LOW] = 0xff;
    drdy(p, c, false);
    set_bias(p, c);
    go(p, c, IDLE, 0);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    spi_edge(p, state, &c->wire, pin, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    chip *c = state;
    return spi_asked(p, state, &c->wire, port, in, bits);
}

const nh_model max31865_model = {
    .name = "max31865",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
};
