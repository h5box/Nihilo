#include "bq27220_drv.h"

enum { CONTROL = 0x00, TEMPERATURE = 0x06, STATE_OF_CHARGE = 0x2c, OPERATION_STATUS = 0x3a, DESIGN = 0x3c };
enum { COMMAND = 0x3e, BLOCK = 0x40, CHECKSUM = 0x60 };
enum { DEVICE_NUMBER = 0x0001, IS_BQ27220 = 0x0220 };
enum { ENTER_UPDATE = 0x0090, LEAVE_ANEW = 0x0091, FULL_ACCESS = 0xffff };
enum { UPDATING_HIGH = 0x04, CHARGED = 0x0200, LOW = 0x0004 };
/* Data memory. */
enum {
    CHARGING_VOLTAGE = 0x91fd,
    TAPER_CURRENT = 0x9201,
    HIBERNATE_CURRENT = 0x9221,
    FULL_CAPACITY = 0x929d,
    DESIGN_CAPACITY = 0x929f,
};
/* The bus rests between two transfers for 66 us. */
enum { BUS_FREE_US = 70, STEP_MS = 2, WAKE_MS = 300 };

static int get(hal_i2c bus, uint8_t address, uint8_t at, uint8_t *data, size_t n) {
    hal_delay_us(BUS_FREE_US);
    return hal_i2c_write_read(bus, address, &at, 1, data, n);
}

/* Above 100 kHz it wants every byte in a transfer of its own. */
static int set(hal_i2c bus, uint8_t address, uint8_t at, const uint8_t *data, size_t n) {
    int e = HAL_OK;
    for (size_t i = 0; i < n && !e; i++) {
        const uint8_t b[] = {(uint8_t)(at + i), data[i]};
        hal_delay_us(BUS_FREE_US);
        e = hal_i2c_write(bus, address, b, sizeof b);
    }
    return e;
}

static int command(hal_i2c bus, uint8_t address, uint8_t at, uint16_t word) {
    const uint8_t b[] = {(uint8_t)word, (uint8_t)(word >> 8)};
    int e = set(bus, address, at, b, sizeof b);
    hal_sleep_ms(STEP_MS);
    return e;
}

/* The checksum and the length behind the word set it going. */
static int store(hal_i2c bus, uint8_t address, uint16_t place, uint16_t value) {
    const uint8_t data[] = {(uint8_t)(value >> 8), (uint8_t)value};
    uint8_t sum = (uint8_t)(place + (place >> 8) + data[0] + data[1]);
    const uint8_t end[] = {(uint8_t)~sum, 4 + sizeof data};
    uint8_t was[2];
    int e = command(bus, address, COMMAND, place);
    if (!e)
        e = set(bus, address, BLOCK, data, sizeof data);
    if (!e)
        e = set(bus, address, CHECKSUM, end, sizeof end);
    hal_sleep_ms(STEP_MS);
    if (!e)
        e = command(bus, address, COMMAND, place);
    if (!e)
        e = get(bus, address, BLOCK, was, sizeof was);
    return e ? e : was[0] == data[0] && was[1] == data[1] ? HAL_OK : HAL_EDATA;
}

static int wait_for_update(hal_i2c bus, uint8_t address, bool on) {
    for (int i = 0; i < 15; i++) {
        uint8_t high;
        hal_sleep_ms(100);
        int e = get(bus, address, OPERATION_STATUS + 1, &high, 1);
        if (e || !!(high & UPDATING_HIGH) == on)
            return e;
    }
    return HAL_EDATA;
}

int bq27220_setup(hal_i2c bus, uint8_t address, const bq27220_cell *cell) {
    uint8_t b[2];
    int e = command(bus, address, CONTROL, DEVICE_NUMBER);
    if (e) { /* it needs 250 ms after its supply has come */
        hal_sleep_ms(WAKE_MS);
        e = command(bus, address, CONTROL, DEVICE_NUMBER);
    }
    if (!e)
        e = get(bus, address, BLOCK, b, sizeof b);
    if (e)
        return e;
    if ((b[0] | b[1] << 8) != IS_BQ27220)
        return HAL_EDATA;
    e = get(bus, address, DESIGN, b, sizeof b);
    if (e || (b[0] | b[1] << 8) == cell->capacity_mah)
        return e;

    static const uint16_t KEYS[] = {0x0414, 0x3672, FULL_ACCESS, FULL_ACCESS, ENTER_UPDATE};
    for (size_t i = 0; i < sizeof KEYS / sizeof KEYS[0] && !e; i++)
        e = command(bus, address, CONTROL, KEYS[i]);
    if (!e)
        e = wait_for_update(bus, address, true);
    /* The manual wants 0 for the mode that the chip does not have, section 4.6. */
    const uint16_t values[][2] = {
        {HIBERNATE_CURRENT, 0},
        {CHARGING_VOLTAGE, cell->charge_mv},
        {TAPER_CURRENT, cell->taper_ma},
        {FULL_CAPACITY, cell->capacity_mah},
        {DESIGN_CAPACITY, cell->capacity_mah},
    };
    for (size_t i = 0; i < sizeof values / sizeof values[0] && !e; i++)
        e = store(bus, address, values[i][0], values[i][1]);
    if (e)
        return e;
    e = command(bus, address, CONTROL, LEAVE_ANEW);
    return e ? e : wait_for_update(bus, address, false);
}

static uint16_t word(const uint8_t *b) {
    return (uint16_t)(b[0] | b[1] << 8);
}

int bq27220_read(hal_i2c bus, uint8_t address, bq27220_reading *out) {
    uint8_t percent, b[18]; /* from Temperature to TimeToEmpty */
    int e = get(bus, address, TEMPERATURE, b, sizeof b);
    if (!e)
        e = get(bus, address, STATE_OF_CHARGE, &percent, 1);
    if (e)
        return e;
    out->percent = percent;
    out->decidegrees = (int16_t)(word(b) - 2732);
    out->millivolts = word(b + 2);
    out->full = word(b + 4) & CHARGED;
    out->low = word(b + 4) & LOW;
    out->milliamps = (int16_t)word(b + 6);
    out->remaining_mah = word(b + 10);
    out->full_mah = word(b + 12);
    out->minutes_left = word(b + 16);
    return HAL_OK;
}
