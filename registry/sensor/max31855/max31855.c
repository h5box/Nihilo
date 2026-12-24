/* MAX31855K, after its datasheet 19-5793, Rev 5.
 *
 * Its own voltage at T- and what tells a short from an open wire are not published: see
 * package.nhl. A result that is ready while CS is low is shown once CS is high. Estimates: what
 * it sends before the first result is zero, and after its 32 bits as well. Left out: noise, and
 * that the voltage of a thermocouple is no straight line, which neither chip nor model knows. */
#include "nh_model.h"

#define SPI_MOSI (-1)
#define SPI_MISO PIN_SO
#include "model/spi/spi.h"

#include <math.h>

#define FIRST (200 * NH_MS)
#define CONVERSION (100 * NH_MS)
#define AMPS 1.5e-3
#define VOLTS_PER_KELVIN 41.276e-6

enum { OPEN = 1, TO_GROUND = 2, TO_SUPPLY = 4, FAULT = 0x10000 };

/* What counts as a short to one of the two, and as a wire that hangs open. */
#define NEAR_GROUND 0.1
#define NEAR_SUPPLY 0.3
#define FULL_SCALE 0.1

typedef struct chip {
    spi_wire wire;
    uint32_t ready, shown; /* the last result, and the one that firmware sees */
    uint8_t sent;          /* bytes of it */
} chip;

/* A number of so many steps, in `bits` bits. */
static uint32_t field(double steps, int bits) {
    double top = (double)(1 << (bits - 1)) - 1, whole = floor(steps + 0.5);
    whole = whole > top ? top : whole < -top - 1 ? -top - 1 : whole;
    return (uint32_t)(int32_t)whole & ((1u << bits) - 1);
}

static uint32_t measure(nh_part *p) {
    double plus = nh_volts(p, PIN_TP), minus = nh_volts(p, PIN_TM), supply = nh_volts(p, PIN_VCC);
    double own = nh_stimulus(p, STIM_TEMPERATURE) + nh_stimulus(p, STIM_OWN_ERROR);
    double far = own + (plus - minus) / VOLTS_PER_KELVIN + nh_stimulus(p, STIM_ERROR);
    uint32_t result = field(own * 16, 12) << 4;
    if (minus < NEAR_GROUND || plus < NEAR_GROUND)
        return result | field(far * 4, 14) << 18 | FAULT | TO_GROUND;
    if (minus > supply - NEAR_SUPPLY)
        return result | field(far * 4, 14) << 18 | FAULT | TO_SUPPLY;
    if (plus - minus > FULL_SCALE)
        return result | 0x1fffu << 18 | FAULT | OPEN;
    return result | field(far * 4, 14) << 18;
}

static uint32_t spi_word(nh_part *p, void *state, uint32_t in, int bits) {
    chip *c = state;
    (void)p;
    (void)in;
    c->sent = bits ? c->sent + 1 : 0;
    if (c->sent > 4)
        c->sent = 4;
    return c->sent < 4 ? c->shown >> (24 - 8 * c->sent) & 0xff : 0;
}

/* It may stop anywhere. */
static void spi_over(nh_part *p, void *state, bool whole) {
    chip *c = state;
    (void)p;
    (void)whole;
    c->shown = c->ready;
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_load(p, PIN_VCC, AMPS);
    nh_wake_at(p, nh_now(p) + FIRST);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    c->ready = measure(p);
    if (!c->wire.selected)
        c->shown = c->ready;
    nh_wake_at(p, nh_now(p) + CONVERSION);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    spi_edge(p, state, &c->wire, pin, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    chip *c = state;
    return spi_asked(p, state, &c->wire, port, in, bits);
}

const nh_model max31855 = {
    .name = "max31855",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
};
