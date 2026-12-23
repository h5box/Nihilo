/* A trap handler for the made-up chip. It counts interrupts, steps over
 * instructions that fail, and keeps a sum of everything it was told. */
#include "chip_registers.h"
#include "firmware.h"

volatile uint32_t ticks, lines, faults, sum;
/* Where to go on after a jump to nowhere. */
volatile uint32_t way_back;

#define CSR_READ(name)                                                                                                 \
    ({                                                                                                                 \
        uint32_t v_;                                                                                                   \
        __asm__ volatile("csrr %0, " name : "=r"(v_));                                                                 \
        v_;                                                                                                            \
    })
#define CSR_WRITE(name, value) __asm__ volatile("csrw " name ", %0" : : "r"((uint32_t)(value)))

static void add(uint32_t value) {
    sum = (sum << 5 | sum >> 27) ^ value;
}

static uint32_t length(uint32_t at) {
#ifdef __riscv_compressed
    return (*(uint16_t *)at & 3) == 3 ? 4 : 2;
#else
    (void)at;
    return 4;
#endif
}

__attribute__((interrupt("machine"), aligned(4))) static void handler(void) {
    uint32_t cause = CSR_READ("mcause"), at = CSR_READ("mepc");
    add(cause);
    add(at);
    add(CSR_READ("mtval"));
    if (cause == 0x80000007) {
        ticks++;
        CHIP(REG_ACK) = 1;
    } else if (cause >> 31) {
        lines++;
        CHIP(REG_ACK) = 2;
    } else {
        faults++;
        CSR_WRITE("mepc", cause == 1 ? way_back : at + length(at));
    }
}

void traps_on(void) {
    CSR_WRITE("mtvec", handler);
    CSR_WRITE("mie", 1 << 7 | 1 << 11);
    CSR_WRITE("mstatus", 1 << 3);
    CHIP(REG_READY) = 100000;
    CHIP(REG_TIMER) = 7300;
}
void traps_off(void) {
    CSR_WRITE("mstatus", 0);
    CHIP(REG_TIMER) = 0;
    CSR_WRITE("mtvec", 0);
    uint32_t seen[] = {ticks, lines, faults, sum};
    put(seen, sizeof seen);
}
