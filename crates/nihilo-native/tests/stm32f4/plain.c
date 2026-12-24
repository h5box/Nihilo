/* plain.c - a program that knows registers only, for the model of the chip and for QEMU. It says at USART1
 * what it finds. Nothing in it may depend on how long something takes, and nothing on clocks, which QEMU
 * does not play. */
#include <stdbool.h>
#include <stdint.h>

#define REG(address) (*(volatile uint32_t *)(address))
#define AHB1ENR REG(0x40023830u)
#define APB2ENR REG(0x40023844u)
#define MODER_A REG(0x40020000u)
#define AFRH_A REG(0x40020024u)
#define USART1 0x40011000u
#define SR REG(USART1 + 0x00)
#define DR REG(USART1 + 0x04)
#define BRR REG(USART1 + 0x08)
#define CR1 REG(USART1 + 0x0c)
#define ICSR REG(0xe000ed04u)
#define AIRCR REG(0xe000ed0cu)
#define CPACR REG(0xe000ed88u)
#define ISER(n) REG(0xe000e100u + 4 * (n))
#define ICER(n) REG(0xe000e180u + 4 * (n))
#define ISPR(n) REG(0xe000e200u + 4 * (n))
#define IPR(n) (*(volatile uint8_t *)(0xe000e400u + (n)))
#define SYST_CSR REG(0xe000e010u)
#define SYST_RVR REG(0xe000e014u)
#define SYST_CVR REG(0xe000e018u)
enum { INTERRUPTS = 82, IRQ_USART1 = 37 };

static void put(char c) {
    while (!(SR & 0x80)) {
    }
    DR = (uint8_t)c;
}
static void text(const char *s) {
    while (*s)
        put(*s++);
}
static void number(const char *name, uint32_t v) {
    text(name);
    put(' ');
    for (int i = 28; i >= 0; i -= 4)
        put("0123456789abcdef"[v >> i & 15]);
    text("\r\n");
}
static uint32_t mix(uint32_t h, uint32_t v) {
    h = (h ^ v) * 16777619u;
    return h ^ h >> 15;
}
static uint32_t random_state;
static uint32_t random(void) {
    random_state ^= random_state << 13;
    random_state ^= random_state >> 17;
    return random_state ^= random_state << 5;
}

/* ------------------------------------------------------------- interrupts */

static volatile uint32_t order, entered, depth, deepest;
static volatile uint32_t ticks;
static uint8_t heard[64];
static volatile uint32_t heard_bytes;

/* Each writes down that it has come and that it goes, and calls another one now and then. */
static void any(void) {
    uint32_t irq = (ICSR & 0x1ff) - 16;
    if (irq == IRQ_USART1 && (SR & 0x20) && (CR1 & 0x20)) {
        uint32_t byte = DR;
        if (heard_bytes < sizeof heard)
            heard[heard_bytes++] = (uint8_t)byte;
        return;
    }
    if (++depth > deepest)
        deepest = depth;
    entered++;
    order = mix(order, irq);
    if (entered % 3 == 0 && entered < 3000) {
        uint32_t next = random() % INTERRUPTS;
        ISPR(next / 32) = 1u << next % 32;
        __asm__ volatile("dsb\n isb");
    }
    order = mix(order, ~irq);
    depth--;
}
static void tick(void) {
    ticks++;
}
static void fault(void) {
    text("fault\r\n");
    for (;;) {
    }
}

static void interrupts(void) {
    AIRCR = 0x05fa0000u | 4u << 8; /* three bits of priority pre-empt, one does not */
    for (uint32_t i = 0; i < INTERRUPTS; i++)
        IPR(i) = random() & 0xf0; /* the chip has four bits of eight, QEMU all */
    uint32_t kept = 0;
    for (uint32_t i = 0; i < INTERRUPTS; i++)
        kept = mix(kept, IPR(i));
    number("priorities", kept);
    for (int round = 0; round < 40; round++) {
        __asm__ volatile("cpsid i");
        for (int n = 0; n < 3; n++) {
            uint32_t all = n == 2 ? (1u << (INTERRUPTS - 64)) - 1 : ~0u;
            ISER(n) = all;
            ISPR(n) = random() & all;
        }
        __asm__ volatile("cpsie i\n isb");
        order = mix(order, 0xffffffff);
    }
    for (int n = 0; n < 3; n++)
        ICER(n) = ~0u;
    number("order", order);
    number("entered", entered);
    number("deepest", deepest);
}

/* ----------------------------------------------------------------- memory */

static uint32_t memory(uint32_t from, uint32_t bytes) {
    for (uint32_t a = from; a < from + bytes; a += 4)
        REG(a) = random();
    uint32_t h = 0;
    for (uint32_t a = from; a < from + bytes; a += 4) {
        *(volatile uint8_t *)(a + 1) = (uint8_t)h;
        h = mix(h, REG(a));
        h = mix(h, *(volatile uint16_t *)(a + 2));
    }
    return h;
}

/* --------------------------------------------------------- floating point */

static uint32_t bits(float f) {
    union {
        float f;
        uint32_t u;
    } x = {f};
    return x.u;
}
static uint32_t calculate(void) {
    uint32_t h = 0;
    float a = 0.1f, sum = 0;
    for (int i = 1; i < 5000; i++) {
        float b = (float)(int32_t)random() / 65536.f;
        a = a * 0.75f + b / (float)i;
        float root;
        __asm__("vsqrt.f32 %0, %1" : "=t"(root) : "t"(a < 0 ? -a : a));
        __asm__("vfma.f32 %0, %1, %2" : "+t"(sum) : "t"(root), "t"(b));
        h = mix(h, bits(sum));
        h = mix(h, (uint32_t)(int32_t)a);
    }
    return h;
}

/* ------------------------------------------------------------------ start */

extern void reset(void);
#define FOUR any, any, any, any
#define SIXTEEN FOUR, FOUR, FOUR, FOUR
__attribute__((section(".vectors"), used)) void (*const vectors[16 + INTERRUPTS])(void) = {
    (void (*)(void))0x20020000,
    reset,
    fault,
    fault,
    fault,
    fault,
    fault,
    0,
    0,
    0,
    0,
    fault,
    fault,
    0,
    fault,
    tick,
    SIXTEEN,
    SIXTEEN,
    SIXTEEN,
    SIXTEEN,
    SIXTEEN,
    any,
    any,
};

__attribute__((noreturn)) void reset(void) {
    CPACR |= 0xfu << 20;
    __asm__ volatile("dsb\n isb");
    order = entered = depth = deepest = ticks = heard_bytes = 0;
    random_state = 7;
    AHB1ENR |= 1;
    APB2ENR |= 1 << 4 | 1 << 14;
    /* PA9 and PA10 with the alternate function 7 */
    AFRH_A = 7u << 4 | 7u << 8;
    MODER_A = 0xa8000000u | 2u << 18 | 2u << 20;
    uint32_t sr = SR;
    BRR = 139; /* 115108 Bd from 16 MHz */
    CR1 = 1u << 13 | 1u << 3 | 1u << 2;
    number("sr", sr);
    number("brr", BRR);
    number("cr1", CR1);
    number("exti", REG(0x40013c00u) | REG(0x40013c08u) | REG(0x40013c0cu) | REG(0x40013c14u));
    for (uint32_t i = 0; i < 4; i++) {
        REG(0x40013808u + 4 * i) = 0x1021u;
        number("exticr", REG(0x40013808u + 4 * i));
        REG(0x40013808u + 4 * i) = 0;
    }
    number("flash", *(const uint32_t *)0x0800000cu == *(const uint32_t *)0x0000000cu);
    number("ram", memory(0x20001000u, 0x1e000));
    number("ccm", memory(0x10000000u, 0x10000));
    number("floats", calculate());
    interrupts();
    SYST_RVR = 15999;
    SYST_CVR = 0;
    SYST_CSR = 7;
    while (ticks < 10)
        __asm__ volatile("wfi");
    SYST_CSR = 0;
    text("go\r\n");
    ISER(1) = 1u << (IRQ_USART1 - 32);
    CR1 |= 1u << 5;
    while (!heard_bytes || heard[heard_bytes - 1] != '\r')
        __asm__ volatile("wfi");
    CR1 &= ~(1u << 5);
    uint32_t h = 0;
    for (uint32_t i = 0; i < heard_bytes; i++)
        h = mix(h, heard[i]);
    number("heard", h);
    number("bytes", heard_bytes);
    text("end\r\n");
    for (;;) {
    }
}
