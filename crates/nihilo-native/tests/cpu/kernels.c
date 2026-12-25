/* The same instructions where the translator has seen them and put together in RAM, where it has not:
 * without wait states both take the same number of cycles. Says what each kernel has taken. */
#include "chip_registers.h"
#include "firmware.h"

/* a0 points to words in RAM, a1 to a register of the chip. */
#define KERNEL(name, body)                                                                                             \
    extern const uint16_t name[], name##_end[];                                                                        \
    __asm__(".text\n.balign 4\n.globl " #name "\n.type " #name ", @function\n" #name ":\n" body "\nret\n.size " #name  \
            ", . - " #name "\n.globl " #name "_end\n" #name "_end:\n");

KERNEL(nothing, "")
KERNEL(sums, "add a2, a2, a3\n addi a2, a2, 1\n lui a3, 5\n auipc a3, 0\n sltu a4, a2, a3")
KERNEL(products, "mul a2, a2, a3\n mul zero, a2, a3")
KERNEL(high, "mulh a2, a2, a3\n mulhu a2, a2, a3\n mulhsu a2, a2, a3\n mulh zero, a2, a3")
KERNEL(by_small, "li a3, 7\n div a2, a1, a3\n li a3, -7\n rem a3, a1, a3\n divu zero, a1, zero")
KERNEL(divisions, "li a3, 1\n div a2, a2, a3\n divu a4, a2, a3\n rem a2, a2, a3\n remu zero, a2, a3")
KERNEL(loads, "lw a2, 0(a0)\n lb a3, 1(a0)\n lhu a4, 2(a0)\n nop")
KERNEL(used_first, "lw a2, 0(a0)\n add a3, a2, a0")
KERNEL(used_second, "lw a2, 0(a0)\n add a3, a0, a2")
KERNEL(used_long, "lbu t0, 0(a0)\n xor t1, t0, a0")
KERNEL(used_later, "lw a2, 0(a0)\n nop\n add a3, a2, a0")
KERNEL(used_as_data, "lw a2, 0(a0)\n sw a2, 4(a0)")
KERNEL(used_as_address, "sw a0, 8(a0)\n lw a2, 8(a0)\n lw a3, 0(a2)")
KERNEL(used_by_branch, "lw a2, 0(a0)\n beqz a2, 1f\n nop\n 1:")
KERNEL(only_written, "lw a2, 0(a0)\n li a2, 5")
KERNEL(only_looks_like_it, "lw a5, 0(a0)\n csrrwi zero, mscratch, 15\n lw a2, 0(a0)\n addi a3, a3, 12\n lui a4, 0x60")
KERNEL(into_nothing, "lw zero, 0(a0)\n add a2, zero, zero")
KERNEL(stores, "sw a2, 0(a0)\n sb a2, 4(a0)\n sh a2, 6(a0)")
KERNEL(units, "lw a2, 0(a1)\n nop\n sw a2, 0(a1)\n lbu a2, 0(a1)\n mv a3, a2\n sh a3, 0(a1)")
KERNEL(crossing, "lw a2, 1(a0)\n sh a2, 3(a0)\n lhu a3, 1(a0)\n sw a2, 2(a0)\n lh a3, 3(a0)")
KERNEL(jumps, "j 1f\n 1: jal t0, 2f\n 2: auipc t0, 0\n jr 8(t0)\n nop")
KERNEL(branches, "beq a0, a0, 1f\n 1: bne a0, a0, 2f\n 2: beqz a0, 3f\n 3: bnez a0, 4f\n 4:")
/* With C, what the branch leads to begins 6 bytes behind a whole word. */
KERNEL(across, "nop\n beq a0, a0, 1f\n 1: lui a3, 0x12345")
/* The same through a register, in a loop that only counts: 100 rounds. */
KERNEL(back,
       "li a2, 100\n 1: nop\n jal t0, 2f\n lui a3, 0x12345\n addi a2, a2, -1\n bnez a2, 1b\n j 3f\n 2: jr t0\n 3:")
KERNEL(registers, "csrr a2, mstatus\n csrw mstatus, a2\n csrrsi a2, mstatus, 0")
KERNEL(kept, "csrr a2, mscratch\n csrw mscratch, a2\n csrrsi a2, mscratch, 1")
KERNEL(fences, "fence\n fence.i\n fence rw, w")
/* Through a register that has just been written, by a sum and by a load, and by neither. */
KERNEL(leads, "lla t0, 1f\n jr t0\n nop\n .balign 4\n 1: lla t0, 2f\n nop\n jr t0\n nop\n .balign 4\n"
              "2: lla t0, 3f\n sw t0, 0(a0)\n lw t0, 0(a0)\n jalr t1, t0\n nop\n .balign 4\n 3:")

#define LINE(name)                                                                                                     \
    { name, name##_end }
static const struct {
    const uint16_t *from, *end;
} kernels[] = {
    LINE(nothing),
    LINE(sums),
    LINE(products),
    LINE(high),
    LINE(divisions),
    LINE(by_small),
    LINE(crossing),
    LINE(loads),
    LINE(used_first),
    LINE(used_second),
    LINE(used_long),
    LINE(used_later),
    LINE(used_as_data),
    LINE(used_as_address),
    LINE(used_by_branch),
    LINE(only_written),
    LINE(only_looks_like_it),
    LINE(into_nothing),
    LINE(stores),
    LINE(units),
    LINE(jumps),
    LINE(branches),
    LINE(across),
    LINE(back),
    LINE(registers),
    LINE(kept),
    LINE(fences),
    LINE(leads),
};

static uint32_t words[4], room[64];

__attribute__((noinline)) static uint32_t takes(const void *code) {
    uint32_t began = CHIP(REG_COUNT);
    ((void (*)(uint32_t *, uint32_t))(uintptr_t)code)(words, REG_SCRATCH);
    return CHIP(REG_COUNT) - began;
}

int main(void) {
    CHIP(REG_PACE) = 1;
    for (uint32_t i = 0; i < sizeof kernels / sizeof *kernels; i++) {
        memcpy(room, kernels[i].from, (size_t)((const uint8_t *)kernels[i].end - (const uint8_t *)kernels[i].from));
        uint32_t both[2] = {takes(kernels[i].from), takes(room)};
        put(both, sizeof both);
    }
    return 42;
}
