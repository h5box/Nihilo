#include "joint.h"

/* All of it runs in every period. Behind a flash with wait states the core would spend half of the period waiting:
 * these functions stand in RAM where the linker script knows `.ramcode`. */
#if defined(__clang__) && defined(__arm__)
#pragma clang section text = ".ramcode"
#endif

#define COPPER 0.00393f /* 1/K, of the resistance of copper at 20 C */

/* For so many periods the angle may be missing or wrong. The rotor goes on as before. */
#define BLIND 10
/* rad of the rotor: no motor gets so far away from where the filter expects it. */
#define JUMP 0.15f
/* Periods for the zero of the amplifiers: so many for a calibration, and the first of them are enough to start, 6 ms at
 * 20 kHz. An arm whose brake has let go falls meanwhile. */
#define SETTLE 1024
#define SETTLED 128
#define ASTRAY_S 0.01f
#define LEAK 20

/* ------------------------------------------------------------------ faults */

static void fail(joint *j, joint_fault why) {
    if (j->state == JOINT_FAULT) {
        return;
    }
    j->state = JOINT_FAULT;
    j->fault = why;
    j->command.kind = JOINT_COMMAND_OFF;
    j->hold_at = j->position;
}

/* Of the bridge itself: also in a joint that still brakes or holds after another fault. */
static void give_up(joint *j, joint_fault why) {
    fail(j, why);
    j->fault = why;
    j->cut = true;
}

static joint_reaction reaction(const joint *j) {
    joint_reaction wanted =
        j->fault == JOINT_SILENCE || j->fault == JOINT_STOPPED ? j->config.silent : j->config.failed;
    switch (j->fault) {
    /* What the supply cannot take or give, and what the heat does not allow, drive() leaves out by
     * itself; it turns the energy of the motion into heat, which a short of a fast motor does not:
     * brake(). */
    case JOINT_SILENCE:
    case JOINT_STOPPED:
    case JOINT_NO_THERMOMETER:
    case JOINT_OVERVOLTAGE:
    case JOINT_UNDERVOLTAGE:
    case JOINT_TOO_HOT:
    case JOINT_OUTPUT:
        return wanted;
    /* Without an angle only the short remains. */
    case JOINT_ENCODER:
    case JOINT_ANGLE:
        return wanted == JOINT_COAST ? JOINT_COAST : JOINT_BRAKE;
    /* The bridge or what it is connected to is broken. */
    default:
        return JOINT_COAST;
    }
}

/* ----------------------------------------------------------------- encoder */

/* A reading, counted in the direction of the field and without the error that a magnet beside
 * the axis makes. */
static uint32_t straight(const joint *j, uint32_t reading) {
    const joint_calibration *m = &j->motor;
    uint32_t turn = m->direction < 0 ? 0u - reading : reading;
    if (!m->valid) {
        return turn;
    }
    /* The values belong to the middles of the bins. */
    uint32_t at = reading - (0x80000000u / JOINT_BINS);
    uint32_t bin = at / (0x80000000u / JOINT_BINS * 2);
    int32_t part = (int32_t)(at % (0x80000000u / JOINT_BINS * 2) >> 10); /* 0..65535 */
    int32_t from = m->bent[bin], to = m->bent[(bin + 1) % JOINT_BINS];
    return turn + (uint32_t)from * 65536u + (uint32_t)(to - from) * (uint32_t)part;
}

static void follow(joint *j, const joint_sense *in) {
    if (in->encoder_ok) {
        j->reading = in->encoder;
    }
    if (!j->seen) {
        if (in->encoder_ok) {
            foc_tracker_init(&j->rotor, j->config.encoder_hertz, j->period, straight(j, in->encoder));
            j->seen = j->fresh = true;
            j->blind = 0;
        }
        return;
    }
    foc_tracker_move(&j->rotor);
    uint32_t reading = straight(j, in->encoder);
    float error = foc_tracker_error(&j->rotor, reading);
    if (in->encoder_ok && foc_abs(error) < JUMP) {
        if (j->fresh) {
            /* Two readings say how fast somebody turns it already. Taken for rest it would run away from the tracker,
             * again and again. */
            j->fresh = false;
            j->rotor.speed = error / ((float)(j->blind + 1) * j->period);
            j->rotor.at += (int32_t)(reading - (uint32_t)j->rotor.at);
        } else {
            foc_tracker_correct(&j->rotor, reading);
        }
        j->blind = 0;
    } else if (++j->blind > BLIND) {
        /* Whole turns may have passed meanwhile. */
        j->seen = false;
        j->referenced = false;
        j->rotor.speed = 0;
    }
}

/* rad, at the joint. */
static float place(const joint *j) {
    return foc_turns(j->rotor.at - j->home) * FOC_TAU * j->joint_per_motor;
}

/* ------------------------------------------------------------------ limits */

/* From 1 at `warm` to 0 at `hot`. */
static float share(float celsius, float warm, float hot) {
    return foc_clamp((hot - celsius) / (hot - warm), 0.0f, 1.0f);
}

/* Ten times a second, because a step of a period would be lost in the rounding. */
static void heat(joint *j, const float amps[3]) {
    for (int i = 0; i < 3; i++) {
        j->squares[i] += amps[i] * amps[i];
    }
    if (++j->squared < (uint32_t)(0.1f * j->config.hertz)) {
        return;
    }
    const joint_config *c = &j->config;
    float seconds = (float)j->squared * j->period;
    float watts = 0, hottest = 0;
    float below = c->housing_k_w > 0 ? j->board_c + j->housing : j->motor_c;
    for (int i = 0; i < 3; i++) {
        float ohms = c->copper_ohms * (1.0f + COPPER * (below + j->warm[i] - 25.0f));
        float w = j->squares[i] / (float)j->squared * ohms;
        /* A phase alone has a third of the way out. */
        j->warm[i] += (w * 3.0f * c->winding_k_w - j->warm[i]) * (1.0f - foc_decay(-seconds / c->winding_s));
        hottest = j->warm[i] > hottest ? j->warm[i] : hottest;
        watts += w;
        j->squares[i] = 0;
    }
    j->squared = 0;
    if (c->housing_k_w > 0) {
        j->housing += (watts * c->housing_k_w - j->housing) * (1.0f - foc_decay(-seconds / c->housing_s));
    }
    j->winding_c = below + hottest;
    float winding = share(j->winding_c, c->motor_warm, c->motor_hot);
    float board = share(j->board_c, c->board_warm, c->board_hot);
    j->amps_allowed = c->amps_max * (winding < board ? winding : board);
    if (j->state == JOINT_RUNNING && j->amps_allowed <= 0) {
        fail(j, JOINT_TOO_HOT);
    }
}

static bool believable(float celsius) {
    return celsius > -40.0f && celsius < 200.0f;
}

void joint_temperatures(joint *j, float board, float motor) {
    /* Also when it is not a number. */
    bool wrong = !believable(board) || (j->config.housing_k_w <= 0 && !believable(motor));
    if (wrong) {
        if (j->state == JOINT_RUNNING) {
            fail(j, JOINT_NO_THERMOMETER);
        }
        return;
    }
    j->board_c = board;
    j->motor_c = motor;
    if (j->state == JOINT_RUNNING && (board >= j->config.board_hot || motor >= j->config.motor_hot)) {
        fail(j, JOINT_TOO_HOT);
    }
}

/* What the supply can still give and take. Above `volts_soft` braking fades, and a current
 * along the magnets, which makes no torque, turns what comes back into heat. */
static foc_dq supply(const joint *j, float q) {
    const joint_config *c = &j->config;
    foc_dq want = {0, q};
    float full = foc_clamp((j->bus - c->volts_soft) / (c->volts_max - 1.0f - c->volts_soft), 0.0f, 1.0f);
    if (q * j->rotor.speed < 0) {
        want.q *= 1.0f - full;
    }
    if (full > 0) {
        want.d = -full * foc_sqrt(j->amps_allowed * j->amps_allowed - want.q * want.q);
    }
    /* A supply that gives way is relieved within the last volt. */
    if (q * j->rotor.speed > 0) {
        want.q *= foc_clamp(j->bus - c->volts_min, 0.0f, 1.0f);
    }
    return want;
}

/* A torque at the joint to a current across the magnets. */
static float amps_for(const joint *j, float torque) {
    const joint_config *c = &j->config;
    torque = foc_clamp(torque, -c->torque_max, c->torque_max);
    /* Fades over the last tenth below the highest speed. */
    if (torque * j->speed > 0) {
        torque *= foc_clamp((c->speed_max - foc_abs(j->speed)) * 10.0f / c->speed_max, 0.0f, 1.0f);
    }
    if (j->referenced && ((j->position > c->high && torque > 0) || (j->position < c->low && torque < 0))) {
        torque = 0;
    }
    return foc_clamp(torque * j->joint_per_motor / c->kt, -j->amps_allowed, j->amps_allowed);
}

/* ----------------------------------------------------------------- outputs */

static uint32_t electrical(const joint *j, float ahead_s) {
    uint32_t turn = (uint32_t)j->rotor.at * j->motor.poles + j->motor.offset;
    return turn + foc_turn(j->rotor.speed * (float)j->motor.poles * ahead_s);
}

/* Voltages at an angle to duties. During the dead time the current picks the diode, so each leg
 * loses a little in the direction of its current: `amps` says which one that will be. */
static void apply(const joint *j, foc_dq volts, foc_dq amps, foc_angle at, joint_drive *out) {
    foc_modulate(foc_unpark(volts, at), j->bus, out->duty);
    float phase[3];
    foc_unclarke(foc_unpark(amps, at), phase);
    float lost = j->motor.dead_s * j->config.hertz, soft = 0.01f * j->config.amps_max;
    for (int i = 0; i < 3; i++) {
        out->duty[i] += lost * foc_clamp(phase[i] / soft, -1.0f, 1.0f);
        out->duty[i] = foc_clamp(out->duty[i], 0.0f, j->config.duty_max);
    }
    out->on = true;
}

static float volts_possible(const joint *j) {
    return j->bus * 0.577350269f * (2.0f * j->config.duty_max - 1.0f);
}

/* One round of the current loop. `at` is the angle now, `later` the one around which the voltage
 * will be applied, `turning` the way of the field in a period. */
static void regulate(joint *j, foc_dq want, foc_dq ahead, uint32_t at, uint32_t later, uint32_t turning, foc_ab amps,
                     joint_drive *out) {
    j->amps = foc_park(amps, foc_sincos(at));
    foc_dq error = {want.d - j->amps.d, want.q - j->amps.q};
    foc_dq volts = foc_limit(foc_loop_wants(&j->loop, &j->tuning, error, ahead), volts_possible(j));
    foc_loop_got(&j->loop, &j->tuning, volts, ahead, foc_sincos(turning));
    j->volts = volts;
    apply(j, volts, want, foc_sincos(later), out);
}

/* The magnets induce speed times flux on the q axis. If what is left of the voltage after
 * resistance and inductance lies elsewhere, the encoder does not show where the rotor is: it
 * slips on its shaft, or was calibrated with another motor. */
static bool astray(joint *j) {
    float w = j->rotor.speed * (float)j->motor.poles;
    float induced = w * j->flux;
    foc_dq stray = {
        j->stood.d - j->motor.ohms * j->amps.d + w * j->motor.henries * j->amps.q,
        j->stood.q - j->motor.ohms * j->amps.q - w * j->motor.henries * j->amps.d - induced,
    };
    float part = j->period / 0.002f;
    j->stray.d += part * (stray.d - j->stray.d);
    j->stray.q += part * (stray.q - j->stray.q);
    float amps = foc_sqrt(j->amps.d * j->amps.d + j->amps.q * j->amps.q);
    float most = 1.0f + 0.5f * j->motor.ohms * amps;
    most = foc_abs(induced) > 2.0f * most ? 0.5f * foc_abs(induced) : most;
    bool wrong = j->stray.d * j->stray.d + j->stray.q * j->stray.q > most * most;
    j->astray = wrong ? (uint16_t)(j->astray + 1) : 0;
    return (float)j->astray * j->period > ASTRAY_S;
}

static void drive(joint *j, float q, foc_dq fixed, foc_ab amps, joint_drive *out) {
    foc_dq want = supply(j, q);
    want.d += fixed.d;
    want = foc_limit(want, j->amps_allowed);
    float w = j->rotor.speed * (float)j->motor.poles;
    foc_dq ahead = {0, w * j->flux};
    float age = j->config.encoder_age_s;
    regulate(j, want, ahead, electrical(j, age), electrical(j, age + (j->config.delay + 0.5f) * j->period),
             foc_turn(w * j->period), amps, out);
}

/* All low sides on. A fast motor makes more current than the transistors bear, and each time the
 * bridge lets go of it, it runs into the supply: a boost converter. So once that has happened, the
 * short waits until the supply has room; a motor that turns freely gives nothing back. */
static void brake(joint *j, const float amps[3], joint_drive *out) {
    out->on = true;
    for (int i = 0; i < 3; i++) {
        out->duty[i] = 0;
        if (foc_abs(amps[i]) > j->config.amps_max) {
            out->on = false;
            j->pumps = true;
        }
    }
    if (j->pumps && j->bus > j->config.volts_soft) {
        out->on = false;
    }
}

static void restart(joint *j, const joint_config *config, const joint_calibration *motor);

/* ------------------------------------------------------------- calibration */

enum { ZERO, RAMP_1, MEAN_1, RAMP_2, MEAN_2, RIPPLE, ALIGN, COUNT_POLES, FORWARD, OVER, BACK, BACKWARD };

static void stage(joint *j, uint8_t next) {
    j->stage = next;
    j->count = 0;
    for (int i = 0; i < 4; i++) {
        j->sum[i] = 0;
    }
}

static uint32_t periods(const joint *j, float seconds) {
    return (uint32_t)(seconds * j->config.hertz);
}

static void turn_field(joint *j, float rate) {
    /* Gently, or the rotor swings around the field. */
    float step = 8.0f * j->period / 0.2f * j->period;
    j->turning = foc_clamp(rate * j->period, j->turning - step, j->turning + step);
    j->field += (int32_t)(j->turning * FOC_TURN);
}

/* Where the encoder is behind the field, collected by the place where it stands. */
static void collect(joint *j, uint32_t reading) {
    uint32_t turn = j->motor.direction < 0 ? 0u - reading : reading;
    uint32_t bin = reading / (0x80000000u / JOINT_BINS * 2);
    j->bends[bin] += (int32_t)((uint32_t)j->field - turn * j->motor.poles - j->reference);
    j->bent_by[bin]++;
}

static bool conclude(joint *j) {
    int64_t mean[JOINT_BINS], all = 0;
    for (int i = 0; i < JOINT_BINS; i++) {
        if (j->bent_by[i] == 0) {
            return false;
        }
        mean[i] = j->bends[i] / (int64_t)j->bent_by[i];
        all += mean[i];
    }
    all /= JOINT_BINS;
    for (int i = 0; i < JOINT_BINS; i++) {
        int64_t bent = (mean[i] - all) / j->motor.poles / 65536;
        /* 5 degrees of the rotor: that is no magnet beside the axis any more. */
        if (bent > 910 || bent < -910) {
            return false;
        }
        j->motor.bent[i] = (int16_t)bent;
    }
    j->motor.offset = j->reference + (uint32_t)all;
    return true;
}

static void calibrate(joint *j, const joint_sense *in, foc_ab amps, joint_drive *out) {
    const joint_config *c = &j->config;
    const foc_angle zero = {0, 1};
    const float rate = 8.0f; /* electrical turns per second */
    foc_dq dq = foc_park(amps, zero);
    j->count++;
    if (!in->encoder_ok) {
        if (++j->blind > BLIND) {
            fail(j, JOINT_ENCODER);
            return;
        }
    } else {
        j->blind = 0;
    }

    /* Resistance: the slope between two currents, and what the dead time takes. */
    if (j->stage <= RIPPLE) {
        float aim = j->stage <= MEAN_1 ? 0.5f * c->calibration_amps : c->calibration_amps;
        float volts = j->push;
        if (j->stage == RAMP_1 || j->stage == RAMP_2) {
            float most = 0.25f * j->bus;
            j->push += most * j->period / 0.5f;
            if (dq.d >= aim) {
                stage(j, j->stage + 1);
            } else if (j->push > most) {
                fail(j, JOINT_NO_MOTOR);
                return;
            }
        } else if (j->stage == MEAN_1 || j->stage == MEAN_2) {
            uint32_t still = periods(j, 0.2f), long_enough = periods(j, 0.3f);
            if (j->count > still) {
                j->sum[0] += dq.d;
                j->sum[1] += dq.q;
            }
            if (j->count == long_enough) {
                float n = (float)(long_enough - still);
                float d = j->sum[0] / n, q = j->sum[1] / n;
                /* Without v or w all of it goes through the other: 1/sqrt(3) = 0.58. Contacts of relays in one of
                 * the two make the shares unequal as well: 0.4 is five and a half times the resistance. */
                if (foc_abs(q) > 0.4f * foc_abs(d) || d <= 0.1f * aim) {
                    fail(j, JOINT_NO_MOTOR);
                    return;
                }
                if (j->stage == MEAN_1) {
                    j->first_volts = j->push;
                    j->first_amps = d;
                    stage(j, RAMP_2);
                } else {
                    j->motor.ohms = (j->push - j->first_volts) / (d - j->first_amps);
                    /* What is left without a current: u loses one way, v and w the other, which
                     * makes 4/3 of what one leg loses. */
                    float lost = j->push - j->motor.ohms * d;
                    j->motor.dead_s = foc_clamp(0.75f * lost / j->bus, 0.0f, 0.05f) * j->period;
                    if (!(j->motor.ohms > 0.001f)) {
                        fail(j, JOINT_NO_MOTOR);
                        return;
                    }
                    stage(j, RIPPLE);
                }
            }
        } else if (j->stage == RIPPLE) {
            /* Inductance: a voltage that changes its sign every other period makes a current that goes
             * up and down. Four samples a round: two neighbours lie on the same slope, and differ by
             * volts / R * 2 (1 - a) a^(1 - d) / (1 + a^2) with a = exp(-R T / L) and the delay d. */
            float sign = j->count & 2 ? 1.0f : -1.0f;
            float swing = foc_clamp(2.0f * j->push, 0.0f, 0.1f * j->bus);
            volts += sign * swing;
            if (j->count >= 200) {
                j->sum[j->count & 1] += sign * dq.d;
            }
            if (j->count == 200 + 3999) {
                float x = (foc_abs(j->sum[0]) + foc_abs(j->sum[1])) / 2000.0f * j->motor.ohms / swing;
                if (!(x > 1e-4f && x < 0.35f)) {
                    fail(j, JOINT_NO_MOTOR);
                    return;
                }
                float y = x; /* R T / L */
                for (int i = 0; i < 12; i++) {
                    float a = foc_decay(-y);
                    y *= x * (1.0f + a * a) / (2.0f * (1.0f - a) * foc_decay(-y * (1.0f - c->delay)));
                }
                j->motor.henries = j->motor.ohms * j->period / y;
                j->tuning = foc_tune(j->motor.ohms, j->motor.henries, j->period, j->config.delay);
                j->loop.integral = (foc_dq){j->push, 0};
                stage(j, ALIGN);
            }
        }
        foc_modulate((foc_ab){volts, 0}, j->bus, out->duty);
        out->on = true;
        return;
    }

    /* The field takes the rotor along: once around to count the poles, then again, and back.
     * Friction holds the rotor behind the field, forward by as much as backward. */
    uint32_t reading = in->encoder;
    if (in->encoder_ok) {
        if (j->stage > ALIGN) {
            j->travel += (int32_t)(reading - j->before);
        }
        j->before = reading;
    }
    switch (j->stage) {
    case ALIGN:
        if (j->count > periods(j, 0.3f)) {
            stage(j, COUNT_POLES);
        }
        break;
    case COUNT_POLES: {
        turn_field(j, rate);
        int64_t travel = j->travel < 0 ? -j->travel : j->travel;
        if (j->field >> 32 >= 64) {
            fail(j, JOINT_NO_TURN);
            return;
        }
        if (travel >> 32 >= 1) {
            j->motor.poles = (uint16_t)((j->field + 0x80000000) >> 32);
            j->motor.direction = j->travel < 0 ? -1 : 1;
            if (j->motor.poles == 0 || (c->poles != 0 && c->poles != j->motor.poles)) {
                fail(j, j->motor.poles == 0 ? JOINT_NO_TURN : JOINT_WRONG_MOTOR);
                return;
            }
            uint32_t turn = j->motor.direction < 0 ? 0u - reading : reading;
            j->reference = (uint32_t)j->field - turn * j->motor.poles;
            j->field_end = j->field + ((int64_t)j->motor.poles << 32);
            stage(j, FORWARD);
        }
        break;
    }
    case FORWARD:
        turn_field(j, rate);
        if (in->encoder_ok) {
            collect(j, reading);
        }
        if (j->field >= j->field_end) {
            stage(j, OVER);
        }
        break;
    case OVER:
        turn_field(j, rate);
        if (j->field >= j->field_end + ((int64_t)2 << 32)) {
            stage(j, BACK);
        }
        break;
    case BACK:
        turn_field(j, -rate);
        if (j->turning < 0 && j->field <= j->field_end) {
            j->field_end -= (int64_t)j->motor.poles << 32;
            stage(j, BACKWARD);
        }
        break;
    case BACKWARD:
        turn_field(j, -rate);
        if (in->encoder_ok) {
            collect(j, reading);
        }
        if (j->field <= j->field_end) {
            if (!conclude(j)) {
                fail(j, JOINT_NO_TURN);
                return;
            }
            j->motor.valid = true;
            restart(j, c, &j->motor);
            return;
        }
        break;
    default:
        break;
    }
    regulate(j, (foc_dq){c->calibration_amps, 0}, (foc_dq){0, 0}, (uint32_t)j->field, (uint32_t)j->field, 0, amps, out);
}

/* -------------------------------------------------------------- one period */

static void run(joint *j, foc_ab amps, joint_drive *out) {
    const joint_command *k = &j->command;
    if (k->kind == JOINT_COMMAND_AMPS) {
        drive(j, foc_clamp(k->amps.q, -j->amps_allowed, j->amps_allowed), (foc_dq){k->amps.d, 0}, amps, out);
        return;
    }
    float aim = foc_clamp(k->position, j->config.low, j->config.high);
    float torque = k->kp * (aim - j->position) + k->kd * (k->speed - j->speed) + k->torque;
    drive(j, amps_for(j, foc_clamp(torque, -k->limit, k->limit)), (foc_dq){0, 0}, amps, out);
}

static void react(joint *j, const float phases[3], foc_ab amps, joint_drive *out) {
    const joint_config *c = &j->config;
    if (j->cut) {
        return;
    }
    switch (reaction(j)) {
    case JOINT_COAST:
        break;
    case JOINT_BRAKE:
        brake(j, phases, out);
        break;
    case JOINT_DAMP:
        drive(j, amps_for(j, -c->damping * j->speed), (foc_dq){0, 0}, amps, out);
        break;
    case JOINT_HOLD:
        drive(j, amps_for(j, c->hold_kp * (j->hold_at - j->position) - c->hold_kd * j->speed), (foc_dq){0, 0}, amps,
              out);
        break;
    }
}

void joint_rest(joint *j) {
    if (!j->owes) {
        return;
    }
    j->owes = false;
    heat(j, j->phases);
    if (j->state != JOINT_RUNNING) {
        return;
    }
    if (astray(j)) {
        fail(j, JOINT_ANGLE);
    } else if (j->config.patience_s > 0 && ++j->silence > periods(j, j->config.patience_s)) {
        fail(j, JOINT_SILENCE);
    }
}

void joint_step(joint *j, const joint_sense *in, joint_drive *out) {
    const joint_config *c = &j->config;
    *out = (joint_drive){0};
    joint_rest(j);
    j->stood = j->volts;

    /* At full power the capacitors move by a volt in a period or two, so there is little time to smooth. */
    j->bus = j->bus > 0 ? j->bus + j->period / (j->period + 0.00002f) * (in->bus - j->bus) : in->bus;
    if (j->state != JOINT_CALIBRATING || j->stage == ZERO) {
        follow(j, in);
    }
    j->speed = j->rotor.speed * j->joint_per_motor;
    j->position = place(j);

    if (in->unguarded && j->state != JOINT_FAULT) {
        give_up(j, JOINT_UNGUARDED);
    }
    if (in->asleep) {
        /* Nothing moves by itself when it wakes up: that takes a joint_clear(). */
        j->cut = j->state != JOINT_OFF;
        j->settled = 0;
        j->amps = (foc_dq){0, 0};
        j->torque = 0;
        heat(j, (const float[3]){0, 0, 0});
        if (j->state == JOINT_RUNNING || j->state == JOINT_CALIBRATING) {
            fail(j, JOINT_STOPPED);
        }
        return;
    }

    /* With all gates off no current flows through the shunts, so that is what 0 looks like. */
    bool idle = j->state == JOINT_OFF || (j->state == JOINT_CALIBRATING && j->stage == ZERO);
    if (idle) {
        if (j->settled < SETTLE) {
            float part = 1.0f / (float)(j->settled + 1);
            for (int i = 0; i < 3; i++) {
                j->zero[i] += part * (in->amps[i] - j->zero[i]);
            }
            j->settled++;
            return;
        }
        for (int i = 0; i < 3; i++) {
            if (foc_abs(j->zero[i]) > 0.1f * c->amps_trip) {
                fail(j, JOINT_OFFSETS);
                return;
            }
        }
    }
    float *phases = j->phases;
    for (int i = 0; i < 3; i++) {
        phases[i] = in->amps[i] - j->zero[i];
    }
    j->owes = true;
    foc_ab amps = foc_clarke(phases[0], phases[1], phases[2]);
    if (j->state != JOINT_RUNNING) { /* there regulate() does it */
        j->amps = foc_park(amps, foc_sincos(electrical(j, c->encoder_age_s)));
    }

    if (in->tripped) {
        j->cut = true;
        fail(j, JOINT_OVERCURRENT);
        return;
    }
    /* Of the short, whose currents are its own, the driver takes care. */
    bool regulates = j->state == JOINT_FAULT && !j->cut && (reaction(j) == JOINT_DAMP || reaction(j) == JOINT_HOLD);
    if (j->state == JOINT_RUNNING || j->state == JOINT_CALIBRATING || regulates) {
        for (int i = 0; i < 3; i++) {
            if (foc_abs(phases[i]) > c->amps_trip) {
                give_up(j, JOINT_OVERCURRENT);
                return;
            }
        }
        /* Three amplifiers with an error of some percent each. */
        float sum = phases[0] + phases[1] + phases[2];
        float most = foc_abs(phases[0]) + foc_abs(phases[1]) + foc_abs(phases[2]);
        bool leaking = foc_abs(sum) > 0.1f * c->amps_max + 0.1f * most;
        j->leaking = leaking ? (uint16_t)(j->leaking + 1) : 0;
        if (j->leaking > LEAK) {
            give_up(j, JOINT_SHUNTS);
            return;
        }
    }
    if (j->state == JOINT_RUNNING || j->state == JOINT_CALIBRATING) {
        if (j->bus > c->volts_max) {
            fail(j, JOINT_OVERVOLTAGE);
        } else if (j->bus < c->volts_min) {
            fail(j, JOINT_UNDERVOLTAGE);
        }
    }
    if (j->state == JOINT_RUNNING) {
        if (!j->seen) {
            fail(j, JOINT_ENCODER);
        }
    } else if (j->state == JOINT_FAULT && !j->seen && j->fault != JOINT_ENCODER && reaction(j) != JOINT_COAST) {
        /* Now it is this one that decides what is still possible. */
        j->fault = JOINT_ENCODER;
    }

    switch (j->state) {
    case JOINT_OFF:
        break;
    case JOINT_RUNNING:
        run(j, amps, out);
        break;
    case JOINT_CALIBRATING:
        if (j->stage == ZERO) {
            stage(j, RAMP_1);
        }
        calibrate(j, in, amps, out);
        break;
    case JOINT_FAULT:
        react(j, phases, amps, out);
        break;
    }
    j->torque = (float)out->on * j->amps.q * c->kt / j->joint_per_motor;
}

/* ---------------------------------------------------------------- from outside */

bool joint_sane(const joint_config *c) {
    /* Written so that a number that is none is wrong everywhere. */
    bool board = c->hertz >= 1000 && c->hertz <= 200000 && c->delay > 0 && c->delay <= 1 && c->duty_max > 0.6f &&
                 c->duty_max <= 1 && c->amps_max > 0 && c->amps_trip > c->amps_max && c->amps_trip < 1000 &&
                 c->volts_min > 0 && c->volts_soft > c->volts_min && c->volts_max > c->volts_soft + 1 &&
                 c->volts_max < 1000 && c->board_hot > c->board_warm && c->board_warm > -40 && c->board_hot < 200;
    bool motor = c->kt > 0 && c->kt < 100 && c->motor_hot > c->motor_warm && c->motor_warm > -40 &&
                 c->motor_hot < 250 && c->winding_k_w >= 0 && c->winding_k_w < 1000 && c->winding_s > 0 &&
                 c->housing_k_w >= 0 && c->housing_k_w < 1000 && (c->housing_k_w <= 0 || c->housing_s > 0) &&
                 c->copper_ohms >= 0 && c->copper_ohms < 1000 && c->encoder_age_s >= 0 && c->encoder_age_s < 0.01f &&
                 c->encoder_hertz > 0 && c->encoder_hertz < 0.1f * c->hertz && c->calibration_amps > 0 &&
                 c->calibration_amps <= c->amps_max;
    return board && motor && c->ratio > 0 && c->ratio < 1e5f && c->torque_max > 0 && c->torque_max < 1e6f &&
           c->speed_max > 0 && c->speed_max < 1e5f && c->low < c->high && c->low > -1e4f && c->high < 1e4f &&
           c->patience_s >= 0 && c->patience_s < 1e4f && (unsigned)c->silent <= JOINT_BRAKE &&
           (unsigned)c->failed <= JOINT_BRAKE && c->damping >= 0 && c->damping < 1e6f && c->hold_kp >= 0 &&
           c->hold_kp < 1e6f && c->hold_kd >= 0 && c->hold_kd < 1e6f && c->output <= 2;
}

void joint_init(joint *j, const joint_config *config, const joint_calibration *motor) {
    *j = (joint){0};
    j->config = *config;
    j->period = 1.0f / config->hertz;
    j->joint_per_motor = (config->reversed ? -1.0f : 1.0f) / config->ratio;
    j->amps_allowed = config->amps_max;
    j->board_c = 25.0f;
    j->motor_c = 25.0f;
    if (motor && motor->valid) {
        j->motor = *motor;
        j->flux = config->kt / (1.5f * (float)motor->poles);
        j->tuning = foc_tune(motor->ohms, motor->henries, j->period, j->config.delay);
    }
}

/* Everything afresh but the heat. */
static void restart(joint *j, const joint_config *config, const joint_calibration *motor) {
    const joint_config with = *config;
    const joint_calibration known = motor ? *motor : (joint_calibration){0};
    const float board = j->board_c, sensor = j->motor_c, housing = j->housing, winding = j->winding_c;
    const float warm[3] = {j->warm[0], j->warm[1], j->warm[2]};
    joint_init(j, &with, &known);
    j->board_c = board;
    j->motor_c = sensor;
    j->housing = housing;
    j->winding_c = winding;
    for (int i = 0; i < 3; i++) {
        j->warm[i] = warm[i];
    }
}

static void leave(joint *j) {
    j->state = JOINT_OFF;
    j->command = (joint_command){0};
    j->settled = 0;
    j->pumps = false;
    for (int i = 0; i < 3; i++) {
        j->zero[i] = 0;
    }
}

bool joint_order(joint *j, const joint_command *c) {
    if (c->kind == JOINT_COMMAND_OFF) {
        if (j->state != JOINT_FAULT && j->state != JOINT_OFF) {
            leave(j);
        }
        return true;
    }
    if (j->state == JOINT_OFF) {
        if (!j->motor.valid || !j->seen || j->settled < SETTLED) {
            return false;
        }
    } else if (j->state != JOINT_RUNNING) {
        return false;
    }
    /* A number that is none compares as false. */
    bool sane = c->kind == JOINT_COMMAND_AMPS
                    ? foc_abs(c->amps.d) < 1e6f && foc_abs(c->amps.q) < 1e6f
                    : foc_abs(c->position) < 1e6f && foc_abs(c->speed) < 1e6f && c->kp >= 0 && c->kp < 1e6f &&
                          c->kd >= 0 && c->kd < 1e6f && foc_abs(c->torque) < 1e6f && c->limit >= 0;
    if (!sane || (c->kind == JOINT_COMMAND_TORQUE && c->kp > 0 && !j->referenced)) {
        return false;
    }
    if (j->state == JOINT_OFF) {
        j->loop = (foc_loop){0};
        j->volts = (foc_dq){0};
        j->stray = (foc_dq){0};
        j->astray = j->leaking = 0;
        /* A rotor that turns already induces this. */
        j->state = JOINT_RUNNING;
    }
    j->command = *c;
    j->silence = 0;
    return true;
}

bool joint_reference(joint *j, float position, uint32_t zero_turn) {
    if (j->state != JOINT_OFF || !j->seen || !j->motor.valid || !(foc_abs(position) < 1e4f)) {
        return false;
    }
    float turns = position / (FOC_TAU * j->joint_per_motor);
    int32_t whole = (int32_t)turns;
    int64_t home =
        j->rotor.at - (int64_t)whole * 0x100000000 - (int64_t)(int32_t)((turns - (float)whole) * 65536.0f) * 65536;
    j->home = home + (int32_t)(straight(j, zero_turn) - (uint32_t)home);
    j->referenced = true;
    j->position = place(j);
    return true;
}

void joint_doubt(joint *j) {
    j->referenced = false;
    fail(j, JOINT_OUTPUT);
}

bool joint_calibrate(joint *j) {
    if (j->state != JOINT_OFF) {
        return false;
    }
    restart(j, &j->config, 0);
    j->state = JOINT_CALIBRATING;
    return true;
}

bool joint_restore(joint *j, const joint_calibration *found) {
    const joint_config *c = &j->config;
    bool sane = found->ohms > 0 && found->ohms <= 100 && found->henries > 0 && found->henries <= 1 &&
                found->dead_s >= 0 && found->dead_s < 0.25f * j->period && found->poles > 0 &&
                (c->poles == 0 || found->poles == c->poles) && (found->direction == 1 || found->direction == -1);
    if (j->state != JOINT_OFF || !sane) {
        return false;
    }
    joint_calibration motor = *found;
    motor.valid = true;
    restart(j, &j->config, &motor);
    return true;
}

bool joint_configure(joint *j, const joint_config *c) {
    if (j->state != JOINT_OFF || !joint_sane(c)) {
        return false;
    }
    const joint_config *old = &j->config;
    bool alike = c->hertz == old->hertz && c->delay == old->delay && c->ratio == old->ratio &&
                 c->reversed == old->reversed && c->kt == old->kt && c->encoder_hertz == old->encoder_hertz;
    if (alike) {
        j->config = *c;
        j->amps_allowed = j->amps_allowed < c->amps_max ? j->amps_allowed : c->amps_max;
    } else {
        restart(j, c, &j->motor);
    }
    return true;
}

void joint_stop(joint *j) {
    if (j->state != JOINT_OFF) {
        fail(j, JOINT_STOPPED);
    }
}

void joint_clear(joint *j) {
    if (j->state == JOINT_FAULT) {
        leave(j);
        j->fault = JOINT_FINE;
        j->cut = false;
    }
}
