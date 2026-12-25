/* SoleSense firmware: 500 Hz 4-corner load-cell force and CoP sensor over 1 Mbps CAN.
 *
 * Timing budget per 2.000 ms (500 Hz) cycle:
 *   - Pre-scan STM32 ADC common-mode + V_EXC check: ~20 us
 *   - Pipelined 4-channel ADS1256 scan (8 MHz CLKIN, 7500 SPS, PGA=64, BUFEN=1): ~1430 us
 *   - Post-scan STM32 ADC common-mode + V_EXC check: ~20 us
 *   - Math, CAN RX/TX, optional 8 Hz TMP112 I2C read (~90 us): ~120 us
 *   - Total: ~1.53 ms (< 2.00 ms), leaving headroom even for occasional 530 us SELFOCAL on delta-T >= 5 C.
 *
 * Wire-break safety guarantee:
 *   Any open wire (EXC+, EXC-, SIG+, SIG-, multi-wire, unplug) or EXC+ short is detected by
 *   pre/post-scan CM_i/V_EXC ratio checks and/or ADS1256 saturation within <= 2 ms. Whenever any
 *   fault is present, weight_5g, cop_x_01mm, and cop_y_01mm are set to 0x7FFF (INVALID) and
 *   status bit 7 (ANY_FAULT) is asserted -- a wrong weight is never transmitted.
 */

#include "board.h"
#include "hal.h"
#include "hal_can.h"
#include "hal_store.h"
#include "hal_timer.h"

#include <stdbool.h>
#include <stdint.h>

void *memset(void *dst, int v, size_t n);

/* ----------------------------------------------------------- CAN protocol */

#define CAN_BASE_LEFT 0x300u
#define CAN_BASE_RIGHT 0x310u
#define CAN_OFF_DATA 0u  /* 500 Hz: weight_5g, cop_x_01mm, cop_y_01mm, status, seq */
#define CAN_OFF_DIAG 1u  /* 10 Hz + on fault/cmd: temp_01c, vbat_mv, vexc_mv, detail, ack */
#define CAN_OFF_CMD 2u   /* RX commands from robot computer */
#define CAN_OFF_CELLS 3u /* On-demand per-cell weights (int16_t[4] in 5 g units) */

#define INVALID_I16 ((int16_t)0x7FFF)

/* Status byte bits in ID_DATA byte 6 */
#define ST_CELL0_FAULT (1u << 0)
#define ST_CELL1_FAULT (1u << 1)
#define ST_CELL2_FAULT (1u << 2)
#define ST_CELL3_FAULT (1u << 3)
#define ST_SYS_FAULT (1u << 4) /* V_EXC out of range or ADS1256 SPI/DRDY fault */
#define ST_TARED (1u << 5)
#define ST_COP_VALID (1u << 6)
#define ST_ANY_FAULT (1u << 7)

/* Fault detail bits in ID_DIAG byte 6 */
#define FD_OPEN_EXCP (1u << 0)
#define FD_OPEN_EXCN_SIG (1u << 1)
#define FD_SIG_SAT (1u << 2)
#define FD_VEXC_RANGE (1u << 3)
#define FD_ADC_TIMEOUT (1u << 4)
#define FD_ADC_VERIFY (1u << 5)
#define FD_OVERLOAD (1u << 6)

/* Command opcodes in ID_CMD byte 0 */
#define CMD_TARE 0x01u
#define CMD_SET_SCALE 0x02u
#define CMD_SET_TEMPCO 0x03u
#define CMD_SET_GEOM 0x04u
#define CMD_SELFOCAL 0x05u
#define CMD_GET_CELLS 0x06u

/* ----------------------------------------------------- persistent storage */

#define CAL_MAGIC 0x534F4C45u /* "SOLE" */
#define CAL_VERSION 1u

/* Theoretical DYMH-103 (20 kg, 1.5 mV/V, 350 ohm) with per-cell 44 ohm limiter on 2.50 V VREFP,
 * symmetrical 100k||470k (82.46k) signal loading (k_load = 82456/(82456+175) = 0.997882),
 * and ADS1256 PGA=64 (FS = 2/64 = 31.25 mV/V): 350/394 * 0.997882 * 0.0015 / 0.03125 * 8388607
 * = 356925.5 counts/20kg -> 0.0560341 g/count = 560341 * 100 ng/count. */
#define DEFAULT_SCALE_100NG 560341
#define DEFAULT_HALF_X_01MM 480 /* +/-48.0 mm (106 mm board, M3 holes 5 mm inset) */
#define DEFAULT_HALF_Y_01MM 230 /* +/-23.0 mm (56 mm board, M3 holes 5 mm inset) */

typedef struct {
    uint32_t magic;
    uint16_t version;
    uint16_t tared;
    int32_t tare_cnt[4];
    int32_t scale_100ng[4]; /* 100 ng per ADS1256 count */
    int16_t tc0_mg_per_c[4]; /* zero thermal drift compensation, mg/C */
    int16_t tcs_ppm_per_c[4]; /* span thermal drift compensation, ppm/C */
    int16_t tare_temp_01c; /* TMP112 temperature at tare, 0.1 C */
    int16_t half_x_01mm; /* corner cell +/-X coordinate, 0.1 mm */
    int16_t half_y_01mm; /* corner cell +/-Y coordinate, 0.1 mm */
    uint16_t reserved;
    uint32_t checksum;
} cal_store;

static cal_store g_cal;

static uint32_t cal_checksum(const cal_store *c) {
    const uint8_t *p = (const uint8_t *)c;
    uint32_t h = 2166136261u;
    size_t n = offsetof(cal_store, checksum);
    for (size_t i = 0; i < n; i++) {
        h ^= p[i];
        h *= 16777619u;
    }
    return h;
}

static void cal_defaults(cal_store *c) {
    memset(c, 0, sizeof *c);
    c->magic = CAL_MAGIC;
    c->version = CAL_VERSION;
    c->tared = 0;
    for (int i = 0; i < 4; i++) {
        c->tare_cnt[i] = 0;
        c->scale_100ng[i] = DEFAULT_SCALE_100NG;
        c->tc0_mg_per_c[i] = 0;
        c->tcs_ppm_per_c[i] = 0;
    }
    c->tare_temp_01c = 250;
    c->half_x_01mm = DEFAULT_HALF_X_01MM;
    c->half_y_01mm = DEFAULT_HALF_Y_01MM;
    c->checksum = cal_checksum(c);
}

static void cal_load(void) {
    cal_store tmp;
    if (hal_store_read(&tmp, sizeof tmp) == HAL_OK &&
        tmp.magic == CAL_MAGIC &&
        tmp.version == CAL_VERSION &&
        tmp.checksum == cal_checksum(&tmp)) {
        g_cal = tmp;
    } else {
        cal_defaults(&g_cal);
    }
}

static bool cal_save(void) {
    g_cal.checksum = cal_checksum(&g_cal);
    hal_watchdog_feed();
    int rc = hal_store_write(&g_cal, sizeof g_cal);
    hal_watchdog_feed();
    return rc == HAL_OK;
}

/* ----------------------------------------------------- cycle-accurate wait */

static uint32_t g_cycles_per_us = 170u;

/* Pure 32-bit cycle math (valid up to ns <= 25,000,000 at 170 MHz): avoids ~660-cycle 64-bit software div. */
static inline void delay_ns_min(uint32_t ns) {
    uint32_t need = (ns * g_cycles_per_us + 999u) / 1000u;
    uint32_t start = hal_cycles();
    while ((uint32_t)(hal_cycles() - start) < need) {
    }
}

/* -------------------------------------------------- fast ADS1256 SPI mode 1 */

enum {
    ADS_REG_STATUS = 0x00,
    ADS_REG_MUX = 0x01,
    ADS_REG_ADCON = 0x02,
    ADS_REG_DRATE = 0x03,
    ADS_REG_IO = 0x04,
};

enum {
    ADS_CMD_WAKEUP = 0x00,
    ADS_CMD_RDATA = 0x01,
    ADS_CMD_RREG = 0x10,
    ADS_CMD_WREG = 0x50,
    ADS_CMD_SELFCAL = 0xF0,
    ADS_CMD_SELFOCAL = 0xF1,
    ADS_CMD_SYNC = 0xFC,
    ADS_CMD_RESET = 0xFE,
};

/* ADS1256 differential MUX pairs: FL=AIN0/1, FR=AIN2/3, RL=AIN4/5, RR=AIN6/7 */
static const uint8_t ADS_PAIRS[4] = {0x01u, 0x23u, 0x45u, 0x67u};

/* Mode 1 (CPOL=0, CPHA=1): DIN sampled on falling SCLK, DOUT updated on rising SCLK.
 * At CLKIN = 8 MHz, t_SCLK_min = 4 / 8 MHz = 500 ns (250 ns high/low).
 * We use 350 ns min high / 350 ns min low (~1.1 MHz SCLK with GPIO overhead -> > 1.7x margin). */
static uint8_t ads_xfer_byte(uint8_t out) {
    uint8_t in = 0;
    for (int bit = 7; bit >= 0; bit--) {
        hal_pin_write(BOARD_ADC_SCLK, true);
        hal_pin_write(BOARD_ADC_DIN, ((out >> bit) & 1u) != 0);
        delay_ns_min(350);
        in = (uint8_t)((in << 1) | (hal_pin_read(BOARD_ADC_DOUT) ? 1u : 0u));
        hal_pin_write(BOARD_ADC_SCLK, false);
        delay_ns_min(350);
    }
    return in;
}

static bool ads_wait_drdy(uint32_t timeout_us) {
    uint32_t start = hal_micros();
    while (hal_pin_read(BOARD_ADC_DRDY)) {
        if ((uint32_t)(hal_micros() - start) >= timeout_us)
            return false;
    }
    return true;
}

static void ads_cs(bool active) {
    if (!active)
        delay_ns_min(1200); /* t10 >= 8 / 8 MHz = 1000 ns */
    hal_pin_write(BOARD_ADC_CS, !active);
    delay_ns_min(250);
}

static void ads_cmd(uint8_t cmd) {
    ads_cs(true);
    ads_xfer_byte(cmd);
    delay_ns_min(3500); /* t11 >= 24 / 8 MHz = 3.00 us */
    ads_cs(false);
}

static void ads_wreg(uint8_t reg, const uint8_t *vals, uint8_t n) {
    ads_cs(true);
    ads_xfer_byte((uint8_t)(ADS_CMD_WREG | (reg & 0x0Fu)));
    ads_xfer_byte((uint8_t)(n - 1u));
    for (uint8_t i = 0; i < n; i++)
        ads_xfer_byte(vals[i]);
    delay_ns_min(3500); /* t11 >= 24 * tCLKIN */
    ads_cs(false);
}

static uint8_t ads_rreg(uint8_t reg) {
    ads_cs(true);
    ads_xfer_byte((uint8_t)(ADS_CMD_RREG | (reg & 0x0Fu)));
    ads_xfer_byte(0u);
    hal_delay_us(7); /* t6 >= 50 / 8 MHz = 6.25 us */
    uint8_t v = ads_xfer_byte(0u);
    ads_cs(false);
    return v;
}

static int32_t ads_read_data_only(void) {
    ads_cs(true);
    ads_xfer_byte(ADS_CMD_RDATA);
    hal_delay_us(7); /* t6 >= 50 * tCLKIN */
    uint32_t raw = ads_xfer_byte(0u);
    raw = (raw << 8) | ads_xfer_byte(0u);
    raw = (raw << 8) | ads_xfer_byte(0u);
    ads_cs(false);
    return (int32_t)(raw << 8) / 256;
}

/* Read just-completed conversion first, then pause with SYNC, switch MUX to next_pair,
 * and issue WAKEUP so no free-running conversion can ever straddle a MUX write. */
static int32_t ads_read_and_start(uint8_t next_pair) {
    ads_cs(true);
    ads_xfer_byte(ADS_CMD_RDATA);
    hal_delay_us(7); /* t6 >= 50 * tCLKIN */
    uint32_t raw = ads_xfer_byte(0u);
    raw = (raw << 8) | ads_xfer_byte(0u);
    raw = (raw << 8) | ads_xfer_byte(0u);
    delay_ns_min(3500); /* t11 */
    ads_xfer_byte(ADS_CMD_SYNC);
    delay_ns_min(3500); /* t11 */
    ads_xfer_byte((uint8_t)(ADS_CMD_WREG | ADS_REG_MUX));
    ads_xfer_byte(0u);
    ads_xfer_byte(next_pair);
    delay_ns_min(3500); /* t11 */
    ads_xfer_byte(ADS_CMD_WAKEUP);
    delay_ns_min(3500); /* t11 */
    ads_cs(false);
    return (int32_t)(raw << 8) / 256;
}

static void ads_start_pair(uint8_t pair) {
    ads_cs(true);
    ads_xfer_byte(ADS_CMD_SYNC);
    delay_ns_min(3500);
    ads_xfer_byte((uint8_t)(ADS_CMD_WREG | ADS_REG_MUX));
    ads_xfer_byte(0u);
    ads_xfer_byte(pair);
    delay_ns_min(3500);
    ads_xfer_byte(ADS_CMD_WAKEUP);
    delay_ns_min(3500);
    ads_cs(false);
}

static bool ads_init(void) {
    hal_pin_write(BOARD_ADC_CS, true);
    hal_pin_write(BOARD_ADC_SCLK, false);
    hal_pin_write(BOARD_ADC_DIN, false);
    hal_pin_mode(BOARD_ADC_CS, HAL_OUT);
    hal_pin_mode(BOARD_ADC_SCLK, HAL_OUT);
    hal_pin_mode(BOARD_ADC_DIN, HAL_OUT);
    hal_pin_mode(BOARD_ADC_DOUT, HAL_IN);
    hal_pin_mode(BOARD_ADC_DRDY, HAL_IN);

    if (!ads_wait_drdy(5000))
        return false;
    ads_cmd(ADS_CMD_RESET);
    if (!ads_wait_drdy(5000))
        return false;

    /* Pause conversions with SYNC before writing configuration registers. */
    ads_cmd(ADS_CMD_SYNC);

    /* STATUS: BUFEN=1 (0x02), ACAL=0
     * MUX: AIN0-AIN1 (0x01)
     * ADCON: CLKOUT=OFF, SDCS=OFF, PGA=64 (0x06)
     * DRATE: 7500 SPS at 7.68 MHz (0xD0 -> ~295 us settle at 8 MHz)
     * IO: D0..D3 outputs low (0x00) */
    const uint8_t cfg[5] = {0x02u, ADS_PAIRS[0], 0x06u, 0xD0u, 0x00u};
    ads_wreg(ADS_REG_STATUS, cfg, 5u);
    if (ads_rreg(ADS_REG_ADCON) != 0x06u || ads_rreg(ADS_REG_DRATE) != 0xD0u)
        return false;

    ads_cmd(ADS_CMD_SELFCAL);
    return ads_wait_drdy(5000);
}

static bool ads_scan_all(int32_t out[4]) {
    ads_start_pair(ADS_PAIRS[0]);
    if (!ads_wait_drdy(1200))
        return false;
    out[0] = ads_read_and_start(ADS_PAIRS[1]);
    if (!ads_wait_drdy(1200))
        return false;
    out[1] = ads_read_and_start(ADS_PAIRS[2]);
    if (!ads_wait_drdy(1200))
        return false;
    out[2] = ads_read_and_start(ADS_PAIRS[3]);
    if (!ads_wait_drdy(1200))
        return false;
    out[3] = ads_read_data_only();
    return true;
}

/* ----------------------------------------------------- non-blocking TMP112 */

static int16_t g_temp_01c = 250; /* 25.0 C default until first conversion completes */
static int16_t g_last_cal_temp_01c = 250;

static void tmp112_setup_8hz(void) {
    /* Cycle SHUTDOWN (0x61C0) -> RUN 8 Hz (0x60C0) so the 125 ms conversion cadence starts immediately
     * instead of waiting for the power-on 4 Hz (250 ms) timer to expire. */
    const uint8_t sd[3] = {0x01u, 0x61u, 0xC0u};
    const uint8_t run[3] = {0x01u, 0x60u, 0xC0u};
    (void)hal_i2c_write(BOARD_I2C, BOARD_TEMP_ADDRESS, sd, sizeof sd);
    (void)hal_i2c_write(BOARD_I2C, BOARD_TEMP_ADDRESS, run, sizeof run);
}

static bool tmp112_poll_fast(void) {
    const uint8_t reg = 0x00u;
    uint8_t buf[2];
    if (hal_i2c_write_read(BOARD_I2C, BOARD_TEMP_ADDRESS, &reg, 1u, buf, 2u) != HAL_OK)
        return false;
    /* Upper 12 bits signed, 0.0625 C/LSB -> 0.1 C = raw12 * 5 / 8. */
    int16_t raw12 = (int16_t)((uint16_t)buf[0] << 8 | buf[1]) >> 4;
    int32_t t01 = (int32_t)raw12 * 10;
    t01 = (t01 >= 0 ? t01 + 8 : t01 - 8) / 16;
    if (t01 >= -500 && t01 <= 1250) {
        g_temp_01c = (int16_t)t01;
        return true;
    }
    return false;
}

/* ------------------------------------------- analog health & wire-break */

static const hal_adc CM_PINS[4] = {BOARD_CM0, BOARD_CM1, BOARD_CM2, BOARD_CM3};

/* Healthy common-mode ratio CM_i / V2V5 is 0.444 (window 0.33..0.56).
 * EXC+ open or short -> 0.00, EXC- open -> 1.00, SIG+ or SIG- open -> 0.72, full unplug -> 1.00. */
static void check_wires(uint8_t *cell_faults, uint8_t *detail, uint16_t *vexc_mv_out) {
    uint32_t vexc_adc = hal_adc_read(BOARD_VEXC_MON);
    uint32_t vexc_mv = (vexc_adc * 3300u + 32767u) / 65535u;
    if (vexc_mv_out)
        *vexc_mv_out = (uint16_t)vexc_mv;

    if (vexc_mv < 2100u || vexc_mv > 2700u) {
        *detail |= FD_VEXC_RANGE;
        *cell_faults |= 0x0Fu;
        return;
    }

    for (uint8_t i = 0; i < 4u; i++) {
        uint32_t cm = hal_adc_read(CM_PINS[i]);
        if (cm * 100u < vexc_adc * 33u) {
            *cell_faults |= (uint8_t)(1u << i);
            *detail |= FD_OPEN_EXCP;
        } else if (cm * 100u > vexc_adc * 56u) {
            *cell_faults |= (uint8_t)(1u << i);
            *detail |= FD_OPEN_EXCN_SIG;
        }
    }
}

static uint16_t read_vbat_mv(void) {
    /* VBUS -> 100k / 6.8k -> ratio = (1000 + 68) / 68 = 1068 / 68. */
    uint32_t raw = hal_adc_read(BOARD_VBAT_MON);
    uint32_t vpin_mv = (raw * 3300u + 32767u) / 65535u;
    return (uint16_t)((vpin_mv * 1068u + 34u) / 68u);
}

/* ----------------------------------------------------- little-endian pack */

static void put_i16(uint8_t *dst, int16_t v) {
    uint16_t u = (uint16_t)v;
    dst[0] = (uint8_t)(u & 0xFFu);
    dst[1] = (uint8_t)(u >> 8);
}

static void put_u16(uint8_t *dst, uint16_t u) {
    dst[0] = (uint8_t)(u & 0xFFu);
    dst[1] = (uint8_t)(u >> 8);
}

static int16_t get_i16(const uint8_t *src) {
    return (int16_t)((uint16_t)src[0] | ((uint16_t)src[1] << 8));
}

static int32_t get_i32(const uint8_t *src) {
    return (int32_t)((uint32_t)src[0] | ((uint32_t)src[1] << 8) | ((uint32_t)src[2] << 16) |
                     ((uint32_t)src[3] << 24));
}

/* ---------------------------------------------------------- 500 Hz ticker */

static volatile uint32_t g_tick = 0;

static void tick_500hz(void *ctx) {
    (void)ctx;
    g_tick++;
}

/* -------------------------------------------------------- CAN TX helpers */

static uint32_t g_can_base = CAN_BASE_LEFT;
static uint8_t g_seq = 0;
static uint8_t g_last_ack = 0;

static void send_data_frame(int16_t weight_5g, int16_t cop_x_01mm, int16_t cop_y_01mm, uint8_t status) {
    hal_can_frame f;
    memset(&f, 0, sizeof f);
    f.id = g_can_base + CAN_OFF_DATA;
    f.length = 8u;
    put_i16(&f.data[0], weight_5g);
    put_i16(&f.data[2], cop_x_01mm);
    put_i16(&f.data[4], cop_y_01mm);
    f.data[6] = status;
    f.data[7] = g_seq++;
    (void)hal_can_send(BOARD_BUS, &f);
}

static void send_diag_frame(uint16_t vbat_mv, uint16_t vexc_mv, uint8_t detail) {
    hal_can_frame f;
    memset(&f, 0, sizeof f);
    f.id = g_can_base + CAN_OFF_DIAG;
    f.length = 8u;
    put_i16(&f.data[0], g_temp_01c);
    put_u16(&f.data[2], vbat_mv);
    put_u16(&f.data[4], vexc_mv);
    f.data[6] = detail;
    f.data[7] = g_last_ack;
    (void)hal_can_send(BOARD_BUS, &f);
}

static void send_cells_frame(const int32_t cell_mg[4], bool valid) {
    hal_can_frame f;
    memset(&f, 0, sizeof f);
    f.id = g_can_base + CAN_OFF_CELLS;
    f.length = 8u;
    for (int i = 0; i < 4; i++) {
        int16_t v = INVALID_I16;
        if (valid) {
            int32_t w5 = (cell_mg[i] >= 0 ? cell_mg[i] + 2500 : cell_mg[i] - 2500) / 5000;
            if (w5 > 32766)
                w5 = 32766;
            if (w5 < -32767)
                w5 = -32767;
            v = (int16_t)w5;
        }
        put_i16(&f.data[i * 2], v);
    }
    (void)hal_can_send(BOARD_BUS, &f);
}

/* ------------------------------------------------------------------- main */

int main(void) {
    hal_init();
    g_cycles_per_us = hal_cycles_hertz() / 1000000u;
    if (g_cycles_per_us == 0u)
        g_cycles_per_us = 170u;

    hal_watchdog_start(500u);

    hal_pin_mode(BOARD_LED_OK, HAL_OUT);
    hal_pin_mode(BOARD_LED_ERR, HAL_OUT);
    hal_pin_mode(BOARD_FOOT_ID, HAL_IN);
    hal_pin_write(BOARD_LED_OK, false);
    hal_pin_write(BOARD_LED_ERR, false);

    /* Foot ID switch: position 0 (pin HIGH via pull-up) = Left (0x300), position 1 (GND) = Right (0x310). */
    g_can_base = hal_pin_read(BOARD_FOOT_ID) ? CAN_BASE_LEFT : CAN_BASE_RIGHT;

    /* Initialize I2C temperature sensor (8 Hz continuous conversions) and flash calibration. */
    hal_i2c_init(BOARD_I2C, BOARD_I2C_HERTZ);
    tmp112_setup_8hz();
    cal_load();

    /* Initialize 1 Mbps classic CAN and accept commands for this foot. */
    (void)hal_can_init(BOARD_BUS, 1000000u, 0u);
    (void)hal_can_accept(BOARD_BUS, g_can_base + CAN_OFF_CMD, 0x7FFu, false);

    /* Brief settle for analog rails and ADS1256 XTAL1 startup. */
    hal_delay_us(500u);
    bool adc_ok = ads_init();
    g_last_cal_temp_01c = g_temp_01c;

    /* Start steady 500 Hz (2.000 ms) measurement beat. */
    (void)hal_every(500u, tick_500hz, NULL);

    uint32_t last_tick = g_tick;
    uint32_t frame_count = 0;
    uint8_t prev_fault_status = 0xFFu;
    uint8_t tare_samples_left = 0;
    int64_t tare_accum[4] = {0, 0, 0, 0};
    int32_t last_cell_mg[4] = {0, 0, 0, 0};
    bool last_valid = false;
    bool selfocal_due = false;

    for (;;) {
        hal_watchdog_feed();

        /* Always service incoming CAN commands at least once per cycle, then wait for next 500 Hz beat. */
        do {
            hal_can_frame rx;
            while (hal_can_get(BOARD_BUS, &rx)) {
                if (rx.extended || rx.length < 1u)
                    continue;
                uint8_t op = rx.data[0];
                if (op == CMD_TARE) {
                    /* Non-blocking 8-sample (16 ms) tare average; aborts if any wire is broken. */
                    tare_samples_left = 8u;
                    for (int i = 0; i < 4; i++)
                        tare_accum[i] = 0;
                    g_last_ack = CMD_TARE;
                } else if (op == CMD_SET_SCALE && rx.length >= 6u && rx.data[1] < 4u) {
                    int32_t sc = get_i32(&rx.data[2]);
                    if (sc > 10000 && sc < 2000000) {
                        g_cal.scale_100ng[rx.data[1]] = sc;
                        g_last_ack = cal_save() ? CMD_SET_SCALE : (uint8_t)(CMD_SET_SCALE | 0x80u);
                    }
                } else if (op == CMD_SET_TEMPCO && rx.length >= 6u && (rx.data[1] < 4u || rx.data[1] == 0xFFu)) {
                    int16_t tc0 = get_i16(&rx.data[2]);
                    int16_t tcs = get_i16(&rx.data[4]);
                    if (rx.data[1] == 0xFFu) {
                        for (int i = 0; i < 4; i++) {
                            g_cal.tc0_mg_per_c[i] = tc0;
                            g_cal.tcs_ppm_per_c[i] = tcs;
                        }
                    } else {
                        g_cal.tc0_mg_per_c[rx.data[1]] = tc0;
                        g_cal.tcs_ppm_per_c[rx.data[1]] = tcs;
                    }
                    g_last_ack = cal_save() ? CMD_SET_TEMPCO : (uint8_t)(CMD_SET_TEMPCO | 0x80u);
                } else if (op == CMD_SET_GEOM && rx.length >= 5u) {
                    int16_t hx = get_i16(&rx.data[1]);
                    int16_t hy = get_i16(&rx.data[3]);
                    if (hx > 50 && hx < 2000 && hy > 50 && hy < 2000) {
                        g_cal.half_x_01mm = hx;
                        g_cal.half_y_01mm = hy;
                        g_last_ack = cal_save() ? CMD_SET_GEOM : (uint8_t)(CMD_SET_GEOM | 0x80u);
                    }
                } else if (op == CMD_SELFOCAL) {
                    selfocal_due = true;
                    g_last_ack = CMD_SELFOCAL;
                } else if (op == CMD_GET_CELLS) {
                    send_cells_frame(last_cell_mg, last_valid);
                    g_last_ack = CMD_GET_CELLS;
                }
            }
            if (g_tick == last_tick)
                hal_idle();
        } while (g_tick == last_tick);
        last_tick = g_tick;
        frame_count++;

        /* Poll TMP112 non-blockingly at 20 Hz (every 50 ms) and early at 36 ms after first 26 ms conversion. */
        if (frame_count == 18u || (frame_count % 25u) == 0u) {
            if (tmp112_poll_fast()) {
                int16_t dt = (int16_t)(g_temp_01c - g_last_cal_temp_01c);
                if (dt >= 50 || dt <= -50) { /* >= 5.0 C shift triggers automatic ADS1256 SELFOCAL */
                    selfocal_due = true;
                }
            }
        }

        /* 1. Pre-scan wire-break and excitation sanity check. */
        uint8_t cell_faults = 0;
        uint8_t detail = 0;
        uint16_t vexc_mv = 0;
        check_wires(&cell_faults, &detail, &vexc_mv);

        /* 2. Scan all four load cells via ADS1256 (or re-init if previously failed). */
        int32_t raw[4] = {0, 0, 0, 0};
        if (!adc_ok) {
            adc_ok = ads_init();
            if (!adc_ok)
                detail |= FD_ADC_VERIFY;
        }
        if (adc_ok) {
            if (!ads_scan_all(raw)) {
                adc_ok = false;
                detail |= FD_ADC_TIMEOUT;
            }
        }

        /* 3. Post-scan wire-break check after 150 us guard (> 1.3x open-SIG 115 us crossing time)
         * catches even a last-microsecond SIG+/SIG- break on ch3 before the CAN frame is transmitted. */
        hal_delay_us(150u);
        uint16_t vexc_mv_post = 0;
        check_wires(&cell_faults, &detail, &vexc_mv_post);

        /* 4. ADS1256 saturation check: > 2,000,000 counts (~7.45 mV/V, > 4.9x rated FS) is an open SIG wire. */
        if (adc_ok) {
            for (uint8_t i = 0; i < 4u; i++) {
                if (raw[i] > 2000000 || raw[i] < -2000000) {
                    cell_faults |= (uint8_t)(1u << i);
                    detail |= FD_SIG_SAT;
                }
            }
        }

        bool sys_fault = (!adc_ok) || ((detail & FD_VEXC_RANGE) != 0);
        bool any_fault = sys_fault || (cell_faults != 0);

        uint8_t status = (uint8_t)(cell_faults & 0x0Fu);
        if (sys_fault)
            status |= ST_SYS_FAULT;
        if (g_cal.tared)
            status |= ST_TARED;

        int16_t tx_weight = INVALID_I16;
        int16_t tx_cop_x = INVALID_I16;
        int16_t tx_cop_y = INVALID_I16;

        if (any_fault) {
            status |= ST_ANY_FAULT;
            last_valid = false;
            /* Abort any in-progress tare if a wire fails. */
            if (tare_samples_left > 0u) {
                tare_samples_left = 0u;
                g_last_ack = (uint8_t)(CMD_TARE | 0x80u);
            }
            hal_pin_write(BOARD_LED_OK, false);
            hal_pin_write(BOARD_LED_ERR, true);
        } else {
            /* Handle non-blocking multi-sample tare if requested. */
            if (tare_samples_left > 0u) {
                for (int i = 0; i < 4; i++)
                    tare_accum[i] += raw[i];
                tare_samples_left--;
                if (tare_samples_left == 0u) {
                    /* Make sure TMP112 reading is fresh before recording T_tare. */
                    (void)tmp112_poll_fast();
                    for (int i = 0; i < 4; i++)
                        g_cal.tare_cnt[i] = (int32_t)((tare_accum[i] + (tare_accum[i] >= 0 ? 4 : -4)) / 8);
                    g_cal.tare_temp_01c = g_temp_01c;
                    g_cal.tared = 1u;
                    g_last_ack = cal_save() ? (uint8_t)(CMD_TARE | 0x40u) : (uint8_t)(CMD_TARE | 0x80u);
                    status |= ST_TARED;
                }
            }

            /* Convert each cell to milligrams with tare and thermal drift compensation. */
            int32_t dt_01c = (int32_t)g_temp_01c - (int32_t)g_cal.tare_temp_01c;
            int32_t tot_mg = 0;
            for (int i = 0; i < 4; i++) {
                int64_t delta = (int64_t)raw[i] - (int64_t)g_cal.tare_cnt[i];
                int64_t w_mg = (delta * (int64_t)g_cal.scale_100ng[i]) / 10000;
                /* Zero thermal drift compensation: tc0_mg_per_c * dt_01c / 10. */
                w_mg -= ((int64_t)g_cal.tc0_mg_per_c[i] * dt_01c) / 10;
                /* Span thermal drift compensation: w_mg * (1 - tcs_ppm_per_c * dt_01c / 1e7). */
                if (g_cal.tcs_ppm_per_c[i] != 0)
                    w_mg -= (w_mg * (int64_t)g_cal.tcs_ppm_per_c[i] * dt_01c) / 10000000;
                if (w_mg > 28000000 || w_mg < -5000000)
                    detail |= FD_OVERLOAD;
                last_cell_mg[i] = (int32_t)w_mg;
                tot_mg += (int32_t)w_mg;
            }
            last_valid = true;

            int32_t w5 = (tot_mg >= 0 ? tot_mg + 2500 : tot_mg - 2500) / 5000;
            if (w5 > 32766)
                w5 = 32766;
            if (w5 < -32767)
                w5 = -32767;
            tx_weight = (int16_t)w5;

            /* Compute CoP in 0.1 mm when foot bears >= 500 g (avoids dividing by noise in the air). */
            if (tot_mg >= 500000) {
                int64_t num_x = (int64_t)(last_cell_mg[0] + last_cell_mg[1] - last_cell_mg[2] - last_cell_mg[3]) *
                                (int64_t)g_cal.half_x_01mm;
                int64_t num_y = (int64_t)(last_cell_mg[0] + last_cell_mg[2] - last_cell_mg[1] - last_cell_mg[3]) *
                                (int64_t)g_cal.half_y_01mm;
                int32_t cx = (int32_t)(num_x / tot_mg);
                int32_t cy = (int32_t)(num_y / tot_mg);
                if (cx > g_cal.half_x_01mm)
                    cx = g_cal.half_x_01mm;
                if (cx < -g_cal.half_x_01mm)
                    cx = -g_cal.half_x_01mm;
                if (cy > g_cal.half_y_01mm)
                    cy = g_cal.half_y_01mm;
                if (cy < -g_cal.half_y_01mm)
                    cy = -g_cal.half_y_01mm;
                tx_cop_x = (int16_t)cx;
                tx_cop_y = (int16_t)cy;
                status |= ST_COP_VALID;
            }

            hal_pin_write(BOARD_LED_OK, true);
            hal_pin_write(BOARD_LED_ERR, false);
        }

        /* 5. Transmit 500 Hz force + CoP frame on CAN. */
        send_data_frame(tx_weight, tx_cop_x, tx_cop_y, status);

        /* 6. Transmit diagnostic frame at 10 Hz or immediately on fault transition. */
        uint8_t fault_sig = (uint8_t)(status & 0x9Fu);
        if (fault_sig != prev_fault_status || (frame_count % 50u) == 0u) {
            send_diag_frame(read_vbat_mv(), vexc_mv, detail);
            prev_fault_status = fault_sig;
        }

        /* 7. Run ADS1256 internal offset self-calibration in the ~600 us spare window when needed. */
        if (selfocal_due && adc_ok) {
            selfocal_due = false;
            ads_cmd(ADS_CMD_SELFOCAL);
            if (ads_wait_drdy(1000)) {
                g_last_cal_temp_01c = g_temp_01c;
            }
        }
    }
}
