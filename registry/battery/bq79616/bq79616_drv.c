/* Numbers in brackets name sections of the datasheet SLUSE81. */
#include "bq79616_drv.h"

enum {
    ME = 0, /* the address it is given */
    MEMORY = 0x000,
    MEMORY_SIZE = 0x36, /* what its checksum covers */
    CRC = 0x036,
    DIR0_ADDR = 0x306,
    CONTROL1 = 0x309,
    CONTROL2 = 0x30a,
    ADC_CTRL1 = 0x30d,
    CB_CELL16 = 0x318,
    VCB_DONE = 0x32a,
    OVUV_CTRL = 0x32c,
    OTUT_CTRL = 0x32d,
    BAL_CTRL2 = 0x32f,
    FAULT_RST1 = 0x331,
    CRC_RESULT = 0x50c,
    FAULT_SUMMARY = 0x52d,
    FAULT_OV1 = 0x53c,
    CB_COMPLETE = 0x556,
    VCELL16 = 0x568,
    DIETEMP1 = 0x5ae,
};
enum { HERTZ = 1000000, READ = 0x80, WRITE = 0x90, WRITE_ALL = 0xd0 };

/* Low RX is a word of its own, 9.4.3.1. A zero at a lower rate is one start bit and eight others. */
enum { CLEAR = 500000, AWAKE = 33333, WAKE = 4000 };
static void pull(hal_uart line, uint32_t hertz) {
    const uint8_t zero = 0;
    hal_uart_init(line, hertz);
    hal_uart_write(line, &zero, 1);
    hal_delay_us(12u * 1000000u / hertz);
    hal_uart_init(line, HERTZ);
    hal_delay_us(5);
    while (hal_uart_get(line) >= 0)
        ;
}

/* CRC-16-IBM. Over a whole frame it is 0. */
static uint16_t crc(uint16_t c, const uint8_t *data, unsigned n) {
    for (; n; n--) {
        c ^= *data++;
        for (int b = 0; b < 8; b++)
            c = c & 1 ? (uint16_t)(c >> 1 ^ 0xa001) : (uint16_t)(c >> 1);
    }
    return c;
}

static void send(hal_uart line, uint8_t *frame, unsigned n) {
    uint16_t check = crc(0xffff, frame, n);
    frame[n] = (uint8_t)check;
    frame[n + 1] = (uint8_t)(check >> 8);
    hal_uart_write(line, frame, n + 2);
}

int bq79616_set(hal_uart line, uint16_t reg, const uint8_t *data, uint8_t n) {
    uint8_t f[14] = {(uint8_t)(WRITE | (n - 1)), ME, (uint8_t)(reg >> 8), (uint8_t)reg};
    if (n < 1 || n > 8)
        return HAL_ERANGE;
    for (unsigned i = 0; i < n; i++)
        f[4 + i] = data[i];
    send(line, f, 4u + n);
    return 0;
}
static int set(hal_uart line, uint16_t reg, uint8_t value) {
    return bq79616_set(line, reg, &value, 1);
}

int bq79616_get(hal_uart line, uint16_t reg, uint8_t *data, uint8_t n) {
    uint8_t f[7] = {READ, ME, (uint8_t)(reg >> 8), (uint8_t)reg, (uint8_t)(n - 1)}, head[4], tail[2];
    if (n < 1 || n > 128)
        return HAL_ERANGE;
    while (hal_uart_get(line) >= 0)
        ;
    send(line, f, 5);
    uint32_t last = hal_micros();
    for (unsigned i = 0; i < n + 6u;) {
        int c = hal_uart_get(line);
        if (c >= 0) {
            *(i < 4 ? &head[i] : i < n + 4u ? &data[i - 4] : &tail[i - 4 - n]) = (uint8_t)c;
            i++;
            last = hal_micros();
        } else if (hal_micros() - last > 1000) {
            /* Whatever it has understood so far, the next byte is a first one again. */
            pull(line, CLEAR);
            return HAL_ETIMEOUT;
        }
    }
    uint16_t check = crc(crc(crc(0xffff, head, 4), data, n), tail, 2);
    if (check || head[0] != n - 1 || head[1] != ME || head[2] != f[2] || head[3] != f[3]) {
        pull(line, CLEAR);
        return HAL_EDATA;
    }
    return 0;
}

/* Changes what the settings in its memory hold, and the checksum over all of them with it: the chip compares. */
static int settings(hal_uart line, const bq79616_pack *k) {
    uint8_t m[MEMORY_SIZE];
    int e = bq79616_get(line, MEMORY, m, MEMORY_SIZE);
    if (e)
        return e;
    unsigned high = k->high_mv >= 4175u  ? 0x22u + (k->high_mv - 4175u) / 25
                    : k->high_mv >= 3500 ? 0x12u + (k->high_mv - 3500u) / 25
                                         : 0x02u + (k->high_mv - 2700u) / 25;
    m[0x03] = (uint8_t)(k->cells - 6);
    m[0x07] = (uint8_t)((m[0x07] & 0xc0) | 2 << 3 | 2); /* means over 38 ms */
    m[0x09] = (uint8_t)high;
    m[0x0a] = (uint8_t)((k->low_mv - 1200u) / 50);
    m[0x0b] = (uint8_t)((k->cold_percent - 66u) / 2 << 5 | (k->hot_percent - 10u));
    for (unsigned i = 0; i < 8; i++) {
        unsigned shift = i & 1 ? 3 : 0;
        m[0x0e + i / 2] = (uint8_t)((m[0x0e + i / 2] & ~(7u << shift)) | (k->thermistors >> i & 1u) << shift);
    }
    for (unsigned at = 0; at < 0x18; at += 8) {
        e = bq79616_set(line, (uint16_t)(MEMORY + at), &m[at], 8);
        if (e)
            return e;
    }
    uint16_t check = crc(0xffff, m, sizeof m);
    const uint8_t sum[2] = {(uint8_t)check, (uint8_t)(check >> 8)};
    uint8_t is[2];
    e = bq79616_set(line, CRC, sum, 2);
    if (!e)
        e = bq79616_get(line, CRC_RESULT, is, 2);
    return e ? e : is[0] == sum[0] && is[1] == sum[1] ? 0 : HAL_EDATA;
}

static bool fits(const bq79616_pack *k) {
    uint16_t h = k->high_mv;
    bool high = (h >= 2700 && h <= 3000) || (h >= 3500 && h <= 3800) || (h >= 4175 && h <= 4475);
    return k->cells >= 6 && k->cells <= 16 && high && k->low_mv >= 1200 && k->low_mv <= 3100 && k->hot_percent >= 10 &&
           k->hot_percent <= 39 && k->cold_percent >= 66 && k->cold_percent <= 80;
}

int bq79616_start(hal_uart line, const bq79616_pack *pack) {
    if (!fits(pack))
        return HAL_ERANGE;
    pull(line, WAKE);
    hal_sleep_ms(12); /* 10 ms at most from SHUTDOWN */
    /* Its address, for all who listen, 9.3.6.1.3.2. */
    uint8_t f[6] = {WRITE_ALL, CONTROL1 >> 8, (uint8_t)CONTROL1, 1};
    send(line, f, 4);
    uint8_t g[6] = {WRITE_ALL, DIR0_ADDR >> 8, (uint8_t)DIR0_ADDR, ME};
    send(line, g, 4);
    int e = settings(line, pack);
    if (!e)
        e = set(line, CONTROL2, 1); /* TSREF */
    if (e)
        return e;
    /* TSREF has to be there before anybody compares with it. */
    hal_sleep_ms(12);
    /* The mean over 38 ms begins with the first value: it is right at once unless something changes. */
    e = set(line, ADC_CTRL1, 0x1e);
    if (!e)
        e = set(line, OVUV_CTRL, 5);
    if (!e)
        e = set(line, OTUT_CTRL, 5);
    hal_sleep_ms(3);
    return e ? e : bq79616_clear(line);
}

static int16_t word(const uint8_t *at) {
    return (int16_t)(at[0] << 8 | at[1]);
}
static int32_t scaled(int32_t x, int32_t times, int32_t over) {
    int32_t y = x * times;
    return (y + (y < 0 ? -over : over) / 2) / over;
}

int bq79616_read(hal_uart line, bq79616_reading *out) {
    uint8_t v[54], d[2], f[FAULT_OV1 + 6 - FAULT_SUMMARY];
    int e = bq79616_get(line, VCELL16, v, sizeof v);
    if (!e)
        e = bq79616_get(line, DIETEMP1, d, 2);
    if (!e)
        e = bq79616_get(line, FAULT_SUMMARY, f, sizeof f);
    if (e)
        return e;
    /* 190.73 uV, 30.52 uV and 0.025 degrees; 152.59 uV against 169.54 uV for the thermistors, table 9-1. */
    for (unsigned i = 0; i < 16; i++) {
        int16_t x = word(&v[2 * (15 - i)]);
        out->cell_mv[i] = x == INT16_MIN ? 0 : (int16_t)scaled(x, 19073, 100000);
    }
    out->bar_uv_per_10 = (int16_t)scaled(word(&v[32]), 3052, 1000);
    int32_t ts = word(&v[36]);
    for (unsigned i = 0; i < 8; i++) {
        int16_t x = word(&v[38 + 2 * i]);
        out->share[i] = x < 0 || ts < 1000 ? 0 : (uint16_t)scaled(x, 9000, ts);
    }
    out->die_decidegrees = (int16_t)scaled(word(d), 1, 4);
    out->faults = f[0];
    const uint8_t *g = &f[FAULT_OV1 - FAULT_SUMMARY];
    out->too_high = (uint16_t)(g[0] << 8 | g[1]);
    out->too_low = (uint16_t)(g[2] << 8 | g[3]);
    out->too_hot = g[4];
    out->too_cold = g[5];
    return 0;
}

int bq79616_clear(hal_uart line) {
    const uint8_t all[2] = {0xff, 0x7f};
    return bq79616_set(line, FAULT_RST1, all, 2);
}

int bq79616_balance(hal_uart line, uint16_t cells, uint16_t seconds, uint16_t stop_mv) {
    uint8_t code = seconds == 10 ? 1 : seconds == 30 ? 2 : seconds == 60 ? 3 : (uint8_t)(4 + seconds / 600), time[8];
    if (cells && ((code > 3 && (seconds < 600 || seconds % 600 || seconds > 7200)) ||
                  (stop_mv && (stop_mv < 2450 || stop_mv > 4000))))
        return HAL_ERANGE;
    int e = 0;
    for (unsigned half = 0; half < 2 && !e; half++) {
        for (unsigned i = 0; i < 8; i++)
            time[i] = cells >> (15 - 8 * half - i) & 1 ? code : 0;
        e = bq79616_set(line, (uint16_t)(CB_CELL16 + 8 * half), time, 8);
    }
    /* It takes the new limit when the comparators begin anew. */
    if (!e)
        e = set(line, VCB_DONE, stop_mv ? (uint8_t)((stop_mv - 2450) / 25 + 1) : 0);
    if (!e)
        e = set(line, OVUV_CTRL, 5);
    return e ? e : set(line, BAL_CTRL2, 3);
}

int bq79616_balancing(hal_uart line, uint16_t *cells) {
    uint8_t done[2], time[16], stat;
    int e = bq79616_get(line, CB_COMPLETE, done, 2);
    if (!e)
        e = bq79616_get(line, CB_CELL16, time, sizeof time);
    if (!e)
        e = bq79616_get(line, 0x52b, &stat, 1);
    if (e)
        return e;
    uint16_t asked = 0;
    for (unsigned i = 0; i < 16; i++)
        asked = (uint16_t)(asked | (time[15 - i] ? 1u << i : 0));
    *cells = stat & 8 ? (uint16_t)(asked & ~(done[0] << 8 | done[1])) : 0;
    return 0;
}

int bq79616_sleep(hal_uart line) {
    return set(line, CONTROL1, 4);
}
int bq79616_awake(hal_uart line) {
    uint8_t stat;
    pull(line, AWAKE);
    /* 230 us, and 4 ms until its inputs have settled again. What it measured before that is in the means, so they begin
     * anew. */
    hal_sleep_ms(5);
    int e = bq79616_get(line, 0x52c, &stat, 1);
    if (!e)
        e = set(line, ADC_CTRL1, 0x1e);
    hal_sleep_ms(2);
    return e;
}
int bq79616_off(hal_uart line) {
    return set(line, CONTROL1, 8);
}
