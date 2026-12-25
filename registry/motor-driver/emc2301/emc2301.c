/* Microchip EMC2301 I2C PWM fan controller and tachometer model (DS20006532A).
 *
 * Models 26/19.53/4.88/2.44 kHz PWM output (open-drain or push-pull, normal or inverted),
 * TACH falling-edge period capture into atomic 13-bit 0x3E/0x3F registers (Eq. 4-3 p. 17:
 * RPM = 3,932,160 * m / COUNT), stall detection, and active-low open-drain ALERT pin. */
#include "nh_model.h"

#include <math.h>

enum {
    REG_CONFIG = 0x20,
    REG_FAN_STATUS = 0x24,
    REG_FAN_STALL = 0x25,
    REG_FAN_SPIN = 0x26,
    REG_DRIVE_FAIL = 0x27,
    REG_FAN_INT_EN = 0x29,
    REG_PWM_POL = 0x2A,
    REG_PWM_OUT_CFG = 0x2B,
    REG_PWM_BASEF123 = 0x2D,
    REG_FAN1_SETTING = 0x30,
    REG_PWM1_DIVIDE = 0x31,
    REG_FAN1_CFG1 = 0x32,
    REG_FAN1_CFG2 = 0x33,
    REG_GAIN1 = 0x35,
    REG_SPIN_UP = 0x36,
    REG_MAX_STEP = 0x37,
    REG_MIN_DRIVE = 0x38,
    REG_VALID_TACH = 0x39,
    REG_TACH1_HI = 0x3E,
    REG_TACH1_LO = 0x3F,
    REG_PRODUCT_ID = 0xFD,
    REG_MFR_ID = 0xFE,
    REG_REVISION = 0xFF,
};

#define STALL_TIMEOUT (35 * NH_MS) /* Missing TACH pulse window for stall detection */

typedef struct {
    bool powered;
    uint8_t regs[256];
    uint8_t ptr;
    bool pointed;
    uint8_t latched_lo;

    /* PWM output waveform generator. */
    bool pwm_high;
    nh_time pwm_next;

    /* TACH falling-edge measurement. */
    bool has_tach_edge;
    nh_time last_tach;
    nh_time stall_deadline;
    uint16_t tach_count;
} emc_state;

static void update_alert(nh_part *p, emc_state *s) {
    bool stall = (s->regs[REG_FAN_STALL] & 0x01u) != 0u;
    if (stall)
        s->regs[REG_FAN_STATUS] |= 0x01u;
    else
        s->regs[REG_FAN_STATUS] &= (uint8_t)~0x01u;
    bool masked = (s->regs[REG_CONFIG] & 0x80u) != 0u;
    bool en = (s->regs[REG_FAN_INT_EN] & 0x01u) != 0u;
    bool active = s->powered && stall && en && !masked;
    nh_drive(p, PIN_ALERT, active ? NH_LOW : NH_Z);
}

static nh_time pwm_period_ns(const emc_state *s) {
    static const double BASE_HZ[4] = {26000.0, 19531.0, 4882.0, 2441.0};
    unsigned base_sel = s->regs[REG_PWM_BASEF123] & 0x03u;
    unsigned div = s->regs[REG_PWM1_DIVIDE];
    if (div == 0u)
        div = 1u;
    double hz = BASE_HZ[base_sel] / (double)div;
    return (nh_time)llround((double)NH_S / hz);
}

static void drive_pwm(nh_part *p, const emc_state *s, bool high) {
    bool inv = (s->regs[REG_PWM_POL] & 0x01u) != 0u;
    bool pp = (s->regs[REG_PWM_OUT_CFG] & 0x01u) != 0u;
    bool level = inv ? !high : high;
    if (level)
        nh_drive(p, PIN_PWM, pp ? NH_HIGH : NH_Z);
    else
        nh_drive(p, PIN_PWM, NH_LOW);
}

static void plan_wake(nh_part *p, const emc_state *s) {
    if (!s->powered)
        return;
    nh_time next = s->pwm_next;
    if (s->stall_deadline < next)
        next = s->stall_deadline;
    nh_wake_at(p, next);
}

static void refresh_pwm(nh_part *p, emc_state *s) {
    uint8_t duty = s->regs[REG_FAN1_SETTING];
    nh_time now = nh_now(p);
    if (duty == 0u) {
        s->pwm_high = false;
        s->pwm_next = NH_NEVER;
        drive_pwm(p, s, false);
    } else if (duty == 255u) {
        s->pwm_high = true;
        s->pwm_next = NH_NEVER;
        drive_pwm(p, s, true);
    } else {
        nh_time period = pwm_period_ns(s);
        nh_time high_t = (period * (nh_time)duty) / 255;
        if (high_t < NH_US)
            high_t = NH_US;
        if (high_t > period - NH_US)
            high_t = period - NH_US;
        if (s->pwm_next == NH_NEVER) {
            s->pwm_high = true;
            drive_pwm(p, s, true);
            s->pwm_next = now + high_t;
        } else if (now >= s->pwm_next) {
            s->pwm_high = !s->pwm_high;
            drive_pwm(p, s, s->pwm_high);
            s->pwm_next = now + (s->pwm_high ? high_t : (period - high_t));
        }
    }
}

static void reset_chip(nh_part *p, emc_state *s) {
    *s = (emc_state){
        .powered = true,
        .pwm_next = NH_NEVER,
        .stall_deadline = nh_now(p) + STALL_TIMEOUT,
        .tach_count = 0x1FFFu,
    };
    s->regs[REG_CONFIG] = 0x40u;
    s->regs[REG_PWM1_DIVIDE] = 0x01u;
    s->regs[REG_FAN1_CFG1] = 0x2Bu;
    s->regs[REG_FAN1_CFG2] = 0x28u;
    s->regs[REG_GAIN1] = 0x2Au;
    s->regs[REG_SPIN_UP] = 0x19u;
    s->regs[REG_MAX_STEP] = 0x10u;
    s->regs[REG_MIN_DRIVE] = 0x66u;
    s->regs[REG_VALID_TACH] = 0xF5u;
    s->regs[REG_TACH1_HI] = 0xFFu;
    s->regs[REG_TACH1_LO] = 0xF8u;
    s->regs[REG_PRODUCT_ID] = 0x37u;
    s->regs[REG_MFR_ID] = 0x5Du;
    s->regs[REG_REVISION] = 0x80u;
    s->latched_lo = 0xF8u;
    nh_load(p, PIN_VDD, 350e-6);
    refresh_pwm(p, s);
    update_alert(p, s);
    plan_wake(p, s);
}

static void power(nh_part *p, void *st, bool on) {
    emc_state *s = st;
    if (!on) {
        s->powered = false;
        nh_drive(p, PIN_PWM, NH_Z);
        nh_drive(p, PIN_ALERT, NH_Z);
        return;
    }
    reset_chip(p, s);
}

static void wake(nh_part *p, void *st) {
    emc_state *s = st;
    if (!s->powered)
        return;
    nh_time now = nh_now(p);
    refresh_pwm(p, s);
    if (now >= s->stall_deadline) {
        s->tach_count = 0x1FFFu;
        s->regs[REG_TACH1_HI] = 0xFFu;
        s->regs[REG_TACH1_LO] = 0xF8u;
        s->has_tach_edge = false;
        s->stall_deadline = NH_NEVER;
        if (s->regs[REG_FAN1_SETTING] > 0u) {
            s->regs[REG_FAN_STALL] |= 0x01u;
            update_alert(p, s);
        }
    }
    plan_wake(p, s);
}

static void edge(nh_part *p, void *st, int pin, bool high) {
    emc_state *s = st;
    if (!s->powered || pin != PIN_TACH || high)
        return;
    /* Falling edge on TACH: standard 2-pole fan emits 2 pulses per revolution. */
    nh_time now = nh_now(p);
    if (s->has_tach_edge && now > s->last_tach) {
        double pulse_s = (double)(now - s->last_tach) / (double)NH_S;
        double rpm = 30.0 / pulse_s; /* 2 pulses/rev -> rev/s = 1/(2*pulse_s) -> RPM = 30/pulse_s */
        unsigned mult = 1u << ((s->regs[REG_FAN1_CFG1] >> 5) & 0x03u);
        double cnt = (3932160.0 * (double)mult) / rpm;
        long c = lround(cnt);
        if (c < 1L)
            c = 1L;
        if (c > 0x1FFFL)
            c = 0x1FFFL;
        s->tach_count = (uint16_t)c;
        s->regs[REG_TACH1_HI] = (uint8_t)(s->tach_count >> 5);
        s->regs[REG_TACH1_LO] = (uint8_t)((s->tach_count & 0x1Fu) << 3);
        if (s->regs[REG_TACH1_HI] < s->regs[REG_VALID_TACH])
            s->regs[REG_FAN_STALL] &= (uint8_t)~0x01u;
        else
            s->regs[REG_FAN_STALL] |= 0x01u;
        update_alert(p, s);
    }
    s->last_tach = now;
    s->has_tach_edge = true;
    s->stall_deadline = now + STALL_TIMEOUT;
    plan_wake(p, s);
}

static bool i2c_start(nh_part *p, void *st, int port, bool read) {
    emc_state *s = st;
    (void)p;
    (void)port;
    if (!s->powered)
        return false;
    if (!read)
        s->pointed = false;
    return true;
}

static bool i2c_write(nh_part *p, void *st, int port, uint8_t byte) {
    emc_state *s = st;
    (void)port;
    if (!s->powered)
        return false;
    if (!s->pointed) {
        s->ptr = byte;
        s->pointed = true;
        return true;
    }
    uint8_t r = s->ptr++;
    if (r == REG_PRODUCT_ID || r == REG_MFR_ID || r == REG_REVISION || r == REG_TACH1_HI || r == REG_TACH1_LO)
        return true;
    s->regs[r] = byte;
    if (r == REG_FAN1_SETTING || r == REG_PWM_POL || r == REG_PWM_OUT_CFG || r == REG_PWM_BASEF123 ||
        r == REG_PWM1_DIVIDE) {
        if (r == REG_FAN1_SETTING && byte > 0u && s->stall_deadline == NH_NEVER)
            s->stall_deadline = nh_now(p) + STALL_TIMEOUT;
        refresh_pwm(p, s);
        plan_wake(p, s);
    }
    if (r == REG_CONFIG || r == REG_FAN_INT_EN)
        update_alert(p, s);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *st, int port) {
    emc_state *s = st;
    (void)port;
    uint8_t r = s->ptr++;
    if (r == REG_TACH1_HI) {
        s->latched_lo = s->regs[REG_TACH1_LO];
        return s->regs[REG_TACH1_HI];
    }
    if (r == REG_TACH1_LO)
        return s->latched_lo;
    if (r == REG_FAN_STALL) {
        uint8_t v = s->regs[REG_FAN_STALL];
        /* Clear-on-read if fan is no longer stalled. */
        if (s->has_tach_edge && s->regs[REG_TACH1_HI] < s->regs[REG_VALID_TACH]) {
            s->regs[REG_FAN_STALL] = 0u;
            update_alert(p, s);
        }
        return v;
    }
    return s->regs[r];
}

const nh_model emc2301_model = {
    .name = "emc2301",
    .state_size = sizeof(emc_state),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
