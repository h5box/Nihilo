/* The same program on this machine and on a Cortex-M4F: a joint around a small motor in `float`,
 * through calibration, a move, a cut encoder and a restart. It says what came out, bit by bit,
 * and on the chip how many instructions a period takes. */
#include "joint_node.h"

#ifdef __arm__
extern uint32_t stack_top[];
int main(void);
void reset(void);

/* Semihosting: 4 writes a text, 0x18 ends. */
static void host(uint32_t what, const void *with) {
    register uint32_t r0 __asm__("r0") = what;
    register const void *r1 __asm__("r1") = with;
    __asm__ volatile("bkpt 0xab" : "+r"(r0) : "r"(r1) : "memory");
}

static void say(const char *text) {
    host(4, text);
}

#define SYSTICK ((volatile uint32_t *)0xe000e010)
#define CPACR (*(volatile uint32_t *)0xe000ed88)

void reset(void) {
    CPACR |= 0xfu << 20; /* the unit for float */
    __asm__ volatile("dsb\nisb");
    SYSTICK[1] = 0xffffff;
    SYSTICK[2] = 0;
    SYSTICK[0] = 5;
    main();
    host(0x18, (const void *)0x20026);
    for (;;) {
    }
}

static void fault(void) {
    say("fault\n");
    host(0x18, 0);
}

__attribute__((section(".vectors"), used)) static const void *const vectors[16] = {
    stack_top, reset, fault, fault, fault, fault, fault,
};

/* What clang calls on Arm for memcpy, memset and a division of 64 bits. */
void *memcpy(void *to, const void *from, size_t n);
void *memset(void *to, int value, size_t n);
int64_t __divdi3(int64_t n, int64_t d);
#define SAME(name) __attribute__((used)) void name
SAME(__aeabi_memcpy)(void *to, const void *from, size_t n) {
    memcpy(to, from, n);
}
SAME(__aeabi_memcpy4)(void *to, const void *from, size_t n) {
    memcpy(to, from, n);
}
SAME(__aeabi_memclr)(void *to, size_t n) {
    memset(to, 0, n);
}
SAME(__aeabi_memclr4)(void *to, size_t n) {
    memset(to, 0, n);
}
SAME(__aeabi_memclr8)(void *to, size_t n) {
    memset(to, 0, n);
}
/* Quotient in r0 and r1; nobody here asks for the rest in r2 and r3. */
__attribute__((used)) int64_t __aeabi_ldivmod(int64_t n, int64_t d) {
    return __divdi3(n, d);
}

static uint32_t ticks(void) {
    return 0xffffff - SYSTICK[2];
}
#else
#include <stdio.h>
#define say(text) fputs(text, stdout)
#define ticks() 0u
#endif

static void number(const char *name, uint32_t x) {
    char text[12];
    char *at = text + sizeof text;
    *--at = 0;
    *--at = '\n';
    do {
        *--at = "0123456789abcdef"[x & 15];
        x >>= 4;
    } while (x);
    say(name);
    say(at);
}

static struct {
    foc_ab amps;
    float speed;
    int64_t at;
    foc_ab volts;
    bool on;
} motor;

static joint J;
static joint_node N;
static uint32_t sum = 2166136261u, slowest, periods, all;

static void mix(uint32_t x) {
    sum = (sum ^ x) * 16777619u;
}

static void period(bool encoder) {
    const float ohms = 0.05f, henries = 28.6e-6f, kt = 0.0273f, t = 50e-6f, inertia = 1.4e-4f, bus = 24;
    joint_sense in = {.bus = bus, .encoder_ok = encoder};
    joint_drive out;
    foc_unclarke(motor.amps, in.amps);
    in.encoder = (uint32_t)motor.at & 0xfffc0000u;
    uint32_t from = ticks();
    joint_step(&J, &in, &out);
    uint32_t took = ticks() - from;
    slowest = took > slowest ? took : slowest;
    all += took;
    periods++;
    /* Two halves: the voltage before, then the new one. */
    for (int half = 0; half < 2; half++) {
        foc_angle at = foc_sincos((uint32_t)motor.at * 7);
        float w = motor.speed * 7 * kt / 10.5f;
        foc_ab emf = {-w * at.sin, w * at.cos};
        if (motor.on) {
            motor.amps.a += (motor.volts.a - emf.a - ohms * motor.amps.a) * (0.5f * t / henries);
            motor.amps.b += (motor.volts.b - emf.b - ohms * motor.amps.b) * (0.5f * t / henries);
        } else {
            motor.amps = (foc_ab){0, 0};
        }
        float torque = kt * foc_park(motor.amps, at).q - 0.0002f * motor.speed;
        motor.speed += torque * (0.5f * t / inertia);
        motor.at += (int32_t)(motor.speed * (0.5f * t * FOC_TURN / FOC_TAU));
        motor.on = out.on;
        motor.volts = foc_clarke(out.duty[0] * bus, out.duty[1] * bus, out.duty[2] * bus);
    }
    mix(joint_can_bits(out.duty[0]));
    mix(joint_can_bits(out.duty[1]));
    mix(joint_can_bits(out.duty[2]));
}

static void run(uint32_t n) {
    for (uint32_t i = 0; i < n; i++) {
        period(true);
    }
}

static joint_can_answer move(float to, uint8_t counter) {
    joint_can_frame in, out;
    joint_can_command c = {JOINT_CAN_MOVE, counter, to, 0, 0, 6, 40, 1.5f};
    joint_can_answer a = {0};
    joint_can_put_command(&in, 1, &c);
    joint_node_hear(&N, &in, &out);
    joint_can_get_answer(&out, &a);
    return a;
}

int main(void) {
    static const joint_config config = {
        .hertz = 20000,
        .delay = 0.5f,
        .duty_max = 0.95f,
        .amps_max = 20,
        .amps_trip = 40,
        .volts_min = 10,
        .volts_soft = 26,
        .volts_max = 30,
        .board_warm = 80,
        .board_hot = 100,
        .kt = 0.0273f,
        .motor_warm = 90,
        .motor_hot = 110,
        .winding_k_w = 0.5f,
        .winding_s = 20,
        .housing_k_w = 0,
        .copper_ohms = 0.047f,
        .encoder_hertz = 300,
        .ratio = 15,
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
    motor.at = 0x23456789;
    joint_node_init(&N, &J, &config, 1, 0);
    run(1100);
    joint_calibrate(&J);
    while (J.state == JOINT_CALIBRATING) {
        period(true);
    }
    number("poles ", J.motor.poles);
    number("ohms ", joint_can_bits(J.motor.ohms));
    number("henries ", joint_can_bits(J.motor.henries));
    number("offset ", J.motor.offset);
    run(1100);
    joint_reference(&J, 0, J.reading);
    joint_can_answer a = {0};
    slowest = periods = all = 0;
    for (uint32_t i = 0; i < 500; i++) {
        a = move(0.5f, (uint8_t)(i & 15));
        run(20);
    }
    uint32_t moving = slowest, mean = all / periods;
    number("position ", joint_can_bits(a.position));
    period(false);
    for (int i = 0; i < 20; i++) {
        period(false);
    }
    number("fault ", J.fault);
    number("checksum ", sum);
#ifdef __arm__
    /* The clock of this board makes 25 ticks in a microsecond, and the emulator counts one
     * instruction per nanosecond. */
    number("instructions ", mean * 40);
    number("at most ", moving * 40);
#else
    (void)moving;
    (void)mean;
#endif
    return 0;
}
