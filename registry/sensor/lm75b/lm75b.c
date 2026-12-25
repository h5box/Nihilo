/* NXP LM75B I2C 11-bit temperature sensor & OS thermal watchdog model (Rev. 6.1).
 *
 * Models Temp (0x00, 11-bit 0.125 C/LSB), Conf (0x01: OS_F_QUE, OS_POL, OS_COMP_INT, SHUTDOWN),
 * Thyst (0x02, POR 75.0 C), Tos (0x03, POR 80.0 C), 10 ms initial conversion + 100 ms periodic
 * conversion, and open-drain OS comparator/interrupt output. */
#include "nh_model.h"

#include <math.h>

enum {
    REG_TEMP = 0x00,
    REG_CONF = 0x01,
    REG_THYST = 0x02,
    REG_TOS = 0x03,
};

#define FIRST_CONV (10 * NH_MS)   /* Table 18 p. 20: tconv(T) = 10 ms typ */
#define CONV_PERIOD (100 * NH_MS) /* Table 18 p. 20: Tconv = 100 ms typ */

typedef struct {
    bool powered;
    uint8_t ptr;
    uint8_t conf;
    int16_t temp_raw;  /* 11-bit signed left-aligned in D[15:5] */
    int16_t thyst_raw; /* 9-bit signed left-aligned in D[15:7] */
    int16_t tos_raw;   /* 9-bit signed left-aligned in D[15:7] */
    bool os_active;
    uint8_t fault_cnt;

    uint8_t wr_idx;
    uint8_t wr_hi;
    uint8_t rd_idx;
    uint16_t rd_word;

    nh_time next_conv;
} lm75_state;

static uint8_t fault_queue_len(uint8_t conf) {
    static const uint8_t Q[4] = {1u, 2u, 4u, 6u};
    return Q[(conf >> 3) & 0x03u];
}

static void drive_os(nh_part *p, const lm75_state *s) {
    bool pol_hi = (s->conf & 0x04u) != 0u;
    /* Open-drain output: pulls LOW when active (if OS_POL=0) or inactive (if OS_POL=1). */
    bool pull_low = s->powered && (pol_hi ? !s->os_active : s->os_active);
    nh_drive(p, PIN_OS, pull_low ? NH_LOW : NH_Z);
}

static void update_load(nh_part *p, const lm75_state *s) {
    if (!s->powered)
        return;
    bool sd = (s->conf & 0x01u) != 0u;
    nh_load(p, PIN_VCC, sd ? 0.2e-6 : 100e-6);
}

static void convert_now(nh_part *p, lm75_state *s) {
    double tc = nh_stimulus(p, STIM_TEMPERATURE);
    long counts = lround(tc * 8.0); /* 0.125 C/LSB */
    if (counts < -1024L)
        counts = -1024L;
    if (counts > 1023L)
        counts = 1023L;
    s->temp_raw = (int16_t)(counts << 5);

    double tos = (double)(s->tos_raw >> 7) * 0.5;
    double thyst = (double)(s->thyst_raw >> 7) * 0.5;
    bool int_mode = (s->conf & 0x02u) != 0u;
    uint8_t fq = fault_queue_len(s->conf);

    if (tc > tos) {
        if (s->fault_cnt < fq)
            s->fault_cnt++;
        if (s->fault_cnt >= fq)
            s->os_active = true;
    } else if (tc < thyst) {
        s->fault_cnt = 0u;
        if (!int_mode)
            s->os_active = false;
    } else if (!int_mode) {
        s->fault_cnt = 0u;
    }
    drive_os(p, s);
}

static void power(nh_part *p, void *st, bool on) {
    lm75_state *s = st;
    if (!on) {
        s->powered = false;
        nh_drive(p, PIN_OS, NH_Z);
        return;
    }
    *s = (lm75_state){
        .powered = true,
        .ptr = REG_TEMP,
        .conf = 0x00u,
        .temp_raw = 0,
        .thyst_raw = 0x4B00, /* 75.0 C POR default */
        .tos_raw = 0x5000,   /* 80.0 C POR default */
        .next_conv = nh_now(p) + FIRST_CONV,
    };
    update_load(p, s);
    drive_os(p, s);
    nh_wake_at(p, s->next_conv);
}

static void wake(nh_part *p, void *st) {
    lm75_state *s = st;
    if (!s->powered || s->next_conv == NH_NEVER)
        return;
    nh_time now = nh_now(p);
    if (now >= s->next_conv) {
        if ((s->conf & 0x01u) == 0u) {
            convert_now(p, s);
            s->next_conv = now + CONV_PERIOD;
        } else {
            s->next_conv = NH_NEVER;
        }
        nh_wake_at(p, s->next_conv);
    }
}

static bool i2c_start(nh_part *p, void *st, int port, bool read) {
    lm75_state *s = st;
    (void)p;
    (void)port;
    if (!s->powered)
        return false;
    if (!read) {
        s->wr_idx = 0u;
    } else {
        s->rd_idx = 0u;
        switch (s->ptr & 0x03u) {
        case REG_TEMP:
            s->rd_word = (uint16_t)s->temp_raw;
            break;
        case REG_CONF:
            s->rd_word = (uint16_t)s->conf << 8;
            break;
        case REG_THYST:
            s->rd_word = (uint16_t)s->thyst_raw;
            break;
        case REG_TOS:
            s->rd_word = (uint16_t)s->tos_raw;
            break;
        }
        /* In OS interrupt mode, any read clears the OS output (Sec. 7.4.2 p. 8). */
        if ((s->conf & 0x02u) != 0u && s->os_active) {
            s->os_active = false;
            drive_os(p, s);
        }
    }
    return true;
}

static bool i2c_write(nh_part *p, void *st, int port, uint8_t byte) {
    lm75_state *s = st;
    (void)port;
    if (!s->powered)
        return false;
    if (s->wr_idx == 0u) {
        s->ptr = byte & 0x03u;
        s->wr_idx = 1u;
    } else if (s->ptr == REG_CONF && s->wr_idx == 1u) {
        bool was_sd = (s->conf & 0x01u) != 0u;
        s->conf = byte & 0x1Fu;
        bool now_sd = (s->conf & 0x01u) != 0u;
        if (now_sd) {
            s->next_conv = NH_NEVER;
        } else if (was_sd) {
            s->next_conv = nh_now(p) + FIRST_CONV;
        }
        update_load(p, s);
        drive_os(p, s);
        nh_wake_at(p, s->next_conv);
        s->wr_idx = 2u;
    } else if ((s->ptr == REG_THYST || s->ptr == REG_TOS) && s->wr_idx == 1u) {
        s->wr_hi = byte;
        s->wr_idx = 2u;
    } else if ((s->ptr == REG_THYST || s->ptr == REG_TOS) && s->wr_idx == 2u) {
        int16_t val = (int16_t)(((uint16_t)s->wr_hi << 8) | (byte & 0x80u));
        if (s->ptr == REG_THYST)
            s->thyst_raw = val;
        else
            s->tos_raw = val;
        s->wr_idx = 3u;
    }
    return true;
}

static uint8_t i2c_read(nh_part *p, void *st, int port) {
    lm75_state *s = st;
    (void)p;
    (void)port;
    if (!s->powered)
        return 0xFFu;
    if (s->rd_idx == 0u) {
        s->rd_idx = 1u;
        return (uint8_t)(s->rd_word >> 8);
    }
    s->rd_idx = 2u;
    return (uint8_t)(s->rd_word & 0xFFu);
}

const nh_model lm75b_model = {
    .name = "lm75b_model",
    .state_size = sizeof(lm75_state),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
