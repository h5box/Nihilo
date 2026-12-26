/* program.h - programs for `Chip` of tests/registry, written by hand.
 *
 * A program is a table `code` of instructions, four bytes each, the first at
 * address 0. run() goes through it as translated code does: ahead of the others
 * within a block, with a look at the budget where a block begins and before
 * everything somebody else can notice; costs are those of nh_cpu.h. */
#ifndef PROGRAM_H
#define PROGRAM_H

#include "chip.h"
#include "nh_cpu.h"

#include <string.h>

NH_SOC_DECLARE(chip);
void nh_core_more(nh_part *p, uint64_t quiet, bool looks); /* see rt/interp.h */

typedef enum {
    OP_NOP,
    OP_LI,
    OP_ADDI,
    OP_ANDI,
    OP_SHLI,
    OP_SHRI,
    OP_ADD,
    OP_SUB,
    OP_AND,
    OP_OR,
    OP_XOR,
    OP_LOAD,
    OP_STORE,
    OP_BEQ,
    OP_BNE,
    OP_BLT,
    OP_JAL,
    OP_JR,
    OP_WFI,
    OP_MRET,
    OP_ILLEGAL
} op;

typedef struct instruction {
    op op;
    uint8_t d, a, b;
    uint8_t bytes; /* of a load or store */
    uint32_t i;
} instruction;

/* d, a and b are numbers of registers, jumps go to an index in the table. A gap
 * in the table is as good as a NOP; clang warns when two instructions want the
 * same place. */
#define NOP                                                                                                            \
    { .op = OP_NOP }
#define LI(d_, i_)                                                                                                     \
    { .op = OP_LI, .d = d_, .i = i_ }
#define ADDI(d_, a_, i_)                                                                                               \
    { .op = OP_ADDI, .d = d_, .a = a_, .i = (uint32_t)(i_) }
#define ANDI(d_, a_, i_)                                                                                               \
    { .op = OP_ANDI, .d = d_, .a = a_, .i = i_ }
#define SHLI(d_, a_, i_)                                                                                               \
    { .op = OP_SHLI, .d = d_, .a = a_, .i = i_ }
#define SHRI(d_, a_, i_)                                                                                               \
    { .op = OP_SHRI, .d = d_, .a = a_, .i = i_ }
#define ADD(d_, a_, b_)                                                                                                \
    { .op = OP_ADD, .d = d_, .a = a_, .b = b_ }
#define SUB(d_, a_, b_)                                                                                                \
    { .op = OP_SUB, .d = d_, .a = a_, .b = b_ }
#define AND(d_, a_, b_)                                                                                                \
    { .op = OP_AND, .d = d_, .a = a_, .b = b_ }
#define OR(d_, a_, b_)                                                                                                 \
    { .op = OP_OR, .d = d_, .a = a_, .b = b_ }
#define XOR(d_, a_, b_)                                                                                                \
    { .op = OP_XOR, .d = d_, .a = a_, .b = b_ }
#define LW(d_, a_, i_)                                                                                                 \
    { .op = OP_LOAD, .d = d_, .a = a_, .bytes = 4, .i = i_ }
#define LB(d_, a_, i_)                                                                                                 \
    { .op = OP_LOAD, .d = d_, .a = a_, .bytes = 1, .i = i_ }
#define SW(b_, a_, i_)                                                                                                 \
    { .op = OP_STORE, .b = b_, .a = a_, .bytes = 4, .i = i_ }
#define SB(b_, a_, i_)                                                                                                 \
    { .op = OP_STORE, .b = b_, .a = a_, .bytes = 1, .i = i_ }
#define BEQ(a_, b_, to_)                                                                                               \
    { .op = OP_BEQ, .a = a_, .b = b_, .i = to_ }
#define BNE(a_, b_, to_)                                                                                               \
    { .op = OP_BNE, .a = a_, .b = b_, .i = to_ }
#define BLT(a_, b_, to_)                                                                                               \
    { .op = OP_BLT, .a = a_, .b = b_, .i = to_ }
#define J(to_)                                                                                                         \
    { .op = OP_JAL, .d = 0, .i = to_ }
#define CALL(to_)                                                                                                      \
    { .op = OP_JAL, .d = 1, .i = to_ }
#define RET                                                                                                            \
    { .op = OP_JR, .a = 1 }
#define WFI                                                                                                            \
    { .op = OP_WFI }
#define MRET                                                                                                           \
    { .op = OP_MRET }
#define ILLEGAL                                                                                                        \
    { .op = OP_ILLEGAL }

enum { VECTOR = CHIP_VECTOR / 4, SP = 2 };

static bool ends_block(op o) {
    return (o >= OP_BEQ && o <= OP_JR) || o >= OP_WFI;
}

/* Whether a block begins at each instruction. */
static const bool *leaders(const instruction *code, size_t count) {
    static bool leader[CHIP_FLASH / 4 + 1];
    static bool known;
    if (!known) {
        leader[0] = leader[VECTOR] = true;
        for (size_t i = 0; i < count; i++) {
            leader[i + 1] |= ends_block(code[i].op);
            if (code[i].op >= OP_BEQ && code[i].op <= OP_JAL) {
                leader[code[i].i] = true;
            }
        }
        known = true;
    }
    return leader;
}

/* RAM, or the image for a load; NULL: the outside of the core. */
static uint8_t *memory_at(uint8_t *ram, const uint8_t *flash, uint32_t address, const instruction *o) {
    if (address - CHIP_RAM_BASE <= (uint32_t)CHIP_RAM - o->bytes) {
        return ram + (address - CHIP_RAM_BASE);
    }
    if (o->op == OP_LOAD && address <= (uint32_t)CHIP_FLASH - o->bytes) {
        return (uint8_t *)(uintptr_t)flash + address;
    }
    return NULL;
}

static uint32_t compute(const instruction *o, uint32_t a, uint32_t b) {
    switch (o->op) {
    case OP_LI:
        return o->i;
    case OP_ADDI:
        return a + o->i;
    case OP_ANDI:
        return a & o->i;
    case OP_SHLI:
        return a << o->i;
    case OP_SHRI:
        return a >> o->i;
    case OP_ADD:
        return a + b;
    case OP_SUB:
        return a - b;
    case OP_AND:
        return a & b;
    case OP_OR:
        return a | b;
    default:
        return a ^ b;
    }
}

static bool taken(const instruction *o, uint32_t a, uint32_t b) {
    return o->op == OP_BEQ ? a == b : o->op == OP_BNE ? a != b : o->op == OP_BLT ? a < b : true;
}

static nh_cpu_event event_of(op o) {
    return o == OP_WFI ? NH_CPU_WFI : o == OP_MRET ? NH_CPU_MRET : NH_CPU_ILLEGAL;
}

/* As translated code does it: what is due and does not concern the chip takes place while
 * the program is under way. With ALONE it leaves for everything. */
#ifndef ALONE
#define ALONE 0
#endif
static int64_t more(nh_part *p, nh_cpu *c, int64_t budget, uint64_t quiet) {
    c->budget = budget;
    if (!ALONE) {
        nh_core_more(p, quiet, false);
    }
    return c->budget;
}

/* Cycles for which it does nothing but count down in two instructions, after a jump back
 * to the first of them. */
static uint64_t counts_down(const instruction *code, size_t count, uint32_t pc, const uint32_t *x, uint32_t wait) {
    if (pc + 1 >= count) {
        return 0;
    }
    const instruction *less = &code[pc], *back = less + 1;
    bool so = less->op == OP_ADDI && less->d == less->a && less->i == UINT32_MAX && back->op == OP_BNE &&
              back->a == less->d && back->b == 0 && back->i == pc;
    return so && x[less->d] ? (uint64_t)(x[less->d] - 1) * (4 + 3 * wait) : 0;
}

static void run_code(nh_part *p, void *state, const instruction *code, size_t count, const uint8_t *flash) {
    nh_cpu *c = state;
    uint8_t *ram = chip_ram(state);
    const bool *leader = leaders(code, count);
    uint32_t x[16], pc = c->pc / 4;
    int64_t budget = c->budget;
    memcpy(x, c->x, sizeof x);
    for (;;) {
        static const instruction beyond = ILLEGAL;
        const instruction *o = pc < count ? &code[pc] : &beyond;
        uint32_t address = x[o->a] + o->i;
        bool access = o->op == OP_LOAD || o->op == OP_STORE;
        uint8_t *memory = access ? memory_at(ram, flash, address, o) : NULL;
        bool event = o->op >= OP_WFI, noticed = event || (access && !memory);
        if ((noticed || pc >= count || leader[pc]) && budget <= 0 && (budget = more(p, c, budget, 0)) <= 0) {
            break;
        }
        c->budget = budget;
        c->retired += o->op != OP_ILLEGAL;
        if (event) {
            memcpy(c->x, x, sizeof x);
            c->pc = 4 * (o->op == OP_WFI ? pc + 1 : pc);
            chip_event(p, state, event_of(o->op), 0);
            memcpy(x, c->x, sizeof x);
            pc = c->pc / 4;
            budget = c->budget - 1 - (o->op == OP_MRET ? 2 + c->wait : 0) - c->wait;
            if (c->asleep) {
                break;
            }
            continue;
        }
        if (access) {
            uint32_t value = x[o->b];
            if (o->op == OP_LOAD) {
                value = 0;
                if (memory) {
                    memcpy(&value, memory, o->bytes);
                } else {
                    value = chip_read(p, state, address, o->bytes);
                }
                x[o->d] = value;
            } else if (memory) {
                memcpy(memory, &value, o->bytes);
            } else {
                chip_write(p, state, address, value, o->bytes);
                if (c->flash_until) {
                    nh_core_awaits_flash(p);
                }
            }
            budget = c->budget - 2 - c->wait;
        } else if (o->op == OP_JR) {
            budget -= 3 + 2 * (int64_t)c->wait;
            pc = x[o->a] / 4 - 1;
        } else if (o->op >= OP_BEQ) {
            bool jumps = taken(o, x[o->a], x[o->b]);
            budget -= jumps ? 3 + 2 * (int64_t)c->wait : 1 + (int64_t)c->wait;
            if (o->op == OP_JAL) {
                x[o->d] = 4 * (pc + 1);
            }
            uint64_t quiet = jumps ? counts_down(code, count, o->i, x, c->wait) : 0;
            if (quiet && budget <= (int64_t)quiet) {
                budget = more(p, c, budget, quiet);
            }
            pc = jumps ? o->i - 1 : pc;
        } else {
            budget -= 1 + (int64_t)c->wait;
            if (o->op != OP_NOP) {
                x[o->d] = compute(o, x[o->a], x[o->b]);
            }
        }
        x[0] = 0;
        if (o->d == SP && x[SP] < c->sp_min) {
            c->sp_min = x[SP];
        }
        pc++;
    }
    memcpy(c->x, x, sizeof x);
    c->pc = 4 * pc;
    c->budget = budget;
}

/* Behind `code` and, from TEXT on in the image, `text`. */
#define TEXT 0x1000
#define STATIC_RAM 0x100
#ifndef PAGES
#define PAGES 0 /* of the flash that it may change */
#endif
#define PROGRAM                                                                                                        \
    static const uint8_t flash[CHIP_FLASH] = {0};                                                                      \
    static void run(nh_part *p, void *state) {                                                                         \
        run_code(p, state, code, sizeof code / sizeof *code, flash);                                                   \
    }                                                                                                                  \
    const nh_firmware nh_image = {flash,      0,                                                                       \
                                  CHIP_FLASH, CHIP_RAM_BASE,                                                           \
                                  CHIP_RAM,   CHIP_RAM_BASE + STATIC_RAM,                                              \
                                  run,        2,                                                                       \
                                  0,          CHIP_FLASH - PAGES * NH_PAGE_BYTES,                                      \
                                  PAGES,      0,                                                                       \
                                  chip_ram,   CHIP_RAM_BASE + CHIP_RAM,                                                \
                                  0,          0,                                                                       \
                                  0,          0,                                                                       \
                                  NULL,       0,                                                                       \
                                  0};

#endif
