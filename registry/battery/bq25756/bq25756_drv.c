#include "bq25756_drv.h"

enum { ADDRESS = 0x6b, PART = 0x78, IS_BQ25756 = 0x10 };
enum { FULL = 0x00, CHARGE = 0x02, INPUT_AMPS = 0x06, INPUT_VOLTS = 0x08, OUT_AMPS = 0x0a, OUT_VOLTS = 0x0c };
enum { PRECHARGE = 0x10, END = 0x12, CONTROL = 0x17, PATH = 0x19, STATUS = 0x21, FAULTS = 0x24, FAULT_FLAGS = 0x27 };
enum { ADC = 0x2b, VALUES = 0x2d, WARMTH = 0x37, PART_INFO = 0x3d };
enum { WD_RST = 0x20, EN_HIZ = 0x04, EN_CHG = 0x01, EN_REV = 0x01, ADC_ONCE = 0xe0, ADC_EN = 0x80 };

static int get(hal_i2c bus, uint8_t reg, uint8_t *values, size_t n) {
    return hal_i2c_write_read(bus, ADDRESS, &reg, 1, values, n);
}

static int set(hal_i2c bus, uint8_t reg, uint8_t value) {
    const uint8_t b[] = {reg, value};
    return hal_i2c_write(bus, ADDRESS, b, sizeof b);
}

/* The lower byte goes first. */
static int set16(hal_i2c bus, uint8_t reg, uint32_t value) {
    const uint8_t b[] = {reg, (uint8_t)value, (uint8_t)(value >> 8)};
    return hal_i2c_write(bus, ADDRESS, b, sizeof b);
}

static int change(hal_i2c bus, uint8_t reg, uint8_t bits, uint8_t to) {
    uint8_t was;
    int e = get(bus, reg, &was, 1);
    return e ? e : set(bus, reg, (uint8_t)((was & ~bits) | to));
}

static uint16_t u16(const uint8_t *b) {
    return (uint16_t)(b[0] | b[1] << 8);
}

/* Steps from bit 2 on. What is out of range the chip itself puts at its end. */
static int steps(hal_i2c bus, uint8_t reg, uint16_t value, uint16_t step) {
    return value ? set16(bus, reg, (uint32_t)(value / step) << 2) : 0;
}

int bq25756_start(hal_i2c bus, const bq25756_limits *l) {
    uint8_t part;
    int e = get(bus, PART_INFO, &part, 1);
    if (e) /* a bus that was held since a reset is free now */
        e = get(bus, PART_INFO, &part, 1);
    if (e)
        return e;
    if ((part & PART) != IS_BQ25756)
        return HAL_EDATA;
    e = steps(bus, CHARGE, l->charge_ma, 50);
    if (!e)
        e = steps(bus, PRECHARGE, l->precharge_ma, 50);
    if (!e)
        e = steps(bus, END, l->end_ma, 50);
    if (!e)
        e = steps(bus, INPUT_AMPS, l->input_ma, 50);
    if (!e)
        e = steps(bus, INPUT_VOLTS, l->input_mv, 20);
    if (!e && l->full_mv) {
        uint16_t mv = l->full_mv < 1504 ? 1504 : l->full_mv > 1566 ? 1566 : l->full_mv;
        e = set16(bus, FULL, (mv - 1504u) / 2);
    }
    return e ? e : change(bus, CONTROL, WD_RST | EN_HIZ | EN_CHG, WD_RST | EN_CHG);
}

int bq25756_feed(hal_i2c bus) {
    return change(bus, CONTROL, WD_RST, WD_RST);
}

int bq25756_look(hal_i2c bus, bq25756_state *state) {
    uint8_t s[4], flags;
    int e = get(bus, STATUS, s, sizeof s);
    if (!e)
        e = get(bus, FAULT_FLAGS, &flags, 1);
    if (e)
        return e;
    state->charge = (bq25756_charge)(s[0] & 7);
    state->limited = (s[0] & 0x60) != 0;
    state->forgotten = (s[0] & 0x08) != 0;
    state->input = (s[1] & 0x80) != 0;
    state->warmth = (bq25756_warmth)(s[1] >> 4 & 7);
    state->reverse = (s[2] & 0x04) != 0;
    state->faults = s[FAULTS - STATUS] | flags;
    return 0;
}

int bq25756_measure(hal_i2c bus) {
    return set(bus, ADC, ADC_ONCE);
}

int bq25756_measured(hal_i2c bus, bq25756_values *v) {
    uint8_t adc, b[8], ts[2];
    int e = get(bus, ADC, &adc, 1);
    if (e)
        return e;
    if (adc & ADC_EN)
        return HAL_EDATA;
    e = get(bus, VALUES, b, sizeof b);
    if (!e)
        e = get(bus, WARMTH, ts, sizeof ts);
    if (e)
        return e;
    v->input_ma = (int16_t)u16(b) * 4 / 5;
    v->battery_ma = (int16_t)u16(b + 2) * 2;
    v->input_mv = u16(b + 4) * 2u;
    v->battery_mv = u16(b + 6) * 2u;
    v->warmth_permille = (uint16_t)(u16(ts) * 1000u / 1024);
    return 0;
}

int bq25756_charge_on(hal_i2c bus, bool on) {
    return change(bus, CONTROL, EN_CHG, on ? EN_CHG : 0);
}

int bq25756_reverse(hal_i2c bus, uint16_t mv, uint16_t ma) {
    if (!mv)
        return change(bus, PATH, EN_REV, 0);
    int e = steps(bus, OUT_VOLTS, mv, 20);
    if (!e)
        e = steps(bus, OUT_AMPS, ma, 50);
    return e ? e : change(bus, PATH, EN_REV, EN_REV);
}
