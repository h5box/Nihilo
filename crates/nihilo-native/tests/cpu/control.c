/* The control of a brushless motor, as firmware does it 20,000 times a second: currents into the
 * frame of the rotor, two controllers with limits, voltages back into three duties. The motor is a
 * few lines, too. It runs in flash, in RAM where the start-up code has put it, and at an address that
 * nobody knew ahead of time.
 *
 * With PERIOD each round waits for the next so many counts of a counter that the chip has explained. */
#include "chip_registers.h"
#include "firmware.h"

#ifndef ROUNDS
#define ROUNDS 200
#endif

typedef struct {
    float angle, speed, d, q;   /* of the motor */
    float sum_d, sum_q, wanted; /* of the controllers */
    float duty[3];
} motor;

#define ALWAYS static inline __attribute__((always_inline))

/* The square root and a product with a sum, rounded once: the core has instructions for them. */
ALWAYS float root(float v) {
#ifdef __ARM_FP
    float r;
    __asm__("vsqrt.f32 %0, %1" : "=t"(r) : "t"(v));
    return r;
#else
    float r = v > 1 ? v : 1;
    for (int i = 0; i < 12; i++)
        r = 0.5f * (r + v / r);
    return r;
#endif
}
ALWAYS float more(float sum, float a, float b) {
#ifdef __ARM_FP
    __asm__("vfma.f32 %0, %1, %2" : "+t"(sum) : "t"(a), "t"(b));
    return sum;
#else
    return sum + a * b;
#endif
}
ALWAYS float limit(float v, float most) {
    return v > most ? most : v < -most ? -most : v;
}

/* For -pi to pi. */
ALWAYS float sine(float x) {
    x = x > 1.5707964f ? 3.1415927f - x : x < -1.5707964f ? -3.1415927f - x : x;
    float s = x * x;
    return x * more(1.0f, s, more(-0.16666667f, s, more(0.0083333310f, s, -0.00019840874f)));
}
ALWAYS float turned(float angle) {
    return angle > 3.1415927f ? angle - 6.2831853f : angle < -3.1415927f ? angle + 6.2831853f : angle;
}

ALWAYS void control(motor *m, const uint16_t raw[2]) {
    float a = ((float)(int32_t)raw[0] - 2048) * 0.01f, b = ((float)(int32_t)raw[1] - 2048) * 0.01f;
    float s = sine(m->angle), c = sine(turned(m->angle + 1.5707964f));
    float beta = (a + 2 * b) * 0.57735027f;
    float d = more(a * c, beta, s), q = more(-a * s, beta, c);
    float wrong_d = -d, wrong_q = m->wanted - q;
    m->sum_d = limit(more(m->sum_d, wrong_d, 0.02f), 10);
    m->sum_q = limit(more(m->sum_q, wrong_q, 0.02f), 10);
    float vd = more(m->sum_d, wrong_d, 0.8f), vq = more(m->sum_q, wrong_q, 0.8f);
    float length = root(vd * vd + vq * vq);
    if (length > 12) {
        vd *= 12 / length;
        vq *= 12 / length;
    }
    float va = vd * c - vq * s, vb = 0.8660254f * more(vd * s, vq, c);
    float phase[3] = {va, vb - 0.5f * va, -vb - 0.5f * va};
    float low = phase[0], high = phase[0];
    for (int i = 1; i < 3; i++) {
        low = phase[i] < low ? phase[i] : low;
        high = phase[i] > high ? phase[i] : high;
    }
    for (int i = 0; i < 3; i++)
        m->duty[i] = 0.5f + (phase[i] - 0.5f * (low + high)) * 0.04f;
    /* The motor */
    m->d += (vd - m->d) * 0.1f;
    m->q += (vq - m->speed * 0.01f - m->q) * 0.1f;
    m->speed += m->q * 0.5f - m->speed * 0.001f;
    m->angle = turned(m->angle + m->speed * 0.00005f);
}

__attribute__((noinline)) static void in_flash(motor *m, const uint16_t raw[2]) {
    control(m, raw);
}
__attribute__((noinline, section(".ramcode"))) static void in_ram(motor *m, const uint16_t raw[2]) {
    control(m, raw);
}

/* With conditions and numbers of its own, and without calls, so that it can stand anywhere. */
__attribute__((noinline, aligned(8))) static uint32_t anywhere(const uint32_t *v, uint32_t n) {
    uint32_t sum = 0x12345678, high = 0, low = ~0u;
    for (uint32_t i = 0; i < n; i++) {
        uint32_t now = v[i] ^ 0xa5c3b10f;
        if (now & 1)
            sum += now;
        else
            sum ^= now >> 3;
        high = now > high ? now : high;
        low = now < low ? now : low;
    }
    return sum ^ high ^ low << 1;
}
__attribute__((noinline, aligned(8))) static void behind(void) {
    __asm__ volatile("");
}

static uint32_t numbers[32];
static uint64_t room[80];

static void somewhere_else(uint32_t round) {
    uintptr_t from = (uintptr_t)anywhere & ~(uintptr_t)1, odd = (uintptr_t)anywhere & 1;
    uint32_t size = ((uint32_t)(uintptr_t)behind & ~1u) - (uint32_t)from;
    if (size > 400) /* the linker has put something else behind it */
        size = 400;
    uint8_t *to = (uint8_t *)room + round % 4 * 8;
    for (uint32_t i = 0; i < size; i++)
        to[i] = ((const uint8_t *)from)[i];
#ifdef __arm__
    __asm__ volatile("dsb\nisb" : : : "memory");
#else
    __asm__ volatile(".4byte 0x0000100f" : : : "memory"); /* fence.i */
#endif
    uint32_t v = ((uint32_t(*)(const uint32_t *, uint32_t))((uintptr_t)to | odd))(numbers, 32);
    put(&v, sizeof v);
}

static uint16_t measured(float v) {
    return (uint16_t)(int32_t)(limit(v * 100, 2000) + 2048);
}

int main(void) {
    static __attribute__((section(".fast"))) motor there = {.angle = 0};
    motor m = {0};
    static const uint8_t mixed[] = {3, 1, 4, 1, 5, 9, 2, 6, 5, 3, 5, 8};
    volatile uint32_t none = 0;
#ifdef PERIOD
    CHIP(REG_PACE) = 1;
    uint32_t since = CHIP(REG_COUNT);
#endif
    for (uint32_t i = 0; i < ROUNDS; i++) {
        m.wanted = i / 50 % 2 ? 4.0f : -2.5f;
        float s = sine(m.angle), c = sine(turned(m.angle + 1.5707964f));
        float a = m.d * c - m.q * s, b = m.d * s + m.q * c;
        uint16_t raw[2] = {measured(a), measured(0.8660254f * b - 0.5f * a)};
        /* Through a pointer of which nobody knows where it leads */
        there = m;
        motor *at = &there + none;
        (i % 3 ? in_ram : in_flash)(at, raw);
        m = *at;
        numbers[i % 11] += mixed[(i + none) % sizeof mixed];
#ifdef PERIOD
        for (int k = 0; k < 3; k++)
            CHIP(REG_SCRATCH) = (uint32_t)(int32_t)(m.duty[k] * 4250);
        while (CHIP(REG_COUNT) - since < PERIOD)
            ;
        since += PERIOD;
#else
        put(&m, sizeof m);
        numbers[i % 32] = numbers[(i + 7) % 32] * 1103515245 + i;
        if (i % 16 == 0)
            somewhere_else(i / 16);
#endif
    }
    put(&m, sizeof m);
    return 42;
}
