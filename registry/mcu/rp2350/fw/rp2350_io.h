/* rp2350_io.h - every access of the drivers to a register, and what they ask of the core.
 *
 * Tests put a file of the same name in front of this one, which calls the model instead. So the
 * drivers run on the computer, and never use the address of a register in another way.
 */
#ifndef RP2350_IO_H
#define RP2350_IO_H

#include <stdint.h>

static inline uint32_t io_get(uint32_t address) {
    return *(volatile uint32_t *)address;
}
static inline void io_put(uint32_t address, uint32_t value) {
    *(volatile uint32_t *)address = value;
}

/* Interrupts off; returns what io_irq_restore() takes to have them as before. */
static inline uint32_t io_irq_off(void) {
    uint32_t old;
    __asm__ volatile("mrs %0, primask\n cpsid i" : "=r"(old) : : "memory");
    return old;
}
static inline void io_irq_restore(uint32_t old) {
    __asm__ volatile("msr primask, %0" : : "r"(old) : "memory");
}
/* Sleeps until an interrupt is pending, also with interrupts off. */
static inline void io_sleep(void) {
    __asm__ volatile("dsb\n wfi\n isb" : : : "memory");
}
/* What was written before has arrived, such as a flag that is cleared. */
static inline void io_barrier(void) {
    __asm__ volatile("dsb" : : : "memory");
}
/* Does not return. */
static inline void io_give_up(void) {
    __builtin_trap();
}

#endif
