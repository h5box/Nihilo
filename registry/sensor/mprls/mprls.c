/* Honeywell MPRLS0025PA00001A behavioral model after 32332628-L-EN (Issue L, March 2025).
 *
 * Models:
 *   - 1 ms power-on/reset startup window (Sec. 3.0 p. 12) and active-low RES pin
 *   - I2C 0x18 output measurement command [0xAA, 0x00, 0x00] (Tables 16-17 pp. 15-16)
 *   - 4.157 ms typical active conversion (Table 7 p. 6), EOC pin, Busy status bit 5
 *   - 24-bit Transfer Function A (10%..90% of 2^24 over 0..25 psi absolute, Sec. 8.0 p. 21)
 *   - Math saturation flag (bit 0) outside 0..25 psi and overpressure fault above 60 psi (Table 12 p. 11).
 */
#include "nh_model.h"
#include <math.h>

#define STARTUP_TIME (1 * NH_MS) /* Sec. 3.0 p. 12: first command after 1 ms */
#define CONV_TIME (4157 * NH_US) /* Table 7 p. 6: typical active time at 3.3 V */
#define STANDBY_AMPS 34e-9       /* Table 6 p. 5: 33.8 nA typical I2C standby */
#define ACTIVE_AMPS 1.13e-3      /* Table 7 p. 6: 3.729 mW / 3.3 V typical active */
#define PA_PER_PSI 6894.757293168361
#define OUT_MIN 1677722.0  /* 10% of 2^24 (Sec. 8.0 p. 21) */
#define OUT_MAX 15099494.0 /* 90% of 2^24 (Sec. 8.0 p. 21) */
#define P_MAX_PSI 25.0
#define OVERPRESSURE_PSI 60.0 /* Table 12 p. 11: 60 psi overpressure limit */

typedef struct {
    bool powered;
    bool in_reset;
    bool busy;
    bool math_sat;
    bool overpressure_faulted;
    uint32_t data24;
    uint8_t cmd_buf[3];
    uint8_t cmd_len;
    uint8_t read_pos;
    nh_time ready_at;
    nh_time done_at;
} mprls_state;

static void update_load_and_eoc(nh_part *p, const mprls_state *s) {
    if (!s->powered || s->in_reset) {
        nh_load(p, PIN_VDD, STANDBY_AMPS);
        nh_drive(p, PIN_EOC, NH_LOW);
        return;
    }
    nh_load(p, PIN_VDD, s->busy ? ACTIVE_AMPS : STANDBY_AMPS);
    nh_drive(p, PIN_EOC, s->busy ? NH_LOW : NH_HIGH);
}

static void reset_chip(nh_part *p, mprls_state *s) {
    s->busy = false;
    s->math_sat = false;
    s->data24 = 0;
    s->cmd_len = 0;
    s->read_pos = 0;
    s->done_at = NH_NEVER;
    s->ready_at = nh_now(p) + STARTUP_TIME;
    update_load_and_eoc(p, s);
    nh_wake_at(p, s->ready_at);
}

static void sample_pressure(nh_part *p, mprls_state *s) {
    double pa = nh_stimulus(p, STIM_PRESSURE);
    double psi = pa / PA_PER_PSI;
    if (psi > OVERPRESSURE_PSI && !s->overpressure_faulted) {
        s->overpressure_faulted = true;
        nh_fault(p, "pressure %.1f psi (%.0f Pa) exceeds 60 psi overpressure limit (Table 12 p. 11)", psi, pa);
    }
    double counts = OUT_MIN + (psi / P_MAX_PSI) * (OUT_MAX - OUT_MIN);
    s->math_sat = (psi < 0.0 || psi > P_MAX_PSI);
    if (counts < 0.0)
        counts = 0.0;
    if (counts > 16777215.0)
        counts = 16777215.0;
    s->data24 = (uint32_t)llround(counts);
}

static void check_overpressure(nh_part *p, mprls_state *s, double value) {
    double psi = value / PA_PER_PSI;
    if (psi > OVERPRESSURE_PSI && !s->overpressure_faulted) {
        s->overpressure_faulted = true;
        nh_fault(p, "pressure %.1f psi (%.0f Pa) exceeds 60 psi overpressure limit (Table 12 p. 11)", psi, value);
    }
}

static void power(nh_part *p, void *state, bool on) {
    mprls_state *s = state;
    *s = (mprls_state){.powered = on, .ready_at = NH_NEVER, .done_at = NH_NEVER};
    if (!on) {
        nh_drive(p, PIN_EOC, NH_Z);
        return;
    }
    s->in_reset = !nh_level(p, PIN_RES);
    if (!s->in_reset)
        reset_chip(p, s);
    else
        update_load_and_eoc(p, s);
    check_overpressure(p, s, nh_stimulus(p, STIM_PRESSURE));
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    mprls_state *s = state;
    if (!s->powered || pin != PIN_RES)
        return;
    if (!high) {
        s->in_reset = true;
        s->busy = false;
        s->done_at = NH_NEVER;
        update_load_and_eoc(p, s);
        nh_wake_at(p, NH_NEVER);
    } else if (s->in_reset) {
        s->in_reset = false;
        reset_chip(p, s);
    }
}

static void wake(nh_part *p, void *state) {
    mprls_state *s = state;
    nh_time now = nh_now(p);
    if (!s->powered || s->in_reset)
        return;
    if (s->ready_at <= now)
        s->ready_at = NH_NEVER;
    if (s->busy && s->done_at <= now) {
        s->busy = false;
        s->done_at = NH_NEVER;
        sample_pressure(p, s);
        update_load_and_eoc(p, s);
    }
    nh_time next = s->ready_at < s->done_at ? s->ready_at : s->done_at;
    nh_wake_at(p, next);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    mprls_state *s = state;
    if (index == STIM_PRESSURE && s->powered)
        check_overpressure(p, s, value);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    mprls_state *s = state;
    (void)port;
    if (!s->powered)
        return false;
    if (!nh_level(p, PIN_RES))
        return false;
    if (s->in_reset) {
        s->in_reset = false;
        s->ready_at = NH_NEVER;
        update_load_and_eoc(p, s);
    }
    if (s->ready_at != NH_NEVER && nh_now(p) < s->ready_at)
        return false;
    if (read)
        s->read_pos = 0;
    else
        s->cmd_len = 0;
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    mprls_state *s = state;
    (void)p;
    (void)port;
    if (!s->powered || s->in_reset)
        return false;
    if (s->cmd_len < 3)
        s->cmd_buf[s->cmd_len++] = byte;
    return true;
}

static void i2c_stop(nh_part *p, void *state, int port) {
    mprls_state *s = state;
    (void)port;
    if (!s->powered || s->in_reset || s->cmd_len == 0)
        return;
    if (s->cmd_len == 3 && s->cmd_buf[0] == 0xAAu && s->cmd_buf[1] == 0x00u && s->cmd_buf[2] == 0x00u) {
        s->busy = true;
        s->done_at = nh_now(p) + CONV_TIME;
        update_load_and_eoc(p, s);
        nh_wake_at(p, s->done_at);
    } else {
        nh_fault(p, "MPRLS received unsupported command (len=%u, b0=0x%02x); expected [0xAA, 0x00, 0x00]",
                 (unsigned)s->cmd_len, (unsigned)s->cmd_buf[0]);
    }
    s->cmd_len = 0;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    mprls_state *s = state;
    (void)p;
    (void)port;
    uint8_t out = 0;
    switch (s->read_pos) {
    case 0:
        out = (uint8_t)(0x40u | (s->busy ? 0x20u : 0u) | (s->math_sat ? 0x01u : 0u));
        break;
    case 1:
        out = (uint8_t)((s->data24 >> 16) & 0xFFu);
        break;
    case 2:
        out = (uint8_t)((s->data24 >> 8) & 0xFFu);
        break;
    case 3:
        out = (uint8_t)(s->data24 & 0xFFu);
        break;
    default:
        out = 0xFFu;
        break;
    }
    if (s->read_pos < 4)
        s->read_pos++;
    return out;
}

const nh_model mprls_model = {
    .name = "mprls",
    .state_size = sizeof(mprls_state),
    .power = power,
    .edge = edge,
    .wake = wake,
    .stimulus = stimulus,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
