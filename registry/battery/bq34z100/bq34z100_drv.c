#include "bq34z100_drv.h"

enum { CONTROL = 0x00, SOC = 0x02, TIME_TO_EMPTY = 0x18 };
enum { FLASH_CLASS = 0x3e, FLASH_BLOCK = 0x3f, BLOCK = 0x40, CHECKSUM = 0x60, BLOCK_CONTROL = 0x61 };
enum { DEVICE_TYPE = 0x0001, RESET = 0x0041, IS_BQ34Z100 = 0x0100 };
/* Subclasses of the flash. */
enum { DATA = 48, REGISTERS = 64, POWERING = 68, STATE = 82, CALIBRATION = 104 };
enum { OUTER_DIVIDER = 0x08 };
/* The bus rests between two transfers for 66 us. */
enum { BUS_FREE_US = 70, FLASH_MS = 250, WAKE_MS = 300 };

static int get(hal_i2c bus, uint8_t address, uint8_t at, uint8_t *data, size_t n) {
    hal_delay_us(BUS_FREE_US);
    return hal_i2c_write_read(bus, address, &at, 1, data, n);
}

static int set(hal_i2c bus, uint8_t address, uint8_t at, uint8_t value) {
    const uint8_t b[] = {at, value};
    hal_delay_us(BUS_FREE_US);
    return hal_i2c_write(bus, address, b, sizeof b);
}

static int control(hal_i2c bus, uint8_t address, uint16_t word) {
    const uint8_t b[] = {CONTROL, (uint8_t)word, (uint8_t)(word >> 8)};
    hal_delay_us(BUS_FREE_US);
    return hal_i2c_write(bus, address, b, sizeof b);
}

static int choose(hal_i2c bus, uint8_t address, uint8_t subclass) {
    int e = set(bus, address, BLOCK_CONTROL, 0);
    if (!e)
        e = set(bus, address, FLASH_CLASS, subclass);
    if (!e)
        e = set(bus, address, FLASH_BLOCK, 0);
    hal_sleep_ms(2);
    return e;
}

/* Changes `n` bytes at `offset` below 32. Returns 1 if they stood there already. */
static int change(hal_i2c bus, uint8_t address, uint8_t subclass, uint8_t offset, const uint8_t *value, uint8_t n) {
    uint8_t was[8], sum;
    int e = choose(bus, address, subclass);
    if (!e)
        e = get(bus, address, (uint8_t)(BLOCK + offset), was, n);
    if (!e)
        e = get(bus, address, CHECKSUM, &sum, 1);
    if (e)
        return e;
    bool same = true;
    for (uint8_t i = 0; i < n; i++) {
        same = same && was[i] == value[i];
        sum = (uint8_t)(sum + was[i] - value[i]);
    }
    if (same)
        return 1;
    for (uint8_t i = 0; i < n && !e; i++)
        e = set(bus, address, (uint8_t)(BLOCK + offset + i), value[i]);
    if (!e)
        e = set(bus, address, CHECKSUM, sum);
    if (e)
        return e;
    hal_sleep_ms(FLASH_MS);
    e = choose(bus, address, subclass);
    if (!e)
        e = get(bus, address, (uint8_t)(BLOCK + offset), was, n);
    for (uint8_t i = 0; i < n && !e; i++)
        e = was[i] == value[i] ? HAL_OK : HAL_EDATA;
    return e;
}

static int change_word(hal_i2c bus, uint8_t address, uint8_t subclass, uint8_t offset, uint16_t value) {
    const uint8_t b[] = {(uint8_t)(value >> 8), (uint8_t)value};
    return change(bus, address, subclass, offset, b, sizeof b);
}

/* over / under in the format of the gauge: 128 more than the exponent, then 24 bits of which
 * the first is always 1 and left out. */
static void as_real(uint64_t over, uint32_t under, uint8_t out[4]) {
    uint8_t exponent = 128 + 24;
    while (over / under < 0x800000) {
        over *= 2;
        exponent--;
    }
    while (over / under > 0xffffff) {
        under *= 2;
        exponent++;
    }
    uint32_t v = (uint32_t)(over / under) & 0x7fffff;
    out[0] = exponent;
    out[1] = (uint8_t)(v >> 16);
    out[2] = (uint8_t)(v >> 8);
    out[3] = (uint8_t)v;
}

int bq34z100_setup(hal_i2c bus, uint8_t address, const bq34z100_pack *pack) {
    uint8_t b[8];
    if (!pack->cells || pack->divider_mv < 5000 || pack->shunt_microohms < 100 || pack->shunt_microohms > 47000)
        return HAL_ERANGE;
    int e = control(bus, address, DEVICE_TYPE);
    if (e) { /* it needs 250 ms after its supply has come */
        hal_sleep_ms(WAKE_MS);
        e = control(bus, address, DEVICE_TYPE);
    }
    hal_sleep_ms(2);
    if (!e)
        e = get(bus, address, CONTROL, b, 2);
    if (e)
        return e;
    if ((b[0] | b[1] << 8) != IS_BQ34Z100)
        return HAL_EDATA;

    bool same = true;
#define STEP(change)                                                                                                   \
    do {                                                                                                               \
        e = change;                                                                                                    \
        if (e < 0)                                                                                                     \
            return e;                                                                                                  \
        same = same && e;                                                                                              \
    } while (0)
    STEP(change_word(bus, address, DATA, 11, pack->capacity_mah));
    STEP(change_word(bus, address, STATE, 0, pack->capacity_mah));
    /* CC Gain and CC Delta: 4.768 and 5677445.6 over the milliohms. */
    as_real(4768, pack->shunt_microohms, b);
    as_real(UINT64_C(5677445600), pack->shunt_microohms, b + 4);
    STEP(change(bus, address, CALIBRATION, 0, b, 8));
    STEP(change_word(bus, address, CALIBRATION, 14, pack->divider_mv));
    STEP(change_word(bus, address, POWERING, 0, (uint16_t)(UINT32_C(14000000) / pack->divider_mv * pack->cells)));
    STEP(change(bus, address, REGISTERS, 7, &pack->cells, 1));
    e = choose(bus, address, REGISTERS);
    if (!e)
        e = get(bus, address, BLOCK, b, 1);
    if (e)
        return e;
    b[0] = pack->divider_mv > 5000 ? b[0] | OUTER_DIVIDER : b[0] & (uint8_t)~OUTER_DIVIDER;
    STEP(change(bus, address, REGISTERS, 0, b, 1));
#undef STEP
    if (same)
        return HAL_OK;
    e = control(bus, address, RESET);
    hal_sleep_ms(WAKE_MS);
    return e;
}

int bq34z100_read(hal_i2c bus, uint8_t address, bq34z100_reading *out) {
    uint8_t b[2];
    int e = get(bus, address, TIME_TO_EMPTY, b, 2);
    if (e)
        return e;
    out->minutes_left = (uint16_t)(b[0] | b[1] << 8);
    /* From StateOfCharge to Current in one go. */
    uint8_t all[16];
    e = get(bus, address, SOC, all, sizeof all);
    if (e)
        return e;
    out->percent = all[0];
    out->remaining_mah = (uint16_t)(all[2] | all[3] << 8);
    out->full_mah = (uint16_t)(all[4] | all[5] << 8);
    out->millivolts = (uint16_t)(all[6] | all[7] << 8);
    out->decidegrees = (int16_t)((all[10] | all[11] << 8) - 2732);
    out->milliamps = (int16_t)(all[14] | all[15] << 8);
    return HAL_OK;
}
