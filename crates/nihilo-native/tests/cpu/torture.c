/* Runs instructions one at a time from RAM, each with known registers, and adds
 * up what they do to registers and memory and which exception stops them. The
 * same image runs on `qemu-system-riscv32 -M virt`, whose serial port and power
 * switch the made-up chip has as well.
 *
 * With C it tries all 2-byte encodings, then TRIALS random words. */
#include "firmware.h"
#include <stdbool.h>

#define SERIAL_DATA (*(volatile uint8_t *)0x10000000)
#define SERIAL_STATUS (*(volatile uint8_t *)0x10000005)
#define SWITCH (*(volatile uint32_t *)0x00100000)

#ifdef __riscv_32e
enum { REGISTERS = 16 };
#else
enum { REGISTERS = 32 };
#endif
#ifdef __riscv_compressed
enum { STEP = 2 };
#else
enum { STEP = 4 };
#endif

/* Jumps reach 4 KiB to both sides, and what registers add to that. */
enum { ZONE = 4096, DATA = 2048 };
uint32_t zone[ZONE], data[DATA];
uint32_t before[32], after[32 + 3], context[14];

/* Loads all registers, goes to the middle of the zone, and comes back when
 * something fails there. x1 is kept in a control register meanwhile. */
void try(void);
void back(void);
void back_from_control(void);
__asm__(".text\n"
        ".p2align 2\n"
        ".macro each what, base\n"
        "\\what x2, 8(\\base)\n\\what x3, 12(\\base)\n\\what x4, 16(\\base)\n\\what x5, 20(\\base)\n"
        "\\what x6, 24(\\base)\n\\what x7, 28(\\base)\n\\what x8, 32(\\base)\n\\what x9, 36(\\base)\n"
        "\\what x10, 40(\\base)\n\\what x11, 44(\\base)\n\\what x12, 48(\\base)\n\\what x13, 52(\\base)\n"
        "\\what x14, 56(\\base)\n\\what x15, 60(\\base)\n"
#ifndef __riscv_32e
        "\\what x16, 64(\\base)\n\\what x17, 68(\\base)\n\\what x18, 72(\\base)\n\\what x19, 76(\\base)\n"
        "\\what x20, 80(\\base)\n\\what x21, 84(\\base)\n\\what x22, 88(\\base)\n\\what x23, 92(\\base)\n"
        "\\what x24, 96(\\base)\n\\what x25, 100(\\base)\n\\what x26, 104(\\base)\n\\what x27, 108(\\base)\n"
        "\\what x28, 112(\\base)\n\\what x29, 116(\\base)\n\\what x30, 120(\\base)\n\\what x31, 124(\\base)\n"
#endif
        ".endm\n"
        ".macro kept what, base\n"
        "\\what ra, 0(\\base)\n\\what sp, 4(\\base)\n\\what gp, 8(\\base)\n\\what tp, 12(\\base)\n"
        "\\what s0, 16(\\base)\n\\what s1, 20(\\base)\n"
#ifndef __riscv_32e
        "\\what s2, 24(\\base)\n\\what s3, 28(\\base)\n\\what s4, 32(\\base)\n\\what s5, 36(\\base)\n"
        "\\what s6, 40(\\base)\n\\what s7, 44(\\base)\n\\what s8, 48(\\base)\n\\what s9, 52(\\base)\n"
#endif
        ".endm\n"
        ".globl try\n.type try, @function\n"
        "try:\n"
        "la t0, context\n"
        "kept sw, t0\n"
#ifndef __riscv_32e
        "addi sp, sp, -16\nsw s10, 0(sp)\nsw s11, 4(sp)\n"
#endif
        "la x1, before\n"
        "each lw, x1\n"
        "lw x1, 4(x1)\n"
        "j zone + 8192\n"
        ".macro come_back csr\n"
        "csrw \\csr, x1\n"
        "la x1, after\n"
        "each sw, x1\n"
        "csrr x2, \\csr\nsw x2, 4(x1)\n"
        "csrr x2, mcause\nsw x2, 128(x1)\n"
        "csrr x2, mepc\nsw x2, 132(x1)\n"
        "csrr x2, mtval\nsw x2, 136(x1)\n"
        "la t0, context\n"
        "kept lw, t0\n"
#ifndef __riscv_32e
        "lw s10, -16(sp)\nlw s11, -12(sp)\n"
#endif
        "ret\n"
        ".endm\n"
        ".p2align 2\n.globl back\n.type back, @function\n"
        "back: come_back mscratch\n"
        ".p2align 2\n.globl back_from_control\n.type back_from_control, @function\n"
        "back_from_control: come_back mtval\n");

static uint32_t seed = 0x2545f491, sum;

static uint32_t random(void) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    return seed ^= seed << 5;
}
static uint32_t value(void) {
    static const uint32_t corners[8] = {0, 1, 0xffffffff, 0x7fffffff, 0x80000000, 0x80000001, 31, 32};
    uint32_t r = random();
    return (r & 7) == 0 ? corners[r >> 3 & 7] : (r & 7) == 1 ? (uint32_t)((int32_t)r >> 24) : r >> (r >> 3 & 7);
}
static void add(uint32_t v) {
    sum = ((sum << 5 | sum >> 27) ^ v) + 0x9e3779b9;
}

static void say(char c) {
    while ((SERIAL_STATUS & 0x20) == 0)
        ;
    SERIAL_DATA = (uint8_t)c;
}
static void number(uint32_t v, int digits) {
    for (int i = 4 * digits - 4; i >= 0; i -= 4)
        say("0123456789abcdef"[v >> i & 15]);
}
/* What has been added up since the last line. */
static void line(char kind, uint32_t which) {
    say(kind);
    number(which, 8);
    say(' ');
    number(sum, 8);
    say('\n');
    sum = 0;
}

static uint32_t pattern(uint32_t i) {
    return (i * 4 + 0x80c0ff01) ^ i << 21;
}
static void check_data(void) {
    for (uint32_t i = 0; i < DATA; i++) {
        if (data[i] != pattern(i)) {
            add(i);
            add(data[i]);
            data[i] = pattern(i);
        }
    }
}

#ifdef __riscv_compressed
static const uint32_t stop = 0x90029002;
#else
static const uint32_t stop = 0x00100073;
#endif

enum { MATH, ACCESS, JUMP };

/* Whether it names a register that RV32E does not have. QEMU lets that pass, so
 * there it is left out, and on our chip it has to be an illegal instruction. */
static bool beyond(uint32_t w, uint32_t length) {
    bool rd = w >> 11 & 1, rs1 = w >> 19 & 1, rs2 = w >> 24 & 1, short_rs2 = w >> 6 & 1;
    if (REGISTERS == 32)
        return false;
    if (length == 2) {
        switch ((w & 3) << 3 | w >> 13) {
        case 010: /* c.addi */
        case 012: /* c.li */
        case 013: /* c.lui */
        case 020: /* c.slli */
        case 022: /* c.lwsp */
            return rd;
        case 024: /* c.mv, c.add, c.jr, c.jalr */
            return rd || short_rs2;
        case 026: /* c.swsp */
            return short_rs2;
        default:
            return false;
        }
    }
    switch (w & 0x7f) {
    case 0x03:
    case 0x13:
    case 0x67:
        return rd || rs1;
    case 0x17:
    case 0x37:
    case 0x6f:
        return rd;
    case 0x23:
    case 0x63:
        return rs1 || rs2;
    case 0x33:
        return rd || rs1 || rs2;
    default:
        return false;
    }
}
static bool on_qemu(void) {
    return SERIAL_STATUS & 0x40;
}

static void one(uint32_t word, uint32_t length, int kind) {
    uint16_t *place = (uint16_t *)&zone[ZONE / 2];
    place[0] = (uint16_t)word;
    if (length == 4)
        place[1] = (uint16_t)(word >> 16);
    __asm__ volatile("fence.i");
    for (int i = 1; i < REGISTERS; i++) {
        uint32_t r = random();
        before[i] = kind == MATH     ? value()
                    : kind == ACCESS ? (uint32_t)&data[DATA / 2] + (r % 1024 & ~3u)
                                     : (uint32_t)&zone[ZONE / 2] + (r % 1024 & ~(STEP - 1u)) + (r >> 31);
    }
    /* The offset must leave the address a multiple of the size. */
    if (kind == ACCESS && length == 4) {
        uint32_t base = word >> 15 & 31, size = 1u << (word >> 12 & 3);
        uint32_t offset = (word & 0x20) ? word >> 7 & 31 : word >> 20;
        before[base & (REGISTERS - 1)] += (0 - offset) & (size - 1);
    }
    if (kind == JUMP) {
        uint32_t *base = &before[length == 4 ? word >> 15 & (REGISTERS - 1) : word >> 7 & (REGISTERS - 1)];
        uint32_t offset = length == 4 ? (uint32_t)((int32_t)word >> 20) : 0;
        if (STEP == 4)
            *base += (0 - offset) & 2;
        if (((*base + offset) & ~3u) == (uint32_t)place)
            *base += 4; /* that would be for ever */
    }
    if (beyond(word, length)) {
        if (on_qemu())
            return;
        try();
        if (after[32] != 2 || after[33] != (uint32_t)place || after[34] != word)
            line('!', word);
        zone[ZONE / 2] = stop;
        return;
    }
    try();
    for (int i = 1; i < REGISTERS; i++)
        add(after[i]);
    for (int i = 32; i < 35; i++)
        add(after[i]);
    if (kind == ACCESS)
        check_data();
    zone[ZONE / 2] = stop;
#ifdef SHOW
    /* To find out which one of a line differs. */
    if (SHOW <= word && word < SHOW + 0x400) {
        number(word, 8);
        for (int i = 1; i < 35; i++) {
            say(' ');
            number(after[i], 8);
        }
        say('\n');
    }
#endif
}

static void all_short(void) {
    for (uint32_t h = 0; h < 0x10000; h++) {
        if ((h & 3) == 3)
            continue;
        uint32_t group = (h & 3) << 3 | h >> 13, rd = h >> 7 & 31, rs2 = h >> 2 & 31;
        bool access = group == 002 || group == 006 || group == 022 || group == 026;
        bool jump = group == 024 && rs2 == 0 && rd != 0;
        /* c.jal, c.j, c.beqz, c.bnez to themselves */
        bool itself = ((group == 011 || group == 015) && (h & 0x1ffc) == 0) ||
                      ((group == 016 || group == 017) && (h & 0x1c7c) == 0);
        if (itself)
            continue;
        one(h, 2, access ? ACCESS : jump ? JUMP : MATH);
        if ((h & 0x3ff) == 0x3fe)
            line('c', h);
    }
}

/* A word that stays within zone and data, whatever else it may be. */
static uint32_t word(int *kind) {
    static const uint8_t opcodes[16] = {0x03, 0x03, 0x13, 0x13, 0x17, 0x23, 0x23, 0x33,
                                        0x33, 0x37, 0x63, 0x67, 0x6f, 0x0f, 0x33, 0};
    uint32_t r = random(), opcode = opcodes[random() & 15];
    uint32_t w = opcode ? (r & ~0x7fu) | opcode : r | 3;
    opcode = w & 0x7f;
    if (opcode == 0x33 && (r & 1))
        w &= 0x01ffffff | (r & 2) << 29; /* the upper seven bits decide whether it exists */
    if (opcode == 0x13 && (r & 1) && (w >> 12 & 3) == 1)
        w &= 0x01ffffff | (r & 2) << 29;
    if (opcode == 0x73) /* SYSTEM has its own tests */
        w ^= 0x40;
    opcode = w & 0x7f;
    *kind = opcode == 0x03 || opcode == 0x23 ? ACCESS : opcode == 0x67 ? JUMP : MATH;
    if (*kind != MATH && (w >> 15 & (REGISTERS - 1)) == 0)
        w |= 8 << 15;
    if (opcode == 0x6f)
        w = (w & 0xfff00fff) | (w >> 31 ? 0xff000 : 0);
    /* Targets are whole instructions, and neither this one nor its second half. */
    uint32_t bit = opcode == 0x6f ? 21 : 8;
    if ((opcode == 0x6f || opcode == 0x63) && STEP == 4)
        w &= ~(1u << bit);
    if ((opcode == 0x6f || opcode == 0x63) && (w >> bit & 15) < 2)
        w |= 2u << bit;
    return w;
}

/* Control registers, calls, the way back from a trap. */
static void system_words(void) {
    __asm__ volatile("csrw mtvec, %0" : : "r"(back_from_control));
    for (uint32_t i = 0; i < 2000; i++) {
        uint32_t r = random(), function = r >> 12 & 7;
        function += (function & 3) == 0;
        __asm__ volatile("csrw mscratch, %0" : : "r"(value()));
        one(0x34000073 | function << 12 | (r & (REGISTERS - 1) << 15) | (r & (REGISTERS - 1) << 7), 4, MATH);
        uint32_t now;
        __asm__ volatile("csrr %0, mscratch" : "=r"(now));
        add(now);
    }
    line('s', 0);
    __asm__ volatile("csrw mtvec, %0" : : "r"(back));
    static const uint32_t words[] = {0x00000073, 0x00100073, 0x30200073, 0x00200073,
                                     0x7b200073, 0x30200173, 0x34004073};
    for (uint32_t i = 0; i < sizeof words / sizeof *words; i++) {
        __asm__ volatile("csrw mepc, %0" : : "r"(&zone[100]));
        one(words[i], 4, MATH);
        line('s', words[i]);
    }
}

int main(void) {
    __asm__ volatile("csrw mtvec, %0" : : "r"(back));
    for (uint32_t i = 0; i < ZONE; i++)
        zone[i] = stop;
    for (uint32_t i = 0; i < DATA; i++)
        data[i] = pattern(i);
    if (STEP == 2)
        all_short();
    for (uint32_t i = 1; i <= TRIALS; i++) {
        int kind;
        uint32_t w = word(&kind);
        one(w, 4, kind);
        if (i % 500 == 0)
            line('w', i);
    }
    system_words();
    SWITCH = 0x5555;
    for (;;)
        ;
}
