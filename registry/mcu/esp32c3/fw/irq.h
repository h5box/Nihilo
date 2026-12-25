/* irq.h - what the drivers share: which interrupt of the core belongs to which, and where they lie. */
#ifndef IRQ_H
#define IRQ_H

#include "esp32c3.h"
#include "hal_mcu.h"

/* The drivers run in RAM: how long they take does not depend then on what the cache of the flash holds, where
 * every 32 bytes that are missing cost 2 us, or 14 if startup.c could not make it faster. */
#pragma clang section text = ".ramcode" rodata = ".ramdata"

enum { IRQ_ALARM = 1, IRQ_UART0, IRQ_UART1, IRQ_GPIO, IRQ_USB, IRQ_TICK, IRQ_CAN, IRQ_SOUND, IRQ_COUNT };

/* Of the core. All handlers but that of IRQ_TICK run to their end; that one gives way to the others. */
enum { TICK_PRIORITY = 1, PRIORITY };

/* Has `handler` called while the source, one of SOURCE_*, asks for it. A handler that is given to
 * nobody is not part of the program. */
void hal_irq(int irq, int source, void (*handler)(void));

static inline uint32_t hal_irq_off(void) {
    uint32_t mstatus;
    __asm__ volatile("csrrci %0, mstatus, 8" : "=r"(mstatus) : : "memory");
    return mstatus & 8;
}
static inline void hal_irq_on(uint32_t before) {
    __asm__ volatile("csrs mstatus, %0" : : "r"(before) : "memory");
}

/* Switches a unit on that has its bits in PERIP_CLK_EN0, and gives it the registers it starts with. */
void hal_unit_on(uint32_t bits);
/* Joins a pin to the output `signal` of the GPIO matrix and enables it. */
void hal_pin_output(int pin, int signal);
/* The input `signal` listens to this pin. */
void hal_pin_input(int pin, int signal);

/* An output that nobody has used yet gets its inactive level. */
void pwm_begin(hal_pwm out);

/* Counts of the system timer, 16 MHz from the crystal, whatever the core does */
#define TICKS_PER_MS (SYSTIMER_HERTZ / 1000)
uint64_t hal_ticks(void);
void hal_ticks_set(uint64_t count);
/* Periods of the crystal in 256 of the slow oscillator, which takes 1.9 ms */
uint32_t hal_slow_periods(void);

/* Changes the bits in `mask` of the register `which` of a block of analog registers. */
enum { ANA_PLL = 0x66, ANA_SAR = 0x69, ANA_REGULATORS = 0x6d };
void hal_analog_set(uint32_t block, uint32_t which, uint32_t mask, uint32_t value);
/* The next reading sets the converter up anew. */
void hal_adc_forget(void);

/* Pins that end a deep sleep, bit = number, and those that have changed since the last one */
enum { PINS = 22 };
extern uint32_t hal_wake_pins;
extern volatile uint32_t hal_wake_changed;
/* Before and after a sleep, with interrupts off; `kept` has room for PINS settings. */
bool hal_pins_doze(uint32_t *kept);
void hal_pins_woke(const uint32_t *kept);

/* Cycles of the core, 80 to the microsecond; the performance counter, TRM 1.4 */
static inline uint32_t cycles_now(void) {
    uint32_t count;
    __asm__ volatile("csrr %0, 0x7e2" : "=r"(count));
    return count;
}

#endif
