/* Portable SPI Mode 0 + CRC-8 driver for TI BQ7694203/BQ7694204 (SLUSE14B Sec. 14.3 pp. 54-57). */
#include "bq76942_drv.h"

enum {
    REG_SAFETY_A = 0x03,
    REG_BATTERY_STATUS = 0x12,
    REG_CELL_1 = 0x14,
    REG_STACK = 0x34,
    REG_PACK = 0x36,
    REG_CC2 = 0x3A,
    REG_SUBCMD = 0x3E,
    REG_BUFFER = 0x40,
    REG_CHECKSUM = 0x60,
    REG_LENGTH = 0x61,
    REG_FET_STATUS = 0x7F,
};

enum {
    SUB_DEVICE_NUMBER = 0x0001,
    SUB_SET_CFGUPDATE = 0x0090,
    SUB_EXIT_CFGUPDATE = 0x0092,
    SUB_FET_CONTROL = 0x0097,
};

enum {
    CFG_ENABLED_A = 0x9261,
    CFG_CUV_THRESH = 0x9275,
    CFG_COV_THRESH = 0x9278,
    CFG_OCD1_THRESH = 0x9282,
    CFG_SCD_THRESH = 0x9286,
    CFG_DA_CONFIG = 0x9303,
    CFG_FET_OPTIONS = 0x9308,
    CFG_BALANCING = 0x9335,
    CFG_MFG_STATUS = 0x9343,
};

/* CRC-8 polynomial x^8 + x^2 + x + 1 (0x07), initial value 0x00 (SLUSE14B p. 55). */
static uint8_t crc8_two(uint8_t b0, uint8_t b1) {
    uint8_t data[2] = {b0, b1};
    uint8_t crc = 0u;
    for (int i = 0; i < 2; i++) {
        crc ^= data[i];
        for (int bit = 0; bit < 8; bit++)
            crc = (crc & 0x80u) ? (uint8_t)((crc << 1) ^ 0x07u) : (uint8_t)(crc << 1);
    }
    return crc;
}

int bq76942_init(hal_spi bus, hal_pin cs, uint32_t hertz) {
    if (hertz == 0u || hertz > 2000000u)
        return HAL_ERANGE;
    hal_pin_mode(cs, HAL_OUT);
    hal_pin_write(cs, true);
    int e = hal_spi_init(bus, hertz, 0);
    if (e)
        return e;
    hal_spi_gap(bus, 500);
    return HAL_OK;
}

/* Executes one 24-bit SPI + CRC-8 transaction and sleeps 60 us (SLUSE14B p. 56 recommends >= 50 us). */
static void spi_frame(hal_spi bus, hal_pin cs, uint8_t hdr, uint8_t data, uint8_t rx[3]) {
    uint8_t tx[3] = {hdr, data, crc8_two(hdr, data)};
    hal_spi_exchange(bus, cs, tx, rx, 3);
    hal_delay_us(60);
}

int bq76942_read_reg(hal_spi bus, hal_pin cs, uint8_t reg, uint8_t *out) {
    uint8_t hdr = reg & 0x7Fu;
    uint8_t rx[3];
    for (int tries = 0; tries < 6; tries++) {
        spi_frame(bus, cs, hdr, 0u, rx);
        /* Follow-up transaction clocks out pipelined response for `hdr`. */
        spi_frame(bus, cs, hdr, 0u, rx);
        if (rx[0] == 0xFFu && rx[1] == 0xFFu) {
            /* 0xFFFFFF = HFO waking; 0xFFFF00 = buffer not ready; 0xFFFFAA = CRC error. */
            if (rx[2] == 0xAAu)
                return HAL_EDATA;
            hal_delay_us(100);
            continue;
        }
        if (rx[0] == hdr && rx[2] == crc8_two(rx[0], rx[1])) {
            *out = rx[1];
            return HAL_OK;
        }
    }
    return HAL_ETIMEOUT;
}

int bq76942_write_reg(hal_spi bus, hal_pin cs, uint8_t reg, uint8_t val) {
    uint8_t hdr = (uint8_t)(0x80u | (reg & 0x7Fu));
    uint8_t rx[3];
    for (int tries = 0; tries < 6; tries++) {
        spi_frame(bus, cs, hdr, val, rx);
        /* Clock out echoed write response with a harmless read of Battery Status (0x12). */
        spi_frame(bus, cs, REG_BATTERY_STATUS, 0u, rx);
        if (rx[0] == 0xFFu && rx[1] == 0xFFu) {
            if (rx[2] == 0xAAu)
                return HAL_EDATA;
            hal_delay_us(100);
            continue;
        }
        if (rx[0] == hdr && rx[1] == val && rx[2] == crc8_two(rx[0], rx[1]))
            return HAL_OK;
    }
    return HAL_ETIMEOUT;
}

static int read_u16(hal_spi bus, hal_pin cs, uint8_t reg, uint16_t *out) {
    uint8_t lo = 0u, hi = 0u;
    int e = bq76942_read_reg(bus, cs, reg, &lo);
    if (!e)
        e = bq76942_read_reg(bus, cs, (uint8_t)(reg + 1u), &hi);
    if (!e)
        *out = (uint16_t)lo | ((uint16_t)hi << 8);
    return e;
}

static int send_subcmd(hal_spi bus, hal_pin cs, uint16_t word, const uint8_t *data, uint8_t n) {
    int e = bq76942_write_reg(bus, cs, REG_SUBCMD, (uint8_t)(word & 0xFFu));
    if (!e)
        e = bq76942_write_reg(bus, cs, REG_SUBCMD + 1u, (uint8_t)(word >> 8));
    if (e || n == 0u)
        return e;
    uint8_t sum = (uint8_t)((word & 0xFFu) + (word >> 8));
    for (uint8_t i = 0; i < n && !e; i++) {
        e = bq76942_write_reg(bus, cs, (uint8_t)(REG_BUFFER + i), data[i]);
        sum = (uint8_t)(sum + data[i]);
    }
    if (!e)
        e = bq76942_write_reg(bus, cs, REG_CHECKSUM, (uint8_t)~sum);
    if (!e)
        e = bq76942_write_reg(bus, cs, REG_LENGTH, (uint8_t)(n + 4u));
    hal_sleep_ms(2);
    return e;
}

static int ask_subcmd(hal_spi bus, hal_pin cs, uint16_t word, uint8_t *out, uint8_t n) {
    int e = send_subcmd(bus, cs, word, NULL, 0u);
    for (int tries = 0; !e && tries < 40; tries++) {
        uint16_t echo = 0u;
        hal_sleep_ms(1);
        e = read_u16(bus, cs, REG_SUBCMD, &echo);
        if (!e && echo == word) {
            for (uint8_t i = 0; i < n && !e; i++)
                e = bq76942_read_reg(bus, cs, (uint8_t)(REG_BUFFER + i), &out[i]);
            return e;
        }
    }
    return e ? e : HAL_ETIMEOUT;
}

static int wait_cfgupdate(hal_spi bus, hal_pin cs, bool want) {
    for (int tries = 0; tries < 50; tries++) {
        uint16_t st = 0u;
        hal_sleep_ms(2);
        int e = read_u16(bus, cs, REG_BATTERY_STATUS, &st);
        if (e)
            return e;
        if (((st & 0x0001u) != 0u) == want)
            return HAL_OK;
    }
    return HAL_ETIMEOUT;
}

static uint8_t cell_step(uint16_t mv) {
    return (uint8_t)((mv * 10u + 253u) / 506u);
}

int bq76942_setup(hal_spi bus, hal_pin cs, const bq76942_pack *pack) {
    static const uint16_t SHORTS[16] = {10, 20, 40, 60, 80, 100, 125, 150, 175, 200, 250, 300, 350, 400, 450, 500};
    if (!pack || (pack->cells & 0x03FFu) == 0u || pack->shunt_microohms < 100u || pack->shunt_microohms > 10000u)
        return HAL_ERANGE;
    if (pack->low_mv < 1012u || pack->low_mv > 4048u || pack->high_mv < 1012u || pack->high_mv > 5566u)
        return HAL_ERANGE;

    uint32_t ocd_mv = (uint32_t)((uint64_t)pack->discharge_ma * pack->shunt_microohms / 1000000u);
    uint32_t scd_mv = (uint32_t)((uint64_t)pack->short_ma * pack->shunt_microohms / 1000000u);
    if (ocd_mv < 4u || ocd_mv > 200u || scd_mv < SHORTS[0])
        return HAL_ERANGE;

    uint8_t scd_idx = 15u;
    while (scd_idx > 0u && SHORTS[scd_idx] > scd_mv)
        scd_idx--;

    uint8_t id[2] = {0, 0};
    int e = ask_subcmd(bus, cs, SUB_DEVICE_NUMBER, id, 2u);
    if (e)
        return e;
    if (((uint16_t)id[0] | ((uint16_t)id[1] << 8)) != BQ76942_DEVICE_NUMBER)
        return HAL_EDATA;

    e = send_subcmd(bus, cs, SUB_SET_CFGUPDATE, NULL, 0u);
    if (!e)
        e = wait_cfgupdate(bus, cs, true);

    const uint8_t cuv = cell_step(pack->low_mv);
    const uint8_t cov = cell_step(pack->high_mv);
    const uint8_t ocd[2] = {(uint8_t)(ocd_mv / 2u), 4u};
    const uint8_t scd[2] = {scd_idx, 2u};
    const uint8_t en_a = 0xACu; /* CUV, COV, OCD1, SCD */
    const uint8_t da[3] = {0x06u, (uint8_t)(pack->cells & 0xFFu), (uint8_t)((pack->cells >> 8) & 0x03u)};
    const uint8_t fet_opt = 0x0Fu;
    const uint8_t bal = pack->balance ? 0x07u : 0x00u;
    const uint8_t mfg[2] = {0x50u, 0x00u};

    if (!e)
        e = send_subcmd(bus, cs, CFG_CUV_THRESH, &cuv, 1u);
    if (!e)
        e = send_subcmd(bus, cs, CFG_COV_THRESH, &cov, 1u);
    if (!e)
        e = send_subcmd(bus, cs, CFG_OCD1_THRESH, ocd, 2u);
    if (!e)
        e = send_subcmd(bus, cs, CFG_SCD_THRESH, scd, 2u);
    if (!e)
        e = send_subcmd(bus, cs, CFG_ENABLED_A, &en_a, 1u);
    if (!e)
        e = send_subcmd(bus, cs, CFG_DA_CONFIG, da, 3u);
    if (!e)
        e = send_subcmd(bus, cs, CFG_FET_OPTIONS, &fet_opt, 1u);
    if (!e)
        e = send_subcmd(bus, cs, CFG_BALANCING, &bal, 1u);
    if (!e)
        e = send_subcmd(bus, cs, CFG_MFG_STATUS, mfg, 2u);
    if (e)
        return e;

    e = send_subcmd(bus, cs, SUB_EXIT_CFGUPDATE, NULL, 0u);
    return e ? e : wait_cfgupdate(bus, cs, false);
}

int bq76942_read(hal_spi bus, hal_pin cs, bq76942_reading *out) {
    if (!out)
        return HAL_ERANGE;
    int e = HAL_OK;
    for (int i = 0; i < 10 && !e; i++)
        e = read_u16(bus, cs, (uint8_t)(REG_CELL_1 + 2 * i), &out->cell_mv[i]);
    uint16_t st = 0u, pk = 0u, cc = 0u;
    if (!e)
        e = read_u16(bus, cs, REG_STACK, &st);
    if (!e)
        e = read_u16(bus, cs, REG_PACK, &pk);
    if (!e)
        e = read_u16(bus, cs, REG_CC2, &cc);
    uint8_t sa = 0u, fets = 0u;
    if (!e)
        e = bq76942_read_reg(bus, cs, REG_SAFETY_A, &sa);
    if (!e)
        e = bq76942_read_reg(bus, cs, REG_FET_STATUS, &fets);
    if (e)
        return e;
    out->stack_mv = (uint32_t)st * 10u;
    out->pack_mv = (uint32_t)pk * 10u;
    out->milliamps = (int32_t)(int16_t)cc * 10;
    out->faults = sa;
    out->transistors = fets & 0x0Fu;
    return HAL_OK;
}

int bq76942_allow(hal_spi bus, hal_pin cs, bool charge, bool discharge) {
    uint8_t off = (uint8_t)((charge ? 0u : 0x0Cu) | (discharge ? 0u : 0x03u));
    return send_subcmd(bus, cs, SUB_FET_CONTROL, &off, 1u);
}
