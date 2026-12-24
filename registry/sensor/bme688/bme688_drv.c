#include "bme688_drv.h"

enum { HEAT_VALUE = 0x00, HEAT_RANGE = 0x02, MEAS_STATUS = 0x1d, RES_HEAT = 0x5a, GAS_WAIT = 0x64 };
enum { CTRL_GAS_0 = 0x70, CTRL_GAS_1 = 0x71, CTRL_HUM = 0x72, CTRL_MEAS = 0x74, CONFIG = 0x75 };
enum { TRIM = 0x8a, TRIM_END = 0xa1, ID = 0xd0, MORE = 0xe1, MORE_END = 0xef };
enum { NEW_DATA = 0x80, MEASURING = 0x20, RUN_GAS = 0x20, GAS_IS_RIGHT = 0x30 };
enum { ONCE_EACH = 0x24, FORCED = 0x01, HUNDRED_MS = 0x59, HOT = 320 };

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *b, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, b, n);
}

/* The trimming by the addresses of tables 13 to 16. */
typedef struct {
    uint8_t low[TRIM_END - TRIM], high[MORE_END - MORE];
} trimming;
static int32_t plain(const trimming *t, int at) {
    const uint8_t *b = at < MORE ? t->low + at - TRIM : t->high + at - MORE;
    return b[0] | b[1] << 8;
}
static int32_t word(const trimming *t, int at) {
    return (int16_t)plain(t, at);
}
static int32_t byte(const trimming *t, int at) {
    return (int8_t)(at < MORE ? t->low[at - TRIM] : t->high[at - MORE]);
}

/* The formulas of section 3.6, in 64 bits: wild numbers that come with a disturbed bus must not overflow. */

/* In 1/5120 of a degree, from which the others start. */
static int32_t fine(const trimming *t, int32_t counts) {
    int64_t a = (counts >> 3) - plain(t, 0xe9) * 2;
    return (int32_t)(((a * word(t, 0x8a)) >> 11) + (((((a >> 1) * (a >> 1)) >> 12) * byte(t, 0x8c) * 16) >> 14));
}

/* Pascal in 1/16, 0 if there is no such pressure. */
static uint32_t pressure(const trimming *t, int32_t counts, int32_t t_fine) {
    int64_t v = (int64_t)t_fine / 2 - 64000, square = v * v;
    int64_t b = square * byte(t, 0x99) / 131072 + v * word(t, 0x96) * 2;
    b = b / 4 + (int64_t)word(t, 0x94) * 65536;
    /* 1/2^34 of the sheet's var1 before par_p1 comes in */
    int64_t a = 17179869184 + square * byte(t, 0x92) / 16384 + v * word(t, 0x90);
    a = (a >> 8) * plain(t, 0x8e) >> 18; /* 1/256 */
    if (a <= 0)
        return 0;
    int64_t x = ((1048576 - (int64_t)counts) * 4096 - b) * 6250 / a; /* 1/16 */
    if (x <= 0 || x > 200000 * 16)
        return 0; /* trimming that a disturbed bus has brought */
    int64_t cube = (x >> 4) * (x >> 4) * (x >> 4) / 16777216;
    int64_t more = (x * x / 256 * word(t, 0x9e) >> 31) + ((x * word(t, 0x9c)) >> 19) +
                   cube * (uint8_t)byte(t, 0xa0) / 131072 + byte(t, 0x98) * 128;
    x += more;
    return x > 0 ? (uint32_t)x : 0;
}

/* Percent in 1/1000. */
static uint32_t humidity(const trimming *t, int32_t counts, int64_t centi_celsius) {
    int32_t shared = (uint8_t)byte(t, 0xe2);
    int64_t h1 = (uint8_t)byte(t, 0xe3) << 4 | (shared & 15), h2 = (uint8_t)byte(t, 0xe1) << 4 | shared >> 4;
    int64_t a = counts - h1 * 16 - centi_celsius * byte(t, 0xe4) / 200;
    /* 1/2^14 */
    int64_t b = 16384 + centi_celsius * byte(t, 0xe5) / 100 + centi_celsius * centi_celsius * byte(t, 0xe6) / 640000;
    int64_t x = a * h2 * b >> 14; /* percent in 1/2^18 */
    x = x < 0 ? 0 : x > 200 << 18 ? 200 << 18 : x;
    int64_t bend = (int64_t)(uint8_t)byte(t, 0xe7) * 128 + centi_celsius * byte(t, 0xe8) / 100; /* 1/2^21 */
    x += ((x >> 6) * (x >> 6) >> 12) * bend / 32768;
    x = x < 0 ? 0 : x * 1000 >> 18;
    return x > 100000 ? 100000 : (uint32_t)x;
}

/* What the register wants for a plate of HOT degrees, section 3.6.5; `heat` are registers 0x00 and 0x02. */
static uint8_t heat_code(const trimming *t, const uint8_t heat[2], int32_t celsius) {
    int64_t v1 = ((int64_t)celsius * byte(t, 0xee) / 10) * 256;
    int64_t v2 = (int64_t)(byte(t, 0xed) + 784) * (((int64_t)(word(t, 0xeb) + 154009) * HOT * 5 / 100 + 3276800) / 10);
    int64_t v4 = (v1 + v2 / 2) / ((heat[1] >> 4 & 3) + 4), v5 = 131 * (int8_t)heat[0] + 65536;
    int64_t code = ((v4 / v5 - 250) * 34 + 50) / 100;
    return code < 0 ? 0 : code > 255 ? 255 : (uint8_t)code;
}

static int is_idle(hal_i2c bus, uint8_t address, int tries) {
    for (;; tries--) {
        uint8_t status;
        int e = get(bus, address, MEAS_STATUS, &status, 1);
        if (e || !(status & MEASURING))
            return e;
        if (tries == 0)
            return HAL_EDATA;
        hal_sleep_ms(5);
    }
}

int bme688_read(hal_i2c bus, uint8_t address, bme688_air *air) {
    trimming t;
    uint8_t id, heat[2], raw[17];
    int e = get(bus, address, ID, &id, 1);
    if (e) { /* a bus that was held since a reset is free now, and the sensor has started */
        hal_sleep_ms(4);
        e = get(bus, address, ID, &id, 1);
    }
    if (e)
        return e;
    if (id != 0x61)
        return HAL_EDATA;
    e = get(bus, address, TRIM, t.low, sizeof t.low);
    if (!e)
        e = get(bus, address, MORE, t.high, sizeof t.high);
    if (!e)
        e = get(bus, address, HEAT_VALUE, &heat[0], 1);
    if (!e)
        e = get(bus, address, HEAT_RANGE, &heat[1], 1);
    /* A measurement that a reset of this processor has interrupted goes on to its end. */
    if (!e)
        e = is_idle(bus, address, 30);
    if (e)
        return e;
    /* 25 C for the air: 10 degrees more or less make 2 of the plate. The mode comes last, with it all begins. */
    const uint8_t start[] = {
        CONFIG,   0, RES_HEAT,  heat_code(&t, heat, 25), GAS_WAIT, HUNDRED_MS, CTRL_GAS_0, 0, CTRL_GAS_1, RUN_GAS,
        CTRL_HUM, 1, CTRL_MEAS, ONCE_EACH | FORCED};
    e = hal_i2c_write(bus, address, start, sizeof start);
    if (e)
        return e;
    hal_sleep_ms(112);
    e = is_idle(bus, address, 5);
    if (!e)
        e = get(bus, address, MEAS_STATUS, raw, sizeof raw);
    if (e)
        return e;
    int32_t up = raw[2] << 12 | raw[3] << 4 | raw[4] >> 4, ut = raw[5] << 12 | raw[6] << 4 | raw[7] >> 4;
    int32_t t_fine = fine(&t, ut);
    uint32_t pascals = pressure(&t, up, t_fine);
    if (!(raw[0] & NEW_DATA) || ut == 0x80000 || up == 0x80000 || !pascals)
        return HAL_EDATA; /* it has not measured, for its supply was gone meanwhile */
    air->milli_celsius = (int32_t)((int64_t)t_fine * 25 / 128);
    air->pascals = (pascals + 8) / 16;
    air->milli_percent = humidity(&t, raw[8] << 8 | raw[9], (int64_t)t_fine * 5 / 256);
    int32_t counts = raw[15] << 2 | raw[16] >> 6;
    uint64_t ohms = ((uint64_t)262144000000 >> (raw[16] & 15)) / (uint32_t)(4096 + 3 * (counts - 512));
    air->gas_ohms = (raw[16] & GAS_IS_RIGHT) == GAS_IS_RIGHT ? (uint32_t)ohms : 0;
    return HAL_OK;
}
