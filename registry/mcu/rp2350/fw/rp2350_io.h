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
/* Where the ROM finds 256 bytes that are in RAM */
static inline uint32_t io_address(const uint8_t *page) {
    return (uint32_t)page;
}
/* Calls a function of the ROM by its two letters, DS 5.4.1. */
static inline uint32_t io_rom(const char *code, uint32_t a, uint32_t b, uint32_t c, uint32_t d) {
    enum { FOR_ARM_SECURE = 4 };
    typedef uint32_t look_up(uint32_t code, uint32_t whose);
    typedef uint32_t function(uint32_t a, uint32_t b, uint32_t c, uint32_t d);
    look_up *find = (look_up *)(uint32_t) * (volatile uint16_t *)0x16;
    function *f = (function *)find((uint32_t)code[0] | (uint32_t)code[1] << 8, FOR_ARM_SECURE);
    return f(a, b, c, d);
}
/* get_sys_info() of the ROM, DS 5.4.8.17; returns how many words it has written, or an error below 0. */
static inline int32_t io_sys_info(uint32_t *to, uint32_t words, uint32_t what) {
    return (int32_t)io_rom("GS", (uint32_t)to, words, what, 0);
}
/* Does not return. */
static inline void io_give_up(void) {
    __builtin_trap();
}

#endif
