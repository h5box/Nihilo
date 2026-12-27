/* TI BQ79616-Q1, after its datasheet SLUSE81 (revision D). Numbers in brackets name its sections. */
#include "nh_model.h"

#define CELLS 16
#define GPIOS 8
#define UART_BIT NH_US
#define ROUND (192 * NH_US) /* one round robin of an ADC, 24 slots */
#define SETTLES (4 * NH_MS) /* the level shifters, after the chip became active */
#define TICK NH_MS
#define THETA 21.6

/* Registers with their defaults and the bits that can be written, 9.5.1 to 9.5.3. All others read 0. */
typedef struct span {
    uint16_t first, last;
    uint8_t reset, writable;
} span;
static const span REGISTERS[] = {
    {0x000, 0x001, 0x01, 0xff}, {0x002, 0x002, 0x54, 0x7f}, {0x003, 0x003, 0x0a, 0xff}, {0x004, 0x008, 0x00, 0xff},
    {0x009, 0x009, 0x3f, 0xff}, {0x00a, 0x00a, 0x00, 0xff}, {0x00b, 0x00b, 0xe0, 0xff}, {0x00c, 0x017, 0x00, 0xff},
    {0x018, 0x018, 0x10, 0xff}, {0x019, 0x035, 0x00, 0xff}, {0x036, 0x036, 0x31, 0xff}, {0x037, 0x037, 0xf3, 0xff},
    {0x300, 0x303, 0x00, 0xff}, {0x306, 0x307, 0x00, 0x00}, {0x308, 0x308, 0x00, 0x03}, {0x309, 0x309, 0x00, 0x81},
    {0x30a, 0x30a, 0x00, 0x01}, {0x30b, 0x30b, 0x00, 0x03}, {0x30d, 0x30d, 0x00, 0x1f}, {0x30e, 0x30e, 0x00, 0x3f},
    {0x30f, 0x30f, 0x00, 0x7f}, {0x318, 0x327, 0x00, 0x1f}, {0x328, 0x328, 0x3f, 0x3f}, {0x329, 0x329, 0x00, 0x1f},
    {0x32a, 0x32a, 0x00, 0x3f}, {0x32b, 0x32b, 0x0f, 0x7f}, {0x32c, 0x32c, 0x00, 0xfb}, {0x32d, 0x32d, 0x00, 0x7b},
    {0x32e, 0x32e, 0x00, 0x07}, {0x32f, 0x32f, 0x00, 0x7d}, {0x330, 0x330, 0x00, 0x1e}, {0x335, 0x335, 0x00, 0x1e},
    {0x336, 0x337, 0x00, 0x02}, {0x338, 0x33a, 0x00, 0xff}, {0x33b, 0x33c, 0x00, 0x7e}, {0x33d, 0x33d, 0x00, 0x03},
    {0x33e, 0x33e, 0x00, 0x01}, {0x343, 0x34b, 0x00, 0xff}, {0x34c, 0x34c, 0x00, 0x0f}, {0x34d, 0x34d, 0x00, 0x7f},
    {0x34e, 0x350, 0x00, 0xff}, {0x351, 0x351, 0x02, 0x02}, {0x352, 0x355, 0x00, 0xff}, {0x500, 0x500, 0x21, 0x00},
    {0x50c, 0x50c, 0x31, 0x00}, {0x50d, 0x50d, 0xf3, 0x00}, {0x700, 0x700, 0x00, 0xff}, {0x701, 0x701, 0x04, 0x1f},
    {0x702, 0x702, 0x0f, 0x0f}, {0x780, 0x780, 0x33, 0x00},
};
enum {
    DIR0_OTP = 0x000,
    DEV_CONF = 0x002,
    ACTIVE_CELL = 0x003,
    ADC_CONF1 = 0x007,
    ADC_CONF2 = 0x008,
    OV_THRESH = 0x009,
    UV_THRESH = 0x00a,
    OTUT_THRESH = 0x00b,
    UV_DISABLE = 0x00c,
    GPIO_CONF1 = 0x00e,
    FAULT_MSK1 = 0x016,
    FAULT_MSK2 = 0x017,
    PWR_TRANSIT = 0x018,
    COMM_TIMEOUT = 0x019,
    TX_HOLD_OFF = 0x01a,
    CUST_CRC = 0x036,
    DIR0_ADDR = 0x306,
    COMM_CTRL = 0x308,
    CONTROL1 = 0x309,
    CONTROL2 = 0x30a,
    OTP_PROG_CTRL = 0x30b,
    ADC_CTRL1 = 0x30d,
    ADC_CTRL2 = 0x30e,
    ADC_CTRL3 = 0x30f,
    CB_CELL16 = 0x318,
    VMB_DONE = 0x328,
    MB_TIMER = 0x329,
    VCB_DONE = 0x32a,
    OTCB_THRESH = 0x32b,
    OVUV_CTRL = 0x32c,
    OTUT_CTRL = 0x32d,
    BAL_CTRL1 = 0x32e,
    BAL_CTRL2 = 0x32f,
    BAL_CTRL3 = 0x330,
    FAULT_RST1 = 0x331,
    FAULT_RST2 = 0x332,
    DIAG_OTP = 0x335,
    DIAG_PWR = 0x337,
    DIAG_COMP3 = 0x33c,
    SPI_EXE = 0x351,
    CUST_CRC_RSLT = 0x50c,
    ADC_STAT1 = 0x527,
    DIAG_STAT = 0x526,
    GPIO_STAT = 0x52a,
    BAL_STAT = 0x52b,
    DEV_STAT = 0x52c,
    FAULT_SUMMARY = 0x52d,
    FAULT_COMM1 = 0x530,
    FAULT_COMM2 = 0x531,
    FAULT_COMM3 = 0x532,
    FAULT_OTP = 0x535,
    FAULT_SYS = 0x536,
    FAULT_PROT1 = 0x53a,
    FAULT_OV1 = 0x53c,
    FAULT_UV1 = 0x53e,
    FAULT_OT = 0x540,
    FAULT_UT = 0x541,
    FAULT_COMP = 0x543,
    FAULT_PWR1 = 0x552,
    FAULT_PWR2 = 0x553,
    FAULT_PWR3 = 0x554,
    CB_COMPLETE = 0x556,
    BAL_TIME = 0x558,
    VCELL16 = 0x568,
    BUSBAR = 0x588,
    TSREF = 0x58c,
    GPIO1 = 0x58e,
    DIETEMP1 = 0x5ae,
    DIETEMP2 = 0x5b0,
    AUX_CELL = 0x5b2,
    AUX_GPIO = 0x5b4,
    AUX_BAT = 0x5b6,
    AUX_REFL = 0x5b8,
    AUX_VBG2 = 0x5ba,
    AUX_AVAO = 0x5be,
    AUX_AVDD = 0x5c0,
    AUX_OV_DAC = 0x5c2,
    AUX_UV_DAC = 0x5c4,
    AUX_OT_DAC = 0x5c6,
    AUX_UT_DAC = 0x5c8,
    AUX_VCB_DAC = 0x5ca,
    AUX_VCM = 0x5cc,
    RESULTS_END = 0x5ce,
    DEBUG_UART_RC = 0x781,
    DEBUG_UART_TR = 0x782,
    SIZE = 0x800,
};
/* FAULT_SYS and FAULT_COMM1 */
enum { TWARN = 1, TSHUT = 2, CTS = 4, CTL = 8, DRST = 16, GPIO_IN = 32 };
enum { STOP_DET = 1, COMMCLR_DET = 2, UART_RC = 4, UART_TR = 16 };
/* DEBUG_UART_RC */
enum { RC_CRC = 1, RC_BYTE = 4, RC_SOF = 8, RC_IERR = 32 };
/* FAULT_PWR1 and 2 */
enum { CVDD_UV = 16 };
enum { TSREF_UV = 2 };
/* ADC_STAT1 */
enum { DRDY_MAIN = 1, DRDY_MISC = 2, DRDY_CELL = 4, DRDY_GPIO = 8 };
/* BAL_STAT */
enum { CB_DONE = 1, MB_DONE = 2, ABORTED = 4, CB_RUN = 8, MB_RUN = 16, IN_PAUSE = 32, OT_PAUSE = 64, INVALID = 128 };

/* Volts per step, table 9-1. */
#define LSB_CELL 190.73e-6
#define LSB_BUSBAR 30.52e-6
#define LSB_TSREF 169.54e-6
#define LSB_GPIO 152.59e-6
#define LSB_BAT 3.05e-3
#define LSB_DIE 0.025 /* degrees */

typedef enum { SHUTDOWN, STARTING, ACTIVE, SLEEP } mode;
enum { D_TICK, D_MAIN, D_AUX, D_MODE, D_ANSWER, DEADLINES };

typedef struct chip {
    uint8_t reg[SIZE];
    nh_time due[DEADLINES];
    uint8_t mode, next; /* and what it becomes at D_MODE */
    bool alive, was_hot, noted_spi, noted_otp, noted_diag;
    nh_time low_since, active_since, tsref_since, heard_at, slept_at;
    uint32_t ticks;

    uint8_t rx[16];
    uint8_t got;
    bool deaf; /* after an error, until a COMM CLEAR */
    uint8_t tx[134];
    uint8_t tx_length, tx_sent;
    bool sending;
    uint64_t held; /* results whose high byte was read and whose low one was not */

    /* The ADCs: rounds since GO, 0 when they are off, and what was sampled at GO. */
    uint32_t main_round, main_most, aux_round, aux_most;
    uint8_t main_ctrl, aux_cell, aux_gpio, cells, gpios, settle;
    double filter, bar_filter, filtered[CELLS], bar;

    /* The protectors and what they were told at GO. */
    bool ovuv, otut, otut_round;
    double ov, uv, vcb, ot, ut, otcb, cooloff;
    uint16_t uv_cells, ov_now, uv_now, drained; /* bits by cell, bit 0 is cell 1 */
    uint8_t ot_now, ut_now, warm;

    /* Balancing, sampled at GO. */
    double left[CELLS], module_left, duty, in_duty, module_stop;
    uint8_t balance, odd; /* BAL_CTRL2; which half has its turn */
    uint16_t wanted, done;
    bool runs, module_runs, die_pause, otcb_pause;
} chip;

static double between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

static void appoint(nh_part *p, const chip *c) {
    nh_time first = NH_NEVER;
    for (int i = 0; i < DEADLINES; i++)
        if (c->due[i] < first)
            first = c->due[i];
    nh_wake_at(p, first);
}

static void put(chip *c, unsigned at, double steps) {
    int v = (int)(between(steps, -32767, 32767) + (steps < 0 ? -0.5 : 0.5));
    if (c->held >> (at - VCELL16) / 2 & 1)
        return;
    c->reg[at] = (uint8_t)((unsigned)v >> 8);
    c->reg[at + 1] = (uint8_t)v;
}
/* The same of what a converter has made of the voltage at a pin. */
static void put_read(nh_part *p, chip *c, unsigned at, int pin, double steps) {
    int32_t v = (int32_t)(between(steps, -32767, 32767) + (steps < 0 ? -0.5 : 0.5));
    if (!(c->held >> (at - VCELL16) / 2 & 1))
        put(c, at, nh_converted_from(p, pin, v, -32767, 32767));
}
static void no_results(chip *c, unsigned from, unsigned to) {
    for (unsigned a = from; a < to; a += 2) {
        c->reg[a] = 0x80;
        c->reg[a + 1] = 0;
    }
}

/* CRC-16-IBM, bits as they come over the wire. Over the 54 registers up to 0x35 as the factory leaves them this gives
 * what the datasheet prints as the default of CUST_CRC. */
static uint16_t crc(const uint8_t *data, unsigned n) {
    unsigned c = 0xffff;
    for (unsigned i = 0; i < n; i++) {
        c ^= data[i];
        for (int b = 0; b < 8; b++)
            c = c >> 1 ^ (c & 1 ? 0xa001 : 0);
    }
    return (uint16_t)c;
}

/* ------------------------------------------------------------------ faults, 9.3.6.2 */

static uint8_t summary(const chip *c) {
    const uint8_t *r = c->reg;
    uint8_t no = r[FAULT_MSK1], no2 = r[FAULT_MSK2], s = 0;
    unsigned comp = 0;
    for (unsigned a = FAULT_COMP; a <= 0x550; a++)
        comp |= r[a];
    if ((r[FAULT_PROT1] | r[FAULT_PROT1 + 1]) && !(no & 0x80))
        s |= 0x80;
    if (comp && !(no & 0x04))
        s |= 0x40;
    if ((r[FAULT_OTP] & 0x0c && !(no2 & 0x40)) || (r[FAULT_OTP] & ~0x0c && !(no2 & 0x20)))
        s |= 0x20;
    if ((r[FAULT_COMM1] && !(no2 & 1)) || (r[FAULT_COMM2] && !(no2 & 2)) || (r[FAULT_COMM3] & 3 && !(no2 & 4)) ||
        (r[FAULT_COMM3] & 4 && !(no2 & 8)) || (r[FAULT_COMM3] & 8 && !(no2 & 16)))
        s |= 0x10;
    if ((r[FAULT_OT] && !(no & 0x20)) || (r[FAULT_UT] && !(no & 0x40)))
        s |= 0x08;
    if (((r[FAULT_OV1] | r[FAULT_OV1 + 1]) && !(no & 0x08)) || ((r[FAULT_UV1] | r[FAULT_UV1 + 1]) && !(no & 0x10)))
        s |= 0x04;
    if (r[FAULT_SYS] && !(no & 0x02))
        s |= 0x02;
    if ((r[FAULT_PWR1] | r[FAULT_PWR2] | r[FAULT_PWR3]) && !(no & 0x01))
        s |= 0x01;
    return s;
}

/* Whether the conditions still hold is seen anew at once: such a bit cannot be cleared. */
static void again(chip *c) {
    uint8_t *r = c->reg;
    r[FAULT_OV1] |= (uint8_t)(c->ov_now >> 8);
    r[FAULT_OV1 + 1] |= (uint8_t)c->ov_now;
    r[FAULT_UV1] |= (uint8_t)(c->uv_now >> 8);
    r[FAULT_UV1 + 1] |= (uint8_t)c->uv_now;
    r[FAULT_OT] |= c->ot_now;
    r[FAULT_UT] |= c->ut_now;
    if (c->was_hot)
        r[FAULT_SYS] |= TWARN;
    uint16_t is = crc(r, CUST_CRC);
    r[CUST_CRC_RSLT] = (uint8_t)is;
    r[CUST_CRC_RSLT + 1] = (uint8_t)(is >> 8);
    if (r[CUST_CRC] != r[CUST_CRC_RSLT] || r[CUST_CRC + 1] != r[CUST_CRC_RSLT + 1])
        r[FAULT_OTP] |= 0x08;
}

static void shows(nh_part *p, chip *c) {
    c->reg[FAULT_SUMMARY] = summary(c);
    bool tells = (c->mode == ACTIVE || c->mode == SLEEP) && c->reg[DEV_CONF] & 4 && c->reg[FAULT_SUMMARY];
    nh_drive(p, PIN_NFAULT, tells ? NH_LOW : NH_Z);
}

static void clears(chip *c, unsigned at, uint8_t v) {
    uint8_t *r = c->reg;
    if (at == FAULT_RST1) {
        if (v & 0x80)
            r[FAULT_PROT1] = r[FAULT_PROT1 + 1] = 0;
        if (v & 0x40)
            r[FAULT_UT] = 0;
        if (v & 0x20)
            r[FAULT_OT] = 0;
        if (v & 0x10)
            r[FAULT_UV1] = r[FAULT_UV1 + 1] = 0;
        if (v & 0x08)
            r[FAULT_OV1] = r[FAULT_OV1 + 1] = 0;
        if (v & 0x04)
            for (unsigned a = FAULT_COMP; a <= 0x550; a++)
                r[a] = 0;
        if (v & 0x02)
            r[FAULT_SYS] = 0;
        if (v & 0x01)
            r[FAULT_PWR1] = r[FAULT_PWR2] = r[FAULT_PWR3] = 0;
    } else {
        if (v & 0x40)
            r[FAULT_OTP] &= (uint8_t)~0x0c;
        if (v & 0x20)
            r[FAULT_OTP] &= 0x0c;
        r[FAULT_COMM3] &= (uint8_t) ~((v & 0x10 ? 8 : 0) | (v & 0x08 ? 4 : 0) | (v & 0x04 ? 3 : 0));
        if (v & 0x02)
            r[FAULT_COMM2] = 0;
        if (v & 0x01)
            r[FAULT_COMM1] = r[DEBUG_UART_RC] = r[DEBUG_UART_TR] = 0;
    }
    again(c);
}

/* ------------------------------------------------------------------- pins */

static const uint8_t VC[] = {PIN_VC0, PIN_VC1,  PIN_VC2,  PIN_VC3,  PIN_VC4,  PIN_VC5,  PIN_VC6,  PIN_VC7, PIN_VC8,
                             PIN_VC9, PIN_VC10, PIN_VC11, PIN_VC12, PIN_VC13, PIN_VC14, PIN_VC15, PIN_VC16};
static const uint8_t CB[] = {PIN_CB0, PIN_CB1,  PIN_CB2,  PIN_CB3,  PIN_CB4,  PIN_CB5,  PIN_CB6,  PIN_CB7, PIN_CB8,
                             PIN_CB9, PIN_CB10, PIN_CB11, PIN_CB12, PIN_CB13, PIN_CB14, PIN_CB15, PIN_CB16};
static const uint8_t GPIO[] = {PIN_GPIO1, PIN_GPIO2, PIN_GPIO3, PIN_GPIO4, PIN_GPIO5, PIN_GPIO6, PIN_GPIO7, PIN_GPIO8};

static uint8_t gpio_mode(const chip *c, int i) {
    return c->reg[GPIO_CONF1 + i / 2] >> (i & 1 ? 3 : 0) & 7;
}
static void gpio(nh_part *p, chip *c, int i) {
    uint8_t m = gpio_mode(c, i);
    nh_out out = m == 4 ? NH_HIGH : m == 5 ? NH_LOW : NH_Z, pull = m == 6 ? NH_HIGH : m == 7 ? NH_LOW : NH_Z;
    if (c->mode == SHUTDOWN || c->mode == STARTING) {
        out = NH_Z;
        pull = NH_LOW;
    } else if (i == 2 && c->module_runs) {
        out = NH_HIGH;
        pull = NH_Z;
    } else if (i == 7 && c->reg[GPIO_CONF1] & 0x80) {
        out = pull = NH_Z;
    }
    nh_drive(p, GPIO[i], out);
    nh_pull(p, GPIO[i], pull);
}
static void gpios(nh_part *p, chip *c) {
    for (int i = 0; i < GPIOS; i++)
        gpio(p, c, i);
}
static bool measured(const chip *c, int i) {
    uint8_t m = gpio_mode(c, i);
    return m == 1 || m == 2 || m >= 6;
}

/* Above the negative supply pin, as the chip sees it. */
static double volts(nh_part *p, int pin) {
    return nh_volts(p, pin) - nh_volts(p, PIN_AVSS);
}
static double cell(nh_part *p, int i) {
    return nh_volts(p, VC[i + 1]) - nh_volts(p, VC[i]);
}
static double cb_cell(nh_part *p, int i) {
    return nh_volts(p, CB[i + 1]) - nh_volts(p, CB[i]);
}
#define SWITCHES (ELEM_CB2_CLOSED - ELEM_CB1_CLOSED)
#define ELEMENTS (ELEMENT_CB2 - ELEMENT_CB1)

/* ------------------------------------------------------------- power, 9.4 */

static void mode_is(nh_part *p, chip *c, mode m) {
    bool up = m == ACTIVE || m == SLEEP;
    c->mode = (uint8_t)m;
    nh_tune(p, ELEM_RUN_VOLTS, up || m == STARTING ? 3 : 0);
    nh_tune(p, ELEM_REFH_VOLTS, up ? 5 : 0);
    nh_tune(p, ELEM_NEG_VOLTS, up ? 4.6 : 0.01);
    if (m == SHUTDOWN)
        nh_tune(p, ELEM_RUN_TSREF_VOLTS, 0);
    /* The sums of both pins are 16 uA, 120 uA and 10.4 mA; of these 5, 25 and 150 uA go into BAT. */
    nh_tune(p, ELEM_OWN_BAT_AMPS, m == ACTIVE ? 150e-6 : m == SLEEP ? 25e-6 : 5e-6);
    nh_tune(p, ELEM_OWN_AMPS, m == ACTIVE || m == STARTING ? 10.25e-3 : m == SLEEP ? 95e-6 : 11e-6);
    nh_drive(p, PIN_TX, up ? NH_HIGH : NH_Z);
    if (m == ACTIVE)
        c->active_since = nh_now(p);
    if (m == SLEEP)
        c->slept_at = nh_now(p);
    gpios(p, c);
    shows(p, c);
}

static void open_all(nh_part *p) {
    for (int i = 0; i < CELLS; i++)
        nh_tune(p, ELEM_CB1_CLOSED + SWITCHES * i, 0);
}

/* A digital reset: all registers as the OTP has them. */
static void resets(nh_part *p, chip *c) {
    uint8_t hot = c->reg[FAULT_SYS] & TSHUT;
    for (unsigned a = 0; a < SIZE; a++)
        c->reg[a] = 0;
    for (unsigned s = 0; s < sizeof REGISTERS / sizeof *REGISTERS; s++)
        for (unsigned a = REGISTERS[s].first; a <= REGISTERS[s].last; a++)
            c->reg[a] = REGISTERS[s].reset;
    c->reg[DIR0_ADDR] = c->reg[DIR0_OTP];
    c->reg[DIR0_ADDR + 1] = c->reg[DIR0_OTP + 1];
    no_results(c, VCELL16, RESULTS_END);
    c->reg[FAULT_SYS] = DRST | hot;
    c->reg[FAULT_COMM1] = COMMCLR_DET;
    c->main_round = c->aux_round = 0;
    c->due[D_MAIN] = c->due[D_AUX] = c->due[D_ANSWER] = NH_NEVER;
    c->ovuv = c->otut = c->runs = c->module_runs = c->was_hot = c->deaf = false;
    c->ov_now = c->uv_now = c->drained = c->wanted = c->done = 0;
    c->ot_now = c->ut_now = c->warm = c->got = c->balance = 0;
    c->tx_length = c->tx_sent = 0;
    c->held = 0;
    c->die_pause = c->otcb_pause = false;
    nh_tune(p, ELEM_RUN_TSREF_VOLTS, 0);
    open_all(p);
}

static void becomes(nh_part *p, chip *c, mode m, nh_time after) {
    c->next = (uint8_t)m;
    c->due[D_MODE] = nh_now(p) + after;
}

static void mode_changes(nh_part *p, chip *c) {
    mode to = (mode)c->next;
    c->due[D_MODE] = NH_NEVER;
    if (to == SHUTDOWN) {
        uint8_t hot = c->reg[FAULT_SYS] & TSHUT;
        resets(p, c);
        c->reg[FAULT_SYS] = hot;
    }
    if (to == ACTIVE && c->mode != SLEEP)
        resets(p, c);
    mode_is(p, c, to);
    if (to == ACTIVE) {
        c->heard_at = nh_now(p);
        if (c->main_round)
            c->due[D_MAIN] = nh_now(p) + ROUND;
        if (c->aux_round)
            c->due[D_AUX] = nh_now(p) + ROUND;
    } else {
        c->due[D_MAIN] = c->due[D_AUX] = NH_NEVER;
    }
}

/* A low RX, 9.4.3.1: its length says what is meant. */
static void ping(nh_part *p, chip *c, nh_time low) {
    double us = (double)low / 1e6;
    if (us < 14.8)
        return;
    if (us < 200) {
        if (us > 20.5)
            nh_note(p, "RX was low for %.0f us: a COMM CLEAR has 15 to 20", us);
        if (c->mode != ACTIVE)
            return;
        c->reg[FAULT_COMM1] |= COMMCLR_DET | STOP_DET;
        if (c->got) {
            c->reg[FAULT_COMM1] |= UART_RC;
            c->reg[DEBUG_UART_RC] |= RC_SOF;
        }
        if (c->sending) {
            c->reg[FAULT_COMM1] |= UART_TR;
            c->reg[DEBUG_UART_TR] |= 16;
            c->tx_length = c->tx_sent;
        }
        c->due[D_ANSWER] = NH_NEVER;
        c->got = 0;
        c->deaf = false;
        shows(p, c);
    } else if (us >= 245 && us <= 305) {
        c->got = 0;
        c->deaf = false;
        if (c->mode == SLEEP) {
            c->reg[FAULT_COMM1] |= COMMCLR_DET;
            becomes(p, c, ACTIVE, 230 * NH_US);
        } else if (c->mode == ACTIVE) {
            c->reg[FAULT_COMM1] |= COMMCLR_DET | STOP_DET;
            shows(p, c);
        }
    } else if (us >= 1950 && us <= 2550) {
        if (c->mode == SHUTDOWN) {
            /* 6 to 10 ms. */
            mode_is(p, c, STARTING);
            becomes(p, c, ACTIVE, 8 * NH_MS);
        } else if (c->mode != STARTING) {
            c->mode = STARTING;
            becomes(p, c, ACTIVE, NH_MS);
        }
    } else if (us >= 6950 && us <= 10100) {
        if (c->mode == ACTIVE || c->mode == SLEEP)
            becomes(p, c, SHUTDOWN, 20 * NH_MS);
    } else if (us >= 35900) {
        if (c->mode == ACTIVE || c->mode == SLEEP) {
            c->reg[FAULT_SYS] = 0;
            becomes(p, c, SHUTDOWN, 75 * NH_MS);
        }
    } else {
        nh_note(p, "RX was low for %.0f us, which means nothing", us);
    }
}

/* ------------------------------------------------------------- ADCs, 9.3.2 */

/* What stands before the ADC has to settle; how it does is an estimate. */
static double settled(nh_part *p, const chip *c) {
    return between((double)(nh_now(p) - c->active_since) / (double)SETTLES, 0, 1);
}

static double die(nh_part *p, const chip *c) {
    double watts = volts(p, PIN_LDOIN) * (c->mode == ACTIVE ? 10.25e-3 : 95e-6);
    for (int i = 0; i < CELLS; i++) {
        double a = nh_amps(p, ELEMENT_CB1 + ELEMENTS * i);
        watts += a * a * 2.6;
    }
    double in = volts(p, PIN_LDOIN);
    watts += (in - volts(p, PIN_CVDD)) * nh_amps(p, ELEMENT_CV) + (in - volts(p, PIN_TSREF)) * nh_amps(p, ELEMENT_TS);
    return nh_ambient(p) + THETA * watts;
}

static void main_go(nh_part *p, chip *c, uint8_t v) {
    static const double COEFFICIENT[8] = {0.007813, 0.015625, 0.03125, 0.0625, 0.125, 0.25, 0.5, 0.25};
    uint8_t conf = c->reg[ADC_CONF1], delay = c->reg[ADC_CONF2] & 0x3f;
    c->main_ctrl = v & 3;
    c->main_round = 0;
    c->due[D_MAIN] = NH_NEVER;
    if (c->main_ctrl != 1 && c->main_ctrl != 2)
        return;
    c->filter = v & 8 ? COEFFICIENT[conf & 7] : 1;
    c->bar_filter = v & 16 ? COEFFICIENT[conf >> 3 & 7] : 1;
    c->cells = (uint8_t)between((c->reg[ACTIVE_CELL] & 15) + 6, 6, CELLS);
    c->main_most = c->main_ctrl == 1 ? 8 : 0;
    c->main_round = 1;
    c->held = 0;
    no_results(c, VCELL16, DIETEMP1 + 2);
    c->reg[ADC_STAT1] &= (uint8_t)~DRDY_MAIN;
    c->due[D_MAIN] = nh_now(p) + (delay <= 40 ? delay * 5 : 0) * NH_US + ROUND;
}

static void main_round(nh_part *p, chip *c) {
    double part = settled(p, c);
    int which = (int)((c->main_round - 1) % GPIOS);
    bool first = c->main_round == 1;
    put(c, DIETEMP1, die(p, c) / LSB_DIE);
    put_read(p, c, TSREF, PIN_TSREF, volts(p, PIN_TSREF) / LSB_TSREF);
    for (int i = 0; i < c->cells; i++) {
        double v = cell(p, i) * part;
        c->filtered[i] = first ? v : c->filtered[i] + c->filter * (v - c->filtered[i]);
        put_read(p, c, VCELL16 + 2 * (unsigned)(CELLS - 1 - i), VC[i + 1], c->filtered[i] / LSB_CELL);
    }
    double bar = (nh_volts(p, PIN_BBP) - nh_volts(p, PIN_BBN)) * part;
    c->bar = first ? bar : c->bar + c->bar_filter * (bar - c->bar);
    put_read(p, c, BUSBAR, PIN_BBP, c->bar / LSB_BUSBAR);
    if (measured(c, which))
        put_read(p, c, GPIO1 + 2 * (unsigned)which, GPIO[which], volts(p, GPIO[which]) / LSB_GPIO);
    if (c->main_round >= GPIOS)
        c->reg[ADC_STAT1] |= DRDY_MAIN;
    if (c->main_most && c->main_round >= c->main_most) {
        c->main_round = 0;
        c->due[D_MAIN] = NH_NEVER;
        return;
    }
    c->main_round++;
    c->due[D_MAIN] = nh_now(p) + ROUND;
}

static void aux_go(nh_part *p, chip *c, uint8_t v) {
    static const uint8_t ROUNDS[4] = {23, 12, 7, 23}; /* 4.3, 2.3 and 1.3 ms */
    c->aux_round = 0;
    c->due[D_AUX] = NH_NEVER;
    if (!(v & 3))
        return;
    c->aux_cell = c->reg[ADC_CTRL2] & 0x1f;
    c->aux_gpio = v >> 3 & 15;
    c->settle = ROUNDS[c->reg[ADC_CONF1] >> 6];
    c->aux_most = (v & 3) == 1 ? 1 : (v & 3) == 3 ? 8 : 0;
    c->module_stop = between(18 + (c->reg[VMB_DONE] & 0x3f), 18, 65);
    c->aux_round = 1;
    c->held = 0;
    no_results(c, DIETEMP2, RESULTS_END);
    c->reg[ADC_STAT1] &= DRDY_MAIN;
    c->due[D_AUX] = nh_now(p) + ROUND;
}

static void aux_round(nh_part *p, chip *c) {
    double part = settled(p, c), ts = volts(p, PIN_TSREF);
    int active = (int)between((c->reg[ACTIVE_CELL] & 15) + 6, 6, CELLS);
    put(c, DIETEMP2, die(p, c) / LSB_DIE);
    put_read(p, c, AUX_BAT, PIN_BAT, volts(p, PIN_BAT) / LSB_BAT);
    put(c, AUX_REFL, 1.1 / LSB_GPIO);
    put(c, AUX_VBG2, 1.1 / LSB_GPIO);
    put(c, AUX_VCM, 2.5 / LSB_GPIO);
    put(c, AUX_AVAO, 2.47 / LSB_GPIO);
    put(c, AUX_AVDD, 2.47 / LSB_GPIO);
    put(c, AUX_OV_DAC, c->ovuv ? c->ov / LSB_CELL : 0);
    put(c, AUX_UV_DAC, c->ovuv ? c->uv / LSB_CELL : 0);
    put(c, AUX_VCB_DAC, c->ovuv ? c->vcb / LSB_CELL : 0);
    put(c, AUX_OT_DAC, c->otut ? c->ot * ts / LSB_GPIO : 0);
    put(c, AUX_UT_DAC, c->otut ? c->ut * ts / LSB_GPIO : 0);
    c->reg[ADC_STAT1] |= DRDY_MISC;
    int one = c->aux_cell;
    if (one && c->aux_round > c->settle) {
        if (one == 1)
            put_read(p, c, AUX_CELL, PIN_BBP, (nh_volts(p, PIN_BBP) - nh_volts(p, PIN_BBN)) * part / LSB_BUSBAR);
        else if (one - 2 < active)
            put_read(p, c, AUX_CELL, CB[one - 1], cb_cell(p, one - 2) * part / LSB_CELL);
    }
    if (c->aux_round > c->settle * (one ? 1u : (unsigned)active))
        c->reg[ADC_STAT1] |= DRDY_CELL;
    if (c->aux_gpio >= 1 && c->aux_gpio <= GPIOS && measured(c, c->aux_gpio - 1))
        put_read(p, c, AUX_GPIO, GPIO[c->aux_gpio - 1], volts(p, GPIO[c->aux_gpio - 1]) / LSB_GPIO);
    if (c->aux_round >= GPIOS)
        c->reg[ADC_STAT1] |= DRDY_GPIO;
    if (c->aux_most && c->aux_round >= c->aux_most) {
        c->aux_round = 0;
        c->due[D_AUX] = NH_NEVER;
        return;
    }
    c->aux_round++;
    c->due[D_AUX] = nh_now(p) + ROUND;
}

/* ------------------------------------------------------ protectors, 9.3.4 */

static double ov_volts(uint8_t code) {
    code &= 0x3f;
    if (code >= 0x02 && code <= 0x0e)
        return 2.7 + 0.025 * (code - 0x02);
    if (code >= 0x12 && code <= 0x1e)
        return 3.5 + 0.025 * (code - 0x12);
    if (code >= 0x22 && code <= 0x2e)
        return 4.175 + 0.025 * (code - 0x22);
    return 2.7;
}

static void ovuv_go(chip *c, uint8_t v) {
    c->ovuv = (v & 3) == 1;
    c->ov_now = c->uv_now = c->drained = 0;
    c->reg[DIAG_STAT] &= (uint8_t)~8;
    c->ov = ov_volts(c->reg[OV_THRESH]);
    c->uv = 1.2 + 0.05 * between(c->reg[UV_THRESH] & 0x3f, 0, 38);
    uint8_t vcb = c->reg[VCB_DONE] & 0x3f;
    c->vcb = vcb ? 2.45 + 0.025 * (vcb - 1) : 0;
    unsigned active = (1u << (int)between((c->reg[ACTIVE_CELL] & 15) + 6, 6, CELLS)) - 1;
    unsigned no = (unsigned)(c->reg[UV_DISABLE] << 8 | c->reg[UV_DISABLE + 1]);
    unsigned bars = (unsigned)(c->reg[5] << 8 | c->reg[6]);
    c->uv_cells = (uint16_t)(active & ~no & ~bars);
}
static void otut_go(chip *c, uint8_t v) {
    c->otut = (v & 3) == 1;
    c->ot_now = c->ut_now = c->warm = 0;
    c->reg[DIAG_STAT] &= (uint8_t)~16;
    c->ot = 0.10 + 0.01 * between(c->reg[OTUT_THRESH] & 0x1f, 0, 29);
    c->ut = 0.66 + 0.02 * (c->reg[OTUT_THRESH] >> 5);
    c->otcb = 0.10 + 0.02 * between(c->reg[OTCB_THRESH] & 15, 0, 7);
    c->cooloff = 0.04 + 0.02 * between(c->reg[OTCB_THRESH] >> 4 & 7, 0, 5);
}

/* One bit of a comparator with hysteresis. */
static bool beyond(bool was, double x, double limit, double back) {
    return was ? x > back : x > limit;
}

static void ovuv_round(nh_part *p, chip *c) {
    unsigned active = (1u << (int)between((c->reg[ACTIVE_CELL] & 15) + 6, 6, CELLS)) - 1;
    unsigned bars = (unsigned)(c->reg[5] << 8 | c->reg[6]);
    /* The comparator below looks at one of its two limits in each round. */
    bool other = c->vcb > 0 && c->ticks / 8 & 1;
    c->reg[DIAG_STAT] |= 8;
    for (int i = 0; i < CELLS; i++) {
        uint16_t bit = (uint16_t)(1u << i);
        double v = cell(p, i);
        if (active & ~bars & bit)
            c->ov_now = beyond(c->ov_now & bit, v, c->ov, c->ov - 0.05) ? c->ov_now | bit : c->ov_now & ~bit;
        if (!(c->uv_cells & bit))
            continue;
        if (other)
            c->drained = v < c->vcb ? c->drained | bit : c->drained & ~bit;
        else
            c->uv_now = beyond(c->uv_now & bit, -v, -c->uv, -c->uv - 0.05) ? c->uv_now | bit : c->uv_now & ~bit;
    }
}

static void otut_round(nh_part *p, chip *c) {
    double ts = volts(p, PIN_TSREF);
    c->otut_round = !c->otut_round;
    c->reg[DIAG_STAT] |= 16;
    if (ts < 4.2) {
        c->ot_now = c->ut_now = 0xff;
        return;
    }
    for (int i = 0; i < GPIOS; i++) {
        uint8_t bit = (uint8_t)(1 << i);
        double part = volts(p, GPIO[i]) / ts;
        if (gpio_mode(c, i) != 1) {
            c->ot_now &= (uint8_t)~bit;
            c->ut_now &= (uint8_t)~bit;
            c->warm &= (uint8_t)~bit;
            continue;
        }
        if (c->otut_round)
            c->ot_now = beyond(c->ot_now & bit, -part, -c->ot, -c->ot - 0.02) ? c->ot_now | bit : c->ot_now & ~bit;
        else
            c->warm = beyond(c->warm & bit, -part, -c->otcb, -c->otcb - c->cooloff) ? c->warm | bit : c->warm & ~bit;
        c->ut_now = beyond(c->ut_now & bit, part, c->ut, c->ut - 0.02) ? c->ut_now | bit : c->ut_now & ~bit;
    }
}

/* ------------------------------------------------------ balancing, 9.3.3 */

static double timer(uint8_t code) {
    static const double FIRST[5] = {0, 10, 30, 60, 300};
    code &= 0x1f;
    return code < 5 ? FIRST[code] : code <= 16 ? 600.0 * (code - 4) : code < 0x1f ? 9000 + 1800.0 * (code - 17) : 36000;
}

static void balance_go(nh_part *p, chip *c, uint8_t v) {
    static const double DUTY[8] = {5, 10, 30, 60, 300, 600, 1200, 1800};
    int active = (int)between((c->reg[ACTIVE_CELL] & 15) + 6, 6, CELLS), count = 0, together = 0, most = 0;
    c->balance = v;
    c->wanted = c->done = 0;
    c->runs = c->module_runs = false;
    c->die_pause = c->otcb_pause = false;
    c->reg[BAL_STAT] = 0;
    c->reg[CB_COMPLETE] = c->reg[CB_COMPLETE + 1] = 0;
    for (int i = 0; i < CELLS; i++) {
        c->left[i] = i < active ? timer(c->reg[CB_CELL16 + CELLS - 1 - i]) : 0;
        together = c->left[i] > 0 ? together + 1 : 0;
        count += c->left[i] > 0;
        most = together > most ? together : most;
        if (c->left[i] > 0)
            c->wanted |= (uint16_t)(1u << i);
    }
    if (!(v & 1) && (count > 8 || most > (c->reg[DEV_CONF] & 0x40 ? 1 : 2))) {
        c->reg[BAL_STAT] = INVALID;
        c->wanted = 0;
    }
    c->runs = c->wanted;
    c->duty = DUTY[c->reg[BAL_CTRL1] & 7];
    c->in_duty = 0;
    c->odd = 0;
    c->module_left = timer(c->reg[MB_TIMER]);
    c->module_runs = c->module_left > 0;
    gpio(p, c, 2);
}

static void balances(nh_part *p, chip *c, double seconds) {
    uint8_t *stat = &c->reg[BAL_STAT];
    double hot = die(p, c);
    c->die_pause = c->runs && (c->die_pause ? hot > 95 : hot > 105);
    if (c->balance & 0x10 && c->otut)
        c->otcb_pause = c->warm;
    bool host = c->reg[BAL_CTRL2] & 0x40, pause = c->runs && (host || c->die_pause || c->otcb_pause);
    if ((c->runs || c->module_runs) && !pause && c->balance & 0x20 && summary(c)) {
        c->runs = c->module_runs = false;
        *stat |= ABORTED;
        gpio(p, c, 2);
    }
    if (c->module_runs) {
        c->module_left -= seconds;
        if (c->module_left <= 0 || (c->aux_round && c->mode == ACTIVE && volts(p, PIN_BAT) < c->module_stop)) {
            c->module_runs = false;
            *stat |= MB_DONE;
            gpio(p, c, 2);
        }
    }
    uint16_t on = 0;
    /* The timers of both halves run together: the datasheet does not say that one waits for the other. */
    if (c->runs) {
        uint16_t half[2] = {(uint16_t)(c->wanted & ~c->done & 0x5555), (uint16_t)(c->wanted & ~c->done & 0xaaaa)};
        for (int i = 0; i < CELLS && !pause; i++) {
            uint16_t bit = (uint16_t)(1u << i);
            if (!(c->wanted & ~c->done & bit))
                continue;
            c->left[i] -= seconds;
            if (c->left[i] <= 0 || (c->vcb > 0 && c->ovuv && c->drained & bit))
                c->done |= bit;
        }
        if (!pause)
            c->in_duty += seconds;
        if (c->in_duty >= c->duty) {
            c->in_duty = 0;
            c->odd ^= 1;
        }
        if (!half[c->odd])
            c->odd ^= 1;
        if (c->done == c->wanted) {
            c->runs = false;
            *stat |= CB_DONE;
        } else if (!pause) {
            on = c->balance & 1 ? half[c->odd] : c->wanted;
            on &= (uint16_t)~c->done;
        }
    }
    c->reg[CB_COMPLETE] = (uint8_t)(c->done >> 8);
    c->reg[CB_COMPLETE + 1] = (uint8_t)c->done;
    *stat = (uint8_t)((*stat & ~(CB_RUN | MB_RUN | IN_PAUSE | OT_PAUSE)) | (c->runs ? CB_RUN : 0) |
                      (c->module_runs ? MB_RUN : 0) | (pause ? IN_PAUSE : 0) |
                      (c->runs && (c->die_pause || c->otcb_pause) ? OT_PAUSE : 0));
    for (int i = 0; i < CELLS; i++)
        nh_tune(p, ELEM_CB1_CLOSED + SWITCHES * i, on >> i & 1);
    if (!c->runs && !c->module_runs && *stat & (CB_DONE | MB_DONE) && c->balance >> 2 & 3 && c->mode == ACTIVE &&
        c->due[D_MODE] == NH_NEVER) {
        becomes(p, c, (c->balance >> 2 & 3) == 1 ? SLEEP : SHUTDOWN, 100 * NH_US);
        c->balance &= (uint8_t)~0x0c;
    }
}

/* What is left, in steps of 5 s or 5 min. */
static uint8_t time_left(const chip *c, int i) {
    if (!(c->wanted >> i & 1))
        return 0x7f;
    unsigned s = (unsigned)(between(c->left[i], 0, 36000) + 0.999);
    return (uint8_t)(s <= 600 ? (s + 4) / 5 : 0x80 | (s + 299) / 300);
}

/* ----------------------------------------------------- registers and frames */

static void control1(nh_part *p, chip *c, uint8_t v) {
    if (v & 0x02) {
        c->mode = STARTING;
        becomes(p, c, ACTIVE, NH_MS);
    } else if (v & 0x08) {
        becomes(p, c, SHUTDOWN, 20 * NH_MS);
    } else if (v & 0x04) {
        becomes(p, c, SLEEP, 100 * NH_US);
    } else if (v & 0x70) {
        nh_note(p, "there is no other chip of the stack here that could hear a tone");
    }
}

static void once(nh_part *p, bool *said, const char *what) {
    if (!*said)
        nh_note(p, "%s", what);
    *said = true;
}

static void written(nh_part *p, chip *c, unsigned at, uint8_t v) {
    switch (at) {
    case CONTROL1:
        control1(p, c, v);
        return;
    case CONTROL2:
        nh_tune(p, ELEM_RUN_TSREF_VOLTS, v & 1 ? 3 : 0);
        c->tsref_since = nh_now(p);
        return;
    case ADC_CTRL1:
        c->reg[at] &= (uint8_t)~4;
        if (v & 4)
            main_go(p, c, v);
        return;
    case ADC_CTRL3:
        c->reg[at] &= (uint8_t)~4;
        if (v & 4)
            aux_go(p, c, v);
        return;
    case OVUV_CTRL:
        if (v & 4)
            ovuv_go(c, v);
        if (v & 4 && v & 2)
            once(p, &c->noted_diag, "a self-test was asked for, which this model does not have");
        return;
    case OTUT_CTRL:
        if (v & 4)
            otut_go(c, v);
        if (v & 4 && v & 2)
            once(p, &c->noted_diag, "a self-test was asked for, which this model does not have");
        return;
    case BAL_CTRL2:
        if (v & 2)
            balance_go(p, c, v);
        return;
    case BAL_CTRL3:
        if (v & 1)
            c->reg[BAL_TIME] = time_left(c, v >> 1 & 15);
        return;
    case FAULT_RST1:
    case FAULT_RST2:
        clears(c, at, v);
        return;
    case OTP_PROG_CTRL:
    case DIAG_OTP:
        once(p, &c->noted_otp, "the OTP memory is not modelled: nothing is written to it or read from it again");
        return;
    case DIAG_PWR:
    case DIAG_COMP3:
        if (v & 1)
            once(p, &c->noted_diag, "a self-test was asked for, which this model does not have");
        return;
    case SPI_EXE:
        once(p, &c->noted_spi, "SPI over the GPIOs is not modelled");
        return;
    default:
        break;
    }
    if (at >= GPIO_CONF1 && at < GPIO_CONF1 + 4)
        gpio(p, c, (int)(at - GPIO_CONF1) * 2), gpio(p, c, (int)(at - GPIO_CONF1) * 2 + 1);
}

static void writes(nh_part *p, chip *c, unsigned at, const uint8_t *data, unsigned n) {
    for (unsigned i = 0; i < n; i++, at++) {
        if (at == DIR0_ADDR || at == DIR0_ADDR + 1) {
            /* Only in auto-addressing, which ends with it. */
            if (c->reg[CONTROL1] & 1)
                c->reg[at] = data[i] & 0x3f;
            c->reg[CONTROL1] &= (uint8_t)~1;
            continue;
        }
        for (unsigned s = 0; s < sizeof REGISTERS / sizeof *REGISTERS; s++)
            if (at >= REGISTERS[s].first && at <= REGISTERS[s].last)
                c->reg[at] = (uint8_t)((data[i] & REGISTERS[s].writable) | (c->reg[at] & ~REGISTERS[s].writable));
        written(p, c, at, data[i]);
    }
    again(c);
    shows(p, c);
}

static uint8_t reads(nh_part *p, chip *c, unsigned at) {
    if (at >= SIZE)
        return 0;
    if (at == GPIO_STAT) {
        uint8_t all = 0;
        for (int i = 0; i < GPIOS; i++)
            if (gpio_mode(c, i) >= 3 && gpio_mode(c, i) <= 5 && nh_level(p, GPIO[i]))
                all |= (uint8_t)(1 << i);
        return all;
    }
    if (at == DEV_STAT) {
        /* Both CRCs are checked again and again. */
        return (uint8_t)(0x60 | (c->otut ? 16 : 0) | (c->ovuv ? 8 : 0) | (c->aux_round ? 2 : 0) |
                         (c->main_round ? 1 : 0));
    }
    if (at >= VCELL16 && at < RESULTS_END) {
        uint64_t bit = (uint64_t)1 << (at - VCELL16) / 2;
        c->held = at & 1 ? c->held & ~bit : c->held | bit;
    }
    return c->reg[at];
}

static void answers(nh_part *p, chip *c) {
    if (c->tx_sent < c->tx_length) {
        nh_msg m = nh_character(c->tx[c->tx_sent++], (uint32_t)UART_BIT);
        if (c->reg[DEV_CONF] & 8)
            m.flags |= NH_STOP2;
        c->sending = true;
        nh_send(p, PORT_UART, &m);
    } else {
        c->sending = false;
    }
}

static unsigned frame_length(uint8_t first) {
    unsigned addressed = (first >> 4 & 7) < 2;
    unsigned data = first & 0x10 ? (first & 7) + 1u : 1;
    return 1 + addressed + 2 + data + 2;
}

static void frame(nh_part *p, chip *c) {
    unsigned n = c->got, kind = c->rx[0] >> 4 & 7, at = kind < 2 ? 2 : 1;
    c->got = 0;
    if (crc(c->rx, n)) {
        c->reg[FAULT_COMM1] |= UART_RC;
        c->reg[DEBUG_UART_RC] |= RC_CRC;
        shows(p, c);
        return;
    }
    c->heard_at = nh_now(p);
    uint8_t mine = c->reg[DIR0_ADDR + (c->reg[CONTROL1] >> 7)];
    if (kind < 2 && (c->rx[1] & 0x3f) != mine)
        return;
    bool stack = c->reg[COMM_CTRL] & 2;
    if ((kind == 2 || kind == 3) && !stack)
        return;
    unsigned reg = (unsigned)(c->rx[at] << 8 | c->rx[at + 1]);
    if (kind & 1 || kind == 6) {
        writes(p, c, reg, &c->rx[at + 2], n - at - 4);
        return;
    }
    unsigned count = (c->rx[at + 2] & 0x7fu) + 1;
    c->tx[0] = (uint8_t)(count - 1);
    c->tx[1] = mine;
    c->tx[2] = (uint8_t)(reg >> 8);
    c->tx[3] = (uint8_t)reg;
    for (unsigned i = 0; i < count; i++)
        c->tx[4 + i] = reads(p, c, reg + i);
    uint16_t check = crc(c->tx, 4 + count);
    c->tx[4 + count] = (uint8_t)check;
    c->tx[5 + count] = (uint8_t)(check >> 8);
    c->tx_length = (uint8_t)(count + 6);
    c->tx_sent = 0;
    /* One bit time of its own is an estimate. */
    c->due[D_ANSWER] = nh_now(p) + (1u + c->reg[TX_HOLD_OFF]) * UART_BIT;
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    chip *c = state;
    (void)port;
    if (!c->alive)
        return;
    int low = 1;
    for (int b = 0; b < 8 && !(m->data[0] >> b & 1); b++)
        low++;
    if (low == 9 && m->bit_ps > UART_BIT * 11 / 10) {
        ping(p, c, (nh_time)low * m->bit_ps);
        appoint(p, c);
        return;
    }
    if (c->mode != ACTIVE)
        return;
    double off = (double)m->bit_ps / (double)UART_BIT;
    bool bad = m->flags & (NH_BAD | NH_BREAK) || off < 0.97 || off > 1.03;
    if (c->deaf || c->sending || c->due[D_ANSWER] != NH_NEVER)
        return;
    if (bad || (!c->got && (!(m->data[0] & 0x80) || (m->data[0] >> 4 & 7) == 7))) {
        c->reg[FAULT_COMM1] |= UART_RC | (bad ? STOP_DET : 0);
        c->reg[DEBUG_UART_RC] |= c->got ? RC_BYTE : RC_IERR;
        c->deaf = true;
        c->got = 0;
        shows(p, c);
        return;
    }
    c->rx[c->got++] = m->data[0];
    if (c->got == frame_length(c->rx[0]))
        frame(p, c);
    appoint(p, c);
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    chip *c = state;
    (void)port, (void)m, (void)good;
    if (c->alive)
        answers(p, c);
}

/* ------------------------------------------------------------- the rest */

static void timeouts(nh_part *p, chip *c) {
    static const uint32_t LONG[8] = {0, 100, 2000, 10000, 60000, 600000, 1800000, 3600000};
    static const uint32_t SLEEPS[8] = {0, 5, 10, 60, 600, 1800, 3600, 7200};
    uint8_t v = c->reg[COMM_TIMEOUT];
    if (c->mode == ACTIVE) {
        nh_time quiet = nh_now(p) - c->heard_at;
        if (v >> 4 & 7 && quiet >= LONG[v >> 4 & 7] * NH_MS)
            c->reg[FAULT_SYS] |= CTS;
        if (v & 7 && quiet >= LONG[v & 7] * NH_MS && c->due[D_MODE] == NH_NEVER) {
            if (!(v & 8))
                c->reg[FAULT_SYS] |= CTL;
            becomes(p, c, v & 8 ? SHUTDOWN : SLEEP, 100 * NH_US);
        }
    }
    uint8_t s = c->reg[PWR_TRANSIT] & 7;
    if (c->mode == SLEEP && s && nh_now(p) - c->slept_at >= SLEEPS[s] * NH_S && c->due[D_MODE] == NH_NEVER)
        becomes(p, c, SHUTDOWN, 20 * NH_MS);
}

static void tick(nh_part *p, chip *c) {
    c->due[D_TICK] = nh_now(p) + TICK;
    if (c->mode != ACTIVE && c->mode != SLEEP)
        return;
    c->ticks++;
    /* Without its supplies the logic begins anew; that takes a millisecond. */
    if (c->mode == ACTIVE && nh_now(p) - c->active_since > 2 * NH_MS &&
        (volts(p, PIN_AVDD) < 4.45 || volts(p, PIN_DVDD) < 1.65)) {
        resets(p, c);
        c->reg[FAULT_PWR3] = 1;
        c->reg[FAULT_COMM1] = 0;
        c->active_since = nh_now(p);
        gpios(p, c);
        shows(p, c);
        return;
    }
    if (volts(p, PIN_CVDD) < 4.45)
        c->reg[FAULT_PWR1] |= CVDD_UV;
    /* It has 10 ms to come up; how long the chip waits is an estimate. */
    if (c->reg[CONTROL2] & 1 && nh_now(p) - c->tsref_since > 10 * NH_MS && volts(p, PIN_TSREF) < 4.2)
        c->reg[FAULT_PWR2] |= TSREF_UV;
    if (c->reg[GPIO_CONF1] & 0x80 && !nh_level(p, PIN_GPIO8))
        c->reg[FAULT_SYS] |= GPIO_IN;
    if (c->ovuv && c->ticks % 8 == 0)
        ovuv_round(p, c);
    if (c->otut && c->ticks % 4 == 0)
        otut_round(p, c);
    double hot = die(p, c), warns = 85 + 10 * (c->reg[PWR_TRANSIT] >> 3 & 3);
    nh_tell(p, NH_TEMPERATURE, hot);
    c->was_hot = hot > (c->was_hot ? warns - 10 : warns);
    if (hot > 137 && c->due[D_MODE] == NH_NEVER) {
        nh_note(p, "the die has %.0f C: it shuts down", hot);
        c->reg[FAULT_SYS] |= TSHUT;
        becomes(p, c, SHUTDOWN, NH_NS);
    }
    balances(p, c, (double)TICK / (double)NH_S);
    timeouts(p, c);
    if (c->ticks % 8 == 0)
        again(c);
    shows(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (!c->alive)
        return;
    nh_time now = nh_now(p);
    if (c->due[D_MODE] <= now)
        mode_changes(p, c);
    if (c->due[D_ANSWER] <= now) {
        c->due[D_ANSWER] = NH_NEVER;
        answers(p, c);
    }
    if (c->due[D_MAIN] <= now)
        main_round(p, c);
    if (c->due[D_AUX] <= now)
        aux_round(p, c);
    if (c->due[D_TICK] <= now)
        tick(p, c);
    appoint(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (!c->alive || pin != PIN_RX)
        return;
    if (!high) {
        c->low_since = volts(p, PIN_CVDD) > 4.45 ? nh_now(p) : 0;
    } else if (c->low_since) {
        ping(p, c, nh_now(p) - c->low_since);
        c->low_since = 0;
        appoint(p, c);
    }
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    c->alive = on;
    if (!on)
        return;
    for (int i = 0; i < DEADLINES; i++)
        c->due[i] = NH_NEVER;
    resets(p, c);
    c->reg[FAULT_SYS] = 0;
    mode_is(p, c, SHUTDOWN);
    c->due[D_TICK] = nh_now(p) + TICK;
    appoint(p, c);
}

const nh_model bq79616 = {
    .name = "bq79616",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .heard = heard,
    .sent = sent,
};
