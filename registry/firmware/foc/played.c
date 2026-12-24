/* played.c - a model of a controller that runs this firmware, for simulations of a power stage and
 * a motor without a chip: joint.c itself, called as hal_motor.h calls it.
 *
 * In every period 0 is the middle of the pulses of the upper transistors, the currents are
 * converted at T/2, and what follows from them counts from the next 0 on. What the part that names it
 * has to have stands in test/packages/rig. */
#include "nh_model.h"
#include <math.h>

#include "foc.c"
#include "joint.c"

#define TURN 6.283185307179586
#define PERIOD (50 * NH_US)
#define DEAD (200 * NH_NS)

typedef struct played {
    joint j;
    joint_drive now, next;
    nh_time start; /* of this period */
    bool sampled, ordered, told;
    int waited; /* periods with the gate driver on */
} played;

static const int UPPER[3] = {PIN_UH, PIN_VH, PIN_WH};
static const int LOWER[3] = {PIN_UL, PIN_VL, PIN_WL};
static const int AMPS[3] = {PIN_SOU, PIN_SOV, PIN_SOW};

static joint_config configuration(nh_part *p) {
    return (joint_config){
        .hertz = 20000,
        .delay = 0.5f,
        .duty_max = 0.95f,
        .amps_max = 20,
        .amps_trip = 32,
        .volts_min = 10,
        .volts_soft = 27,
        .volts_max = 32,
        .board_warm = 85,
        .board_hot = 105,
        .poles = (uint16_t)nh_param(p, PARAM_POLES),
        .kt = (float)nh_param(p, PARAM_KT),
        .motor_warm = 90,
        .motor_hot = 110,
        .winding_k_w = 0.5f,
        .winding_s = 20,
        .copper_ohms = (float)nh_param(p, PARAM_OHMS),
        .encoder_hertz = 300,
        .ratio = 1,
        .torque_max = 1,
        .speed_max = 600,
        .low = -10000 + 1,
        .high = 10000 - 1,
        .silent = JOINT_COAST,
        .failed = JOINT_COAST,
        .hold_kp = 1,
        .calibration_amps = 6,
    };
}

static uint32_t electrical_zero(nh_part *p) {
    return (uint32_t)(int64_t)llround(-nh_param(p, PARAM_ZERO) / 360 * nh_param(p, PARAM_POLES) * 4294967296.0);
}

/* 12 bits against VREF, as a share of it. */
static double converted(nh_part *p, int pin) {
    double share = nh_volts(p, pin) / nh_volts(p, PIN_VREF);
    return floor(fmin(fmax(share, 0), 1) * 4095 + 0.5) / 4095;
}

static void order(nh_part *p, played *s) {
    joint_command c = {.kind = JOINT_COMMAND_OFF};
    if (nh_stimulus(p, STIM_RUN) > 0)
        c = (joint_command){.kind = JOINT_COMMAND_AMPS,
                            .amps = {(float)nh_stimulus(p, STIM_ALONG), (float)nh_stimulus(p, STIM_AMPS)}};
    if (nh_stimulus(p, STIM_CALIBRATE) > 0 && !s->told && s->j.state == JOINT_OFF && s->j.settled >= SETTLE)
        s->told = joint_calibrate(&s->j);
    if (s->j.state != JOINT_CALIBRATING && joint_order(&s->j, &c))
        s->ordered = true;
}

static void sample(nh_part *p, played *s) {
    double full = nh_volts(p, PIN_VREF) / (nh_param(p, PARAM_GAIN) * nh_param(p, PARAM_SHUNT));
    s->waited += s->waited < 1000;
    joint_sense in = {.asleep = s->waited < 40, .tripped = !nh_level(p, PIN_FAULT)};
    in.bus = (float)(nh_volts(p, PIN_BUS));
    for (int k = 0; k < 3; k++)
        in.amps[k] = (float)((converted(p, AMPS[k]) - 0.5) * full);
    double turn = nh_angle(p, PIN_SHAFT) / TURN + nh_param(p, PARAM_ZERO) / 360;
    in.encoder = (uint32_t)((turn - floor(turn)) * 16384) << 18;
    in.encoder_ok = true;
    order(p, s);
    joint_state before = s->j.state;
    joint_step(&s->j, &in, &s->next);
    if (s->j.state == JOINT_FAULT && before != JOINT_FAULT)
        nh_note(p, "fault %d of joint.h", s->j.fault);
    if (before == JOINT_CALIBRATING && s->j.state == JOINT_OFF)
        nh_note(p, "calibrated: %.4f ohm, %.2f uH, %.0f ns, %d pairs of poles", (double)s->j.motor.ohms,
                (double)s->j.motor.henries * 1e6, (double)s->j.motor.dead_s * 1e9, s->j.motor.poles);
    if (!s->next.on)
        s->now = s->next;
    nh_tune(p, ELEM_Q_VOLTS, (double)s->j.amps.q / 10);
    nh_tune(p, ELEM_D_VOLTS, (double)s->j.amps.d / 10);
    nh_tune(p, ELEM_R_VOLTS, (double)s->j.motor.ohms * 10);
    nh_tune(p, ELEM_L_VOLTS, (double)s->j.motor.henries * 1e5);
    nh_tune(p, ELEM_STATE_VOLTS, s->j.state == JOINT_FAULT ? s->j.fault : 0);
    /* What the calibration has found beside the truth. */
    int32_t off = (int32_t)(s->j.motor.offset - electrical_zero(p));
    nh_tune(p, ELEM_OFF_VOLTS, off / 4294967296.0 * 36);
}

/* What the six inputs are at this moment of the period; returns when the next one changes. */
static nh_time gates(nh_part *p, const played *s, nh_time at) {
    nh_time next = PERIOD;
    for (int k = 0; k < 3; k++) {
        nh_time half = (nh_time)((double)s->now.duty[k] * (double)PERIOD / 2);
        nh_time edges[4] = {half, half + DEAD, PERIOD - half, PERIOD - half + DEAD};
        bool never = half < DEAD;
        bool upper = s->now.on && !never && (at < edges[0] || at >= edges[3]);
        bool lower = s->now.on && (never || (at >= edges[1] && at < edges[2]));
        nh_drive(p, UPPER[k], upper ? NH_HIGH : NH_LOW);
        nh_drive(p, LOWER[k], lower ? NH_HIGH : NH_LOW);
        for (int i = 0; i < 4 && !never; i++)
            if (edges[i] > at && edges[i] < next)
                next = edges[i];
    }
    return next;
}

static void wake(nh_part *p, void *state) {
    played *s = state;
    nh_time at = nh_now(p) - s->start;
    if (at >= PERIOD) {
        s->start += PERIOD;
        at -= PERIOD;
        s->sampled = false;
        s->now = s->next;
    }
    if (!s->sampled && at >= PERIOD / 2) {
        s->sampled = true;
        sample(p, s);
    }
    nh_time next = gates(p, s, at);
    if (!s->sampled && next > PERIOD / 2)
        next = PERIOD / 2;
    nh_wake_at(p, s->start + next);
}

static void power(nh_part *p, void *state, bool on) {
    played *s = state;
    if (!on)
        return;
    joint_config c = configuration(p);
    joint_calibration known = {
        .ohms = (float)nh_param(p, PARAM_OHMS),
        .henries = (float)nh_param(p, PARAM_HENRIES),
        .dead_s = (float)nh_param(p, PARAM_DEAD),
        .poles = (uint16_t)nh_param(p, PARAM_POLES),
        .offset = electrical_zero(p),
        .direction = 1,
        .valid = true,
    };
    if (!joint_sane(&c))
        nh_fault(p, "these numbers make no sense");
    joint_init(&s->j, &c, &known);
    s->start = nh_now(p);
    nh_drive(p, PIN_ENABLE, NH_HIGH);
    nh_wake_at(p, nh_now(p) + 1);
}

const nh_model foc_played = {.name = "foc", .state_size = sizeof(played), .power = power, .wake = wake};
