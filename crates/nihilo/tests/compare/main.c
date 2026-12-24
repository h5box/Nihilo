/* Says how many cycles the instructions of its chip take, sixteen of a kind each time, without the way
 * there and back. */
#include "board.h"
#include "hal.h"

#define CYCLES (*(volatile uint32_t *)0xe000f008)
#define COUNTED 0xe000f000 /* its registers do nothing when they are read */

typedef void kernel(uint32_t *ram, uint32_t unit);
#define KERNEL(name, body)                                                                                             \
    __attribute__((naked, noinline, aligned(4))) static void name(__attribute__((unused)) uint32_t *ram,               \
                                                                  __attribute__((unused)) uint32_t unit) {             \
        __asm__(".rept 16\n" body "\n.endr\nret");                                                                     \
    }

KERNEL(nothing, "")
KERNEL(add, "add a2, a2, a3")
KERNEL(load, "lw a2, 0(a0)")
KERNEL(load_use, "lw a2, 0(a0)\n mv a3, a2")
KERNEL(store, "sw a2, 0(a0)")
KERNEL(unit_load, "lw a2, 0(a1)")
KERNEL(unit_store, "sw a2, 0(a1)")
KERNEL(jump, "j 1f\n 1:")
KERNEL(branch_taken, "beqz zero, 1f\n 1:")
KERNEL(branch_passed, "bnez zero, 1f\n 1:")
KERNEL(csr, "csrr a2, mscratch")

static void number(uint32_t value) {
    char text[11];
    int at = sizeof text - 1;
    text[at] = 0;
    do
        text[--at] = (char)('0' + value % 10);
    while (value /= 10);
    hal_uart_puts(BOARD_TERM, text + at);
}

static void say(const char *name, uint32_t value) {
    hal_uart_puts(BOARD_TERM, name);
    hal_uart_puts(BOARD_TERM, " ");
    number(value);
    hal_uart_puts(BOARD_TERM, "\r\n");
}

__attribute__((noinline)) static uint32_t whole(kernel *code) {
    uint32_t word = 0;
    __asm__ volatile("csrci mstatus, 8");
    uint32_t began = CYCLES;
    code(&word, COUNTED + 0x10);
    uint32_t took = CYCLES - began;
    __asm__ volatile("csrsi mstatus, 8");
    return took;
}

static uint32_t takes(kernel *code) {
    return whole(code) - whole(nothing);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_TERM, 115200);
    hal_uart_puts(BOARD_TERM, "measures itself\r\n");
    say("sixteen", 16);
    say("  add", takes(add));
    say("  load", takes(load));
    say("  load_use", takes(load_use));
    say("  store", takes(store));
    say("  unit_load", takes(unit_load));
    say("  unit_store", takes(unit_store));
    say("  jump", takes(jump));
    say("  branch_taken", takes(branch_taken));
    say("  branch_passed", takes(branch_passed));
    say("  csr", takes(csr));
    hal_uart_puts(BOARD_TERM, "done\r\n");
    for (;;)
        hal_idle();
}
