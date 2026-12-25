/* What the chip does when a program goes where nothing is. An `a` tries all of it with a handler of its own, which
 * writes down what the core says; a watchdog frees the chip if it hangs, and the next start goes on behind that place.
 * An `l` tells: `NAME cause where value times read`,
 *   cause   mcause; 99 if nothing came
 *   where   mepc, less the address of the instruction
 *   value   mtval
 *   times   how often the handler ran; 77 if the chip hung
 *   read    what a load gave, 0x5a5a5a5a if it left the register alone
 * Then `starts`, and why each of the last ones was. `0`, `1` and `2` break the program with the handler of the driver,
 * which has to start it anew: a store to address 0, a jump there, an instruction that is none. `h`
 * hangs until the watchdog bites, `x` hangs with the clock of that watchdog switched off. Reasons: 0 power, 1 computer,
 * 2 watchdog, 3 software.
 *
 * Nothing is driven but the pins of the USB port. It reads where no unit is and never writes there; the stores go to
 * address 0, to the ROM and to where the flash is read, none of which can be written that way. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_usb.h"
#include "irq.h"

/* What the handler finds; the assembler below counts on this order. */
static struct {
    uint32_t cause, epc, value, times, resume;
} seen;

struct result {
    uint32_t cause, where, value, times, read;
};
enum { ALL = 24, STARTS = 8, KEPT = 0x6b657074 };
static struct {
    uint32_t mark, now; /* now: the one that is under way, plus one */
    struct result of[ALL];
    uint32_t starts, reasons[STARTS];
} kept __attribute__((section(".noinit")));

/* Entry 0 is for exceptions; interrupts are off. Every place that breaks has given up t0 to t2. */
__attribute__((naked, used, aligned(256), section(".ramcode"))) static void catches(void) {
    __asm__(".option push\n .option norvc\n .rept 32\n j 1f\n .endr\n .option pop\n"
            "1: csrr t1, mcause\n csrr t2, mepc\n la t0, %0\n sw t1, 0(t0)\n sw t2, 4(t0)\n"
            "csrr t1, mtval\n sw t1, 8(t0)\n lw t1, 12(t0)\n addi t1, t1, 1\n sw t1, 12(t0)\n"
            "lw t1, 16(t0)\n csrw mepc, t1\n mret"
            :
            : "i"(&seen));
}

/* The instructions behind it give the chip time: a store may be told late. */
#define TRY(name, text)                                                                                                \
    __attribute__((noinline, section(".ramcode"))) static void name(struct result *r, uint32_t to) {                   \
        uint32_t site, got = 0x5a5a5a5a;                                                                               \
        __asm__ volatile("la t1, 2f\n sw t1, %[resume]\n la %[site], 1f\n fence\n"                                     \
                         ".option push\n .option norvc\n"                                                              \
                         "1: " text "\n .rept 32\n nop\n .endr\n"                                                      \
                         "2: .option pop\n"                                                                            \
                         : [got] "+&r"(got), [site] "=&r"(site), [resume] "=m"(seen.resume)                            \
                         : [to] "r"(to)                                                                                \
                         : "t0", "t1", "t2", "ra", "memory");                                                          \
        r->where = site;                                                                                               \
        r->read = got;                                                                                                 \
    }
TRY(load, "lw %[got], 0(%[to])")
TRY(load_byte, "lbu %[got], 0(%[to])")
TRY(store, "sw zero, 0(%[to])")
TRY(jump, "jalr ra, 0(%[to])")
TRY(zeros, ".word 0")
TRY(ones, ".word 0xffffffff")
TRY(no_csr, "csrr %[got], 0x7ff")
TRY(calls, "ecall")
TRY(breaks, "ebreak")

static uint32_t data;

/* The one that did it stands in the table, so none can be told under the name of another. */
static const struct {
    const char *name;
    void (*with)(struct result *r, uint32_t to);
    uint32_t to;
} tries[] = {
    {"load_0", load, 0},
    {"load_byte_0", load_byte, 0},
    {"store_0", store, 0},
    {"load_below_the_ram", load, 0x3fc00000},
    {"load_behind_the_ram", load, 0x3fce0000},
    {"load_behind_the_code_ram", load, 0x403e0000},
    {"load_behind_the_rtc_ram", load, 0x50002000},
    {"load_between_units", load, 0x60005000},
    {"load_behind_the_units", load, 0x600d2000},
    {"load_80000000", load, 0x80000000},
    {"load_ffffffff", load_byte, 0xffffffff},
    {"load_rom", load, 0x40000000},
    {"store_rom", store, 0x40000000},
    {"store_flash", store, 0x3c000000},
    {"store_flash_code", store, 0x42000000},
    {"jump_0", jump, 0},
    {"jump_data", jump, 1}, /* `data` below */
    {"jump_ffffffff", jump, 0xfffffffc},
    {"zeros", zeros, 0},
    {"ones", ones, 0},
    {"no_csr", no_csr, 0},
    {"ecall", calls, 0},
    {"ebreak", breaks, 0},
};
enum { TRIES = sizeof tries / sizeof tries[0] };
_Static_assert(TRIES <= ALL, "room for all results");

static void say(const char *text) {
    hal_usb_puts(BOARD_HOST, text);
}

static void number(uint32_t value) {
    char text[12];
    int at = sizeof text - 1;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    say(" ");
    say(text + at);
}

static void try_all(void) {
    uint32_t mask = hal_irq_off(), before;
    __asm__ volatile("csrrw %0, mtvec, %1" : "=r"(before) : "r"(catches));
    while (kept.now && kept.now <= TRIES) {
        uint32_t i = kept.now - 1;
        struct result *r = &kept.of[i];
        *r = (struct result){99, 0, 0, 77, 0};
        hal_watchdog_feed();
        seen.cause = 99;
        seen.epc = seen.value = seen.times = 0;
        tries[i].with(r, tries[i].to == 1 ? (uint32_t)&data : tries[i].to);
        r->cause = seen.cause;
        r->where = seen.times ? seen.epc - r->where : 0;
        r->value = seen.value;
        r->times = seen.times;
        kept.now++;
    }
    kept.now = 0;
    __asm__ volatile("csrw mtvec, %0" : : "r"(before));
    hal_irq_on(mask);
}

static void tell(void) {
    say("\r\n");
    for (int i = 0; i < TRIES; i++) {
        const struct result *r = &kept.of[i];
        say(tries[i].name);
        number(r->cause);
        number(r->where);
        number(r->value);
        number(r->times);
        number(r->read);
        say("\r\n");
        hal_watchdog_feed();
    }
    say("starts");
    number(kept.starts);
    say("\r\nreasons");
    for (uint32_t i = 0; i < STARTS && i < kept.starts; i++)
        number(kept.reasons[i]);
    say("\r\nthat is all\r\n");
}

int main(void) {
    if (kept.mark != KEPT || hal_reset_reason() == HAL_RESET_POWER) {
        kept.mark = KEPT;
        kept.now = kept.starts = 0;
        for (int i = 0; i < ALL; i++)
            kept.of[i] = (struct result){0, 0, 0, 0, 0};
    }
    kept.reasons[kept.starts++ % STARTS] = (uint32_t)hal_reset_reason();
    hal_watchdog_start(1000);
    if (kept.now) { /* the last one hung */
        kept.now++;
        try_all();
    }
    hal_usb_init(BOARD_HOST);
    for (;;) {
        hal_watchdog_feed();
        switch (hal_usb_get(BOARD_HOST)) {
        case 'a':
            kept.now = 1;
            try_all();
            break;
        case 'l':
            tell();
            break;
        case '0':
            *(volatile uint32_t *)(uintptr_t)(data & 0) = 1;
            break;
        case '1':
            __asm__ volatile("jr %0" : : "r"(0));
            break;
        case 'h': /* the watchdog bites after 1 s; does the port stay? */
            say("hangs\r\n");
            for (;;) {
            }
        case 'x': /* the same without the clock of the timer groups: only the one that stands behind is left */
            say("hangs without clock\r\n");
            SYSTEM_PERIP_CLK_EN0 &= ~(BIT(13) | BIT(15));
            for (;;) {
            }
        case '2':
            __asm__ volatile(".word 0");
            break;
        }
    }
}
