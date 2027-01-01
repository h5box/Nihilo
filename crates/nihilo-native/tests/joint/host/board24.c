/* board24.c - the board of examples/joint24 as its firmware sees it: gate driver, converter,
 * encoder, bus and flash, around the motor of bench.c. The firmware's main() is called
 * joint24_main() here and has a stack of its own; whenever it sleeps, the test goes on, which plays
 * the hub at the other end of the bus and lets the time pass. */
#include "bench.h"
#include "board.h"
#include "hal_can.h"
#include "hal_motor.h"
#include "hal_spi.h"
#include "hal_store.h"
#include "joint_node.h"
#include <ucontext.h>

int joint24_main(void);

#define NODE 1

static bench B;
static ucontext_t test, firmware;

static struct {
    bool level[PINS], latch[PINS], output[PINS];
    hal_motor_setup setup;
    void (*step)(void *, const hal_motor_sample *);
    bool on, latched; /* of the timer */
    int waking;       /* periods until the gate driver is ready */
    int asleep;       /* periods since its enable went */
    int trimmed;      /* periods for which its amplifiers have looked for their zero */
    bool broken;      /* it has seen a fault, and says so until it has slept */
    int miso;         /* 0 in order, 1 cut, 2 on ground */
    bool no_magnet;
    int refuses; /* the bus of the encoder, that of the hub or the timer: 1, 2, 3 */
    uint16_t answer, errors;
    double behind_zero; /* turns: the encoder behind the gear at 0 of the joint */
    bool behind_back;   /* it counts down */
    int behind_cut;     /* 1: nothing comes, 2: its wire is on ground, 3: bits of the frame tip over */
    bool behind_loose;  /* its magnet is gone */
    uint32_t behind_frame;
    double board_c, motor_c;
    bool ntc_open;
    bool leads[2]; /* the contacts of the brake in U and W stand at the bridge */
    int pulls;     /* periods since the coils got their current, or lost it */
    int welded[2]; /* 1: such a contact stays at the bridge, 2: at rest */
    bool coil_broken;
    double contact_ohms; /* of a contact at rest; above 1e6 it does not touch */
    double load;         /* Nm that pull at the joint */
    bool deaf;           /* what stands between the stop line and the enable of the gate driver is broken */
    joint_can_frame to[64], from;
    unsigned put, got; /* `to` */
    bool answered;
    unsigned unasked; /* frames that nobody asked for */
    joint_can_answer told;
    uint8_t flash[HAL_STORE_BYTES];
    size_t written;
    bool flash_broken;
    uint64_t periods, fed, patience;
} H;

/* ---------------------------------------------------------- what is on the board */

/* The coils of the relays have their current. */
static bool pulled(void) {
    return H.level[PIN_RELEASE] && (H.level[PIN_PERMIT] || H.deaf) && !H.coil_broken && B.bus > 17;
}

static bool enabled(void) {
    return H.level[PIN_ENABLE] && (H.level[PIN_PERMIT] || H.deaf) && pulled();
}

/* The contacts take 8 ms to the bridge and bounce there for 1 ms, and 5 ms back. */
static void relays(void) {
    const bool on = pulled();
    H.pulls = on == H.level[PIN_COIL] ? H.pulls + 1 : 0;
    H.level[PIN_COIL] = on;
    for (int i = 0; i < 2; i++) {
        if (on && H.pulls >= 160) {
            H.leads[i] = H.pulls >= 180 || H.pulls % 8 < 4;
        } else if (!on && H.pulls >= 100) {
            H.leads[i] = false;
        }
        H.leads[i] = H.welded[i] ? H.welded[i] == 1 : H.leads[i];
        /* While the bridge works its wires are anywhere. */
        H.level[PIN_AWAY_U + i] = H.level[PIN_ASK] && (B.next.on ? H.periods & 1 : !H.leads[i]);
    }
}

static bool awake(void) {
    return enabled() && H.waking == 0;
}

static void driver(void) {
    if (!enabled()) {
        /* All gates are low at once; after 1 ms the driver forgets. */
        B.next.on = false;
        if (++H.asleep >= 20) {
            H.broken = false;
        }
        H.waking = 20;
        H.trimmed = 0;
    } else {
        H.asleep = 0;
        H.waking -= H.waking > 0;
    }
    H.broken = H.broken || B.tripped;
    B.tripped = false;
    H.level[PIN_FAULT] = !H.broken && H.waking == 0;
    if (!H.level[PIN_FAULT]) {
        H.latched = true;
        H.on = false;
    }
}

static uint16_t code(double volts) {
    double share = volts / 3.3;
    share = share < 0 ? 0 : share > 1 ? 1 : share;
    return (uint16_t)(((uint32_t)(share * 4095 + 0.5)) << 4 | (uint32_t)(share * 15));
}

/* `beta` of the one on the board, NCP18XH103F03RB, and of the one that registry/motor/brushless has. */
static double ntc(double celsius, double beta) {
    double ohms = 10000 * exp(beta * (1 / (celsius + 273.15) - 1 / 298.15));
    return H.ntc_open ? 3.3 : 3.3 * ohms / (ohms + 10000);
}

/* One period: the converter, the interrupt, the motor. */
static void pass(void) {
    relays();
    driver();
    joint_sense in;
    bench_sense(&B, &in);
    hal_motor_sample s = {0};
    for (int k = 0; k < 3; k++) {
        /* 2 mohm and 20 V/V. Up to 4 mV beside the zero, less after 100 us with CAL high; how much less is an
         * assumption. As long as CAL is high the inputs are shorted. */
        double off = k == 0 ? (H.trimmed > 2 ? 0.001 : 0.004) : 0;
        double out = 1.65 + 20 * (off + (H.level[PIN_ZERO] ? 0 : 0.002 * (double)in.amps[k]));
        out = out < 0.25 ? 0.25 : out > 3.05 ? 3.05 : out; /* the amplifiers do not reach further */
        s.current[k] = code(awake() ? out : 0);
    }
    s.input[0] = code(B.bus * 6800 / 106800);
    s.input[1] = code(ntc(H.board_c, 3380));
    s.input[2] = code(ntc(H.motor_c, 3988));
    H.trimmed += awake() && H.level[PIN_ZERO];
    if (H.step) {
        H.step(NULL, &s);
    }
    B.next.on = H.on && awake();
    if (B.next.on && !(H.leads[0] && H.leads[1])) {
        printf("FAIL the bridge works on a motor that is not there\n");
        exit(1);
    }
    /* A shorted winding: the current is what the magnets induce over the resistance, whose rise takes less than a
     * millisecond. */
    const bool shorted = !B.next.on && !H.leads[0] && !H.leads[1];
    B.load_torque = H.load - (shorted ? B.ratio * B.kt * B.kt * B.speed / (1.5 * (B.ohms + H.contact_ohms)) : 0);
    bench_turn(&B);
    H.periods++;
    if (H.patience && H.periods - H.fed > H.patience) {
        printf("FAIL the watchdog bites\n");
        exit(1);
    }
}

/* ------------------------------------------------------------------------- hal.h */

/* MT6701 after its datasheet, 7.8: 14 bits of the angle, 4 of the state and 6 of a CRC, the first bit first, each of
 * them from a rising edge of the clock on. Nobody drives the line as long as the chip is not selected. */
static void behind(hal_pin pin, bool high) {
    static bool clock;
    const bool rises = pin == PIN_BEHIND_SCK && high && !clock;
    clock = pin == PIN_BEHIND_SCK ? high : clock;
    if (pin == PIN_BEHIND_CS) {
        double turn = (H.behind_back ? -1 : 1) * bench_position(&B) / (2 * M_PI) + H.behind_zero;
        uint32_t data = (uint32_t)((turn - floor(turn)) * 16384) % 16384 << 4 | (H.behind_loose ? 2 : 0);
        uint32_t left = data << 6; /* divided by x^6 + x + 1 */
        for (int bit = 23; bit >= 6; bit--) {
            left ^= left >> bit & 1 ? 0x43u << (bit - 6) : 0;
        }
        H.behind_frame = (data << 6 | left) ^ (H.behind_cut == 3 ? 0x000400 : 0);
        H.level[PIN_BEHIND_MISO] = true;
    } else if (rises && !H.level[PIN_BEHIND_CS]) {
        H.level[PIN_BEHIND_MISO] = H.behind_frame >> 23 & 1;
        H.behind_frame <<= 1;
    }
}

void hal_init(void) {}
void hal_delay_us(uint32_t us) {
    (void)us; /* far below a period */
}
uint32_t hal_millis(void) {
    return (uint32_t)(H.periods / 20);
}
void hal_pin_mode(hal_pin pin, hal_mode mode) {
    H.output[pin] = mode == HAL_OUT;
    H.level[pin] = mode == HAL_OUT ? H.latch[pin] : mode == HAL_IN_PULLUP ? true : H.level[pin];
}
void hal_pin_write(hal_pin pin, bool high) {
    H.latch[pin] = high;
    H.level[pin] = H.output[pin] ? high : H.level[pin];
    behind(pin, H.level[pin]);
}
bool hal_pin_read(hal_pin pin) {
    return pin == PIN_BEHIND_MISO && H.behind_cut == 1   ? true
           : pin == PIN_BEHIND_MISO && H.behind_cut == 2 ? false
                                                         : H.level[pin];
}
void hal_watchdog_start(uint32_t ms) {
    H.patience = ms * 20;
    H.fed = H.periods;
}
void hal_watchdog_feed(void) {
    H.fed = H.periods;
}

void hal_idle(void) {
    swapcontext(&firmware, &test);
}

int hal_motor_init(hal_motor m, const hal_motor_setup *setup, void (*step)(void *, const hal_motor_sample *),
                   void *context) {
    (void)m;
    (void)context;
    H.setup = *setup;
    H.step = step;
    bool fits = setup->pwm_hertz == 20000 && setup->currents == 3 && setup->trip == PIN_FAULT;
    return fits && H.refuses != 3 ? HAL_OK : HAL_ERANGE;
}
void hal_motor_duty(hal_motor m, uint16_t u, uint16_t v, uint16_t w) {
    (void)m;
    B.next.duty[0] = (float)u / 65535.0f;
    B.next.duty[1] = (float)v / 65535.0f;
    B.next.duty[2] = (float)w / 65535.0f;
}
void hal_motor_on(hal_motor m, bool on) {
    (void)m;
    H.on = on && !H.latched;
}
bool hal_motor_tripped(hal_motor m) {
    (void)m;
    return H.latched;
}
void hal_motor_clear(hal_motor m) {
    (void)m;
    H.latched = !H.level[PIN_FAULT];
}

int hal_spi_init(hal_spi bus, uint32_t hertz, int mode) {
    (void)bus;
    return hertz <= 10000000 && mode == 1 && H.refuses != 1 ? HAL_OK : HAL_ERANGE;
}
void hal_spi_gap(hal_spi bus, uint32_t ns) {
    (void)bus;
    if (ns < 350) {
        printf("FAIL the encoder needs 350 ns\n");
        exit(1);
    }
}

static uint16_t with_parity(uint32_t value) {
    value &= 0x3fff;
    value |= H.errors ? 0x4000 : 0;
    return (uint16_t)(value | (uint32_t)(__builtin_popcount(value) & 1) << 15);
}

/* AS5047P: what a frame asks for comes with the next one. */
uint16_t hal_spi_exchange16(hal_spi bus, hal_pin select, uint16_t out) {
    (void)bus;
    (void)select;
    uint16_t said = H.answer;
    uint32_t reg = out & 0x3fff;
    if (__builtin_popcount(out) & 1) {
        H.errors |= 4;
        H.answer = with_parity(0);
    } else if (!(out & 0x4000)) {
        printf("FAIL the firmware writes to the encoder\n");
        exit(1);
    } else if (reg == 0x3fff) {
        joint_sense in;
        bench now = B;
        bench_sense(&now, &in);
        H.answer = with_parity(in.encoder >> 18);
    } else if (reg == 0x3ffc) {
        H.answer = with_parity(H.no_magnet ? 0x09ff : 0x0180);
    } else if (reg == 0x0001) {
        uint32_t e = H.errors;
        H.errors = 0;
        H.answer = with_parity(e);
    } else {
        H.errors |= 2;
        H.answer = with_parity(0);
    }
    return H.miso == 1 ? 0xffff : H.miso == 2 ? 0 : said;
}

int hal_can_init(hal_can bus, uint32_t rate, uint32_t fast) {
    (void)bus;
    return rate == 1000000 && fast == 5000000 && H.refuses != 2 ? HAL_OK : HAL_ERANGE;
}
int hal_can_accept(hal_can bus, uint32_t id, uint32_t mask, bool extended) {
    (void)bus;
    return id == 0 && mask == 0 && !extended ? HAL_OK : HAL_ERANGE;
}
int hal_can_send(hal_can bus, const hal_can_frame *f) {
    (void)bus;
    IS("a frame of FD", f->fd && f->fast && !f->extended, true);
    H.from.id = (uint16_t)f->id;
    H.from.length = f->length;
    memcpy(H.from.data, f->data, f->length);
    H.unasked += H.answered;
    H.answered = true;
    if (f->id == JOINT_CAN_ANSWER + NODE) {
        IS("an answer", joint_can_get_answer(&H.from, &H.told), true);
    }
    return HAL_OK;
}
bool hal_can_get(hal_can bus, hal_can_frame *f) {
    (void)bus;
    if (H.got == H.put) {
        return false;
    }
    const joint_can_frame *t = &H.to[H.got++ % 64];
    *f = (hal_can_frame){.id = t->id, .fd = true, .fast = true, .length = t->length};
    memcpy(f->data, t->data, t->length);
    return true;
}

int hal_store_read(void *to, size_t n) {
    if (H.written != n) {
        return HAL_EDATA;
    }
    memcpy(to, H.flash, n);
    return HAL_OK;
}
int hal_store_write(const void *from, size_t n) {
    IS("the bridge is off while flash is written", H.on, false);
    if (H.flash_broken) {
        return HAL_EDATA;
    }
    memcpy(H.flash, from, n);
    H.written = n;
    return HAL_OK;
}

/* ------------------------------------------------------------------------- the hub */

static void wait(double seconds) {
    for (long n = lround(seconds * 20000); n > 0; n--) {
        pass();
        swapcontext(&test, &firmware);
    }
}

static void hear(const joint_can_frame *f) {
    H.answered = false;
    H.to[H.put++ % 64] = *f;
}

static uint32_t request_bits(uint8_t operation, uint16_t index, uint32_t bits) {
    joint_can_frame f = {.id = JOINT_CAN_REQUEST + NODE, .length = 8};
    f.data[0] = operation;
    f.data[1] = (uint8_t)H.put;
    f.data[2] = (uint8_t)index;
    for (int i = 0; i < 4; i++) {
        f.data[4 + i] = (uint8_t)(bits >> 8 * i);
    }
    hear(&f);
    for (int i = 0; i < 400 && !(H.answered && H.from.id == JOINT_CAN_REPLY + NODE); i++) {
        wait(1.0 / 20000);
    }
    IS("reply", H.from.id, JOINT_CAN_REPLY + NODE);
    IS("reply to this request", H.from.data[1], f.data[1]);
    IS("accepted", H.from.data[0], operation);
    bits = 0;
    for (int i = 0; i < 4; i++) {
        bits |= (uint32_t)H.from.data[4 + i] << 8 * i;
    }
    return bits;
}

static uint32_t request(uint8_t operation, uint16_t index, float value) {
    return request_bits(operation, index, joint_can_bits(value));
}

static joint_can_command ORDER;
/* Says ORDER once per millisecond. */
static void move(double seconds) {
    for (long n = lround(seconds * 1000); n > 0; n--) {
        ORDER.counter = (ORDER.counter + 1) & 15;
        joint_can_frame f;
        joint_can_put_command(&f, NODE, &ORDER);
        hear(&f);
        wait(0.001);
    }
}

/* ------------------------------------------------------------------------- stories */

static void torque(float nm) {
    ORDER = (joint_can_command){.kind = JOINT_CAN_MOVE, .torque = nm, .limit = 8, .counter = ORDER.counter};
}

/* rad of the joint, while the encoder on the rotor sees nothing. */
static void put_to(double place) {
    H.miso = 1;
    wait(0.01);
    B.angle = place * B.ratio;
    B.speed = 0;
    H.miso = 0;
    wait(0.1);
}

static void test_output_wire(void) {
    H.behind_zero = 0.3;
    wait(0.2);
    request(JOINT_CAN_WRITE, 28, 0); /* as joint24 comes: nothing behind the gear */
    request(JOINT_CAN_DO, JOINT_CAN_CALIBRATE, 0);
    wait(8);
    request_bits(JOINT_CAN_WRITE, 28, 1);
    wait(0.1);
    request(JOINT_CAN_DO, JOINT_CAN_ZERO_HERE, 0);
    const double zero = bench_position(&B);
    put_to(zero + 2.1);
    torque(0);
    ORDER.kind = JOINT_CAN_OFF;
    move(0.01);
    BETWEEN("where somebody has put it, rad", H.told.position, 2.099, 2.101);
    /* Somebody turns it while nobody looks. */
    for (int k = -3; k <= 3; k++) {
        put_to(zero + k * 0.97);
        move(0.01);
        IS("knows its place", H.told.referenced, true);
        IS("fault", H.told.fault, JOINT_FINE);
        BETWEEN("rad off", H.told.position - (bench_position(&B) - zero), -0.001, 0.001);
    }
    for (int how = 1; how <= 4; how++) {
        H.behind_cut = how < 4 ? how : 0;
        H.behind_loose = how == 4;
        wait(0.2);
        move(0.01);
        IS("fault", H.told.fault, JOINT_OUTPUT);
        IS("knows no place any more", H.told.referenced, false);
        H.behind_cut = 0;
        H.behind_loose = false;
        request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
        wait(0.1);
        move(0.01);
        IS("knows its place again", H.told.referenced, true);
    }
    /* A line on ground says that the encoder is at its 0. Where it comes from beside that, it may stay there; where
     * nobody knows, it is not believed. */
    const double nothing = (-0.3 + 0.5 / 16384) * 2 * M_PI;
    put_to(nothing + 0.001);
    B.angle = nothing * B.ratio;
    wait(0.3);
    move(0.01);
    IS("stands at its 0", H.told.referenced && H.told.fault == JOINT_FINE, true);
}

/* Calibrated over the bus, 0 where it stands, and awake. */
static void ready(void) {
    wait(0.2);
    request(JOINT_CAN_DO, JOINT_CAN_CALIBRATE, 0);
    wait(8);
    request(JOINT_CAN_DO, JOINT_CAN_ZERO_HERE, 0);
    wait(0.01);
}

static void test_new_board(void) {
    wait(0.2);
    torque(1);
    move(0.05);
    BETWEEN("periods for the zero of the amplifiers", H.trimmed, 3, 10);
    IS("which are over", H.level[PIN_ZERO], false);
    IS("refused without calibration", H.told.refused, true);
    ready();
    torque(0);
    move(0.002);
    IS("calibrated", H.told.calibrated, true);
    IS("no fault", H.told.fault, JOINT_FINE);
    NEAR("resistance, ohm", joint_can_number(request(JOINT_CAN_READ, 64, 0)), 0.051, 0.05);
    torque(0);
    ORDER.kind = JOINT_CAN_OFF;
    move(0.01);
    IS("saved: calibration and zero", joint_can_bits(0) + request(JOINT_CAN_READ, 84, 0), 2);
    IS("in flash", H.written, sizeof(joint_stored));
    double zero = bench_position(&B);
    ORDER = (joint_can_command){
        .kind = JOINT_CAN_MOVE, .position = 0.5f, .kp = 80, .kd = 2, .limit = 6, .counter = ORDER.counter};
    move(1.5);
    /* Friction and cogging of the motor, 0.018 Nm times 15, against 80 Nm/rad: 3.4 mrad. */
    BETWEEN("position, rad", bench_position(&B) - zero, 0.496, 0.504);
    BETWEEN("as the joint says", H.told.position - (bench_position(&B) - zero), -0.001, 0.001);
    BETWEEN("supply, V", H.told.bus, 23.7, 24.3);
    BETWEEN("board, C", H.told.board, 39, 41);
    IS("frames nobody asked for", H.unasked, 0);

    H.flash_broken = true;
    ORDER.kind = JOINT_CAN_OFF;
    move(0.01);
    request(JOINT_CAN_DO, JOINT_CAN_SAVE, 0);
    wait(0.01);
    IS("flash that is worn out", request(JOINT_CAN_READ, 85, 0), 1);
}

static void test_stall_on_board(void) {
    ready();
    B.blocked = true;
    torque(4);
    move(0.05);
    NEAR("torque at stall, Nm", B.torque * 15, 4, 0.05);
    NEAR("as the joint says", H.told.torque, 4, 0.05);
    torque(-4);
    move(0.05);
    NEAR("the other way, Nm", B.torque * 15, -4, 0.05);
}

/* Somebody opens the loop of the emergency stop. */
static void test_stop_line(void) {
    ready();
    torque(1);
    move(0.05);
    IS("bridge", B.now.on, true);
    H.unasked = 0;
    H.level[PIN_PERMIT] = false;
    wait(2.0 / 20000);
    IS("off within two periods", B.now.on, false);
    wait(0.005);
    IS("the joint says so by itself", H.unasked, 1);
    IS("why", H.told.fault, JOINT_STOPPED);
    H.level[PIN_PERMIT] = true;
    move(0.1);
    IS("still off with the loop closed and commands coming", B.now.on, false);
    IS("fault", H.told.fault, JOINT_STOPPED);
    request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
    wait(0.07);
    move(0.05);
    IS("runs after a clear", B.now.on, true);
    IS("no fault", H.told.fault, JOINT_FINE);
    /* Told to run while the loop is open. */
    ORDER.kind = JOINT_CAN_OFF;
    move(0.01);
    H.level[PIN_PERMIT] = false;
    wait(0.1);
    torque(1);
    move(0.05);
    IS("bridge", B.now.on, false);
    IS("refused", H.told.refused, true);
}

/* The enable of the gate driver stays although the line is open. */
static void test_stop_line_stuck(void) {
    ready();
    torque(1);
    move(0.05);
    H.deaf = true;
    H.level[PIN_PERMIT] = false;
    wait(2.0 / 20000);
    IS("off within two periods", B.now.on, false);
    wait(0.01);
    H.level[PIN_PERMIT] = true;
    wait(0.01);
    request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
    wait(0.07);
    move(0.05);
    IS("one way to stop is not enough to go on", B.now.on, false);
    IS("why", H.told.fault, JOINT_UNGUARDED);
    /* Repaired: the next time the line opens shows it. */
    H.deaf = false;
    H.level[PIN_PERMIT] = false;
    wait(0.01);
    H.level[PIN_PERMIT] = true;
    wait(0.01);
    request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
    wait(0.07);
    move(0.05);
    IS("runs again", B.now.on, true);
    IS("no fault", H.told.fault, JOINT_FINE);
}

/* Nobody has to press a button for that: a joint that is off brakes. */
static void test_brakes_at_rest(void) {
    wait(0.5);
    IS("nobody has asked for anything", H.leads[0] || H.leads[1] || H.level[PIN_RELEASE], false);
    ready();
    wait(0.2);
    IS("after a calibration", H.leads[0] || H.leads[1], false);
    torque(1);
    move(0.03);
    IS("runs 30 ms after the first word", H.told.state, JOINT_RUNNING);
    ORDER.kind = JOINT_CAN_OFF;
    move(0.001);
    IS("bridge", B.now.on, false);
    IS("coils", H.level[PIN_COIL], false);
    move(0.007);
    IS("brakes", H.leads[0] || H.leads[1], false);
    /* A supply that sags is no fault of the relays. */
    torque(1);
    move(0.05);
    B.bus = 15;
    move(0.05);
    IS("off below what the coils need", B.now.on, false);
    ORDER.kind = JOINT_CAN_OFF;
    move(0.1);
    IS("which is no broken brake", H.told.fault, JOINT_STOPPED);
    /* Whoever asks once and falls silent holds no arm up. */
    B.bus = 24;
    request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
    H.told.state = JOINT_FAULT;
    ORDER = (joint_can_command){.kind = JOINT_CAN_MOVE, .kp = 1, .limit = 1, .counter = ORDER.counter};
    move(0.001);
    wait(0.15);
    IS("one word is not enough", H.leads[0] || H.leads[1], false);
}

static void test_broken_brake(void) {
    ready();
    for (int how = 0; how < 5; how++) {
        ORDER.kind = JOINT_CAN_OFF;
        move(0.05);
        H.welded[0] = how == 0 ? 1 : how == 1 ? 2 : 0;
        H.welded[1] = how == 2 ? 1 : how == 3 ? 2 : 0;
        H.coil_broken = how == 4;
        wait(0.005);
        torque(1);
        move(0.05);
        IS("why", H.told.fault, JOINT_UNGUARDED);
        IS("bridge", B.now.on, false);
        IS("coils", H.level[PIN_RELEASE], false);
        request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
        move(0.05);
        IS("clear alone does not help", H.told.fault, JOINT_UNGUARDED);
        /* Repaired. The line has to be open for once. */
        H.welded[0] = H.welded[1] = 0;
        H.coil_broken = false;
        H.level[PIN_PERMIT] = false;
        wait(0.05);
        H.level[PIN_PERMIT] = true;
        request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
        move(0.05);
        IS("runs again", H.told.state, JOINT_RUNNING);
    }
}

/* What a joint carries before it lets go tells how fast it may sink. */
static void test_weak_brake(void) {
    ready();
    H.load = 4;
    /* A good contact, one as bad as its sheet allows, and one that does not touch. */
    static const double CONTACT[] = {0.005, 0.1, 1e9};
    /* A joint near the hand, and the shoulder of an arm: that one takes a while to fall. */
    static const double INERTIA[] = {0.02, 0.2};
    for (int how = 0; how < 6; how++) {
        if (how == 3) {
            IS("it fell, and says so", H.told.fault, JOINT_UNGUARDED);
            request(JOINT_CAN_WRITE, 27, 0);
            request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
            wait(0.05);
        }
        B.load_inertia = INERTIA[how / 3];
        H.contact_ohms = CONTACT[how % 3];
        ORDER = (joint_can_command){.kind = JOINT_CAN_MOVE, .kp = 200, .kd = 12, .limit = 8, .counter = ORDER.counter};
        request(JOINT_CAN_DO, JOINT_CAN_ZERO_HERE, 0);
        move(1);
        IS("holds", H.told.state, JOINT_RUNNING);
        NEAR("carries, Nm", fabs(H.told.torque), 4, 0.15);
        ORDER.kind = JOINT_CAN_OFF;
        move(0.6);
        if (how % 3 == 2) {
            BETWEEN("falls, rad/s", fabs(B.speed / B.ratio), 5, 1000);
            B.speed = 0; /* on the table */
        } else {
            /* Friction and cogging of the motor, 0.27 Nm at the joint: held against them, sinking with them. */
            NEAR("one phase of the shorted motor, ohm", joint_can_number(request(JOINT_CAN_READ, 87, 0)),
                 B.ohms + CONTACT[how % 3], 0.2);
            IS("a brake", H.told.fault, JOINT_FINE);
        }
    }
    IS("it fell, and says so", H.told.fault, JOINT_UNGUARDED);
    joint_stored kept;
    memcpy(&kept, H.flash, sizeof kept);
    IS("and will after the next power-up", kept.settings[26], 1);
    H.load = 0;
    H.contact_ohms = 0.005;
    B.load_inertia = 0.2;
    H.level[PIN_PERMIT] = false;
    wait(0.05);
    H.level[PIN_PERMIT] = true;
    request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
    torque(1);
    move(0.05);
    IS("no button makes a contact better", H.told.fault, JOINT_UNGUARDED);
    ORDER.kind = JOINT_CAN_OFF;
    move(0.01);
    /* Somebody has changed the relay. */
    request(JOINT_CAN_WRITE, 27, 0);
    request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
    wait(0.05);
    torque(1);
    move(0.05);
    IS("runs again", H.told.state, JOINT_RUNNING);
    /* Let go while it turns, without a load: with a brake it comes to rest. */
    ORDER.kind = JOINT_CAN_OFF;
    move(0.6);
    IS("rests", H.told.fault, JOINT_FINE);
    request(JOINT_CAN_DO, JOINT_CAN_ZERO_HERE, 0);
    /* A shoulder that swings when it is let go. */
    torque(3);
    move(0.4);
    IS("no fault yet", H.told.fault, JOINT_FINE);
    BETWEEN("swings, rad/s", fabs(B.speed / B.ratio), 3, 12);
    ORDER.kind = JOINT_CAN_OFF;
    move(0.6);
    IS("comes to rest", H.told.fault, JOINT_FINE);
    /* Without a brake, let go on its way down: nobody knows the load, but none that it can carry sinks so fast. */
    H.contact_ohms = 1e9;
    H.load = 4;
    torque(1);
    move(0.05);
    ORDER.kind = JOINT_CAN_OFF;
    move(0.6);
    IS("falls", H.told.fault, JOINT_UNGUARDED);
}

/* 1: cut, reads as ones; 2: on ground, reads as zeros; 3: the magnet falls off. */
static void test_encoder_wire(void) {
    ready();
    for (int how = 1; how <= 3; how++) {
        torque(1);
        move(0.05);
        IS("runs", H.told.state, JOINT_RUNNING);
        double before = B.speed;
        H.miso = how < 3 ? how : 0;
        H.no_magnet = how == 3;
        move(0.02);
        IS("encoder", H.told.fault, JOINT_ENCODER);
        move(0.3);
        BETWEEN("comes to rest, rad/s", fabs(B.speed), 0, fabs(before) * 0.1 + 5);
        H.miso = 0;
        H.no_magnet = false;
        wait(0.05);
        request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
        wait(0.07);
        torque(0);
        move(0.002);
        IS("knows no position any more", H.told.referenced, false);
        ORDER.kind = JOINT_CAN_OFF;
        move(0.01);
    }
    /* One bad frame in a while is none. */
    torque(1);
    for (int i = 0; i < 20; i++) {
        H.answer ^= 0x0010;
        move(0.01);
    }
    IS("runs through single errors", H.told.state, JOINT_RUNNING);
}

static void test_gate_driver(void) {
    ready();
    torque(1);
    move(0.05);
    B.ground = true;
    move(0.01);
    IS("phase to ground", H.told.fault, JOINT_OVERCURRENT);
    IS("bridge", B.now.on, false);
    /* It stays: whoever clears is told again. */
    B.ground = false;
    B.tripped = true;
    request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
    /* The driver has slept while the joint braked, and wakes up for the next start. */
    move(0.05);
    B.tripped = true;
    move(0.1);
    IS("still there", H.told.fault, JOINT_OVERCURRENT);
    request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
    wait(0.08);
    move(0.05);
    IS("over after a sleep of the driver", H.told.state, JOINT_RUNNING);
    IS("bridge", B.now.on, true);
}

static void test_hub_is_gone(void) {
    ready();
    torque(1);
    move(0.05);
    IS("runs", H.told.state, JOINT_RUNNING);
    H.unasked = 0;
    wait(0.09);
    IS("not yet", H.unasked, 0);
    wait(0.02);
    IS("silence", H.told.fault, JOINT_SILENCE);
    IS("told once", H.unasked, 1);
}

static void test_thermometers(void) {
    ready();
    double most = 0, board = 0;
    for (double c = -20; c <= 80; c += 5) {
        H.motor_c = H.board_c = c;
        wait(0.4);
        board = fmax(board, fabs(joint_can_number(request(JOINT_CAN_READ, 86, 0)) - c));
        most = fmax(most, fabs(joint_can_number(request(JOINT_CAN_READ, 83, 0)) - c));
    }
    BETWEEN("motor, error in K", most, 0, 0.2);
    BETWEEN("board, error in K", board, 0, 0.2);
    H.board_c = 40;
    H.motor_c = 40;
    wait(0.4);
    torque(1);
    move(0.05);
    IS("runs", H.told.state, JOINT_RUNNING);
    H.motor_c = 85;
    move(0.4);
    IS("too hot", H.told.fault, JOINT_TOO_HOT);
    H.motor_c = 40;
    wait(0.4);
    request(JOINT_CAN_DO, JOINT_CAN_CLEAR, 0);
    wait(0.07);
    move(0.05);
    IS("runs again", H.told.state, JOINT_RUNNING);
    H.ntc_open = true;
    move(0.4);
    IS("wire of a thermometer is cut", H.told.fault, JOINT_NO_THERMOMETER);
}

/* How often in a second the lamp goes on, and for what share of it. */
static void lamp(int *flashes, double *share) {
    int lit = 0;
    bool was = H.level[PIN_LED];
    *flashes = 0;
    for (int ms = 0; ms < 1000; ms++) {
        wait(0.001);
        *flashes += H.level[PIN_LED] && !was;
        was = H.level[PIN_LED];
        lit += was;
    }
    *share = lit / 1000.0;
}

/* Whoever looks at the lamp can tell all of these from each other. */
static void test_lamp(void) {
    int flashes;
    double share;
    if (H.refuses) {
        lamp(&flashes, &share);
        BETWEEN("flickers where something did not start, 1/s", flashes, 9, 11);
        BETWEEN("half of the time", share, 0.4, 0.6);
        return;
    }
    ready();
    lamp(&flashes, &share);
    IS("off: flashes", flashes, 1);
    BETWEEN("short ones", share, 0.03, 0.07);
    torque(0);
    move(0.05);
    int gone = 0;
    for (int i = 0; i < 50; i++) {
        move(0.01);
        gone += !H.level[PIN_LED];
    }
    IS("steady while it runs", gone, 0);
    wait(0.2);
    IS("the hub is gone", H.told.fault, JOINT_SILENCE);
    lamp(&flashes, &share);
    IS("fault: flashes", flashes, 2);
}

static char stack[1 << 20];

static void run_firmware(void) {
    joint24_main();
}

int main(int count, char **names) {
    static const struct {
        const char *name;
        void (*run)(void);
    } all[] = {
        {"new-board", test_new_board},
        {"stall", test_stall_on_board},
        {"stop-line", test_stop_line},
        {"stop-line-stuck", test_stop_line_stuck},
        {"brakes-at-rest", test_brakes_at_rest},
        {"broken-brake", test_broken_brake},
        {"weak-brake", test_weak_brake},
        {"encoder-wire", test_encoder_wire},
        {"output-wire", test_output_wire},
        {"gate-driver", test_gate_driver},
        {"hub-is-gone", test_hub_is_gone},
        {"thermometers", test_thermometers},
        {"lamp", test_lamp},
        {"no-encoder-bus", test_lamp},
        {"no-hub-bus", test_lamp},
        {"no-timer", test_lamp},
    };
    for (size_t i = 0; count == 2 && i < sizeof all / sizeof *all; i++) {
        if (strcmp(names[1], all[i].name) == 0) {
            bench_init(&B, false);
            B.encoder_age = 0; /* ANGLECOM */
            H.level[PIN_PERMIT] = true;
            H.waking = 20;
            H.contact_ohms = 0.005;
            H.board_c = 40;
            H.motor_c = 30;
            H.answered = true;
            H.refuses = strcmp(names[1], "no-encoder-bus") == 0 ? 1
                        : strcmp(names[1], "no-hub-bus") == 0   ? 2
                        : strcmp(names[1], "no-timer") == 0     ? 3
                                                                : 0;
            getcontext(&firmware);
            firmware.uc_stack.ss_sp = stack;
            firmware.uc_stack.ss_size = sizeof stack;
            makecontext(&firmware, run_firmware, 0);
            swapcontext(&test, &firmware);
            all[i].run();
            return failures > 0;
        }
    }
    return 2;
}
