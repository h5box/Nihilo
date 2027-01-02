/* The joint as a node on the bus: `firmware/joint-can`. */
#include "bench.h"
#include "joint_node.h"

static joint J;
static joint_node N;
static bench B;
static joint_stored FLASH;
static uint8_t COUNTER;

static joint_config node_config(const bench *b) {
    joint_config c = bench_config(b);
    c.silent = JOINT_BRAKE;
    return c;
}

static void power_up(const joint_stored *stored) {
    joint_config c = node_config(&B);
    IS("whole flash", joint_node_init(&N, &J, &c, 5, stored), stored != NULL);
}

/* What the main loop does, a thousand times a second. */
static void node_run(double seconds) {
    for (long n = lround(seconds * B.hertz); n > 0; n--) {
        joint_can_frame out;
        bench_step(&B, &J);
        if (n % 20 == 0) {
            joint_node_speaks(&N, &out);
        }
        if (N.save) {
            joint_node_store(&N, &FLASH);
            N.save = false;
        }
    }
}

static uint32_t ask(uint8_t operation, uint16_t index, uint32_t bits, uint8_t *refused) {
    joint_can_frame in, out;
    uint32_t node = N.number;
    joint_can_put_request(&in, (uint8_t)N.number, operation, ++COUNTER, index, bits);
    IS("a reply", joint_node_hear(&N, &in, &out), true);
    IS("its identifier", out.id, 0x280 + node);
    IS("its tag", out.data[1], COUNTER);
    IS("its index", out.data[2] | out.data[3] << 8, index);
    *refused = out.data[0] >> 7;
    IS("its operation", out.data[0] & 0x7f, operation);
    return out.data[4] | out.data[5] << 8 | out.data[6] << 16 | (uint32_t)out.data[7] << 24;
}

static uint32_t good(uint8_t operation, uint16_t index, uint32_t bits) {
    uint8_t refused;
    uint32_t got = ask(operation, index, bits, &refused);
    IS("accepted", refused, 0);
    return got;
}

static uint32_t bad(uint8_t operation, uint16_t index, uint32_t bits) {
    uint8_t refused;
    uint32_t got = ask(operation, index, bits, &refused);
    IS("refused", refused, 1);
    return got;
}

static joint_can_answer say(const joint_can_command *c) {
    joint_can_frame in, out = {0};
    joint_can_answer a = {0};
    joint_can_put_command(&in, (uint8_t)N.number, c);
    IS("an answer", joint_node_hear(&N, &in, &out), true);
    IS("its identifier", out.id, 0x180 + N.number);
    IS("readable", joint_can_get_answer(&out, &a), true);
    return a;
}

/* The bytes come from another program: struct.pack of Python with the layout in docs/JOINT.md,
 * "<BBihhHHH", "<BBihhHbbBB" and "<BBHf". */
void test_wire(void) {
    static const uint8_t command[] = {0x91, 0x01, 0x79, 0x29, 0xed, 0xff, 0x06, 0xff,
                                      0xd2, 0x04, 0x20, 0x03, 0x5d, 0x02, 0x9b, 0x00};
    static const uint8_t answer[] = {0x53, 0x09, 0xd9, 0xef, 0x2f, 0x00, 0xe0, 0xff,
                                     0x3f, 0xfd, 0x67, 0x09, 0xf4, 0x3d, 0x0a, 0x01};
    static const uint8_t request[] = {0x02, 0x77, 0x0d, 0x00, 0x00, 0x00, 0x78, 0x41};
    joint_can_frame f;
    joint_can_command c = {JOINT_CAN_MOVE, 9, -1.234567f, -2.5f, 12.34f, 8, 60.5f, 1.55f}, c2;
    joint_can_put_command(&f, 5, &c);
    IS("identifier", f.id, 0x105);
    IS("length", f.length, sizeof command);
    IS("command", memcmp(f.data, command, sizeof command), 0);
    IS("back", joint_can_get_command(&f, &c2), true);
    NEAR("position", c2.position, c.position, 1e-6);
    NEAR("speed", c2.speed, c.speed, 1e-6);
    NEAR("torque", c2.torque, c.torque, 1e-6);
    NEAR("limit", c2.limit, c.limit, 1e-6);
    NEAR("kp", c2.kp, c.kp, 1e-6);
    NEAR("kd", c2.kd, c.kd, 1e-6);
    joint_can_answer a = {3, 5, 9, 3.141593f, -0.32f, -7.05f, 24.07f, -12, 61, false, true, false, true}, a2;
    joint_can_put_answer(&f, 127, &a);
    IS("identifier", f.id, 0x1ff);
    IS("answer", memcmp(f.data, answer, sizeof answer), 0);
    IS("back", joint_can_get_answer(&f, &a2), true);
    IS("fault", a2.fault, 9);
    IS("counter", a2.counter, 5);
    IS("winding", a2.winding, -12);
    IS("calibrated", a2.calibrated && a2.refused && !a2.warm && !a2.referenced, true);
    joint_can_put_request(&f, 1, JOINT_CAN_WRITE, 0x77, 13, joint_can_bits(15.5f));
    IS("request", f.id == 0x201 && f.length == 8 && memcmp(f.data, request, 8) == 0, true);

    /* What does not fit ends at the end of the range and never on its other side. */
    c = (joint_can_command){JOINT_CAN_MOVE, 0, 1e9f, -1e9f, INFINITY, -5, NAN, 1e9f};
    joint_can_put_command(&f, 5, &c);
    joint_can_get_command(&f, &c2);
    NEAR("position", c2.position, 2147.48, 1e-3);
    NEAR("speed", c2.speed, -327.67, 1e-3);
    NEAR("torque", c2.torque, 327.67, 1e-3);
    IS("limit", c2.limit, 0);
    IS("kp", c2.kp, 0);
    NEAR("kd", c2.kd, 655.35, 1e-3);

    joint_can_put_command(&f, 5, &c);
    f.data[1] = 2;
    IS("another version", joint_can_get_command(&f, &c2), false);
    f.data[1] = 1;
    f.length = 12;
    IS("another length", joint_can_get_command(&f, &c2), false);
}

static void parameters(void) {
    uint8_t refused;
    int found = 0, writable = 0;
    for (uint16_t i = 0; i < 100; i++) {
        joint_can_frame in, out;
        joint_can_put_request(&in, 5, JOINT_CAN_DESCRIBE, 1, i, 0);
        joint_node_hear(&N, &in, &out);
        if (out.data[0] & 0x80) {
            continue;
        }
        found++;
        IS("length", out.length, 48);
        IS("has a name", out.data[24] >= 'a' && out.data[24] <= 'z' && memchr(out.data + 24, 0, 24) != NULL, true);
        uint32_t now = good(JOINT_CAN_READ, i, 0);
        if (out.data[5]) {
            writable++;
            IS("takes what it has", good(JOINT_CAN_WRITE, i, now), now);
            /* A little above the range that it tells. */
            uint32_t bits;
            memcpy(&bits, out.data + 12, 4);
            float high = joint_can_number(bits);
            bits = out.data[4] ? (uint32_t)high + 1 : joint_can_bits(high * 1.001f + 0.001f);
            if (i != 68) { /* an angle, of which each value is one */
                IS("too much", bad(JOINT_CAN_WRITE, i, bits), JOINT_CAN_RANGE);
            }
        } else {
            IS("read only", bad(JOINT_CAN_WRITE, i, now), JOINT_CAN_READ_ONLY);
        }
    }
    IS("parameters", found, 43);
    IS("to be written", writable, 35);
    IS("unknown parameter", bad(JOINT_CAN_READ, 999, 0), JOINT_CAN_UNKNOWN);
    IS("unknown operation", bad(77, 2, 0), JOINT_CAN_UNKNOWN);
    IS("unknown action", bad(JOINT_CAN_DO, 99, 0), JOINT_CAN_UNKNOWN);
    IS("no number", bad(JOINT_CAN_WRITE, 3, joint_can_bits(NAN)), JOINT_CAN_RANGE);
    /* Right alone, wrong together: the lower end above the upper one. */
    IS("range the wrong way round", bad(JOINT_CAN_WRITE, 5, joint_can_bits(4)), JOINT_CAN_RANGE);
    ask(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0, &refused);
    IS("nothing to clear", refused, 1);
}

/* From a new board to a joint that knows where it is, all over the bus. */
void test_node(void) {
    bench_init(&B, false);
    power_up(NULL);
    node_run(0.06);
    parameters();
    joint_can_command go = {.kind = JOINT_CAN_MOVE, .limit = 5, .counter = 1};
    joint_can_answer a = say(&go);
    IS("refused without calibration", a.refused && !a.calibrated, true);
    good(JOINT_CAN_WRITE, 4, joint_can_bits(12));
    good(JOINT_CAN_WRITE, 1, 9);
    IS("another number", N.number, 9);
    good(JOINT_CAN_DO, JOINT_CAN_CALIBRATE, 0);
    IS("not twice", bad(JOINT_CAN_DO, JOINT_CAN_CALIBRATE, 0), JOINT_CAN_NOT_NOW);
    IS("no parameter meanwhile", bad(JOINT_CAN_WRITE, 4, joint_can_bits(5)), JOINT_CAN_NOT_NOW);
    node_run(8);
    IS("calibrated", J.motor.valid, true);
    IS("stored by itself", FLASH.motor.valid, true);
    NEAR("resistance over the bus", joint_can_number(good(JOINT_CAN_READ, 64, 0)), B.ohms + B.on_ohms, 0.05);
    IS("pole pairs over the bus", good(JOINT_CAN_READ, 66, 0), 7);
    node_run(0.06);
    good(JOINT_CAN_DO, JOINT_CAN_ZERO_HERE, 0);
    node_run(0.01);
    double zero = bench_position(&B);

    /* Without a supply, and turned by hand meanwhile. */
    bench old = B;
    bench_init(&B, false);
    B.dice = old.dice;
    B.angle = (zero + 1.7) * B.ratio;
    for (int i = 0; i < AGES; i++) {
        B.late[i] = B.angle;
    }
    power_up(&FLASH);
    IS("its number", N.number, 9);
    node_run(0.06);
    NEAR("the limit that was written", joint_can_number(good(JOINT_CAN_READ, 4, 0)), 12, 1e-6);
    go.kp = 40;
    go.kd = 1.5f;
    go.position = 1.7f;
    a = say(&go);
    IS("refused without reference", a.refused && a.calibrated && !a.referenced, true);
    good(JOINT_CAN_DO, JOINT_CAN_REFERENCE, joint_can_bits(1.6f));
    node_run(0.001);
    go.counter = 2;
    a = say(&go);
    IS("runs", a.state == JOINT_RUNNING && a.referenced && !a.refused, true);
    BETWEEN("where it is, rad", a.position, 1.695, 1.705);
    for (int i = 0; i < 1000; i++) {
        go.position = 1.7f - 0.001f * (float)i;
        go.speed = -1;
        go.counter = (uint8_t)(i & 15);
        joint_can_frame in, out;
        joint_can_put_command(&in, 9, &go);
        joint_node_hear(&N, &in, &out);
        joint_can_get_answer(&out, &a);
        node_run(0.001);
    }
    NEAR("speed that it tells, rad/s", a.speed, -1, 0.1);
    BETWEEN("where it goes, rad", bench_position(&B) - zero, 0.68, 0.72);

    /* A computer that hangs while its controller repeats the last frame. */
    for (int i = 0; i < 200; i++) {
        joint_can_frame in, out;
        joint_can_put_command(&in, 9, &go);
        joint_node_hear(&N, &in, &out);
        joint_can_get_answer(&out, &a);
        node_run(0.001);
    }
    IS("the same counter is silence", a.state == JOINT_FAULT && a.fault == JOINT_SILENCE, true);
    good(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
    node_run(0.06);
    IS("cleared", J.state, JOINT_OFF);

    /* Everybody stops. */
    go.position = (float)(bench_position(&B) - zero);
    go.speed = 0;
    go.counter++;
    a = say(&go);
    node_run(0.001);
    IS("runs again", J.state, JOINT_RUNNING);
    joint_can_frame stop = {.id = JOINT_CAN_STOP}, out;
    IS("nobody answers a stop", joint_node_hear(&N, &stop, &out), false);
    IS("stopped", J.fault, JOINT_STOPPED);
    IS("says so unasked", joint_node_speaks(&N, &out), true);
    IS("once", joint_node_speaks(&N, &out), false);
    joint_can_get_answer(&out, &a);
    IS("with the fault", a.fault, JOINT_STOPPED);

    /* Frames for others. */
    joint_can_frame other;
    go.counter++;
    joint_can_put_command(&other, 8, &go);
    IS("for another node", joint_node_hear(&N, &other, &out), false);
    other.id = JOINT_CAN_ANSWER + 9;
    IS("an answer", joint_node_hear(&N, &other, &out), false);
}

void test_flash(void) {
    bench_init(&B, false);
    joint_config c = node_config(&B);
    joint_node_init(&N, &J, &c, 5, NULL);
    J.motor = bench_truth(&B);
    J.motor.bent[63] = -77;
    N.wakes_at_rest = 1;
    N.rest = 0.5f;
    N.zero_turn = 0x12345678;
    joint_node_store(&N, &FLASH);
    power_up(&FLASH);
    IS("calibration", memcmp(&FLASH.motor, &J.motor, sizeof J.motor), 0);
    node_run(0.1);
    IS("reference after waking up", J.referenced, true);
    BETWEEN("at rest, rad", J.position, 0.5 - M_PI / 15, 0.5 + M_PI / 15);
    /* The encoder was gone for a moment: now it need not be at rest any more. */
    B.encoder_gone = true;
    node_run(0.01);
    B.encoder_gone = false;
    node_run(0.1);
    IS("not a second time", J.referenced, false);

    /* Each bit that tips over is noticed. */
    int taken = 0;
    for (size_t i = 0; i < sizeof FLASH * 8; i++) {
        joint_stored torn = FLASH;
        ((uint8_t *)&torn)[i / 8] ^= (uint8_t)(1 << i % 8);
        taken += joint_node_init(&N, &J, &c, 5, &torn);
    }
    IS("torn flash that was taken", taken, 0);
    IS("as built", N.number == 5 && !J.motor.valid, true);
    memset(&FLASH, 0xff, sizeof FLASH);
    IS("erased flash", joint_node_init(&N, &J, &c, 5, &FLASH), false);
    /* Whole, but from a board that bears more. */
    c.amps_max = 25;
    joint_node_init(&N, &J, &c, 5, NULL);
    joint_node_store(&N, &FLASH);
    c.amps_max = 20;
    IS("from a stronger board", joint_node_init(&N, &J, &c, 5, &FLASH), false);
}

static void write_calibration(const joint_calibration *m) {
    good(JOINT_CAN_WRITE, 64, joint_can_bits(m->ohms));
    good(JOINT_CAN_WRITE, 65, joint_can_bits(m->henries));
    good(JOINT_CAN_WRITE, 66, m->poles);
    good(JOINT_CAN_WRITE, 67, joint_can_bits(m->direction));
    good(JOINT_CAN_WRITE, 68, m->offset);
    good(JOINT_CAN_WRITE, 69, joint_can_bits(m->dead_s));
}

/* A new board on an old motor, by a hub that has kept what the last calibration found. */
/* ---------------------------------------------------------- an encoder behind the gear */

/* What it does wrong, rad of the joint: the chip, the play and what the gear bends. */
static struct {
    double off, zero;
    bool back, gone;
} BEHIND;

static void behind_run(double seconds) {
    for (long n = lround(seconds * 100); n > 0; n--) {
        double turn = (BEHIND.back ? -1 : 1) * (bench_position(&B) + BEHIND.off) / (2 * M_PI) + BEHIND.zero;
        joint_node_output(&N, !BEHIND.gone, (uint32_t)((uint64_t)((turn - floor(turn)) * 16384) % 16384 << 18));
        node_run(0.01);
    }
}

/* A joint that has been told once where its 0 is, and then wakes up at `place`, rad. */
static void wakes(bool against, double place) {
    bench_init(&B, false);
    B.encoder_bent = 0; /* which a calibration takes out */
    BEHIND.off = 0;
    BEHIND.gone = false;
    BEHIND.back = against;
    joint_config c = node_config(&B);
    c.output = against ? 2 : 1;
    joint_node_init(&N, &J, &c, 5, NULL);
    J.motor = bench_truth(&B);
    behind_run(0.1);
    IS("nobody has said where its 0 is", J.referenced, false);
    good(JOINT_CAN_DO, JOINT_CAN_ZERO_HERE, 0);
    behind_run(0.02);
    B.angle += place * B.ratio;
    memset(&N, 0, sizeof N);
    memset(&J, 0, sizeof J);
    IS("whole flash", joint_node_init(&N, &J, &c, 5, &FLASH), true);
}

void test_output(void) {
    /* A whole turn of the gear's output, and the errors of chip and gear at their worst: 4.3 degrees. */
    double worst = 0;
    for (int i = 0; i < 60; i++) {
        BEHIND.zero = i * 0.37;
        wakes(i % 2, -3 + 0.1 * i);
        BEHIND.off = (i % 3 - 1) * 4.3 * M_PI / 180;
        behind_run(0.1);
        IS("knows its place", J.referenced, true);
        IS("without a fault", J.fault, JOINT_FINE);
        worst = fmax(worst, fabs(J.position - bench_position(&B)));
    }
    /* The step of the encoder on the rotor, 2^14 in a turn, and its noise, behind 15:1. */
    BETWEEN("worst angle, rad", worst, 0, 1e-4);

    /* The bounds of a turn: +-3 rad are told from each other, and nothing is guessed for a joint that goes further. */
    BEHIND.zero = 0.1;
    wakes(false, 2.9);
    N.joint->config.high = 4;
    behind_run(0.1);
    IS("more than a turn", J.referenced, false);

    /* No plug, no magnet: a fault after 0.1 s, and no order. */
    wakes(false, 1);
    BEHIND.gone = true;
    behind_run(0.05);
    IS("patience", J.state, JOINT_OFF);
    behind_run(0.1);
    IS("silent", J.fault, JOINT_OUTPUT);
    joint_can_command go = {.kind = JOINT_CAN_MOVE, .position = 1, .kp = 50, .kd = 1, .limit = 5, .counter = 1};
    IS("does not move", say(&go).state, JOINT_FAULT);
    IS("no zero without it", bad(JOINT_CAN_DO, JOINT_CAN_ZERO_HERE, 0), JOINT_CAN_NOT_NOW);
    good(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
    behind_run(0.02);
    IS("again", J.fault, JOINT_OUTPUT);
    BEHIND.gone = false;
    good(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
    behind_run(0.1);
    IS("back in its place", J.state == JOINT_OFF && J.referenced, true);

    /* It goes on for a while when the wire breaks on the way, then lets itself down. */
    for (int how = 0; how < 2; how++) {
        wakes(false, 0.5);
        behind_run(0.1);
        go.position = 0.5f;
        for (int i = 0; i < 20; i++) {
            go.counter = (uint8_t)((go.counter + 1) & 15);
            say(&go);
            behind_run(0.01);
        }
        IS("runs", J.state, JOINT_RUNNING);
        /* The magnet slips by 7 degrees. */
        BEHIND.gone = how == 0;
        BEHIND.off = how == 1 ? 7 * M_PI / 180 : 0;
        for (int i = 0; i < 12; i++) {
            go.counter = (uint8_t)((go.counter + 1) & 15);
            say(&go);
            behind_run(0.01);
        }
        IS("stops", J.fault, JOINT_OUTPUT);
        IS("and does not believe its place", J.referenced, false);
    }

    /* Mounted the wrong way round, or its sign set wrong: after 3 degrees the two are 6 apart. */
    wakes(false, 0);
    behind_run(0.1);
    IS("nothing to see at 0", J.referenced, true);
    BEHIND.back = true;
    go = (joint_can_command){.kind = JOINT_CAN_MOVE, .speed = 1, .kd = 3, .limit = 5, .counter = 1};
    for (int i = 0; i < 100 && J.state != JOINT_FAULT; i++) {
        go.counter = (uint8_t)((go.counter + 1) & 15);
        say(&go);
        behind_run(0.01);
    }
    IS("wrong way round", J.fault, JOINT_OUTPUT);
    BETWEEN("degrees until then", fabs(bench_position(&B)) * 180 / M_PI, 2, 6);

    /* The same when it wakes up elsewhere: only where the rotor fits it is not seen at once. */
    wakes(false, 0.15);
    BEHIND.back = true;
    behind_run(0.1);
    IS("seen at rest", J.fault, JOINT_OUTPUT);

    /* The magnet has come loose while nobody looked. */
    wakes(false, 1);
    BEHIND.off = 9 * M_PI / 180;
    behind_run(0.1);
    IS("loose", J.fault, JOINT_OUTPUT);
}

void test_restore(void) {
    bench_init(&B, false);
    joint_config c = node_config(&B);
    c.poles = 7;
    joint_node_init(&N, &J, &c, 5, NULL);
    B.blocked = true;
    node_run(0.06);
    joint_calibration m = bench_truth(&B);
    IS("nothing was written", bad(JOINT_CAN_DO, JOINT_CAN_RESTORE, 0), JOINT_CAN_RANGE);
    write_calibration(&m);
    IS("does not count yet", J.motor.valid, false);
    IS("nor is it told as found", good(JOINT_CAN_READ, 66, 0), 0);
    IS("other pole pairs than the motor", good(JOINT_CAN_WRITE, 66, 8), 8);
    IS("do not count", bad(JOINT_CAN_DO, JOINT_CAN_RESTORE, 0), JOINT_CAN_RANGE);
    good(JOINT_CAN_WRITE, 66, m.poles);
    good(JOINT_CAN_WRITE, 64, joint_can_bits(0));
    IS("nor does no resistance", bad(JOINT_CAN_DO, JOINT_CAN_RESTORE, 0), JOINT_CAN_RANGE);
    good(JOINT_CAN_WRITE, 64, joint_can_bits(m.ohms));
    good(JOINT_CAN_WRITE, 67, joint_can_bits(0));
    IS("nor no direction", bad(JOINT_CAN_DO, JOINT_CAN_RESTORE, 0), JOINT_CAN_RANGE);
    IS("not calibrated by any of it", J.motor.valid, false);
    good(JOINT_CAN_WRITE, 67, joint_can_bits(m.direction));
    good(JOINT_CAN_DO, JOINT_CAN_RESTORE, 0);
    node_run(0.06);
    IS("calibrated", J.motor.valid, true);
    IS("and stored", FLASH.motor.valid && FLASH.motor.offset == m.offset, true);
    NEAR("told", joint_can_number(good(JOINT_CAN_READ, 64, 0)), m.ohms, 1e-6);

    joint_can_command go = {.kind = JOINT_CAN_MOVE, .torque = 3, .limit = 5, .counter = 1};
    joint_can_answer a = say(&go);
    node_run(0.05);
    IS("runs", a.state == JOINT_RUNNING && !a.refused, true);
    NEAR("torque of the motor, Nm", B.torque * B.ratio, 3, 0.05);
    IS("not while it runs", bad(JOINT_CAN_DO, JOINT_CAN_RESTORE, 0), JOINT_CAN_NOT_NOW);
    IS("nor is anything written", bad(JOINT_CAN_WRITE, 64, joint_can_bits(m.ohms)), JOINT_CAN_NOT_NOW);
}

void test_any_frame(void) {
    bench_init(&B, false);
    power_up(NULL);
    J.motor = bench_truth(&B);
    joint_config c = J.config;
    joint_calibration m = J.motor;
    joint_init(&J, &c, &m);
    node_run(0.06);
    bench dice = {.dice = 11};
    int answers = 0;
    for (int i = 0; i < 20000; i++) {
        joint_can_frame in, out;
        for (size_t k = 0; k < sizeof in.data; k++) {
            bench_random(&dice);
            in.data[k] = (uint8_t)(dice.dice >> 37);
        }
        static const uint16_t kinds[] = {0x100, 0x200, 0x200, 0x200, 0x180};
        in.id = (uint16_t)(kinds[dice.dice >> 40 & 3] + N.number);
        in.length = in.id >= 0x200 ? 8 : 16;
        if (dice.dice >> 50 & 7) {
            /* Mostly near to what makes sense. */
            in.data[0] = in.id < 0x200 ? (in.data[0] & 0xf0) | 1 : 1 + in.data[0] % 5;
            in.data[1] = 1;
            in.data[2] = in.id < 0x200 ? in.data[2] : in.data[2] % 100;
            in.data[3] = in.id < 0x200 ? in.data[3] : 0;
        } else {
            in.length = in.data[63] % 65;
            in.id = (uint16_t)(in.data[62] << 3);
        }
        answers += joint_node_hear(&N, &in, &out);
        node_run(0.0005);
        if (!joint_sane(&J.config)) {
            break;
        }
    }
    BETWEEN("answers", answers, 10000, 20000);
    IS("still makes sense", joint_sane(&J.config), true);
    BETWEEN("highest current, A", B.highest_amps, 0, 60);
}
