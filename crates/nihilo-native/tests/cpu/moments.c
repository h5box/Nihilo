/* The same sequence again and again, with an interrupt one cycle later each
 * time. It has one of each kind of instruction, all of them with 4 bytes. */
#include "chip_registers.h"
#include "firmware.h"

/* More cycles than the sequence takes; the first interrupt comes before it. */
enum { MOMENTS = 260, BEFORE_NS = 1900, CYCLE_NS = 21 };

/* Compilers leave gp and tp alone. Acknowledges an interrupt, 1 for the timer
 * and 2 for the line, and steps over an instruction that has raised something. */
__asm__(".text\n.option push\n.option norvc\n.p2align 2\n"
        "handler:\n"
        "    csrr gp, mcause\n"
        "    bgez gp, 1f\n"
        "    srli gp, gp, 3\n"
        "    andi gp, gp, 1\n"
        "    addi gp, gp, 1\n"
        "    li tp, 0x40000014\n"
        "    sw gp, 0(tp)\n"
        "    mret\n"
        "1:  csrr gp, mepc\n"
        "    addi gp, gp, 4\n"
        "    csrw mepc, gp\n"
        "    mret\n"
        ".option pop\n");

/* a0: two words of RAM, a1: carried() in RAM, a2: REG_SCRATCH */
__asm__(".text\n.option push\n.option norvc\n.p2align 2\n.globl sequence\n.type sequence, @function\n"
        "sequence:\n"
        "    lw a4, 0(a0)\n"
        "    addi a4, a4, 1\n"
        "    sw a4, 0(a0)\n"
        "    sw a4, 0(a2)\n"
        "    csrw mscratch, a4\n"
        "    lw a5, 0(a2)\n"
        "    csrrs a4, mscratch, a5\n"
        "    csrrci a4, mscratch, 1\n"
        "    la t0, 1f + 8 # into the middle of a block\n"
        "    add a5, a5, a4\n"
        "    jr t0\n"
        "1:  addi a5, a5, 1\n"
        "    addi a5, a5, 2\n"
        "    addi a5, a5, 3\n"
        "    csrr a4, mscratch\n"
        "    lw a3, 0(t0)\n"
        "    xor a5, a5, a4\n"
        "    ecall\n"
        "    la t0, 2f + 8\n"
        "    jr a1\n"
        "2:  addi a5, a5, 4\n"
        "    addi a5, a5, 5\n"
        "    addi a5, a5, 6\n"
        "    .4byte 0xffffffff\n"
        "    lw a4, 1(a0)\n"
        "    sh a4, 1(a0)\n"
        "    ebreak\n"
        "    andi a4, a5, 1\n"
        "    bnez a4, 3f\n"
        "    addi a5, a5, 7\n"
        "3:  wfi\n"
        "    sw a5, 4(a0)\n"
        "    ret\n"
        ".size sequence, . - sequence\n"
        "carried:\n"
        "    addi a5, a5, 8\n"
        "    csrr a4, mscratch\n"
        "    sw a5, 0(a2)\n"
        "    jr t0\n"
        ".option pop\n");
void sequence(uint32_t *cells, const uint32_t *in_ram, uint32_t scratch);
extern const uint32_t carried[4];
extern const uint8_t handler[];

int main(void) {
    static uint32_t cells[2], in_ram[4];
    memcpy(in_ram, carried, sizeof in_ram);
    __asm__ volatile("fence.i\ncsrw mtvec, %0\ncsrw mie, %1\ncsrsi mstatus, 8" : : "r"(handler), "r"(1 << 7 | 1 << 11));
    for (uint32_t i = 0; i < MOMENTS; i++) {
        CHIP(REG_TIMER) = BEFORE_NS + i * CYCLE_NS;
        uint32_t rounds = 20;
        __asm__ volatile("1: addi %0, %0, -1\nbnez %0, 1b" : "+r"(rounds));
        sequence(cells, in_ram, REG_SCRATCH);
        CHIP(REG_TIMER) = 0;
    }
    __asm__ volatile("csrci mstatus, 8\ncsrw mtvec, x0");
    put(cells, sizeof cells);
    return 42;
}
