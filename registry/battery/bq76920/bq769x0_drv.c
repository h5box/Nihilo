#include "bq769x0_drv.h"

enum { SYS_STAT, CELLBAL1, SYS_CTRL1 = 4, SYS_CTRL2, PROTECT1, OV_TRIP = 9, UV_TRIP, CC_CFG, VC1, BAT = 0x2a };
enum { TS1 = 0x2c, CC = 0x32, ADCGAIN1 = 0x50, ADCOFFSET = 0x51, ADCGAIN2 = 0x59 };
enum { SHUT_B = 1, SHUT_A = 2, TEMP_SEL = 8, ADC_EN = 16, LOAD_PRESENT = 128 };
enum { TRANSISTORS = 3, CC_EN = 64 };
enum { MOST = 30 };

static uint8_t crc8(uint8_t crc, uint8_t byte) {
    crc ^= byte;
    for (int i = 0; i < 8; i++)
        crc = (uint8_t)(crc << 1 ^ (crc & 128 ? 7 : 0));
    return crc;
}

static int put(const bq769x0 *chip, uint8_t at, uint8_t value) {
    uint8_t b[3] = {at, value, 0};
    b[2] = crc8(crc8(crc8(0, (uint8_t)(chip->address << 1)), at), value);
    return hal_i2c_write(chip->bus, chip->address, b, chip->crc ? 3 : 2);
}

/* Up to MOST bytes. */
static int get(const bq769x0 *chip, uint8_t at, uint8_t *data, size_t n) {
    uint8_t b[2 * MOST];
    if (!chip->crc)
        return hal_i2c_write_read(chip->bus, chip->address, &at, 1, data, n);
    int e = hal_i2c_write_read(chip->bus, chip->address, &at, 1, b, 2 * n);
    if (e)
        return e;
    /* The first CRC covers the address, too. */
    uint8_t crc = crc8(0, (uint8_t)(chip->address << 1 | 1));
    for (size_t i = 0; i < n; i++) {
        if (crc8(crc, b[2 * i]) != b[2 * i + 1])
            return HAL_EDATA;
        data[i] = b[2 * i];
        crc = 0;
    }
    return HAL_OK;
}

static uint32_t two(const uint8_t *b) {
    return (uint32_t)b[0] << 8 | b[1];
}

/* The middle eight of the fourteen bits that a cell of so many mV reads as; `base` are the others. */
static int trip(const bq769x0 *chip, uint16_t millivolts, uint16_t base, uint8_t *out) {
    int32_t code = ((int32_t)millivolts - chip->offset) * 1000 / chip->gain - base;
    if (code < 0 || code > 0xfff)
        return HAL_ERANGE;
    *out = (uint8_t)(code >> 4);
    return HAL_OK;
}

int bq769x0_setup(bq769x0 *chip, const bq769x0_limits *limits) {
    static const uint16_t SHORT_US[] = {70, 100, 200, 400};
    /* In 10 uV, for RSNS = 1: 5.56 mV x (n + 3) and 22.2 mV x (n + 2); half of it for RSNS = 0. */
    const uint32_t step = 556, short_step = 2220;
    uint32_t limit = (uint32_t)((uint64_t)limits->discharge_ma * chip->shunt_microohms / 10000);
    uint32_t shorted = (uint32_t)((uint64_t)limits->short_ma * chip->shunt_microohms / 10000);
    if (chip->inputs % 5 || chip->inputs < 5 || chip->inputs > 15 || !chip->shunt_microohms)
        return HAL_ERANGE;
    bool coarse = limit > step * 18 / 2 || shorted > short_step * 9 / 2;
    if (!coarse) {
        limit *= 2;
        shorted *= 2;
    }
    if (limit < step * 3 || limit > step * 19 || shorted < short_step * 2 || shorted > short_step * 10)
        return HAL_ERANGE;
    uint32_t n = limit / step - 3, m = shorted / short_step - 2;
    uint8_t wait = 0, wait_short = 0;
    while (wait < 7 && (wait ? 10u << wait : 8u) < limits->discharge_ms)
        wait++;
    while (wait_short < 3 && SHORT_US[wait_short] < limits->short_us)
        wait_short++;

    uint8_t b[2], low, high;
    int e = get(chip, ADCGAIN1, b, 2);
    if (e)
        return e;
    chip->gain = (uint16_t)(365 + (b[0] >> 2 & 3) * 8);
    chip->offset = (int8_t)b[1];
    e = get(chip, ADCGAIN2, b, 1);
    if (e)
        return e;
    chip->gain = (uint16_t)(chip->gain + (b[0] >> 5));
    e = trip(chip, limits->high_mv, 0x2008, &high);
    if (!e)
        e = trip(chip, limits->low_mv, 0x1000, &low);
    if (e)
        return e;
    const uint8_t values[][2] = {
        {SYS_CTRL2, 0},
        {CC_CFG, 0x19},
        {PROTECT1, (uint8_t)((coarse ? 128 : 0) | wait_short << 3 | (m > 7 ? 7 : m))},
        {PROTECT1 + 1, (uint8_t)(wait << 4 | (n > 15 ? 15 : n))},
        {PROTECT1 + 2, 1 << 6 | 1 << 4},
        {OV_TRIP, high},
        {UV_TRIP, low},
        {SYS_CTRL1, ADC_EN | TEMP_SEL},
        {SYS_CTRL2, CC_EN},
    };
    for (size_t i = 0; i < sizeof values / sizeof values[0]; i++) {
        e = put(chip, values[i][0], values[i][1]);
        if (!e && values[i][0] >= PROTECT1) {
            e = get(chip, values[i][0], b, 1);
            if (!e && b[0] != values[i][1])
                e = HAL_EDATA;
        }
        if (e)
            return e;
    }
    return HAL_OK;
}

int bq769x0_read(bq769x0 *chip, bq769x0_reading *out) {
    uint8_t b[MOST];
    /* Without the offsets the stack is the sum of what the cells read, over four. */
    uint32_t cells = 0;
    int e = get(chip, VC1, b, 2u * chip->inputs);
    if (e)
        return e;
    for (int i = 0; i < 15; i++) {
        uint32_t code = i < chip->inputs ? two(b + 2 * i) : 0;
        int32_t mv = (int32_t)(code * chip->gain / 1000) + chip->offset;
        /* What the chip itself takes for no cell. */
        out->cell_mv[i] = code < 0x518 || mv < 0 ? 0 : (uint16_t)mv;
        cells += out->cell_mv[i] != 0;
    }
    e = get(chip, BAT, b, 8);
    if (e)
        return e;
    out->stack_mv = (uint32_t)((int32_t)(two(b) * 4 * chip->gain / 1000) + (int32_t)cells * chip->offset);
    for (int i = 0; i < 3; i++) {
        /* 10 kohm to 3.3 V. */
        uint32_t uv = two(b + 2 + 2 * i) * 382;
        out->thermistor_ohms[i] =
            5 * i >= chip->inputs || uv > 3200000 ? UINT32_MAX : (uint32_t)(UINT64_C(10000) * uv / (3300000 - uv));
    }
    e = get(chip, CC, b, 2);
    if (e)
        return e;
    out->milliamps = (int32_t)((int64_t)(int16_t)two(b) * 8440 / (int32_t)chip->shunt_microohms);
    e = get(chip, SYS_STAT, &out->status, 1);
    if (e)
        return e;
    e = get(chip, SYS_CTRL1, b, 2);
    if (e)
        return e;
    out->load = b[0] & LOAD_PRESENT;
    out->transistors = b[1] & TRANSISTORS;
    return HAL_OK;
}

int bq769x0_clear(bq769x0 *chip, uint8_t status) {
    return put(chip, SYS_STAT, status);
}

int bq769x0_switch(bq769x0 *chip, bool charge, bool discharge) {
    return put(chip, SYS_CTRL2, (uint8_t)(CC_EN | (discharge ? 2 : 0) | (charge ? 1 : 0)));
}

int bq769x0_balance(bq769x0 *chip, uint16_t cells) {
    uint32_t left = cells;
    for (int set = 0; 5 * set < chip->inputs; set++, left >>= 5)
        if (left & 31 & (left & 31) >> 1)
            return HAL_ERANGE;
    if (left)
        return HAL_ERANGE;
    int e = HAL_OK;
    for (int set = 0; !e && 5 * set < chip->inputs; set++)
        e = put(chip, (uint8_t)(CELLBAL1 + set), (uint8_t)(cells >> 5 * set & 31));
    return e;
}

int bq769x0_ship(bq769x0 *chip) {
    int e = put(chip, SYS_CTRL1, 0);
    e = e ? e : put(chip, SYS_CTRL1, SHUT_B);
    return e ? e : put(chip, SYS_CTRL1, SHUT_A);
}
