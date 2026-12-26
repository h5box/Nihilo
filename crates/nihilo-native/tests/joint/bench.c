#include "bench.h"

int failures;

void expect(const char *what, double got, double low, double high) {
    bool good = got >= low && got <= high;
    printf("%s %-52s %.6g (%.6g .. %.6g)\n", good ? "ok  " : "FAIL", what, got, low, high);
    failures += !good;
}

void near(const char *what, double got, double want, double share) {
    expect(what, got, want - fabs(want * share), want + fabs(want * share));
}

double bench_random(bench *b) {
    /* Twelve numbers of a linear congruential generator add up to nearly a bell. */
    double sum = 0;
    for (int i = 0; i < 12; i++) {
        b->dice = b->dice * 6364136223846793005u + 1442695040888963407u;
        sum += (double)(b->dice >> 32) / 4294967296.0;
    }
    return sum - 6;
}

void bench_init(bench *b, bool ideal) {
    *b = (bench){
        /* mj5208, as registry/motor/brushless says it, with where each number comes from. */
        .ohms = 0.047,         .henries = 28.6e-6,  .kt = 0.0273,           .poles = 7,       .inertia = 5.6e-5,
        .winding_k_w = 0.5,    .winding_s = 20,     .housing_k_w = 4.55,    .housing_s = 749, .air = 25,
        .hertz = 20000,        .delay = 0.5,        .limit_amps = 80,       .counts = 4250,   .encoder_bits = 14,
        .encoder_age = 100e-6, .encoder_at = 1.234, .amps_gain = {1, 1, 1}, .volts = 24,      .supply_ohms = 0.03,
        .farads = 310e-6,      .ratio = 15,         .load_inertia = 0.02,   .dice = 1,        .divider_s = 30e-6,
    };
    if (!ideal) {
        b->friction = 0.0129;
        b->viscous = 2.34e-5;
        b->cogging = 0.005;
        b->cogs = 84;
        b->dead_s = 200e-9;
        b->on_ohms = 0.004;
        b->amps_noise = 0.06;
        b->amps_step = 80.0 / 4096;
        b->amps_zero[0] = 0.7;
        b->amps_zero[1] = -0.5;
        b->amps_zero[2] = 0.3;
        b->amps_gain[0] = 1.01;
        b->amps_gain[2] = 0.99;
        b->encoder_noise = 0.068 * M_PI / 180;
        b->encoder_bent = 0.6 * M_PI / 180;
    }
    b->bus = b->bus_seen = b->volts;
    b->highest_bus = b->volts;
    b->hottest = b->air;
}

joint_config bench_config(const bench *b) {
    return (joint_config){
        .hertz = (float)b->hertz,
        .delay = (float)b->delay,
        .duty_max = 0.95f,
        .amps_max = 20,
        .amps_trip = 40,
        .volts_min = 10,
        .volts_max = 30,
        .volts_soft = 26,
        .board_warm = 80,
        .board_hot = 100,
        .kt = (float)b->kt,
        .motor_warm = 90,
        .motor_hot = 110,
        .winding_k_w = (float)b->winding_k_w,
        .winding_s = (float)b->winding_s,
        .copper_ohms = (float)b->ohms,
        .encoder_age_s = (float)b->encoder_age,
        .encoder_hertz = 300,
        .ratio = (float)b->ratio,
        .torque_max = 8,
        .speed_max = 20,
        .low = -3,
        .high = 3,
        .patience_s = 0.1f,
        .silent = JOINT_HOLD,
        .failed = JOINT_DAMP,
        .damping = 1,
        .hold_kp = 60,
        .hold_kd = 1.5f,
        .calibration_amps = 6,
    };
}

joint_calibration bench_truth(const bench *b) {
    double turn = b->encoder_at / (2 * M_PI) * b->poles;
    if (!b->encoder_back) {
        turn = -turn;
    }
    turn -= floor(turn);
    return (joint_calibration){
        .ohms = (float)(b->ohms + b->on_ohms),
        .henries = (float)b->henries,
        .dead_s = (float)b->dead_s,
        .offset = (uint32_t)(int64_t)(turn * 4294967296.0),
        .poles = (uint16_t)b->poles,
        .direction = b->encoder_back ? -1 : 1,
        .valid = true,
    };
}

double bench_position(const bench *b) {
    return b->angle / b->ratio;
}

void bench_sense(bench *b, joint_sense *in) {
    *in = (joint_sense){0};
    for (int k = 0; k < 3; k++) {
        /* Nothing flows through a shunt while all gates are off. */
        double amps = (b->now.on ? b->i[k] * b->amps_gain[k] : 0) + b->amps_zero[k] + b->amps_noise * bench_random(b);
        in->amps[k] = (float)(b->amps_step > 0 ? b->amps_step * floor(amps / b->amps_step + 0.5) : amps);
    }
    in->bus = (float)b->bus_seen;
    unsigned late = (unsigned)lround(b->encoder_age / STEP);
    double at = b->late[(b->at - late) % AGES] + b->slip;
    at += b->encoder_bent * sin(at + 0.5) + b->encoder_noise * bench_random(b);
    at = (b->encoder_back ? -at : at) + b->encoder_at;
    double turn = at / (2 * M_PI);
    turn -= floor(turn);
    uint32_t steps = 1u << b->encoder_bits;
    in->encoder = ((uint32_t)(turn * steps) % steps) << (32 - b->encoder_bits);
    in->encoder_ok = !b->encoder_gone;
    if (b->encoder_gone) {
        in->encoder = 0xffffffffu;
    }
    in->tripped = b->tripped;
    in->asleep = b->asleep;
    for (int k = 0; b->asleep && k < 3; k++) {
        /* An amplifier without supply says 0 V, which is the lowest number. */
        in->amps[k] = -41;
    }
}

static double clip(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

static void turn(bench *b) {
    double drawn = 0, v[3], e[3], sum = 0;
    double flux = b->kt / (1.5 * b->poles);
    for (int k = 0; k < 3; k++) {
        double at = b->poles * b->angle - k * 2 * M_PI / 3;
        e[k] = -flux * b->poles * b->speed * sin(at);
        if (b->now.on && !b->tripped) {
            double duty = round(b->now.duty[k] * b->counts) / b->counts;
            /* While both are off the current runs through a diode of the side it comes from. */
            double lost = duty > 0 && duty < 1 ? clip(b->i[k] / 0.1, -1, 1) * b->dead_s * b->hertz : 0;
            v[k] = (duty - lost) * b->bus - b->i[k] * b->on_ohms;
            drawn += (duty - lost) * b->i[k];
        } else {
            /* What it takes to stop the current, as far as the diodes let it. */
            double want = b->bus / 2 + e[k] - b->i[k] * b->henries / (3 * STEP);
            v[k] = clip(want, -0.8, b->bus + 0.8);
            if (v[k] > b->bus) {
                drawn += b->i[k];
            }
        }
    }
    if (b->open) {
        /* Phase v ends in the air: it takes the voltage at which nothing flows. */
        double star = (v[0] - e[0] + v[2] - e[2]) / 2;
        v[1] = star + e[1] - b->i[1] * b->henries / STEP;
    }
    v[0] -= b->i[0] * b->contact;
    v[2] -= b->i[2] * b->contact;
    for (int k = 0; k < 3; k++) {
        sum += v[k] - e[k];
    }
    double torque = 0, watts = 0;
    for (int k = 0; k < 3; k++) {
        double at = b->poles * b->angle - k * 2 * M_PI / 3;
        double ohms = b->ohms * (1 + 0.00393 * (b->housing + b->warm[k] + b->air - 25));
        torque -= flux * b->poles * b->i[k] * sin(at);
        double w = b->i[k] * b->i[k] * ohms;
        watts += w;
        b->warm[k] += (w * 3 * b->winding_k_w - b->warm[k]) * STEP / b->winding_s;
        b->hottest = fmax(b->hottest, b->air + b->housing + b->warm[k]);
        b->i[k] += (v[k] - e[k] - sum / 3 - ohms * b->i[k]) * STEP / b->henries;
        b->highest_amps = fmax(b->highest_amps, fabs(b->i[k]));
    }
    b->housing += (watts * b->housing_k_w - b->housing) * STEP / b->housing_s;
    b->torque = torque;

    double inertia = b->inertia + b->load_inertia / (b->ratio * b->ratio);
    double push = torque + b->load_torque / b->ratio - b->viscous * b->speed + b->cogging * sin(b->cogs * b->angle);
    double dry = b->friction + b->load_friction / b->ratio;
    double speed = b->speed + push * STEP / inertia;
    /* Dry friction takes the speed to 0, never through it. */
    double most = dry * STEP / inertia;
    speed = speed > most ? speed - most : speed < -most ? speed + most : 0;
    b->speed = b->blocked ? 0 : speed;
    b->angle += b->speed * STEP;
    b->late[++b->at % AGES] = b->angle;

    double given = (b->volts - b->bus) / b->supply_ohms;
    if (b->gives_only && given < 0) {
        given = 0;
    }
    if (b->most_amps > 0 && given > b->most_amps) {
        given = b->most_amps;
    }
    b->bus += (given - drawn) * STEP / b->farads;
    b->bus_seen += (b->bus - b->bus_seen) * STEP / b->divider_s;
    b->highest_bus = fmax(b->highest_bus, b->bus);
    /* A short to ground drives hundreds of amperes through the high side: the gate driver sees
     * the voltage across it within microseconds. */
    if (b->now.on && ((b->ground && b->now.duty[0] > 0) || b->highest_amps > b->limit_amps)) {
        b->tripped = true;
    }
    b->seconds += STEP;
}

void bench_step(bench *b, joint *j) {
    joint_sense in;
    bench_sense(b, &in);
    joint_step(j, &in, &b->next);
    if (b->rests) {
        joint_rest(j);
    }
    bench_turn(b);
}

void bench_turn(bench *b) {
    /* Off is off at once: that does not wait for the timer. */
    if (!b->next.on) {
        b->now = b->next;
    }
    int steps = (int)lround(1 / b->hertz / STEP), late = (int)lround(b->delay * steps);
    for (int i = 0; i < steps; i++) {
        if (i == late) {
            b->now = b->next;
        }
        turn(b);
    }
    if (late == steps) {
        b->now = b->next;
    }
}

void bench_run(bench *b, joint *j, double seconds) {
    for (long n = lround(seconds * b->hertz); n > 0; n--) {
        j->silence = 0;
        bench_step(b, j);
    }
}
