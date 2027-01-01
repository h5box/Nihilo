/* joint24 - firmware of the 24 V joint.
 *
 * The control lives in firmware/foc, the bus protocol in firmware/joint-can. Here they meet the
 * board: period() runs in the interrupt of the converter, 20000 times a second, and is the only
 * place that touches the joint. main() carries frames and temperatures to it. */
#include "board.h"
#include "hal_can.h"
#include "hal_motor.h"
#include "hal_spi.h"
#include "hal_store.h"
#include "joint_node.h"
#include "mt6701_drv.h"

#define PWM_HERTZ 20000
#define DEAD_NS 200

/* GAIN of the DRV8323H open: 20 V/V around half of the supply. */
#define SHUNT_GAIN 20.0f
#define SHUNT_OHMS 2e-3f
#define SUPPLY_VOLTS 3.3f
#define AMPS_FULL (SUPPLY_VOLTS / (SHUNT_GAIN * SHUNT_OHMS))
#define BUS_FULL (SUPPLY_VOLTS * (float)(BOARD_RTOP_OHMS + BOARD_RBOTTOM_OHMS) / (float)BOARD_RBOTTOM_OHMS)

/* Both have 10 kohm at 25 C, against a resistor of as many ohms to the supply. NCP18XH103F03RB on the board: B
 * between 25 and 50 C. On the motor whatever is glued there, here 3988 K as in motor/brushless. */
#define BOARD_BETA 3380.0f
#define MOTOR_BETA 3988.0f
#define NTC_KELVIN 298.15f

/* The gate driver is awake 1 ms after its enable, and asleep 1 ms after it is gone. */
#define WAKE (PWM_HERTZ * 2 / 1000)
/* Then its amplifiers look for their zero as long as CAL is high, which has to be 100 us. */
#define ZERO_FROM 12
#define ZERO_TO 6

/* The relays that brake: 10 ms to pull in and 10 to drop at most, says their sheet, without what they bounce. */
#define RELAY (PWM_HERTZ * 15 / 1000)
/* Looks in a row, one each period, that have to say the same: 2 ms, longer than a contact bounces (an estimate). */
#define LOOKS (PWM_HERTZ * 2 / 1000)
/* Below 20 V the two coils may lack what they need, which is no fault: the joint waits. */
#define COIL_CODE (uint16_t)(20.0f / BUS_FULL * 65535.0f)
/* So long after its last call a joint that did not start brakes again. */
#define CALLED (PWM_HERTZ / 10)

/* The way of a joint that has been let go is measured three times for so long. */
#define SINKS (PWM_HERTZ / 10)
/* The worst that the sheet of the relays allows for a contact. */
#define CONTACT_OHMS 0.1f
/* What a contact may part from: the sheet says 25 A, and neither for a motor nor above 16 V. */
#define CONTACT_AMPS 20.0f

#define CAN_HERTZ 1000000
#define CAN_FAST_HERTZ 5000000
// Its number on the bus until somebody stores another one. A machine gives each joint its own.
#ifndef NUMBER
#define NUMBER 1
#endif
#define FIRST_NODE NUMBER
// What hangs behind the motor, where a machine says it: 1 if the gear turns the joint the other way round, and rad/s of
// the joint above which it does not push. Faster than 3.4 the relays that brake close on more than the 20 A that their
// contacts are taken to bear, docs/JOINT.md.
#ifndef REVERSED
#define REVERSED 0
#endif
#ifndef SPEED_MAX
#define SPEED_MAX 3.4f
#endif
// An encoder of examples/joint24/behind on the axis of the joint: 0 none, 1 it counts up with the joint, 2 down.
#ifndef OUTPUT
#define OUTPUT 0
#endif

static const joint_config CONFIG = {
    .hertz = PWM_HERTZ,
    .delay = 0.5f, /* hal_motor.h */
    /* The low sides are on for 2.5 us at least and the currents are sampled in the middle of that: the
     * amplifiers settle within 0.6 us. */
    .duty_max = 0.95f,
    .amps_max = 20,
    .amps_trip = 32,
    .volts_min = 10,
    .volts_soft = 27,
    .volts_max = 33,
    /* Of the board beside the lower transistors. The controller bears 85 C around it. */
    .board_warm = 70,
    .board_hot = 85,
    /* mjbots mj5208: registry/motor/brushless says where each number comes from. */
    .poles = 7,
    .kt = 0.0273f,
    .motor_warm = 65,
    .motor_hot = 80,
    .winding_k_w = 0.5f,
    .winding_s = 20,
    .copper_ohms = 0.047f,
    /* The encoder makes up for its own delay. The angle is that of the period before, taken by
     * read_encoder() 28 us after its currents. */
    .encoder_age_s = 22e-6f,
    .encoder_hertz = 300,
    .ratio = 15,
    .reversed = REVERSED,
    .output = OUTPUT,
    .torque_max = 8,
    .speed_max = SPEED_MAX,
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

static joint the_joint;
static joint_node node;
/* Who changes it: period(), or main() while period() leaves it alone. */
static float board_code, motor_code; /* 0..1, smoothed */
static uint32_t periods;

/* ----------------------------------------------------------------- encoder */

/* AS5047P: reads with even parity over all 16 bits. The answer to a frame comes with the next one. */
#define READ_ANGLE 0xffffu    /* 0x3fff, with the delay of the chip taken out */
#define READ_DIAGNOSE 0xfffcu /* 0x3ffc */
#define READ_ERRORS 0x4001u   /* 0x0001; reading it clears it */
#define FRAME_ERROR 0x4000u
#define FIELD_WEAK 0x0800u /* the magnet is gone, or too far away */
#define CORDIC_OVERFLOW 0x0200u
#define OFFSETS_READY 0x0100u

static bool whole(uint16_t frame) {
    return !(frame & FRAME_ERROR) && !(__builtin_popcount(frame) & 1);
}

/* Two frames, when the bridge has its orders: a period in which everything is long has no time to wait for
 * them before. The first makes the chip take its angle and brings the state that was asked for in the period
 * before; the second brings that angle, and the next period uses both. A wire that is cut reads as ones
 * because of its pull-up, one on ground as zeros: the state then has the bit for an error, or lacks the one
 * for being ready. */
static struct {
    uint32_t turn;
    uint16_t asked;
    bool fine;
} encoder;

/* From here to the end of period() the code stands in RAM, as that of the joint: no wait states. */
#pragma clang section text = ".ramcode"
static void read_encoder(void) {
    uint16_t state = hal_spi_exchange16(BOARD_ENC, BOARD_ENC_CS, READ_ANGLE);
    bool fine = encoder.asked == READ_DIAGNOSE && whole(state) && (state & OFFSETS_READY) &&
                !(state & (FIELD_WEAK | CORDIC_OVERFLOW));
    encoder.asked = encoder.asked == READ_DIAGNOSE && !whole(state) ? READ_ERRORS : READ_DIAGNOSE;
    uint16_t angle = hal_spi_exchange16(BOARD_ENC, BOARD_ENC_CS, encoder.asked);
    encoder.turn = (uint32_t)(angle & 0x3fffu) << 18;
    encoder.fine = fine && whole(angle);
}

/* ------------------------------------------------- between main() and period() */

static uint32_t rest; /* periods until the gate driver can be used */

/* A calibration that waits until the relays have pulled in. */
static struct {
    joint_can_frame ask;
    uint32_t left; /* periods */
} later;

/* One thing at a time: main() fills it in and waits, period() does it. */
static struct {
    enum { NOTHING, HEAR, SPEAK, WARMTH, PLACE } what;
    joint_can_frame in, out;
    bool says; /* `out` is to be sent */
    float board, motor;
    bool seen; /* by the encoder behind the gear */
    uint16_t steps;
} errand = {.steps = MT6701_UNKNOWN};

static bool ask(int what) {
    __atomic_store_n(&errand.what, what, __ATOMIC_RELEASE);
    while (__atomic_load_n(&errand.what, __ATOMIC_ACQUIRE) != NOTHING) {
        hal_idle();
    }
    return errand.says;
}

static void run_errand(void) {
    int what = __atomic_load_n(&errand.what, __ATOMIC_ACQUIRE);
    if (what == NOTHING) {
        return;
    }
    errand.says = false;
    if (what == HEAR) {
        if (rest > 0 && joint_node_calibrates(&node, &errand.in)) {
            later.ask = errand.in;
            later.left = CALLED - 1;
        } else {
            errand.says = joint_node_hear(&node, &errand.in, &errand.out);
        }
    } else if (what == SPEAK) {
        if (later.left > 0 && (rest == 0 || later.left == 1)) {
            later.left = 0;
            errand.says = joint_node_hear(&node, &later.ask, &errand.out);
        } else {
            errand.says = joint_node_speaks(&node, &errand.out);
        }
    } else if (what == PLACE) {
        joint_node_output(&node, errand.seen, (uint32_t)errand.steps << 18);
    } else {
        joint_temperatures(&the_joint, errand.board, errand.motor);
    }
    __atomic_store_n(&errand.what, NOTHING, __ATOMIC_RELEASE);
}

/* ------------------------------------------------------------------- brake */

/* At rest the relays join the wires of the motor, and that brakes. They pull in when somebody wants the joint to move
 * and drop when it is off, so an arm that nobody has started, or that was let go, sinks and does not fall.
 *
 * With the gates off, U and W of the bridge are high only where a contact joins them to the motor and through it to V,
 * which a resistor lifts. So both have to be low while the relays are at rest and high once they have pulled in. A
 * joint whose contacts do otherwise could not brake, or would drive two phases: it does not start. Contacts that no
 * longer join the phases well at rest look the same as good ones here: sinks_step() sees those. */
static struct {
    enum { DROPS, RESTS, PULLS, LEADS } is;
    uint32_t since, same; /* periods */
    uint32_t called;      /* periods since somebody wanted the joint to move */
    bool stuck;
} relays;

#pragma clang section text = ".ramcode"
static void relays_go(int to) {
    relays.is = to;
    relays.since = relays.same = 0;
}

/* What sinks_judge() has measured since these contacts closed, winding and contact together; 0: nothing. */
static float shorted_ohms;

/* A motor that is turned while its wires are joined carries kt w / (1.5 R), at most: without its inductance, and
 * with contacts of 0 ohm unless they have shown what they have. A joint that sinks on poor contacts is fast and
 * carries little, and has to be caught. */
static bool parts_gently(void) {
    const joint_config *c = &the_joint.config;
    const float ohms = shorted_ohms > c->copper_ohms ? shorted_ohms : c->copper_ohms;
    return c->kt * c->ratio * foc_abs(the_joint.speed) < 1.5f * CONTACT_AMPS * ohms;
}

/* `open`: the line of the stop. An open and closed stop is also the way out for one that was stuck. */
static void relays_step(bool open, uint16_t supply) {
    const bool coil = hal_pin_read(BOARD_COIL), u = !hal_pin_read(BOARD_AWAY_U), w = !hal_pin_read(BOARD_AWAY_W);
    if (node.called) {
        node.called = false;
        relays.called = 0;
    }
    relays.called += relays.called < CALLED;
    const bool off = the_joint.state == JOINT_OFF, cut = the_joint.state == JOINT_FAULT && the_joint.cut;
    const bool wanted = !open && !relays.stuck && !cut && (!off || (node.moves && relays.called < CALLED));
    relays.stuck = relays.stuck && !open;
    relays.since++;
    switch (relays.is) {
    case DROPS:
        if (relays.since < RELAY || relays.stuck) {
            break;
        }
        relays.same = u || w || coil ? 0 : relays.same + 1;
        if (relays.same == LOOKS) {
            relays_go(RESTS);
        } else if (relays.since == 2 * RELAY && !open) {
            relays.stuck = true;
        }
        break;
    case RESTS:
        relays.same = u || w || coil ? relays.same + 1 : 0;
        if (relays.same == LOOKS && !open) {
            relays.stuck = true;
            relays_go(DROPS);
        } else if (wanted && parts_gently()) {
            shorted_ohms = 0;
            relays_go(PULLS);
        }
        break;
    case PULLS:
        relays.same = u && w && coil ? relays.same + 1 : 0;
        if (!wanted) {
            relays_go(DROPS);
        } else if (relays.same == LOOKS) {
            relays_go(LEADS);
        } else if (relays.since == RELAY) {
            relays.stuck = supply >= COIL_CODE;
            relays_go(DROPS);
        }
        break;
    case LEADS:
        /* Without current in the coils the gates are off already. */
        if (!wanted || !coil) {
            relays_go(DROPS);
        }
        break;
    }
}

/* A shorted motor turned with w needs kt^2 w / (1.5 R). The joint knows what it carried before it was let go, so it
 * knows how fast it may sink in the end with the worst contacts that the sheet allows. Half as fast again is left for
 * what the load changes on the way (an estimate). How soon a joint gets to its speed depends on the masses that hang on
 * it, which it does not know: three speeds, one after the other, tell where they lead. */
static struct {
    bool led;          /* it was driven since the last look */
    uint32_t calm;     /* periods for which it has stood still */
    float load, speed; /* Nm and rad/s, smoothed over 31 ms */
    float most;        /* Nm, since the coils were called */
    uint32_t since;
    float from, was[3]; /* rad; rad/s */
} sinks;

/* What an exponential through three speeds comes to. */
static float in_the_end(const float v[3]) {
    const float first = v[1] - v[0], then = v[2] - v[1];
    /* So little is a load that changes with the angle. */
    if (foc_abs(then) <= 0.2f * foc_abs(v[2]) || first * then <= 0) {
        return v[2];
    }
    const float left = then / first;
    if (left < 0.97f) {
        return v[2] + then * left / (1 - left);
    }
    /* It still gets faster as at the start, which is a fall, or slower, which tells nothing. */
    return then * v[2] > 0 ? 1000 * then / foc_abs(then) : 0;
}

static void sinks_judge(void) {
    const joint_config *c = &the_joint.config;
    const float kt = c->kt * c->ratio;
    const float ohm = kt * kt / 1.5f; /* Nm s/rad of a joint that is shorted by 1 ohm */
    const float end = in_the_end(sinks.was);
    /* One that moved when it was let go had a load that nobody knows: the most that it has carried counts. */
    const bool knows = sinks.calm == SINKS;
    const float down = knows ? (sinks.load > 0 ? -end : end) : foc_abs(end);
    const float load = knows ? foc_abs(sinks.load) : sinks.most;
    /* A hand that moves an unloaded joint is no fall. */
    if (down * ohm > 1.5f * (load > 1 ? load : 1) * (c->copper_ohms + CONTACT_OHMS)) {
        node.brake_weak = 1;
        node.save = true;
    } else if (knows && load > 1 && down > 0.01f) {
        node.brake_ohms = shorted_ohms = down * ohm / load;
    }
}

static void sinks_step(void) {
    const joint *j = &the_joint;
    if (relays.is == LEADS && j->state == JOINT_RUNNING) {
        if (!sinks.led) {
            sinks.most = sinks.load = sinks.speed = 0;
            sinks.calm = 0;
        }
        sinks.led = true;
        sinks.load += (j->torque - sinks.load) * (32.0f / PWM_HERTZ);
        sinks.speed += (j->speed - sinks.speed) * (32.0f / PWM_HERTZ);
        sinks.most = foc_abs(sinks.load) > sinks.most ? foc_abs(sinks.load) : sinks.most;
        sinks.calm = foc_abs(sinks.speed) < 0.05f ? sinks.calm + (sinks.calm < SINKS) : 0;
    }
    if (relays.is != RESTS || !sinks.led) {
        sinks.since = 0;
        return;
    }
    if (!j->seen) { /* without an encoder nobody knows */
        sinks.led = false;
        return;
    }
    const uint32_t part = sinks.since / SINKS;
    if (sinks.since++ % SINKS == 0) {
        if (part > 0) {
            sinks.was[part - 1] = (j->position - sinks.from) * ((float)PWM_HERTZ / SINKS);
        }
        sinks.from = j->position;
        if (part == 3) {
            sinks.led = false;
            sinks_judge();
        }
    }
}

/* ------------------------------------------------------------------- period */

static void period(void *context, const hal_motor_sample *now) {
    static uint32_t open; /* periods since the stop line opened */
    static bool retried, on, unguarded, proves, before;
    (void)context;

    /* The stop line takes the enable of the gate driver and the coils of the relays away by itself, and that pulls the
     * trip input down. The pulses end here as well, in case that something between the two is broken; and if it is,
     * nobody would ever know who does not look. So the firmware asks for both until it has looked: contacts take longer
     * than that to move, and there are no pulses. */
    bool tripped = hal_motor_tripped(BOARD_DRIVE);
    /* Either of the two may show an open line first. The timer has switched off by itself, so there is a period of
     * time to see which it was, the line or the driver. */
    bool driver = tripped && before;
    before = tripped;
    if (hal_pin_read(BOARD_PERMIT)) {
        open = 0;
        proves = false;
    } else {
        proves |= open == 0;
        open += open < 2 * WAKE;
        if (proves && open == 2 * WAKE) {
            unguarded = !tripped || hal_pin_read(BOARD_COIL);
            proves = false;
        }
    }
    relays_step(open > 0, now->input[0]);
    if (relays.is != LEADS) {
        rest = WAKE;
    }
    if (the_joint.state != JOINT_OFF) {
        retried = false;
    } else if (tripped && rest == 0 && !retried) {
        /* A fault that the driver has latched ends with a sleep. If it is still there afterwards,
         * the joint is told. */
        retried = true;
        rest = 2 * WAKE;
    }
    hal_pin_write(BOARD_RELEASE, relays.is == PULLS || relays.is == LEADS || proves);
    hal_pin_write(BOARD_ENABLE, (relays.is == LEADS && rest <= WAKE) || proves);
    /* By the pull-up alone, so that CAL on ground overloads nothing. Else the pin is an output, and low. */
    static bool lifts;
    const bool lift = rest <= ZERO_FROM && rest > ZERO_TO;
    if (lift != lifts) {
        hal_pin_mode(BOARD_ZERO, lift ? HAL_IN_PULLUP : HAL_OUT);
        lifts = lift;
    }

    joint_sense in = {
        .bus = (float)now->input[0] / 65535.0f * BUS_FULL,
        .tripped = driver,
        .asleep = rest > 0,
        /* Not before it lies in flash, for only a joint whose bridge is off writes there. */
        .unguarded = unguarded || relays.stuck || (node.brake_weak && !node.save),
        .encoder_ok = encoder.fine,
        .encoder = encoder.turn,
    };
    if (rest > 0) {
        rest--;
        hal_motor_clear(BOARD_DRIVE);
    }
    for (int i = 0; i < 3; i++) {
        in.amps[i] = ((float)now->current[i] / 65535.0f - 0.5f) * AMPS_FULL;
    }
    board_code += ((float)now->input[1] / 65535.0f - board_code) / 256.0f;
    motor_code += ((float)now->input[2] / 65535.0f - motor_code) / 256.0f;

    joint_drive out;
    joint_step(&the_joint, &in, &out);
    hal_motor_duty(BOARD_DRIVE, (uint16_t)(out.duty[0] * 65535.0f), (uint16_t)(out.duty[1] * 65535.0f),
                   (uint16_t)(out.duty[2] * 65535.0f));
    if (out.on != on) {
        on = out.on;
        hal_motor_on(BOARD_DRIVE, on);
    }
    read_encoder();
    sinks_step(); /* no duty needs it */
    joint_rest(&the_joint);
    later.left -= later.left > 1;
    run_errand();
    __atomic_store_n(&periods, periods + 1, __ATOMIC_RELEASE);
}
#pragma clang section text = ""

/* --------------------------------------------------------------------- main */

/* Natural logarithm of a positive number, to 1e-5. */
static float ln(float x) {
    union {
        float x;
        uint32_t bits;
    } u = {x};
    int32_t two = (int32_t)(u.bits >> 23) - 127;
    u.bits = (u.bits & 0x7fffffu) | 0x3f800000u;
    float y = (u.x - 1.0f) / (u.x + 1.0f), z = y * y;
    return (float)two * 0.69314718f + 2.0f * y * (1.0f + z * (1.0f / 3 + z * (1.0f / 5 + z * (1.0f / 7 + z / 9))));
}

/* Of an open or a shorted sensor: far below what can be. */
static float celsius(float code, float beta) {
    if (code < 0.001f || code > 0.999f) {
        return -273.15f;
    }
    return 1.0f / (1.0f / NTC_KELVIN + ln(code / (1.0f - code)) / beta) - 273.15f;
}

static void send(const joint_can_frame *f) {
    hal_can_frame out = {.id = f->id, .fd = true, .fast = true, .length = f->length};
    for (int i = 0; i < f->length; i++) {
        out.data[i] = f->data[i];
    }
    /* Without room nobody listens, and the next answer says the same. */
    (void)hal_can_send(BOARD_NET, &out);
}

static void listen(void) {
    hal_can_frame f;
    while (hal_can_get(BOARD_NET, &f)) {
        if (f.extended || f.remote) {
            continue;
        }
        errand.in.id = (uint16_t)f.id;
        errand.in.length = f.length;
        for (int i = 0; i < f.length; i++) {
            errand.in.data[i] = f.data[i];
        }
        if (ask(HEAR)) {
            send(&errand.out);
        }
    }
}

static joint_stored block;
_Static_assert(sizeof block <= HAL_STORE_BYTES, "the settings do not fit into the flash");

static void save(void) {
    /* The core stands still meanwhile; a joint whose bridge is off does not mind. Nothing but this
     * function's caller changes the settings. */
    joint_node_store(&node, &block);
    if (hal_store_write(&block, sizeof block) == HAL_OK) {
        node.saved++;
    } else {
        node.unsaved++;
    }
    node.save = false;
}

/* On: running. Two short flashes a second: a fault. One: off. Ten: something did not start. */
static void light(uint32_t ms) {
    uint32_t at = ms % 1000;
    joint_state s = the_joint.state;
    bool lit = s == JOINT_RUNNING || s == JOINT_CALIBRATING || at < 50 || (s == JOINT_FAULT && at >= 200 && at < 250);
    hal_pin_write(BOARD_LED, lit);
}

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_ENABLE, HAL_OUT);
    hal_pin_write(BOARD_ENABLE, false);
    hal_pin_mode(BOARD_ZERO, HAL_OUT);
    hal_pin_mode(BOARD_RELEASE, HAL_OUT);
    hal_pin_write(BOARD_RELEASE, false);
    hal_pin_mode(BOARD_COIL, HAL_IN);
    hal_pin_mode(BOARD_ASK, HAL_OUT);
    hal_pin_write(BOARD_ASK, true);
    hal_pin_mode(BOARD_AWAY_U, HAL_IN);
    hal_pin_mode(BOARD_AWAY_W, HAL_IN);
    hal_pin_mode(BOARD_PERMIT, HAL_IN);
    hal_pin_mode(BOARD_LED, HAL_OUT);
    hal_pin_mode(BOARD_ENC_CS, HAL_OUT);
    hal_pin_write(BOARD_ENC_CS, true);
    mt6701_init(BOARD_BEHIND_CS, BOARD_BEHIND_SCK, BOARD_BEHIND_MISO);

    bool known = hal_store_read(&block, sizeof block) == HAL_OK;
    joint_node_init(&node, &the_joint, &CONFIG, FIRST_NODE, known ? &block : NULL);

    hal_motor_setup setup = {
        .pwm_hertz = PWM_HERTZ,
        .dead_time_ns = DEAD_NS,
        .currents = 3,
        .inputs = 3,
        .current = {BOARD_AMPS_U, BOARD_AMPS_V, BOARD_AMPS_W},
        .input = {BOARD_SUPPLY, BOARD_BOARD_NTC, BOARD_MOTOR_NTC},
        .trip = BOARD_TRIP,
        .trip_high = false,
    };
    int wrong = hal_spi_init(BOARD_ENC, 10000000, 1);
    if (!wrong) {
        hal_spi_gap(BOARD_ENC, 350);
        wrong = hal_can_init(BOARD_NET, CAN_HERTZ, CAN_FAST_HERTZ);
    }
    if (!wrong) {
        wrong = hal_can_accept(BOARD_NET, 0, 0, false);
    }
    if (!wrong) {
        wrong = hal_motor_init(BOARD_DRIVE, &setup, period, NULL);
    }
    if (wrong) {
        /* Pins or clocks that this chip does not have: a board that was never right. */
        for (;;) {
            hal_pin_write(BOARD_LED, hal_millis() % 100 < 50);
            hal_idle();
        }
    }
    hal_watchdog_start(HAL_STORE_MS + 100);

    uint32_t fed = 0, warmed = hal_millis(), looked = warmed;
    for (;;) {
        uint32_t ms = hal_millis();
        listen();
        if (ask(SPEAK)) {
            send(&errand.out);
        }
        if (the_joint.config.output && ms - looked >= 10) {
            looked = ms;
            int found = mt6701_read(BOARD_BEHIND_CS, BOARD_BEHIND_SCK, BOARD_BEHIND_MISO, &errand.steps);
            errand.seen = found == MT6701_GOOD;
            (void)ask(PLACE);
        }
        if (ms - warmed >= 100) {
            warmed = ms;
            errand.board = celsius(board_code, BOARD_BETA);
            errand.motor = celsius(motor_code, MOTOR_BETA);
            (void)ask(WARMTH);
        }
        /* After a stop as well: whoever pulls the plug next must not wipe out that the brake was weak. */
        if (node.save && (the_joint.state == JOINT_OFF || (the_joint.cut && relays.is == RESTS))) {
            save();
        }
        light(ms);
        /* Fed only while both halves live. */
        uint32_t now = __atomic_load_n(&periods, __ATOMIC_ACQUIRE);
        if (now != fed) {
            fed = now;
            hal_watchdog_feed();
        }
        hal_idle();
    }
}
