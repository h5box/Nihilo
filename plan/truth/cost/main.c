/* What short sequences of instructions cost on the chip. Each is run a thousand times in a loop that begins at a
 * multiple of four; the first line has what the loop itself takes. The black box made these questions: it is slower
 * than simulated when it only looks, and faster when it writes. */
#include "black_box.h"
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

/* The first time fills the cache, the second counts. `a` points to RAM and `f` to flash. */
#define TIME(name, code)                                                                                               \
    do {                                                                                                               \
        uint32_t took = 0;                                                                                             \
        for (int twice = 0; twice < 2; twice++) {                                                                      \
            register uint32_t *a __asm__("a0") = words;                                                                \
            register const uint32_t *f __asm__("a1") = constant;                                                       \
            uint32_t rounds = ROUNDS, from = hal_cycles();                                                             \
            __asm__ volatile(".option push\n .option rvc\n .balign 4\n .option norvc\n 1:\n" code                      \
                             "\n .option norvc\n addi %0, %0, -1\n bnez %0, 1b\n .option pop\n"                        \
                             : "+r"(rounds)                                                                            \
                             : "r"(a), "r"(f)                                                                          \
                             : "a2", "a3", "a4", "a5", "t0", "t1", "t2", "memory");                                    \
            took = hal_cycles() - from;                                                                                \
        }                                                                                                              \
        say(name, took);                                                                                               \
    } while (0)

static const box_channel SEEN[] = {{"v", "", BOX_STATE, 1, 0}, {"w", "", BOX_STATE, 1, 0}};
BOX_ROOM(room, BOX_WORDS(2, 16));
static black_box box;

static void notes(const char *name, int32_t step) {
    uint32_t took = 0;
    for (int twice = 0; twice < 2; twice++) {
        uint32_t from = hal_cycles();
        for (int32_t i = 0; i < ROUNDS; i++)
            box_note(&box, 0, i * step);
        took = hal_cycles() - from;
    }
    say(name, took);
}

int main(void) {
    hal_usb_init(BOARD_HOST);
    /* Nobody listens before somebody has sent a character. */
    while (hal_usb_get(BOARD_HOST) < 0)
        hal_idle();
    TIME("empty loop", "");
    TIME("4 nop", ".rept 4\n nop\n .endr");
    TIME("8 nop of 2 bytes", ".option rvc\n .rept 8\n c.nop\n .endr");
    TIME("4 nop at odd halves", ".option rvc\n c.nop\n .option norvc\n .rept 4\n nop\n .endr\n .option rvc\n c.nop");
    TIME("4 sw", "sw a2, 0(a0)\n sw a2, 4(a0)\n sw a2, 8(a0)\n sw a2, 12(a0)");
    TIME("4 lw", "lw a2, 0(a0)\n lw a3, 4(a0)\n lw a4, 8(a0)\n lw a5, 12(a0)");
    TIME("4 of lw and what uses it", ".rept 4\n lw a2, 0(a0)\n addi a2, a2, 1\n .endr");
    TIME("4 of lw, another, what uses it", ".rept 4\n lw a2, 0(a0)\n nop\n addi a2, a2, 1\n .endr");
    TIME("4 of sw and lw of the same", ".rept 4\n sw a2, 0(a0)\n lw a2, 0(a0)\n .endr");
    TIME("4 of sw and lw of another", ".rept 4\n sw a2, 0(a0)\n lw a3, 4(a0)\n .endr");
    TIME("4 of lw and sw of what came", ".rept 4\n lw a2, 0(a0)\n sw a2, 4(a0)\n .endr");
    TIME("4 of sw and add", ".rept 4\n sw a2, 0(a0)\n nop\n .endr");
    TIME("4 of lw and add", ".rept 4\n lw a2, 0(a0)\n nop\n .endr");
    TIME("4 lbu", "lbu a2, 0(a0)\n lbu a3, 1(a0)\n lbu a4, 2(a0)\n lbu a5, 3(a0)");
    TIME("4 lw from flash", "lw a2, 0(a1)\n lw a3, 4(a1)\n lw a4, 8(a1)\n lw a5, 12(a1)");
    TIME("4 of lw from flash and what uses it", ".rept 4\n lw a2, 0(a1)\n addi a2, a2, 1\n .endr");
    TIME("4 mul", "li a2, 3\n .rept 4\n mul a3, a2, a2\n .endr");
    TIME("4 of mul and what uses it", "li a2, 3\n .rept 4\n mul a3, a2, a2\n addi a3, a3, 1\n .endr");
    TIME("4 branches not taken", ".rept 4\n bnez zero, 1b\n .endr");
    TIME("4 branches to the next line", ".rept 4\n beqz zero, 2f\n nop\n .balign 4\n 2:\n .endr");
    TIME("4 branches to an odd half with 4 bytes",
         ".rept 4\n beqz zero, 2f\n .option rvc\n c.nop\n 2:\n .option norvc\n nop\n .option rvc\n c.nop\n .option "
         "norvc\n .endr");
    TIME("4 branches to an odd half with 2 bytes",
         ".rept 4\n beqz zero, 2f\n .option rvc\n c.nop\n 2:\n c.nop\n .option norvc\n .endr");
    TIME("4 jumps to the next line", ".rept 4\n j 2f\n nop\n .balign 4\n 2:\n .endr");
    TIME("4 calls and returns", ".rept 4\n jal t0, 2f\n j 3f\n .balign 4\n 2:\n jr t0\n .balign 4\n 3:\n .endr");
    TIME("lw of what a branch asks", ".rept 4\n lw a2, 0(a0)\n beq a2, a0, 1b\n .endr");
    TIME("add of what a branch asks", ".rept 4\n addi a2, zero, 1\n beqz a2, 1b\n .endr");
    TIME("4 sltu and add", ".rept 4\n sltu a2, a3, a4\n add a2, a2, a5\n .endr");
    for (int twice = 0; twice < 2; twice++) {
        uint32_t from = hal_cycles();
        for (int i = 0; i < ROUNDS; i++)
            (void)hal_micros();
        uint32_t took = hal_cycles() - from;
        if (twice)
            say("hal_micros()", took);
    }
    box_begin(&box, room, sizeof room, SEEN, 2, 0);
    notes("box_note() of the same", 0);
    notes("box_note() of another", 1);
    hal_usb_puts(BOARD_HOST, "that is all\r\n");
    for (;;)
        hal_idle();
}
