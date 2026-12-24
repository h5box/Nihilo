#include "ads1256_drv.h"

enum { STATUS, MUX, ADCON, IO = 4 };
enum { WAKEUP = 0x00, RDATA = 0x01, RREG = 0x10, WREG = 0x50, SELFCAL = 0xf0, SYNC = 0xfc, STANDBY, RESET };
enum { BUFFER = 0x02, INPUTS = 0xf0 };

/* Mode 1: the chip gives a bit when SCLK rises and takes one when it falls. */
static uint8_t swap(const ads1256 *d, uint8_t out) {
    uint8_t in = 0;
    for (int bit = 7; bit >= 0; bit--) {
        hal_pin_write(d->sclk, true);
        hal_pin_write(d->din, out >> bit & 1);
        hal_delay_us(1);
        in = (uint8_t)(in << 1 | hal_pin_read(d->dout));
        hal_pin_write(d->sclk, false);
        hal_delay_us(1);
    }
    return in;
}

/* 24 cycles between two commands and 8 before CS goes up. */
static void select(const ads1256 *d, bool on) {
    hal_delay_us(4);
    hal_pin_write(d->cs, !on);
    hal_delay_us(1);
}

static void command(const ads1256 *d, uint8_t what) {
    select(d, true);
    swap(d, what);
    select(d, false);
}

static void put(const ads1256 *d, uint8_t at, const uint8_t *values, int n) {
    select(d, true);
    swap(d, (uint8_t)(WREG | at));
    swap(d, (uint8_t)(n - 1));
    for (int i = 0; i < n; i++)
        swap(d, values[i]);
    select(d, false);
}

static uint8_t get(const ads1256 *d, uint8_t at) {
    select(d, true);
    swap(d, (uint8_t)(RREG | at));
    swap(d, 0);
    hal_delay_us(8); /* 50 cycles until the answer is there */
    uint8_t v = swap(d, 0);
    select(d, false);
    return v;
}

static int wait(const ads1256 *d, uint32_t ms) {
    uint32_t begin = hal_millis();
    while (hal_pin_read(d->drdy))
        if (hal_millis() - begin > ms)
            return HAL_ETIMEOUT;
    return 0;
}

int ads1256_start(const ads1256 *d) {
    hal_pin_write(d->cs, true);
    hal_pin_write(d->sclk, false);
    hal_pin_write(d->din, false);
    hal_pin_mode(d->cs, HAL_OUT);
    hal_pin_mode(d->sclk, HAL_OUT);
    hal_pin_mode(d->din, HAL_OUT);
    hal_pin_mode(d->dout, HAL_IN);
    hal_pin_mode(d->drdy, HAL_IN);
    command(d, RESET);
    int e = wait(d, 5);
    if (e)
        return e;
    ads1256_pins(d, 0, 0);
    /* The clock at D0 off. */
    const uint8_t gain = ADS1256_X64;
    put(d, ADCON, &gain, 1);
    return get(d, ADCON) == gain ? 0 : HAL_EDATA;
}

int ads1256_set(const ads1256 *d, uint8_t gain, uint8_t rate, bool buffer) {
    const uint8_t all[4] = {buffer ? BUFFER : 0, ADS1256_PAIR(0, 1), gain, rate};
    command(d, WAKEUP);
    put(d, STATUS, all, 4);
    command(d, SELFCAL);
    return wait(d, 1500);
}

int ads1256_read(const ads1256 *d, uint8_t pair, uint32_t ms, int32_t *result) {
    put(d, MUX, &pair, 1);
    command(d, SYNC);
    command(d, WAKEUP);
    int e = wait(d, ms);
    if (e)
        return e;
    select(d, true);
    swap(d, RDATA);
    hal_delay_us(8);
    uint32_t raw = swap(d, 0);
    raw = raw << 8 | swap(d, 0);
    raw = raw << 8 | swap(d, 0);
    select(d, false);
    *result = (int32_t)(raw << 8) / 256;
    return 0;
}

void ads1256_pins(const ads1256 *d, uint8_t outputs, uint8_t levels) {
    const uint8_t io = (uint8_t)((INPUTS & ~(outputs << 4)) | (levels & 15));
    put(d, IO, &io, 1);
}

void ads1256_sleep(const ads1256 *d) {
    command(d, STANDBY);
}
