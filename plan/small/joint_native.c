/* How long a period of 50 us takes when the control of examples/joint24 is compiled for this computer, and its bridge
 * is one mean voltage a period.
 *
 *     clang -O2 -I registry/firmware/foc -o joint_native plan/small/joint_native.c -lm && ./joint_native 60 10
 *
 * plays 60 joints for 10 s, each following a sine of its own. It is a measurement of speed and no more: the motor was
 * not held against the full simulation, and what main.c does beside the control (messages, frames of the encoder,
 * relays, temperatures) is missing. */
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

#include "foc.c"
#include "joint.c"

#define TURN 6.283185307179586
#define HERTZ 20000
#define MOST 64
#define BUS 24.0
#define LOAD 0.05      /* Nm at the motor */
#define AMPS_FULL 82.5 /* of the converter: 3.3 V / (20 V/V * 2 mohm) */
#define SWING 0.8      /* rad of the joint */
#define READY 8000     /* periods until its offsets are known */

/* The same numbers as in examples/joint24/fw/main.c. */
static const joint_config CONFIG = {
    .hertz = HERTZ,
    .delay = 0.5f,
    .duty_max = 0.95f,
    .amps_max = 20,
    .amps_trip = 32,
    .volts_min = 10,
    .volts_soft = 27,
    .volts_max = 33,
    .board_warm = 70,
    .board_hot = 85,
    .poles = 7,
    .kt = 0.0273f,
    .motor_warm = 65,
    .motor_hot = 80,
    .winding_k_w = 0.5f,
    .winding_s = 20,
    .copper_ohms = 0.047f,
    .encoder_age_s = 22e-6f,
    .encoder_hertz = 300,
    .ratio = 15,
    .torque_max = 8,
    .speed_max = 3.4f,
    .low = -3.1f,
    .high = 3.1f,
    .patience_s = 0.1f,
    .silent = JOINT_DAMP,
    .failed = JOINT_DAMP,
    .damping = 2,
    .hold_kp = 60,
    .hold_kd = 1.5f,
    .calibration_amps = 6,
};

typedef struct {
    joint control;
    joint_drive drive;
    double a, b;         /* A, of the winding, standing still */
    double angle, speed; /* of the rotor, rad */
} unit;

static double seconds_now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (double)t.tv_sec + 1e-9 * (double)t.tv_nsec;
}

/* Half a period: the mean voltage of the three legs on resistance, coil and turning magnet. In halves, so that the
 * currents are read in the middle. */
static void half(unit *u) {
    const double ohms = 0.0515, henries = 28.6e-6, poles = 7, flux = 0.0273 / 1.5 / poles;
    const double inertia = 0.000056 + 0.02 / 225, dt = 0.5 / HERTZ, keep = exp(-ohms / henries * dt);
    double s = sin(poles * u->angle), c = cos(poles * u->angle), w = poles * u->speed;
    const float *duty = u->drive.duty;
    if (u->drive.on) {
        double mean = (double)(duty[0] + duty[1] + duty[2]) / 3;
        double along = BUS * ((double)duty[0] - mean), across = BUS * (double)(duty[1] - duty[2]) / 1.7320508075688772;
        u->a = keep * u->a + (1 - keep) / ohms * (along + w * flux * s);
        u->b = keep * u->b + (1 - keep) / ohms * (across - w * flux * c);
    } else {
        u->a = u->b = 0;
    }
    double torque = 1.5 * poles * flux * (u->b * c - u->a * s);
    u->speed += (torque - LOAD - 2e-5 * u->speed) / inertia * dt;
    u->angle += u->speed * dt;
}

/* What the converters and the encoder of 14 bits say. */
static joint_sense sensed(const unit *u) {
    double turn = u->angle / TURN;
    joint_sense in = {
        .bus = (float)BUS, .encoder_ok = true, .encoder = (uint32_t)(int64_t)((turn - floor(turn)) * 16384) << 18};
    double amps[3] = {u->a, -u->a / 2 + u->b * 0.8660254037844386, -u->a / 2 - u->b * 0.8660254037844386};
    for (int k = 0; k < 3; k++) {
        in.amps[k] = (float)((floor((amps[k] / AMPS_FULL + 0.5) * 4095 + 0.5) / 4095 - 0.5) * AMPS_FULL);
    }
    return in;
}

static unit units[MOST];

int main(int argc, char **argv) {
    int many = argc > 1 ? atoi(argv[1]) : 1;
    double seconds = argc > 2 ? atof(argv[2]) : 10;
    if (many < 1 || many > MOST || !(seconds > 0)) {
        fprintf(stderr, "joint_native [JOINTS, 1 to %d] [SECONDS]\n", MOST);
        return 2;
    }
    const joint_calibration motor = {.ohms = 0.0515f, .henries = 28.6e-6f, .poles = 7, .direction = 1, .valid = true};
    for (int n = 0; n < many; n++) {
        joint_init(&units[n].control, &CONFIG, &motor);
        joint_temperatures(&units[n].control, 30, 30);
    }
    double began = seconds_now(), worst = 0;
    long periods = (long)(seconds * HERTZ);
    for (long k = 0; k < periods; k++) {
        double t = (double)k / HERTZ;
        for (int n = 0; n < many; n++) {
            unit *u = &units[n];
            half(u);
            joint_sense in = sensed(u);
            if (k == READY) {
                joint_reference(&u->control, 0, in.encoder);
            }
            if (k > READY && k % 20 == n % 20) { /* a command each ms */
                joint_command c = {.kind = JOINT_COMMAND_TORQUE, .kp = 60, .kd = 1.5f, .limit = 8};
                c.position = (float)(SWING * sin(2 * t + n));
                c.speed = (float)(2 * SWING * cos(2 * t + n));
                joint_order(&u->control, &c);
            }
            joint_drive next;
            joint_step(&u->control, &in, &next);
            half(u);
            u->drive = next;
            joint_rest(&u->control);
            if (t > 2) {
                worst = fmax(worst, fabs((double)u->control.position - SWING * sin(2 * t + n)));
            }
        }
    }
    double took = seconds_now() - began;
    int runs = 0;
    for (int n = 0; n < many; n++) {
        runs += units[n].control.state == JOINT_RUNNING;
    }
    printf("%d joints, %d of them running at the end, never more than %.3f rad beside their sine\n", many, runs, worst);
    printf("%.0f ns for a joint and a period; %.0f s took %.2f s of one core, %.1f times as fast as the clock\n",
           took * 1e9 / (double)periods / many, seconds, took, seconds / took);
    return runs == many ? 0 : 1;
}
