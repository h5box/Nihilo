#include "bq25895_drv.h"

enum { ADDRESS = 0x6a };
enum { INPUT = 0x00, MODES = 0x02, SYSTEM = 0x03, FAST = 0x04, STATUS = 0x0b, FAULT = 0x0c, BATV = 0x0e };
enum { SHIP = 0x09, LIMITS = 0x13, ID = 0x14 };
enum { LIMIT_MASK = 0x3f, CONV_START = 0x80, WD_RST = 0x40, OTG = 0x20, CHARGE = 0x10, BATFET_DIS = 0x20 };
enum { VDPM = 0x80, IDPM = 0x40, PART = 0x38, CHARGE_BELOW_3V = 0x02 };

static int get(hal_i2c bus, uint8_t reg, uint8_t *values, size_t n) {
    return hal_i2c_write_read(bus, ADDRESS, &reg, 1, values, n);
}

static int set(hal_i2c bus, uint8_t reg, uint8_t value) {
    const uint8_t b[] = {reg, value};
    return hal_i2c_write(bus, ADDRESS, b, sizeof b);
}

static int change(hal_i2c bus, uint8_t reg, uint8_t bits, uint8_t to) {
    uint8_t was;
    int e = get(bus, reg, &was, 1);
    return e ? e : set(bus, reg, (uint8_t)((was & ~bits) | to));
}

/* Steps above an offset, no more than there are. */
static uint8_t steps(uint16_t x, uint16_t offset, uint16_t step, uint8_t most) {
    unsigned n = x < offset ? 0 : (unsigned)(x - offset) / step;
    return n > most ? most : (uint8_t)n;
}

int bq25895_start(hal_i2c bus, const bq25895_cell *cell) {
    uint8_t id;
    int e = get(bus, ID, &id, 1);
    if (e) /* a bus that was held since a reset is free now */
        e = get(bus, ID, &id, 1);
    if (e)
        return e;
    if ((id & PART) != PART)
        return HAL_EDATA;
    const uint8_t told[] = {
        FAST,
        steps(cell->charge_ma, 0, 64, 0x4f),
        (uint8_t)(steps(cell->precharge_ma, 64, 64, 15) << 4 | steps(cell->end_ma, 64, 64, 15)),
        (uint8_t)(steps(cell->full_mv, 3840, 16, 0x30) << 2 | CHARGE_BELOW_3V),
    };
    e = hal_i2c_write(bus, ADDRESS, told, sizeof told);
    return e ? e : change(bus, SYSTEM, WD_RST | OTG | CHARGE, WD_RST | CHARGE);
}

int bq25895_feed(hal_i2c bus) {
    return change(bus, SYSTEM, WD_RST, WD_RST);
}

int bq25895_look(hal_i2c bus, bq25895_state *state) {
    uint8_t status, faults, now, limits;
    int e = get(bus, STATUS, &status, 1);
    /* The first reading has what was, the second what is. */
    if (!e)
        e = get(bus, FAULT, &faults, 1);
    if (!e)
        e = get(bus, FAULT, &now, 1);
    if (!e)
        e = get(bus, LIMITS, &limits, 1);
    if (e)
        return e;
    state->input = (bq25895_input)(status >> 5);
    state->charge = (bq25895_charge)(status >> 3 & 3);
    state->faults = (uint8_t)(faults | now);
    state->input_limit_ma = (uint16_t)(100 + (limits & LIMIT_MASK) * 50);
    state->limited = limits & (VDPM | IDPM);
    return HAL_OK;
}

int bq25895_input_limit(hal_i2c bus, uint16_t ma) {
    return change(bus, INPUT, LIMIT_MASK, steps(ma, 100, 50, LIMIT_MASK));
}

int bq25895_measure(hal_i2c bus) {
    return change(bus, MODES, CONV_START, CONV_START);
}

int bq25895_measured(hal_i2c bus, bq25895_values *values) {
    uint8_t busy, b[5];
    int e = get(bus, MODES, &busy, 1);
    if (e)
        return e;
    if (busy & CONV_START)
        return HAL_EDATA;
    e = get(bus, BATV, b, sizeof b);
    if (e)
        return e;
    values->cell_mv = (uint16_t)(2304 + (b[0] & 0x7f) * 20);
    values->system_mv = (uint16_t)(2304 + (b[1] & 0x7f) * 20);
    values->warmth_permille = (uint16_t)(210 + (b[2] & 0x7f) * 465 / 100);
    values->input_mv = (uint16_t)(b[3] & 0x80 ? 2600 + (b[3] & 0x7f) * 100 : 0);
    values->charge_ma = (uint16_t)((b[4] & 0x7f) * 50);
    return HAL_OK;
}

int bq25895_boost(hal_i2c bus, bool on) {
    return change(bus, SYSTEM, OTG | WD_RST, (uint8_t)((on ? OTG : 0) | WD_RST));
}

int bq25895_ship(hal_i2c bus) {
    return change(bus, SHIP, BATFET_DIS, BATFET_DIS);
}
