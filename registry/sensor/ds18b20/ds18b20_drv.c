#include "ds18b20_drv.h"

enum { MATCH = 0x55, SEARCH = 0xf0, SKIP = 0xcc, CONVERT = 0x44, READ = 0xbe };
enum { FAMILY = 0x28, TRIES = 3, AFTER_POWER = 0x0550 };

static uint8_t checksum(const uint8_t *b, int n) {
    unsigned crc = 0;
    while (n--) {
        crc ^= *b++;
        for (int bit = 0; bit < 8; bit++)
            crc = crc & 1 ? crc >> 1 ^ 0x8c : crc >> 1;
    }
    return (uint8_t)crc;
}

/* Waits for a level, `us` or a little longer. It does not ask for the time: that takes 13 us
 * on a processor that cannot divide, as long as the answer to a reset lets wait. */
static bool becomes(hal_pin pin, bool high, int us) {
    for (; hal_pin_read(pin) != high; us -= 2) {
        if (us <= 0)
            return false;
        hal_delay_us(2);
    }
    return true;
}

static int reset(hal_pin pin) {
    hal_pin_write(pin, true);
    hal_pin_mode(pin, HAL_OUT_OPEN_DRAIN);
    if (!becomes(pin, true, 300))
        return HAL_EBUS;
    hal_pin_write(pin, false);
    hal_delay_us(520);
    hal_pin_write(pin, true);
    if (!becomes(pin, true, 10))
        return HAL_EBUS;
    /* They answer after 15 to 60 us, for 60 to 240 us. */
    if (!becomes(pin, false, 80))
        return HAL_ENACK;
    hal_delay_us(520);
    return hal_pin_read(pin) ? HAL_OK : HAL_EBUS;
}

/* Writes a bit; one that is 1 may be pulled down by who answers. */
static bool slot(hal_pin pin, bool bit) {
    hal_pin_write(pin, false);
    hal_delay_us(bit ? 2 : 66);
    hal_pin_write(pin, true);
    hal_delay_us(bit ? 8 : 2);
    bool seen = hal_pin_read(pin); /* within 15 us after it fell */
    hal_delay_us(bit ? 60 : 8);
    return seen;
}

/* An interrupt may make a 1 out of one 0, not of two in a row. */
static bool says_one(hal_pin pin) {
    return slot(pin, true) && slot(pin, true);
}

/* The interrupt that counts the milliseconds would hit every tenth bit or so. Eight bits
 * fit in between two of them. */
static void after_a_tick(void) {
    uint32_t now = hal_millis();
    while (hal_millis() == now) {
    }
}

static void put(hal_pin pin, uint8_t byte) {
    after_a_tick();
    for (int i = 0; i < 8; i++)
        slot(pin, byte >> i & 1);
}

static uint8_t get(hal_pin pin) {
    unsigned byte = 0;
    after_a_tick();
    for (int i = 0; i < 8; i++)
        byte |= (unsigned)slot(pin, true) << i;
    return (uint8_t)byte;
}

/* The next one behind `rom`, where it last took a 0 at bit `fork` although there were
 * others with a 1. Returns the next such bit, 64 if this was the last one, or an error. */
static int next(hal_pin pin, uint8_t *rom, int fork) {
    int last = 64, e = reset(pin);
    if (e)
        return e;
    put(pin, SEARCH);
    for (int i = 0; i < 64; i++) {
        if (i % 2 == 0)
            after_a_tick();
        bool one = slot(pin, true), zero = slot(pin, true);
        if (one && zero)
            return HAL_EDATA;
        bool way = one;
        if (!one && !zero) {
            way = i == fork || (i < fork && fork < 64 && (rom[i / 8] >> i % 8 & 1));
            if (!way)
                last = i;
        }
        slot(pin, way);
        rom[i / 8] = (uint8_t)((rom[i / 8] & ~(1u << i % 8)) | (unsigned)way << i % 8);
    }
    return checksum(rom, 7) == rom[7] ? last : HAL_EDATA;
}

int ds18b20_find(hal_pin pin, uint8_t (*roms)[8], int most) {
    uint8_t rom[8] = {0};
    int found = 0, fork = 64;
    do {
        int e = HAL_EDATA;
        for (int n = 0; n < TRIES && e == HAL_EDATA; n++) {
            uint8_t from[8];
            for (int i = 0; i < 8; i++)
                from[i] = rom[i];
            e = next(pin, from, fork);
            for (int i = 0; i < 8 && e >= 0; i++)
                rom[i] = from[i];
        }
        if (e < 0)
            return e;
        fork = e;
        if (rom[0] != FAMILY)
            continue;
        for (int i = 0; i < 8 && found < most; i++)
            roms[found][i] = rom[i];
        found++;
    } while (fork < 64);
    return found;
}

static int say(hal_pin pin, const uint8_t *rom, uint8_t command) {
    int e = reset(pin);
    if (e)
        return e;
    put(pin, rom ? MATCH : SKIP);
    for (int i = 0; rom && i < 8; i++)
        put(pin, rom[i]);
    put(pin, command);
    return HAL_OK;
}

static int measure(hal_pin pin, const uint8_t *rom, int16_t *raw) {
    int e = HAL_EDATA;
    /* Who has understood says 0 at once; else the last result would pass for a new one. */
    for (int n = 0; n < TRIES && e == HAL_EDATA; n++) {
        e = say(pin, rom, CONVERT);
        if (!e && says_one(pin))
            e = HAL_EDATA;
    }
    if (e)
        return e;
    /* It says 0 as long as it works: 750 ms at most, but each sleep may be 1.5 ms short. */
    for (int ms = 0; !says_one(pin); ms += 10) {
        if (ms > 1000)
            return HAL_ETIMEOUT;
        hal_sleep_ms(10);
    }
    for (int n = 0; n < TRIES; n++) {
        uint8_t pad[9];
        e = say(pin, rom, READ);
        if (e)
            return e;
        for (int i = 0; i < 9; i++)
            pad[i] = get(pin);
        /* Nine times 0 has a right checksum, too; the last bits of the 5th are always 1. */
        if (checksum(pad, 8) == pad[8] && (pad[4] & 0x9f) == 0x1f) {
            *raw = (int16_t)(pad[1] << 8 | pad[0]);
            return HAL_OK;
        }
    }
    return HAL_EDATA;
}

int ds18b20_read(hal_pin pin, const uint8_t *rom, int16_t *centi_celsius) {
    int16_t raw;
    int e = measure(pin, rom, &raw);
    if (!e && raw == AFTER_POWER)
        e = measure(pin, rom, &raw);
    if (e)
        return e;
    int32_t c = raw * 100;
    *centi_celsius = (int16_t)((c + (c < 0 ? -8 : 8)) / 16);
    return HAL_OK;
}
