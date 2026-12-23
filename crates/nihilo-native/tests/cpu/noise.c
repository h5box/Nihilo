/* noise.c - throws the core into random bytes, again and again. A trap handler
 * steps over what fails; only the timer or a jump to nowhere ends a trial. */
#include "chip_registers.h"
#include "firmware.h"

enum { TRIALS = 1000 };
#ifdef __riscv_32e
enum { REGISTERS = 16 };
#else
enum { REGISTERS = 32 };
#endif
#ifdef __riscv_compressed
enum { ALIGNMENT = 2 };
#else
enum { ALIGNMENT = 4 };
#endif

extern const uint8_t noise[], noise_end[];

/* At the last trap: registers, cause, address, value. */
uint32_t registers[REGISTERS + 3];
/* Registers of the C code during a trial. */
uint32_t kept[16];
/* What trials start with, each somewhere else in it. */
static uint32_t values[3 * REGISTERS];
/* Most pointers begin in the middle of it. */
static uint32_t ground[1024];
/* Nobody needs the ends of the RAM: .data begins with this, and above the stack
 * of the C code stays as much. */
enum { EDGE = 256 };
uint8_t first[EDGE] = {1};
extern uint8_t _stack[];

/* Goes to an address with these registers and interrupts on, after it has set the
 * timer. */
void throw_to(const uint8_t *to, const uint32_t *with, uint32_t timer);
void caught(void);

#define EACH_LOW(DO) DO(1) DO(2) DO(3) DO(4) DO(5) DO(6) DO(7) DO(8) DO(9) DO(10) DO(11) DO(12) DO(13) DO(14)
#ifdef __riscv_32e
#define EACH(DO) EACH_LOW(DO)
#define KEPT(DO) DO(1) DO(2) DO(3) DO(4) DO(8) DO(9)
#define BEHIND "64"
#else
#define EACH(DO)                                                                                                       \
    EACH_LOW(DO)                                                                                                       \
    DO(16) DO(17) DO(18) DO(19) DO(20) DO(21) DO(22) DO(23) DO(24) DO(25) DO(26) DO(27) DO(28) DO(29) DO(30) DO(31)
#define KEPT(DO)                                                                                                       \
    DO(1) DO(2) DO(3) DO(4) DO(8) DO(9) DO(18) DO(19) DO(20) DO(21) DO(22) DO(23) DO(24) DO(25) DO(26) DO(27)
#define BEHIND "128"
#endif
#define LOAD(n) "lw x" #n ", 4*" #n "(x15)\n"
#define STORE(n) "sw x" #n ", 4*" #n "(x15)\n"
/* Fewer than 16 of them: by the order in which they come. */
#define PUSH(n) "sw x" #n ", (x15)\n addi x15, x15, 4\n"
#define PULL(n) "lw x" #n ", (x15)\n addi x15, x15, 4\n"

/* As much as EDGE */
__asm__(".text\n.globl main\nmain:\n addi sp, sp, -256\n j trials\n");

__asm__(".text\n.globl throw_to, caught\nthrow_to:\n"
        "csrw mepc, a0\n"
        "la x15, kept\n" KEPT(
            PUSH) "li x14, 0x80\n"
                  "csrw mstatus, x14\n"
                  "li x14, 60000\n sw x14, (a2)\n"
                  "mv x15, a1\n" EACH(
                      LOAD) "lw x15, 60(x15)\n"
                            "mret\n"

                            ".balign 4\ncaught:\n"
                            "csrw mscratch, x15\n"
                            "la x15, registers\n" EACH(
                                STORE) "csrr x14, mscratch\n sw x14, 60(x15)\n"
                                       "csrr x14, mcause\n sw x14, " BEHIND "(x15)\n"
                                       "csrr x13, mtval\n sw x13, " BEHIND "+8(x15)\n"
                                       "csrr x13, mepc\n sw x13, " BEHIND "+4(x15)\n"
                                       "li x12, 1\n beq x14, x12, 3f\n"
                                       "bgez x14, 1f\n"
                                       /* The line from outside: goes on where it was. */
                                       "li x12, 0x80000007\n beq x14, x12, 3f\n"
                                       "li x14, 0x40000014\n li x12, 2\n sw x12, (x14)\n"
                                       "j 2f\n"
                                       "1: lhu x12, (x13)\n andi x12, x12, 3\n addi x12, x12, -3\n addi x13, x13, 2\n"
                                       "bnez x12, 2f\n addi x13, x13, 2\n"
                                       "2: csrw mepc, x13\n" EACH(LOAD) "lw x15, 60(x15)\n"
                                                                        "mret\n"
                                                                        "3: la x15, kept\n" KEPT(PULL) "ret\n");

static uint32_t seed = 1;
static uint32_t random(void) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    return seed ^= seed << 5;
}

static uint32_t value(void) {
    uint32_t kind = random() % 16, some = random();
    if (kind < 9)
        return (uint32_t)&ground[448 + some % 128];
    if (kind == 9)
        return (uint32_t)ground + 2048 - 256 + some % 512;
    if (kind == 10)
        return (uint32_t)noise + some % 1024;
    if (kind == 11)
        return REG_PAGE + 2048;
    if (kind == 12)
        return (uint32_t)(some & 4 ? first : _stack) + some / 8 % 16 * 4 - 32;
    return kind == 13 ? some : some % 16 - 8;
}

__attribute__((noreturn, used)) void trials(void) {
    uint32_t places = 1;
    while (2 * places * ALIGNMENT <= (uint32_t)(noise_end - noise))
        places *= 2;
    for (uint32_t i = 0; i < sizeof values / sizeof *values; i++)
        values[i] = value();
    for (int i = 0; i < TRIALS; i++) {
        __asm__ volatile("csrw mtvec, %0\n csrw mie, %1" : : "r"(caught), "r"(1 << 7 | 1 << 11));
        CHIP(REG_SPEED) = 1 | 1 << 8;
        throw_to(noise + (random() & (places - 1)) * ALIGNMENT, values + random() % (2 * REGISTERS), REG_TIMER);
        __asm__ volatile("csrw mstatus, zero\n csrw mtvec, zero");
        CHIP(REG_TIMER) = 0;
        CHIP(REG_ACK) = 3;
        put(registers, sizeof registers);
    }
    put(ground, sizeof ground);
    leave(42);
}
