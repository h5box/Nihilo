/* Each test is run alone: `tests <name>`. What is compared with stands beside it. */
#include "bench.h"

#define DEG (M_PI / 180)

static joint J;
static bench B;

static void start(bool ideal) {
    bench_init(&B, ideal);
    joint_config c = bench_config(&B);
    joint_calibration m = bench_truth(&B);
    joint_init(&J, &c, &m);
}

/* The zero of the amplifiers is found while off. */
static void wake(void) {
    bench_run(&B, &J, 0.06);
    IS("off", J.state, JOINT_OFF);
    joint_calibration m = J.motor;
    double turn = B.encoder_at / (2 * M_PI);
    IS("reference", joint_reference(&J, (float)bench_position(&B), (uint32_t)(turn * 4294967296.0)), true);
    J.motor = m;
}

static void amps(double d, double q) {
    joint_command c = {.kind = JOINT_COMMAND_AMPS, .amps = {(float)d, (float)q}};
    IS("order", joint_order(&J, &c), true);
}

static void torque(double nm) {
    joint_command c = {.kind = JOINT_COMMAND_TORQUE, .torque = (float)nm, .limit = 100};
    IS("order", joint_order(&J, &c), true);
}

static void place(double at, double kp, double kd) {
    joint_command c = {
        .kind = JOINT_COMMAND_TORQUE, .position = (float)at, .kp = (float)kp, .kd = (float)kd, .limit = 100};
    IS("order", joint_order(&J, &c), true);
}

/* The current across the magnets, from the phases of the motor itself. */
static foc_dq true_amps(void) {
    double d = 0, q = 0;
    for (int k = 0; k < 3; k++) {
        double at = B.poles * B.angle - k * 2 * M_PI / 3;
        d += 2.0 / 3 * B.i[k] * cos(at);
        q -= 2.0 / 3 * B.i[k] * sin(at);
    }
    return (foc_dq){(float)d, (float)q};
}

/* Against the library of this machine. */
static void test_maths(void) {
    double worst = 0, decay = 0, root = 0;
    for (uint64_t t = 0; t < 1ull << 32; t += 99991) {
        double x = (double)t / 4294967296.0 * 2 * M_PI;
        foc_angle a = foc_sincos((uint32_t)t);
        worst = fmax(worst, fmax(fabs(a.sin - sin(x)), fabs(a.cos - cos(x))));
    }
    BETWEEN("sine and cosine", worst, 0, 1e-6);
    for (double x = -20; x <= 0; x += 0.0007) {
        decay = fmax(decay, fabs(foc_decay((float)x) - exp(x)));
    }
    BETWEEN("decay", decay, 0, 5e-6);
    for (double x = 1e-9; x < 1e9; x *= 1.013) {
        root = fmax(root, fabs(foc_sqrt((float)x) / sqrt(x) - 1));
    }
    BETWEEN("square root", root, 0, 5e-7);
    IS("root of nothing", foc_sqrt(0), 0);
    IS("root of a negative number", foc_sqrt(-1), 0);
    IS("half a turn", foc_turn((float)M_PI) >> 8, 0x7fffff);

    /* What the modulation makes between two phases is what was asked for, up to bus / sqrt 3. */
    double off = 0, low = 1, high = 0;
    for (int i = 0; i < 360; i++) {
        double x = i * DEG, v = 24 / sqrt(3) * 0.9999;
        float duty[3];
        foc_modulate((foc_ab){(float)(v * cos(x)), (float)(v * sin(x))}, 24, duty);
        for (int k = 0; k < 3; k++) {
            int n = (k + 1) % 3;
            double want = v * (cos(x - k * 2 * M_PI / 3) - cos(x - n * 2 * M_PI / 3));
            off = fmax(off, fabs((duty[k] - duty[n]) * 24 - want));
            low = fmin(low, duty[k]);
            high = fmax(high, duty[k]);
        }
    }
    BETWEEN("voltage between two phases", off, 0, 1e-4);
    BETWEEN("lowest duty", low, 0, 0.01);
    BETWEEN("highest duty", high, 0.99, 1);
}

/* What the difference equation in foc.h says, with the exact shares: the voltage before counts for
 * d of the period and fades during the rest of it. */
typedef struct {
    double g, old, new, now, before, ordered;
} formula;

static formula formula_for(double ohms, double henries, double delay) {
    double whole = 1 - exp(-ohms / henries / B.hertz), rest = exp(-ohms / henries / B.hertz * (1 - delay));
    return (formula){.g = 1 / pow(1 + sqrt(delay), 2), .old = (rest - (1 - whole)) / whole, .new = (1 - rest) / whole};
}

static void formula_step(formula *f, double aim) {
    double next = f->now + f->g * (f->old * (f->ordered - f->before) + f->new *(aim - f->now));
    f->before = f->now;
    f->now = next;
    f->ordered = aim;
}

/* The current after a step is what the difference equation in foc.h says, whatever the motor. */
static void step_of(double ohms, double henries, double delay) {
    start(true);
    B.delay = delay;
    B.ohms = ohms;
    B.henries = henries;
    B.blocked = true;
    B.counts = 1 << 30; /* the formula knows no steps of the timer */
    B.winding_k_w = B.housing_k_w = 0;
    joint_config c = bench_config(&B);
    c.winding_k_w = 0;
    joint_calibration m = bench_truth(&B);
    joint_init(&J, &c, &m);
    wake();
    const double aim = 2;
    amps(0, aim);
    formula f = formula_for(ohms, henries, delay);
    double worst = 0, highest = 0;
    for (int k = 0; k < 60; k++) {
        /* The value at the moment of sample k, before that period begins. */
        double got = true_amps().q;
        worst = fmax(worst, fabs(got - f.now));
        highest = fmax(highest, got);
        formula_step(&f, aim);
        bench_step(&B, &J);
    }
    BETWEEN("off the formula, A", worst, 0, 0.01 * aim);
    BETWEEN("highest, A", highest, 0.99 * aim, 1.005 * aim);
    NEAR("at the end", true_amps().q, aim, 0.001);
}

static void test_step(void) {
    step_of(0.047, 28.6e-6, 0.5);
    step_of(0.047, 28.6e-6, 1);
    step_of(0.05, 20e-6, 0.5);
    step_of(0.9, 600e-6, 0.5);
    step_of(1.62, 780e-6, 1);
}

/* 20 A at once: the voltage of the supply does not suffice for the formula, and nothing swings
 * over because of it. */
static void test_large_step(void) {
    start(true);
    B.blocked = true;
    B.henries = 400e-6;
    joint_calibration m = bench_truth(&B);
    joint_config c = bench_config(&B);
    joint_init(&J, &c, &m);
    wake();
    amps(0, 20);
    double highest = 0;
    int there = 0;
    for (int k = 0; k < 200; k++) {
        bench_step(&B, &J);
        highest = fmax(highest, true_amps().q);
        there += true_amps().q < 0.9 * 18;
    }
    BETWEEN("highest, A", highest, 19.9, 20.4);
    /* L di/dt = v - R i with v = 0.9 bus / sqrt 3 */
    double tau = 400e-6 / B.ohms, most = 0.9 * 24 / sqrt(3) / B.ohms;
    double fastest = -tau * log(1 - 16.2 / most) / 50e-6;
    BETWEEN("periods to 16.2 A", there, fastest, fastest + 6);
}

/* Torque is kt times current times ratio. */
static void stall_at(double nm, double at) {
    start(false);
    B.angle = at;
    for (int i = 0; i < AGES; i++) {
        B.late[i] = at;
    }
    wake();
    B.blocked = true;
    torque(nm);
    bench_run(&B, &J, 0.05);
    double sum = 0, told = 0;
    for (int i = 0; i < 2000; i++) {
        bench_run(&B, &J, 1 / B.hertz);
        sum += B.torque * B.ratio / 2000;
        told += J.torque / 2000;
    }
    NEAR("torque at stall, Nm", sum, nm, 0.05);
    NEAR("torque that the joint tells, Nm", told, nm, 0.01);
    foc_dq i = true_amps();
    NEAR("current, A", hypot(i.d, i.q), fabs(nm) / B.ratio / B.kt, 0.05);
    IS("running", J.state, JOINT_RUNNING);
}

static void test_stall(void) {
    for (int k = 0; k < 6; k++) {
        stall_at(4, k * 0.4);
    }
    stall_at(-7.5, 1);
    stall_at(0.5, 2);
}

/* A motor at constant speed: the delays of encoder and loop turn the field by 0.5 rad here,
 * and none of it may remain. */
static void test_speed(void) {
    start(false);
    B.friction = B.cogging = 0;
    B.load_inertia = 0;
    B.inertia = 1; /* so heavy that nothing changes the speed */
    joint_config c = bench_config(&B);
    c.speed_max = 1000;
    joint_calibration m = bench_truth(&B);
    joint_init(&J, &c, &m);
    B.speed = 300;
    bench_run(&B, &J, 0.1);
    NEAR("speed of the joint, rad/s", J.speed, B.speed / B.ratio, 0.01);
    for (int back = 0; back < 2; back++) {
        torque(back ? -4 : 4);
        bench_run(&B, &J, 0.1);
        double sum = 0, d = 0;
        for (int i = 0; i < 2000; i++) {
            bench_run(&B, &J, 1 / B.hertz);
            sum += B.torque * B.ratio / 2000;
            d += true_amps().d / 2000;
        }
        NEAR("torque, Nm", sum, back ? -4 : 4, 0.05);
        BETWEEN("current along the magnets, A", d, -0.5, 0.5);
    }
    IS("running", J.state, JOINT_RUNNING);
}

/* The same formula while the field turns by 10 degrees per period: only if the voltage is meant
 * for the angle that the rotor has reached by then, and the induced voltage is there from the
 * first period on. */
static void test_step_at_speed(void) {
    start(true);
    B.load_inertia = 0;
    B.inertia = 1;
    B.counts = 1 << 30;
    B.encoder_bits = 24;
    joint_config c = bench_config(&B);
    c.speed_max = 1000;
    joint_calibration m = bench_truth(&B);
    joint_init(&J, &c, &m);
    B.speed = 500;
    bench_run(&B, &J, 0.1);
    amps(0, 0);
    double kick = 0;
    for (int k = 0; k < 200; k++) {
        bench_step(&B, &J);
        kick = fmax(kick, hypot(true_amps().d, true_amps().q));
    }
    BETWEEN("current when the bridge comes on, A", kick, 0, 0.5);
    const double aim = 8;
    formula f = formula_for(B.ohms, B.henries, B.delay);
    double rest = true_amps().q, worst = 0, across = 0;
    amps(0, aim);
    for (int k = 0; k < 60; k++) {
        worst = fmax(worst, fabs(true_amps().q - rest - f.now));
        across = fmax(across, fabs(true_amps().d));
        formula_step(&f, aim);
        bench_step(&B, &J);
    }
    BETWEEN("off the formula, A", worst, 0, 0.05 * aim);
    BETWEEN("along the magnets meanwhile, A", across, 0, 0.1 * aim);
}

/* Calibration knows nothing and finds what the motor was built with. */
static void calibration(bool back, double bent, double delay) {
    start(false);
    B.delay = delay;
    B.encoder_back = back;
    B.encoder_bent = bent;
    B.encoder_noise = 0.03 * DEG;
    joint_config c = bench_config(&B);
    joint_init(&J, &c, 0);
    bench_run(&B, &J, 0.06);
    joint_command run = {.kind = JOINT_COMMAND_AMPS};
    IS("runs without calibration", joint_order(&J, &run), false);
    IS("starts", joint_calibrate(&J), true);
    double seconds = 0;
    for (; J.state == JOINT_CALIBRATING && seconds < 20; seconds += 0.01) {
        bench_run(&B, &J, 0.01);
    }
    IS("fault", J.fault, JOINT_FINE);
    IS("done", J.state, JOINT_OFF);
    BETWEEN("seconds", seconds, 1, 10);
    joint_calibration want = bench_truth(&B);
    IS("valid", J.motor.valid, true);
    IS("pole pairs", J.motor.poles, want.poles);
    IS("direction", J.motor.direction, want.direction);
    NEAR("resistance, ohm", J.motor.ohms, want.ohms, 0.05);
    NEAR("inductance, H", J.motor.henries, want.henries, 0.05);
    NEAR("dead time, s", J.motor.dead_s, want.dead_s, 0.15);
    /* The electrical angle over a whole turn of the rotor. */
    bench_run(&B, &J, 0.06);
    double worst = 0, angle = B.angle;
    B.encoder_noise = 0;
    for (int i = 0; i < 97; i++) {
        B.angle = angle + i * 2 * M_PI / 97;
        for (int k = 0; k < AGES; k++) {
            B.late[k] = B.angle;
        }
        B.speed = 0;
        J.seen = false;
        J.settled = 0;
        bench_step(&B, &J);
        uint32_t at = (uint32_t)J.rotor.at * J.motor.poles + J.motor.offset;
        double off = (double)(int32_t)(at - foc_turn((float)remainder(B.angle * B.poles, 2 * M_PI)));
        worst = fmax(worst, fabs(off) / 4294967296.0 * 360);
    }
    /* cos 6 degrees = 0.995 */
    BETWEEN("electrical angle is off by, degrees", worst, 0, 6);
}

static void test_calibration(void) {
    calibration(false, 0.6 * DEG, 0.5);
    calibration(true, 0.6 * DEG, 1);
    calibration(false, 2.5 * DEG, 0.75);
}

/* Relays that brake at rest have their contacts in two of the three wires: up to 0.1 ohm each, twice what the
 * winding has. The field of the first two steps stands on u, so what it meets is u and behind it v beside w. */
static void test_calibration_contacts(void) {
    for (int k = 1; k <= 2; k++) {
        start(false);
        B.contact = 0.05 * k;
        joint_config c = J.config;
        joint_init(&J, &c, 0);
        bench_run(&B, &J, 0.06);
        IS("starts", joint_calibrate(&J), true);
        for (int i = 0; J.state == JOINT_CALIBRATING && i < 2000; i++) {
            bench_run(&B, &J, 0.01);
        }
        IS("fault", J.fault, JOINT_FINE);
        IS("pole pairs", J.motor.poles, B.poles);
        double v = B.ohms + B.on_ohms, w = v + B.contact;
        NEAR("resistance, ohm", J.motor.ohms, (w + v * w / (v + w)) / 1.5, 0.05);
        NEAR("inductance, H", J.motor.henries, B.henries, 0.1);
        /* With what it found it gives the torque that is asked for. */
        bench_run(&B, &J, 0.06);
        double at = B.encoder_at / (2 * M_PI);
        IS("reference", joint_reference(&J, (float)bench_position(&B), (uint32_t)(at * 4294967296.0)), true);
        B.blocked = true;
        torque(3);
        double mean = 0;
        bench_run(&B, &J, 0.2);
        for (int i = 0; i < 1000; i++) {
            bench_run(&B, &J, 1 / B.hertz);
            mean += B.torque * B.ratio / 1000;
        }
        IS("running", J.state, JOINT_RUNNING);
        NEAR("torque, Nm", mean, 3, 0.03);
    }
}

static joint_fault calibration_fault(void) {
    joint_config c = J.config;
    c.failed = JOINT_COAST;
    joint_init(&J, &c, 0);
    bench_run(&B, &J, 0.06);
    joint_calibrate(&J);
    for (int i = 0; J.state == JOINT_CALIBRATING && i < 2000; i++) {
        bench_run(&B, &J, 0.01);
    }
    IS("not valid", J.motor.valid, false);
    IS("bridge off", B.next.on, false);
    return J.fault;
}

static void test_calibration_faults(void) {
    start(false);
    B.open = true;
    IS("phase v is open", calibration_fault(), JOINT_NO_MOTOR);
    start(false);
    B.blocked = true;
    IS("rotor is blocked", calibration_fault(), JOINT_NO_TURN);
    start(false);
    J.config.poles = 14;
    IS("another motor", calibration_fault(), JOINT_WRONG_MOTOR);
    start(false);
    B.encoder_gone = true;
    IS("no encoder", calibration_fault(), JOINT_ENCODER);
    start(false);
    B.amps_zero[1] = 9;
    IS("an amplifier is broken", calibration_fault(), JOINT_OFFSETS);
}

/* Stiffness and damping make an inertia a pendulum: x = 1 - e^(-a t) (cos w t + a/w sin w t). */
static void test_impedance(void) {
    start(false);
    B.friction = B.cogging = B.viscous = B.encoder_bent = 0;
    wake();
    const double kp = 20, kd = 0.6, aim = 0.1;
    double inertia = B.load_inertia + B.inertia * B.ratio * B.ratio;
    double a = kd / (2 * inertia), w = sqrt(kp / inertia - a * a);
    place(aim, kp, kd);
    double worst = 0, highest = 0;
    for (int k = 0; k < 10000; k++) {
        double t = k / B.hertz;
        double want = aim * (1 - exp(-a * t) * (cos(w * t) + a / w * sin(w * t)));
        worst = fmax(worst, fabs(bench_position(&B) - want));
        highest = fmax(highest, bench_position(&B));
        bench_run(&B, &J, 1 / B.hertz);
    }
    BETWEEN("off the formula, rad", worst, 0, 0.03 * aim);
    NEAR("overshoot", highest / aim - 1, exp(-a * M_PI / w), 0.05);
    BETWEEN("where it stays, rad", bench_position(&B), aim - 0.0005, aim + 0.0005);
}

static void test_limits(void) {
    /* A torque without end: the speed stays below its limit, the position within its range. */
    start(false);
    wake();
    J.config.speed_max = 5;
    torque(3);
    double fastest = 0;
    for (int i = 0; i < 60; i++) {
        bench_run(&B, &J, 0.01);
        fastest = fmax(fastest, B.speed / B.ratio);
    }
    BETWEEN("speed, rad/s", fastest, 4, 5.1);
    /* From 5 rad/s only friction stops it there: 4 mNm at the rotor, 60 mNm at the joint. */
    place(99, 60, 1.5);
    bench_run(&B, &J, 2);
    NEAR("no further than the range, rad", bench_position(&B), J.config.high, 0.01);
    IS("running", J.state, JOINT_RUNNING);
    torque(3);
    bench_run(&B, &J, 0.3);
    BETWEEN("no torque leads out of it, rad", bench_position(&B), J.config.high - 0.01, J.config.high + 0.05);

    start(false);
    wake();
    B.blocked = true;
    joint_command c = {.kind = JOINT_COMMAND_TORQUE, .torque = 5, .limit = 1};
    IS("order", joint_order(&J, &c), true);
    bench_run(&B, &J, 0.1);
    NEAR("limit of the command, Nm", J.torque, 1, 0.05);
    torque(1000);
    bench_run(&B, &J, 0.1);
    foc_dq i = true_amps();
    NEAR("limit of the current, A", hypot(i.d, i.q), 20, 0.05);

    float none = NAN;
    c.torque = none;
    IS("no number", joint_order(&J, &c), false);
    c = (joint_command){.kind = JOINT_COMMAND_TORQUE, .kp = -1, .limit = 1};
    IS("negative stiffness", joint_order(&J, &c), false);
}

/* 18 A into a rotor that cannot turn: the current goes back before the winding is too hot, also if a
 * single phase carries most of it. The housing warms up ten times faster than the real one, so
 * that two minutes show what it does in twenty. */
static void test_blocked(void) {
    for (int k = 0; k < 2; k++) {
        start(false);
        B.housing_s /= 10;
        double at = k * M_PI / 6 / B.poles;
        B.angle = at;
        for (int i = 0; i < AGES; i++) {
            B.late[i] = at;
        }
        wake();
        B.blocked = true;
        torque(7.5);
        double peak = 0;
        for (int i = 0; i < 1200 && J.state == JOINT_RUNNING; i++) {
            bench_run(&B, &J, 0.1);
            joint_temperatures(&J, 40, (float)(B.air + B.housing));
            peak = i == 10 ? hypot(true_amps().d, true_amps().q) : peak;
        }
        NEAR("a second at full current, A", peak, 7.5 / 15 / B.kt, 0.05);
        IS("still holds", J.state, JOINT_RUNNING);
        BETWEEN("hottest winding, C", B.hottest, 90, 110);
        BETWEEN("torque that is left, Nm", J.torque, 1, 7);
        double real = B.air + B.housing + fmax(B.warm[0], fmax(B.warm[1], B.warm[2]));
        BETWEEN("calculated winding is off by, K", J.winding_c - real, -2, 2);
    }
    start(false);
    wake();
    torque(1);
    joint_temperatures(&J, 101, 30);
    IS("board", J.fault, JOINT_TOO_HOT);
    start(false);
    wake();
    torque(1);
    joint_temperatures(&J, NAN, 30);
    IS("broken thermometer", J.fault, JOINT_NO_THERMOMETER);
}

static void test_encoder(void) {
    for (int k = 0; k < 2; k++) {
        start(false);
        J.config.failed = k ? JOINT_DAMP : JOINT_COAST;
        wake();
        torque(2);
        bench_run(&B, &J, 0.05);
        double speed = B.speed;
        BETWEEN("moves, rad/s", speed / B.ratio, 1, 20);
        B.encoder_gone = true;
        double before = B.seconds;
        while (J.state == JOINT_RUNNING && B.seconds < before + 1) {
            bench_run(&B, &J, 1 / B.hertz);
        }
        IS("pulled off", J.fault, JOINT_ENCODER);
        BETWEEN("seen after, s", B.seconds - before, 0, 0.001);
        bench_run(&B, &J, 0.05);
        IS("reference is lost", J.referenced, false);
        /* The short brakes without knowing the angle. */
        BETWEEN("share of the speed after 50 ms", B.speed / speed, k ? -0.01 : 0.5, k ? 0.2 : 1);
        IS("bridge", B.next.on, k == 1);
        B.encoder_gone = false;
        joint_clear(&J);
        bench_run(&B, &J, 0.06);
        torque(0);
        bench_run(&B, &J, 0.1);
        IS("runs again", J.state, JOINT_RUNNING);
    }
    /* A few bad readings do no harm. */
    start(false);
    wake();
    place(0.5, 60, 1.5);
    for (int i = 0; i < 20000; i++) {
        B.encoder_gone = i % 20 < 5;
        bench_run(&B, &J, 1 / B.hertz);
    }
    IS("every fourth reading is bad", J.state, JOINT_RUNNING);
    BETWEEN("position, rad", bench_position(&B), 0.49, 0.51);
    /* The shaft turns already when the firmware wakes up, or when the encoder comes back: 200 turns in a second either
     * way, as somebody turns it from outside, are not taken for rest. */
    for (int k = 0; k < 4; k++) {
        start(false);
        B.speed = k % 2 ? -1257 : 1257;
        bench_run(&B, &J, 0.01);
        if (k > 1) {
            B.encoder_gone = true;
            bench_run(&B, &J, 0.005);
            B.encoder_gone = false;
            bench_run(&B, &J, 0.01);
        }
        BETWEEN("still turns, rad/s", fabs(B.speed), 1000, 1257);
        BETWEEN("share of the speed that is told", J.speed / (B.speed / B.ratio), 0.99, 1.01);
    }
}

/* The magnet has turned by half an electrical turn: every torque pushes the wrong way, and a
 * position would run away faster and faster. */
static void test_angle(void) {
    for (int k = 0; k < 2; k++) {
        start(false);
        wake();
        double from = bench_position(&B);
        B.slip = M_PI / B.poles;
        J.seen = false;
        bench_run(&B, &J, 0.01);
        J.referenced = true;
        J.home = J.rotor.at;
        place(0.2, 60, 1.5);
        double fastest = 0;
        for (int i = 0; i < 2000; i++) {
            bench_run(&B, &J, 0.0005);
            fastest = fmax(fastest, fabs(B.speed / B.ratio));
        }
        IS("noticed", J.fault, JOINT_ANGLE);
        BETWEEN("fastest, rad/s", fastest, 0, 12);
        BETWEEN("way it went, rad", fabs(bench_position(&B) - from), 0, 1);
        BETWEEN("stands, rad/s", fabs(B.speed), 0, 0.5);
    }
}

/* A supply that takes nothing back, and a load that is stopped from full speed. */
static void test_braking(void) {
    double volts[2];
    for (int k = 0; k < 2; k++) {
        start(false);
        B.gives_only = true;
        B.load_inertia = 0.3;
        J.config.volts_soft = k ? 26 : 28.99f;
        J.config.volts_max = k ? 30 : 1000;
        wake();
        B.speed = 15 * B.ratio;
        J.seen = false;
        joint_command c = {.kind = JOINT_COMMAND_TORQUE, .kd = 5, .limit = 6};
        bench_run(&B, &J, 0.01);
        IS("order", joint_order(&J, &c), true);
        bench_run(&B, &J, 3);
        volts[k] = B.highest_bus;
        BETWEEN("stands, rad/s", fabs(B.speed) / B.ratio, 0, 0.1);
        IS("running", J.state, JOINT_RUNNING);
    }
    BETWEEN("supply without the limit, V", volts[0], 35, 1000);
    BETWEEN("supply with it, V", volts[1], 26, 29.5);

    /* Somebody else on the supply drives it up. */
    start(false);
    wake();
    torque(1);
    B.volts = 32;
    bench_run(&B, &J, 0.05);
    IS("too high", J.fault, JOINT_OVERVOLTAGE);
    start(false);
    wake();
    torque(1);
    B.volts = 5;
    bench_run(&B, &J, 0.05);
    IS("too low", J.fault, JOINT_UNDERVOLTAGE);
}

/* 24 V behind a long cable: full power would pull the supply down to nothing. */
static void test_weak_supply(void) {
    start(false);
    B.supply_ohms = 1.5;
    B.load_inertia = 0.3;
    J.config.volts_min = 14;
    wake();
    torque(7.5);
    double lowest = 99;
    for (int i = 0; i < 4000; i++) {
        bench_run(&B, &J, 0.0005);
        lowest = fmin(lowest, B.bus);
    }
    BETWEEN("lowest supply, V", lowest, 13.5, 16);
    IS("running", J.state, JOINT_RUNNING);
    BETWEEN("speed, rad/s", B.speed / B.ratio, 5, 25);
}

static void silence_with(joint_reaction r, double load) {
    start(false);
    B.load_torque = load;
    J.config.silent = r;
    wake();
    place(0.3, 60, 1.5);
    bench_run(&B, &J, 1);
    double from = bench_position(&B), when = B.seconds;
    while (J.state == JOINT_RUNNING && B.seconds < when + 1) {
        bench_step(&B, &J);
    }
    NEAR("patience, s", B.seconds - when, 0.1, 0.01);
    IS("fault", J.fault, JOINT_SILENCE);
    for (int i = 0; i < 10000; i++) {
        bench_step(&B, &J);
    }
    double fell = fabs(bench_position(&B) - from), speed = fabs(B.speed / B.ratio);
    switch (r) {
    case JOINT_HOLD:
        /* 1 Nm on 60 Nm/rad more than before */
        BETWEEN("holds, rad", fell, 0, 0.04);
        BETWEEN("speed, rad/s", speed, 0, 0.01);
        break;
    case JOINT_DAMP:
        /* 1 Nm less friction on 1 Nm s/rad */
        BETWEEN("sinks, rad/s", speed, 0.7, 1.1);
        break;
    case JOINT_BRAKE: {
        /* Shorted, 3/2 (flux poles)^2 / R brakes: 1 Nm less friction. */
        double b = B.kt * B.kt / 1.5 / (B.ohms + B.on_ohms) * B.ratio * B.ratio;
        NEAR("sinks, rad/s", speed, (load - B.friction * B.ratio) / b, 0.15);
        break;
    }
    case JOINT_COAST:
        BETWEEN("falls, rad/s", speed, 5, 100);
        break;
    }
    joint_command c = {.kind = JOINT_COMMAND_TORQUE, .limit = 1};
    IS("takes orders before it is cleared", joint_order(&J, &c), false);
    joint_clear(&J);
    IS("cleared", J.state, JOINT_OFF);
    bench_step(&B, &J);
    IS("bridge", B.next.on, false);
}

static void test_silence(void) {
    silence_with(JOINT_HOLD, 1);
    silence_with(JOINT_DAMP, 1);
    silence_with(JOINT_BRAKE, 1);
    silence_with(JOINT_COAST, 1);
}

/* What waits until the duties are written changes nothing but the moment of its faults. */
static void test_rest(void) {
    double at[2], amps[2], angle[2], warm[2];
    for (int rests = 0; rests < 2; rests++) {
        start(false);
        B.rests = rests;
        B.load_torque = 1;
        wake();
        place(0.3, 60, 1.5);
        bench_run(&B, &J, 1);
        amps[rests] = J.amps.q;
        angle[rests] = B.angle;
        warm[rests] = J.warm[0];
        while (J.state == JOINT_RUNNING && B.seconds < 5) {
            bench_step(&B, &J);
        }
        at[rests] = B.seconds * B.hertz;
        IS("fault", J.fault, JOINT_SILENCE);
    }
    IS("current", amps[0] == amps[1] && amps[0] != 0, true);
    IS("angle", angle[0] == angle[1], true);
    IS("heat", warm[0] == warm[1] && warm[0] > 0, true);
    BETWEEN("periods earlier", at[0] - at[1], -0.01, 1.01);
}

/* The short of a fast motor would carry flux * w / sqrt(R^2 + (w L)^2) = 80 A. */
static void test_fast_brake(void) {
    start(false);
    B.load_inertia = 0;
    B.inertia = 2e-3;
    J.config.silent = JOINT_BRAKE;
    J.config.speed_max = 1000;
    wake();
    B.speed = 600;
    J.seen = false;
    bench_step(&B, &J);
    bench_run(&B, &J, 0.01);
    torque(0);
    J.silence = 10000;
    bench_step(&B, &J);
    bench_step(&B, &J);
    IS("fault", J.fault, JOINT_SILENCE);
    B.highest_amps = 0;
    for (int i = 0; i < 20000; i++) {
        bench_step(&B, &J);
    }
    BETWEEN("highest current, A", B.highest_amps, 20, 45);
    /* Friction alone takes 13 rad/s. */
    BETWEEN("speed after a second, rad/s", B.speed, 0, 450);
}

/* Shorted and let go again and again, a motor and its bridge are a boost converter. */
static void test_brake_pumps_nothing(void) {
    static const joint_fault why[] = {JOINT_ENCODER, JOINT_ANGLE, JOINT_OVERVOLTAGE, JOINT_UNDERVOLTAGE, JOINT_TOO_HOT};
    static const char *const name[] = {"encoder: highest supply, V", "angle: highest supply, V",
                                       "too high: highest supply, V", "too low: highest supply, V",
                                       "too hot: highest supply, V"};
    for (int k = 0; k < 5; k++) {
        start(false);
        B.gives_only = true;
        B.load_inertia = 0.1;
        /* The smoothing of the angle is not what this is about. */
        B.speed = 20 * B.ratio;
        J.seen = false;
        wake();
        torque(0);
        bench_run(&B, &J, 0.002);
        J.state = JOINT_FAULT;
        J.fault = why[k];
        if (why[k] == JOINT_TOO_HOT) {
            J.amps_allowed = 0;
        }
        B.highest_amps = B.highest_bus = 0;
        double before = B.speed;
        bench_run(&B, &J, 1);
        BETWEEN(name[k], B.highest_bus, 23, 32);
        /* 1.5 times the current of one phase while the driver looks away: far below what demagnetizes. */
        BETWEEN("highest current, A", B.highest_amps, 0, 45);
        if (why[k] == JOINT_OVERVOLTAGE || why[k] == JOINT_UNDERVOLTAGE) {
            BETWEEN("slower after a second", B.speed / before, 0, 0.6);
        }
    }
}

/* All the torque there is against all the speed there is, into a supply that takes nothing back. */
static void test_full_stop(void) {
    static const double inertia[] = {0.02, 0.1, 0.3};
    for (int k = 0; k < 3; k++) {
        start(false);
        B.gives_only = true;
        B.load_inertia = inertia[k];
        J.config.volts_soft = 27;
        J.config.volts_max = 32;
        wake();
        B.speed = 20 * B.ratio;
        J.seen = false;
        bench_run(&B, &J, 0.01);
        joint_command c = {.kind = JOINT_COMMAND_TORQUE, .kd = 40, .limit = 8};
        IS("order", joint_order(&J, &c), true);
        /* Nothing but the windings takes the energy: 3/2 R I^2 with all the current along the magnets, less
         * of it as the speed goes down. */
        double joules = 0.5 * inertia[k] * 20 * 20, watts = 1.5 * (B.ohms + B.on_ohms) * 20 * 20;
        bench_run(&B, &J, 2 * joules / watts + 0.1);
        IS("runs on", J.state, JOINT_RUNNING);
        BETWEEN("highest supply, V", B.highest_bus, 27, 32);
        BETWEEN("stands, rad/s", fabs(B.speed) / B.ratio, 0, 0.1);
    }
}

/* A supply that gives 3 A and not more. */
static void test_supply_gives_way(void) {
    start(false);
    B.most_amps = 3;
    B.load_inertia = 1;
    wake();
    torque(8);
    double lowest = 99;
    for (int i = 0; i < 20000; i++) {
        bench_run(&B, &J, 1 / B.hertz);
        lowest = fmin(lowest, B.bus);
    }
    /* The gate driver goes out between 5.4 and 5.8 V. */
    BETWEEN("lowest supply, V", lowest, 7, 24);
}

/* What still can do harm does it after a fault too. */
static void test_faults_after_a_fault(void) {
    start(false);
    J.config.silent = JOINT_HOLD;
    wake();
    B.load_torque = 2;
    torque(2);
    bench_run(&B, &J, 0.02);
    J.silence = 1000000;
    bench_step(&B, &J);
    IS("silence", J.fault, JOINT_SILENCE);
    bench_run(&B, &J, 0.05);
    IS("holds", B.next.on, true);
    B.amps_zero[2] += 45;
    bench_run(&B, &J, 0.005);
    IS("lets go of what draws too much", B.next.on, false);
    IS("and says so", J.fault, JOINT_OVERCURRENT);
}

static void test_shorts(void) {
    start(false);
    wake();
    torque(2);
    bench_run(&B, &J, 0.01);
    B.ground = true;
    bench_step(&B, &J);
    bench_step(&B, &J);
    IS("phase to ground", J.fault, JOINT_OVERCURRENT);
    IS("bridge", B.next.on, false);
    J.config.failed = JOINT_BRAKE;
    bench_run(&B, &J, 0.1);
    IS("bridge stays off", B.next.on, false);

    /* An amplifier that says half of what flows. */
    start(false);
    wake();
    B.blocked = true;
    torque(4);
    B.amps_gain[1] = 0.5;
    B.amps_gain[2] = 0.5;
    B.angle += 0.1;
    bench_run(&B, &J, 0.05);
    IS("amplifiers", J.fault, JOINT_SHUNTS);
}

/* The hardware takes the gate driver's enable away and gives it back. */
static void test_asleep(void) {
    start(false);
    B.asleep = true;
    bench_run(&B, &J, 0.1);
    IS("asleep from the start", J.state, JOINT_OFF);
    IS("no commands", joint_order(&J, &(joint_command){.kind = JOINT_COMMAND_TORQUE, .limit = 1}), false);
    B.asleep = false;
    wake();
    NEAR("zero of u, A", J.zero[0], 0.7, 0.05);
    torque(2);
    bench_run(&B, &J, 0.02);
    IS("runs", J.state, JOINT_RUNNING);
    B.asleep = true;
    bench_step(&B, &J);
    IS("stopped within a period", J.fault, JOINT_STOPPED);
    IS("bridge", B.next.on, false);
    B.asleep = false;
    J.config.failed = JOINT_HOLD;
    J.config.silent = JOINT_HOLD;
    bench_run(&B, &J, 0.1);
    IS("still stopped when it is back", J.state, JOINT_FAULT);
    IS("bridge stays off", B.next.on, false);
    joint_clear(&J);
    wake();
    torque(2);
    bench_run(&B, &J, 0.01);
    IS("goes on when it is told to", J.state, JOINT_RUNNING);

    /* Of two ways to stop one does not work. */
    joint_command off = {.kind = JOINT_COMMAND_OFF};
    joint_order(&J, &off);
    bench_run(&B, &J, 0.01);
    joint_sense in;
    joint_drive out;
    bench_sense(&B, &in);
    in.unguarded = true;
    joint_step(&J, &in, &out);
    IS("unguarded", J.fault, JOINT_UNGUARDED);
    joint_clear(&J);
    joint_step(&J, &in, &out);
    IS("for as long as this is so", J.fault, JOINT_UNGUARDED);
    IS("bridge", out.on, false);
    joint_clear(&J);
    wake();
    torque(2);
    bench_run(&B, &J, 0.01);
    IS("goes on when it is over", J.state, JOINT_RUNNING);

    /* A joint that holds after silence lets go, and does not begin again by itself. */
    J.silence = 1000000;
    bench_step(&B, &J);
    IS("silence", J.fault, JOINT_SILENCE);
    IS("holds", B.next.on, true);
    B.asleep = true;
    bench_step(&B, &J);
    B.asleep = false;
    bench_run(&B, &J, 0.05);
    IS("holds no more", B.next.on, false);
}

static void test_reference(void) {
    /* The rotor alone does not know which of 15 turns it is in. */
    start(false);
    B.angle = 2.2 * 15;
    for (int i = 0; i < AGES; i++) {
        B.late[i] = B.angle;
    }
    bench_run(&B, &J, 0.06);
    joint_command c = {.kind = JOINT_COMMAND_TORQUE, .kp = 1, .limit = 1};
    IS("a position without reference", joint_order(&J, &c), false);
    double turn = B.encoder_at / (2 * M_PI);
    /* 0.1 rad beside the truth; half a turn of the rotor is 0.21. */
    IS("reference", joint_reference(&J, 2.3f, (uint32_t)(turn * 4294967296.0)), true);
    bench_step(&B, &J);
    NEAR("position, rad", J.position, 2.2, 0.001);
    IS("a position with it", joint_order(&J, &c), true);
    IS("a reference while running", joint_reference(&J, 0, 0), false);

    start(false);
    J.config.reversed = true;
    J.joint_per_motor = -J.joint_per_motor;
    wake();
    place(0.4, 60, 1.5);
    bench_run(&B, &J, 1);
    NEAR("reversed, rad", bench_position(&B), -0.4, 0.02);
    NEAR("reversed as it says, rad", J.position, 0.4, 0.02);
}

/* Anything at any time: nothing that is undefined, no current beyond what trips. */
static void test_anything(void) {
    start(false);
    bench dice = {.dice = 7};
    for (int round = 0; round < 3000; round++) {
        float x[8];
        for (int i = 0; i < 8; i++) {
            x[i] = (float)(bench_random(&dice) * pow(10, 2 * bench_random(&dice)));
        }
        int what = (int)(fabs(bench_random(&dice)) * 8);
        joint_command c = {
            what & 1 ? JOINT_COMMAND_TORQUE : JOINT_COMMAND_AMPS, x[0], x[1], x[2], x[3], x[4], x[5], {x[6], x[7]}};
        switch (what) {
        case 0:
        case 1:
        case 2:
        case 3:
            joint_order(&J, &c);
            break;
        case 4:
            joint_reference(&J, x[0], (uint32_t)dice.dice);
            break;
        case 5:
            joint_temperatures(&J, x[0], x[1]);
            break;
        case 6:
            B.encoder_gone = !B.encoder_gone;
            break;
        case 7:
            joint_calibrate(&J);
            break;
        case 8:
            B.volts = 5 + fabs(x[0]);
            B.volts = B.volts > 35 ? 24 : B.volts;
            break;
        default:
            joint_clear(&J);
            J.motor = bench_truth(&B);
            break;
        }
        bench_run(&B, &J, 0.003);
        if (!(B.highest_amps < 60) || !(B.highest_bus < 45)) {
            break;
        }
    }
    BETWEEN("highest current, A", B.highest_amps, 1, 60);
    BETWEEN("highest supply, V", B.highest_bus, 24, 45);
}

int main(int count, char **names) {
    static const struct {
        const char *name;
        void (*run)(void);
    } all[] = {
        {"maths", test_maths},
        {"step", test_step},
        {"large-step", test_large_step},
        {"stall", test_stall},
        {"speed", test_speed},
        {"step-at-speed", test_step_at_speed},
        {"calibration", test_calibration},
        {"calibration-contacts", test_calibration_contacts},
        {"calibration-faults", test_calibration_faults},
        {"impedance", test_impedance},
        {"limits", test_limits},
        {"blocked", test_blocked},
        {"encoder", test_encoder},
        {"angle", test_angle},
        {"braking", test_braking},
        {"weak-supply", test_weak_supply},
        {"silence", test_silence},
        {"rest", test_rest},
        {"fast-brake", test_fast_brake},
        {"brake-pumps-nothing", test_brake_pumps_nothing},
        {"full-stop", test_full_stop},
        {"supply-gives-way", test_supply_gives_way},
        {"faults-after-a-fault", test_faults_after_a_fault},
        {"shorts", test_shorts},
        {"asleep", test_asleep},
        {"reference", test_reference},
        {"anything", test_anything},
        {"wire", test_wire},
        {"node", test_node},
        {"flash", test_flash},
        {"output", test_output},
        {"restore", test_restore},
        {"any-frame", test_any_frame},
    };
    int run = 0;
    for (size_t i = 0; i < sizeof all / sizeof *all; i++) {
        if (count < 2 || strcmp(names[1], all[i].name) == 0) {
            printf("-- %s\n", all[i].name);
            all[i].run();
            run++;
        }
    }
    return failures > 0 || run == 0;
}
