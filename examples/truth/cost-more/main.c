/* More of what short sequences of instructions cost on the chip: jumps behind jumps, units, code in RAM. Each is run a
 * thousand times in a loop that begins at a multiple of four; the first line has what the loop itself takes. The black
 * box made these questions: it is slower than simulated when it only looks, and faster when it writes. */
#include "board.h"
#include "hal.h"
#include "hal_timer.h"
#include "hal_usb.h"

#define ROUNDS 1000

static uint32_t words[16] __attribute__((aligned(16)));
static const uint32_t constant[4] __attribute__((aligned(16))) = {3, 5, 7, 11};

static void number(uint32_t value) {
    char text[12];
    int at = sizeof text - 1;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    hal_usb_puts(BOARD_HOST, text + at);
}

static void say(const char *name, uint32_t cycles) {
    hal_usb_puts(BOARD_HOST, name);
    hal_usb_puts(BOARD_HOST, ": ");
    number(cycles);
    hal_usb_puts(BOARD_HOST, "\r\n");
}

/* The first time fills the cache, the second counts. `a` points to RAM, `f` to flash and `u` to a unit. */
#define TIME(name, code) TIME_AT(name, 0x60004000u, code)
#define TIME_AT(name, unit, code) say(name, TOOK(unit, code))
#define TOOK(unit, code)                                                                                               \
    ({                                                                                                                 \
        uint32_t took = 0;                                                                                             \
        for (int twice = 0; twice < 2; twice++) {                                                                      \
            register uint32_t *a __asm__("a0") = words;                                                                \
            register const uint32_t *f __asm__("a1") = constant;                                                       \
            register uint32_t u __asm__("a6") = (unit);                                                                \
            uint32_t rounds = ROUNDS, from = hal_cycles();                                                             \
            __asm__ volatile(".option push\n .option rvc\n .balign 4\n .option norvc\n 1:\n" code                      \
                             "\n .option norvc\n addi %0, %0, -1\n bnez %0, 1b\n .option pop\n"                        \
                             : "+r"(rounds)                                                                            \
                             : "r"(a), "r"(f), "r"(u)                                                                  \
                             : "a2", "a3", "a4", "a5", "t0", "t1", "t2", "memory");                                    \
            took = hal_cycles() - from;                                                                                \
        }                                                                                                              \
        took;                                                                                                          \
    })
#define IN_RAM(name, code)                                                                                             \
    HAL_IN_RAM __attribute__((noinline)) static uint32_t name(void) {                                                  \
        return TOOK(0x60004000u, code);                                                                                \
    }

IN_RAM(ram_empty, "")
IN_RAM(ram_4_nop, ".rept 4\n nop\n .endr")
IN_RAM(ram_8_nop_2, ".option rvc\n .rept 8\n c.nop\n .endr")
IN_RAM(ram_4_sw, "sw a2, 0(a0)\n sw a2, 4(a0)\n sw a2, 8(a0)\n sw a2, 12(a0)")
IN_RAM(ram_4_lw, "lw a2, 0(a0)\n lw a3, 4(a0)\n lw a4, 8(a0)\n lw a5, 12(a0)")
IN_RAM(ram_4_c_sw, ".option rvc\n c.sw a2, 0(a0)\n c.sw a2, 4(a0)\n c.sw a2, 8(a0)\n c.sw a2, 12(a0)")
IN_RAM(ram_4_c_lw, ".option rvc\n c.lw a2, 0(a0)\n c.lw a3, 4(a0)\n c.lw a4, 8(a0)\n c.lw a5, 12(a0)")
IN_RAM(ram_lw_3_nop, "lw a2, 0(a0)\n nop\n nop\n nop")
IN_RAM(ram_sw_3_nop, "sw a2, 0(a0)\n nop\n nop\n nop")
IN_RAM(ram_lw_7_c_nop, ".option rvc\n c.lw a2, 0(a0)\n .rept 7\n c.nop\n .endr")
IN_RAM(ram_sw_7_c_nop, ".option rvc\n c.sw a2, 0(a0)\n .rept 7\n c.nop\n .endr")
IN_RAM(ram_4_lw_flash, "lw a2, 0(a1)\n lw a3, 4(a1)\n lw a4, 8(a1)\n lw a5, 12(a1)")
IN_RAM(ram_lw_use, ".rept 4\n lw a2, 0(a0)\n addi a2, a2, 1\n .endr")
IN_RAM(ram_4_unit, ".rept 4\n lw a2, 60(a6)\n .endr")

int main(void) {
    hal_usb_init(BOARD_HOST);
    /* Nobody listens before somebody has sent a character. */
    while (hal_usb_get(BOARD_HOST) < 0)
        hal_idle();
    TIME("empty loop", "");
    /* jumps and what they meet first */
    TIME("4 of nop and jump", ".rept 4\n nop\n j 2f\n nop\n .balign 4\n 2:\n .endr");
    TIME("4 of 2 nop and jump", ".rept 4\n nop\n nop\n j 2f\n nop\n .balign 4\n 2:\n .endr");
    TIME("4 of nop and branch taken", ".rept 4\n nop\n beqz zero, 2f\n nop\n .balign 4\n 2:\n .endr");
    TIME("4 of 2 nop and branch taken", ".rept 4\n nop\n nop\n beqz zero, 2f\n nop\n .balign 4\n 2:\n .endr");
    TIME("4 jumps to what follows", ".rept 4\n j 2f\n 2:\n .endr");
    TIME("4 jumps over 2 nop", ".rept 4\n j 2f\n nop\n nop\n 2:\n .endr");
    TIME("4 jumps over 3 nop", ".rept 4\n j 2f\n nop\n nop\n nop\n 2:\n .endr");
    TIME("4 jumps over 7 nop", ".rept 4\n j 2f\n .rept 7\n nop\n .endr\n 2:\n .endr");
    TIME("4 branches over 7 nop", ".rept 4\n beqz zero, 2f\n .rept 7\n nop\n .endr\n 2:\n .endr");
    TIME("4 jumps of 2 bytes over 2 bytes", ".option rvc\n .rept 4\n c.j 2f\n c.nop\n 2:\n .endr");
    TIME("4 of 2 c.nop and c.j", ".option rvc\n .rept 4\n c.nop\n c.nop\n c.j 2f\n c.nop\n 2:\n .endr");
    TIME("4 of jal and jr with nop between",
         ".rept 4\n jal t0, 2f\n nop\n j 3f\n .balign 4\n 2:\n nop\n jr t0\n .balign 4\n 3:\n nop\n .endr");
    TIME("4 of jal and jr without", ".rept 4\n jal t0, 2f\n j 3f\n .balign 4\n 2:\n jr t0\n nop\n nop\n 3:\n .endr");
    TIME("4 of auipc, addi, jr", ".rept 4\n 5: auipc t0, 0\n addi t0, t0, 16\n jr t0\n nop\n .endr");
    TIME("4 of auipc, addi, nop, jr", ".rept 4\n auipc t0, 0\n addi t0, t0, 20\n nop\n jr t0\n nop\n .endr");
    TIME("4 of load, not taken", ".rept 4\n lw a2, 0(a0)\n nop\n beq a2, a0, 1b\n .endr");
    TIME("4 of not taken, jump", ".rept 4\n bnez zero, 1b\n j 2f\n nop\n .balign 4\n 2:\n .endr");
    TIME("4 of store, jump", ".rept 4\n sw a2, 0(a0)\n j 2f\n nop\n .balign 4\n 2:\n .endr");
    TIME("4 of load, jump", ".rept 4\n lw a2, 0(a0)\n j 2f\n nop\n .balign 4\n 2:\n .endr");
    /* data in flash */
    TIME("4 of lw from flash and nop", ".rept 4\n lw a2, 0(a1)\n nop\n .endr");
    TIME("4 of lw from flash and from RAM", ".rept 4\n lw a2, 0(a1)\n lw a3, 0(a0)\n .endr");
    TIME("4 of lw from flash and sw to RAM", ".rept 4\n lw a2, 0(a1)\n sw a3, 0(a0)\n .endr");
    TIME("8 lw from flash", ".rept 2\n lw a2, 0(a1)\n lw a3, 4(a1)\n lw a4, 8(a1)\n lw a5, 12(a1)\n .endr");
    TIME("4 sb", "sb a2, 0(a0)\n sb a2, 1(a0)\n sb a2, 2(a0)\n sb a2, 3(a0)");
    /* registers of the core and of units */
    TIME("4 reads of mstatus", ".rept 4\n csrr a2, mstatus\n .endr");
    TIME("4 clears of nothing in mstatus", ".rept 4\n csrrci a2, mstatus, 0\n .endr");
    TIME("4 reads of the count of cycles", ".rept 4\n csrr a2, 0x7e2\n .endr");
    TIME("4 of mscratch written", ".rept 4\n csrw mscratch, a2\n .endr");
    TIME("4 fences", ".rept 4\n fence\n .endr");
    TIME("4 reads of GPIO_IN", ".rept 4\n lw a2, 60(a6)\n .endr");
    TIME("4 of GPIO_IN and what uses it", ".rept 4\n lw a2, 60(a6)\n addi a2, a2, 1\n .endr");
    TIME("4 of GPIO_IN and 4 nop", ".rept 4\n lw a2, 60(a6)\n nop\n nop\n nop\n nop\n .endr");
    TIME("4 writes to GPIO", ".rept 4\n sw zero, 8(a6)\n .endr");
    TIME("1 write to GPIO", "sw zero, 8(a6)");
    TIME("1 write to GPIO and 8 nop", "sw zero, 8(a6)\n .rept 8\n nop\n .endr");
    TIME("4 of a write to GPIO and 4 nop", ".rept 4\n sw zero, 8(a6)\n nop\n nop\n nop\n nop\n .endr");
    TIME("4 of write and read of GPIO", ".rept 4\n sw zero, 8(a6)\n lw a2, 60(a6)\n .endr");
    TIME("4 of write to GPIO and to RAM", ".rept 4\n sw zero, 8(a6)\n sw a2, 0(a0)\n .endr");
    TIME_AT("4 reads of the time", 0x60023000u, ".rept 4\n lw a2, 68(a6)\n .endr");
    TIME_AT("4 writes to the system timer", 0x60023000u, ".rept 4\n sw zero, 100(a6)\n .endr");
    TIME_AT("4 reads of UART_STATUS", 0x60000000u, ".rept 4\n lw a2, 28(a6)\n .endr");
    TIME_AT("4 reads of a register that keeps", 0x60008000u, ".rept 4\n lw a2, 80(a6)\n .endr");
    TIME_AT("4 reads of the system registers", 0x600c0000u, ".rept 4\n lw a2, 0(a6)\n .endr");
    TIME_AT("4 reads of the map of interrupts", 0x600c2000u, ".rept 4\n lw a2, 0(a6)\n .endr");
    /* long ones */
    TIME("4 mulh", "li a2, 3\n .rept 4\n mulh a3, a2, a2\n .endr");
    TIME("4 of mulh and what uses it", "li a2, 3\n .rept 4\n mulh a3, a2, a2\n addi a3, a3, 1\n .endr");
    TIME("4 divu by 3", "li a2, 3\n .rept 4\n divu a3, a0, a2\n .endr");
    TIME("4 of divu by 3 and what uses it", "li a2, 3\n .rept 4\n divu a3, a0, a2\n addi a3, a3, 1\n .endr");
    TIME("4 of divu by 3 and nop", "li a2, 3\n .rept 4\n divu a3, a0, a2\n nop\n .endr");
    TIME("4 rem by -3", "li a2, -3\n .rept 4\n rem a3, a0, a2\n .endr");
    /* the same in RAM */
    say("ram: empty loop", ram_empty());
    say("ram: 4 nop", ram_4_nop());
    say("ram: 8 nop of 2 bytes", ram_8_nop_2());
    say("ram: 4 sw", ram_4_sw());
    say("ram: 4 lw", ram_4_lw());
    say("ram: 4 sw of 2 bytes", ram_4_c_sw());
    say("ram: 4 lw of 2 bytes", ram_4_c_lw());
    say("ram: lw and 3 nop", ram_lw_3_nop());
    say("ram: sw and 3 nop", ram_sw_3_nop());
    say("ram: lw and 7 nop of 2 bytes", ram_lw_7_c_nop());
    say("ram: sw and 7 nop of 2 bytes", ram_sw_7_c_nop());
    say("ram: 4 lw from flash", ram_4_lw_flash());
    say("ram: 4 of lw and what uses it", ram_lw_use());
    say("ram: 4 reads of GPIO_IN", ram_4_unit());
    hal_usb_puts(BOARD_HOST, "that is all\r\n");
    /* The simulation refuses the rest. */
    while (hal_usb_get(BOARD_HOST) < 0)
        hal_idle();
    /* not aligned */
    TIME("4 lw at 1", ".rept 4\n lw a2, 1(a0)\n .endr");
    TIME("4 lh at 1", ".rept 4\n lh a2, 1(a0)\n .endr");
    TIME("4 sw at 2", ".rept 4\n sw a2, 2(a0)\n .endr");
    hal_usb_puts(BOARD_HOST, "that too\r\n");
    for (;;)
        hal_idle();
}
