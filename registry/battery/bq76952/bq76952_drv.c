#include "bq76952_drv.h"

/* Direct commands. */
enum { SAFETY_STATUS_A = 0x03, BATTERY_STATUS = 0x12, CELL_1 = 0x14, SUBCOMMAND = 0x3e, BUFFER = 0x40 };
enum { CHECKSUM = 0x60, TS1 = 0x70, FET_STATUS = 0x7f };
enum { CONFIGURING = 0x01, HAS_RESET = 0x08 };
/* Subcommands. */
enum { DEVICE_NUMBER = 0x0001, CELLS_BALANCED = 0x0083, BEGIN_SETTINGS = 0x0090, END_SETTINGS = 0x0092 };
enum { FET_CONTROL = 0x0097 };
/* Settings. */
enum {
    CC_GAIN = 0x91a8,
    ENABLED = 0x9261,
    CELL_LOW = 0x9275,
    CELL_HIGH = 0x9278,
    CHARGE = 0x9280,
    DISCHARGE = 0x9282,
    SHORT = 0x9286,
    ALERT_PIN = 0x92fc,
    UNITS = 0x9303, /* and the cells in use after it */
    FET_OPTIONS = 0x9308,
    BALANCING = 0x9335,
    MANUFACTURING = 0x9343,
};
enum { WAIT_MS = 2, TRIES = 200 };

static int get(hal_i2c bus, uint8_t address, uint8_t at, uint8_t *data, size_t n) {
    return hal_i2c_write_read(bus, address, &at, 1, data, n);
}

/* A subcommand, with data if `n` is not 0. */
static int put(hal_i2c bus, uint8_t address, uint16_t word, const uint8_t *data, uint8_t n) {
    uint8_t b[3 + 8] = {SUBCOMMAND, (uint8_t)word, (uint8_t)(word >> 8)};
    uint8_t sum = (uint8_t)(b[1] + b[2]);
    for (uint8_t i = 0; i < n; i++) {
        b[3 + i] = data[i];
        sum = (uint8_t)(sum + data[i]);
    }
    int e = hal_i2c_write(bus, address, b, 3u + n);
    if (e || !n)
        return e;
    const uint8_t end[] = {CHECKSUM, (uint8_t)~sum, (uint8_t)(n + 4)};
    hal_sleep_ms(WAIT_MS);
    e = hal_i2c_write(bus, address, end, sizeof end);
    hal_sleep_ms(WAIT_MS);
    return e;
}

/* The answer to a subcommand. */
static int ask(hal_i2c bus, uint8_t address, uint16_t word, uint8_t *data, uint8_t n) {
    uint8_t b[2];
    int e = put(bus, address, word, NULL, 0);
    for (int i = 0; !e && i < TRIES; i++) {
        hal_sleep_ms(1);
        e = get(bus, address, SUBCOMMAND, b, sizeof b);
        if (!e && (b[0] | b[1] << 8) == word)
            return get(bus, address, BUFFER, data, n);
    }
    return e ? e : HAL_ETIMEOUT;
}

/* Until the chip has gone into the mode for settings, or left it. */
static int until(hal_i2c bus, uint8_t address, bool configuring) {
    uint8_t b[2];
    for (int i = 0; i < TRIES; i++) {
        hal_sleep_ms(WAIT_MS);
        int e = get(bus, address, BATTERY_STATUS, b, sizeof b);
        if (e)
            return e;
        if (!!(b[0] & CONFIGURING) == configuring)
            return HAL_OK;
    }
    return HAL_ETIMEOUT;
}

/* over / under as a binary floating-point number of 32 bits. */
static void as_real(uint64_t over, uint32_t under, uint8_t out[4]) {
    uint32_t exponent = 127 + 23;
    uint64_t divisor = under;
    while (over / divisor < 0x800000) {
        over *= 2;
        exponent--;
    }
    while (over / divisor > 0xffffff) {
        divisor *= 2;
        exponent++;
    }
    uint32_t v = exponent << 23 | ((uint32_t)(over / divisor) & 0x7fffff);
    for (int i = 0; i < 4; i++)
        out[i] = (uint8_t)(v >> 8 * i);
}

/* mV across the shunt. */
static uint32_t drop(const bq76952_pack *pack, uint32_t milliamps) {
    return (uint32_t)((uint64_t)milliamps * pack->shunt_microohms / 1000000);
}
/* The step of 50.6 mV that is nearest. */
static uint8_t cell_step(uint16_t millivolts) {
    return (uint8_t)((millivolts * 10u + 253) / 506);
}

int bq76952_setup(hal_i2c bus, uint8_t address, const bq76952_pack *pack) {
    static const uint16_t SHORTS[] = {10, 20, 40, 60, 80, 100, 125, 150, 175, 200, 250, 300, 350, 400, 450, 500};
    uint32_t shunt = pack->shunt_microohms, charge = drop(pack, pack->charge_ma);
    uint32_t discharge = drop(pack, pack->discharge_ma), shorted = drop(pack, pack->short_ma);
    if (!pack->cells || shunt < 100 || shunt > 10000 || charge < 4 || charge > 124 || discharge < 4 ||
        discharge > 200 || shorted < SHORTS[0])
        return HAL_ERANGE;
    if (pack->low_mv < 1012 || pack->low_mv > 4048 || pack->high_mv < 1012 || pack->high_mv > 5566)
        return HAL_ERANGE;
    uint8_t step = 15, b[8];
    while (SHORTS[step] > shorted)
        step--;

    int e = ask(bus, address, DEVICE_NUMBER, b, 2);
    if (e)
        return e;
    /* The manual does not print the number; SLUAA11B shows 0x7694 for the BQ76942. */
    if (b[1] != 0x76)
        return HAL_EDATA;
    e = put(bus, address, BEGIN_SETTINGS, NULL, 0);
    if (!e)
        e = until(bus, address, true);
#define SET(at, ...)                                                                                                   \
    do {                                                                                                               \
        const uint8_t v[] = {__VA_ARGS__};                                                                             \
        e = e ? e : put(bus, address, at, v, (uint8_t)sizeof v);                                                       \
    } while (0)
    /* CC Gain and Capacity Gain: 7.4768 and 2230042.463 over the milliohms. */
    as_real(74768, shunt * 10, b);
    as_real(UINT64_C(2230042463), shunt, b + 4);
    e = e ? e : put(bus, address, CC_GAIN, b, 8);
    SET(CELL_LOW, cell_step(pack->low_mv));
    SET(CELL_HIGH, cell_step(pack->high_mv));
    /* 2 mV a step; 4 more rounds of 3.3 ms than two. */
    SET(CHARGE, (uint8_t)(charge / 2), 4);
    SET(DISCHARGE, (uint8_t)(discharge / 2), 4);
    /* 2 means 15 us. */
    SET(SHORT, step, 2);
    /* Cells, currents and short circuit; with the thermistor both temperatures. */
    SET(ENABLED, 0xbc, pack->thermistor ? 0x33 : 0);
    /* Low when something has happened, else let go. */
    SET(ALERT_PIN, 0x82, pack->thermistor ? 0x07 : 0);
    /* 10 mV and 10 mA. */
    SET(UNITS, 0x06, (uint8_t)pack->cells, (uint8_t)(pack->cells >> 8));
    /* Transistors in series, and the one for charging stays shut while the chip sleeps. */
    SET(FET_OPTIONS, 0x0f);
    SET(BALANCING, pack->balance ? 0x07 : 0);
    /* The chip shuts the transistors by itself. */
    SET(MANUFACTURING, 0x50, 0);
#undef SET
    if (e)
        return e;
    e = put(bus, address, END_SETTINGS, NULL, 0);
    return e ? e : until(bus, address, false);
}

int bq76952_forgot(hal_i2c bus, uint8_t address) {
    uint8_t b[2];
    int e = get(bus, address, BATTERY_STATUS, b, sizeof b);
    return e ? e : !!(b[0] & HAS_RESET);
}

int bq76952_read(hal_i2c bus, uint8_t address, bq76952_reading *out) {
    uint8_t b[40];
    /* 16 cells, stack, PACK, LD and the current. */
    int e = get(bus, address, CELL_1, b, sizeof b);
    if (e)
        return e;
    for (int i = 0; i < 16; i++)
        out->cell_mv[i] = (uint16_t)(b[2 * i] | b[2 * i + 1] << 8);
    out->stack_mv = (uint32_t)(b[32] | b[33] << 8) * 10;
    out->pack_mv = (uint32_t)(b[34] | b[35] << 8) * 10;
    out->milliamps = (int16_t)(b[38] | b[39] << 8) * 10;
    e = get(bus, address, SAFETY_STATUS_A, b, 5);
    if (e)
        return e;
    out->faults = b[0] | (uint32_t)b[2] << 8 | (uint32_t)b[4] << 16;
    e = get(bus, address, TS1, b, 2);
    if (e)
        return e;
    out->decidegrees = (int16_t)((b[0] | b[1] << 8) - 2732);
    e = get(bus, address, FET_STATUS, b, 1);
    out->transistors = b[0] & 0x0f;
    return e;
}

int bq76952_allow(hal_i2c bus, uint8_t address, bool charge, bool discharge) {
    /* The bits keep PCHG, CHG, PDSG and DSG open. */
    const uint8_t off = (uint8_t)((charge ? 0 : 0x0c) | (discharge ? 0 : 0x03));
    return put(bus, address, FET_CONTROL, &off, 1);
}

int bq76952_balanced(hal_i2c bus, uint8_t address, uint16_t *cells) {
    uint8_t b[2];
    int e = ask(bus, address, CELLS_BALANCED, b, sizeof b);
    *cells = (uint16_t)(b[0] | b[1] << 8);
    return e;
}
