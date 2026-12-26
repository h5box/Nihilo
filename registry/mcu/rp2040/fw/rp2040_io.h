/* rp2040_io.h - every access of the drivers to a register, and what they ask of the core.
 *
 * Tests put a file of the same name in front of this one, which calls the model instead. So the
 * drivers run on the computer, and never use the address of a register in another way. All of it is inlined always, for
 * flash.c calls it while there is no flash.
 */
#ifndef RP2040_IO_H
#define RP2040_IO_H

#include <stdint.h>

__attribute__((always_inline)) static inline uint32_t io_get(uint32_t address) {
    return *(volatile uint32_t *)address;
}
__attribute__((always_inline)) static inline void io_put(uint32_t address, uint32_t value) {
    *(volatile uint32_t *)address = value;
}

/* Interrupts off; returns what io_irq_restore() takes to have them as before. */
__attribute__((always_inline)) static inline uint32_t io_irq_off(void) {
    uint32_t old;
    __asm__ volatile("mrs %0, primask\n cpsid i" : "=r"(old) : : "memory");
    return old;
}
__attribute__((always_inline)) static inline void io_irq_restore(uint32_t old) {
    __asm__ volatile("msr primask, %0" : : "r"(old) : "memory");
}
/* Sleeps until an interrupt is pending, also with interrupts off. */
__attribute__((always_inline)) static inline void io_sleep(void) {
    __asm__ volatile("dsb\n wfi\n isb" : : : "memory");
}
/* What was written before has arrived, such as a flag that is cleared. */
__attribute__((always_inline)) static inline void io_barrier(void) {
    __asm__ volatile("dsb" : : : "memory");
}
/* Where the ROM finds 256 bytes that are in RAM */
__attribute__((always_inline)) static inline uint32_t io_address(const uint8_t *page) {
    return (uint32_t)page;
}
/* A function of the ROM by its two letters, DS 2.8.3 */
typedef uint32_t (*io_rom_function)(uint32_t a, uint32_t b, uint32_t c, uint32_t d);
__attribute__((always_inline)) static inline io_rom_function io_rom_find(const char *code) {
    typedef uint32_t look_up(uint32_t table, uint32_t code);
    look_up *find = (look_up *)(uint32_t) * (volatile uint16_t *)0x18;
    return (io_rom_function)find(*(volatile uint16_t *)0x14, (uint32_t)code[0] | (uint32_t)code[1] << 8);
}
__attribute__((always_inline)) static inline uint32_t io_rom_call(io_rom_function f, uint32_t a, uint32_t b, uint32_t c,
                                                                  uint32_t d) {
    return f(a, b, c, d);
}
/* Does not return. */
__attribute__((always_inline)) static inline void io_give_up(void) {
    __builtin_trap();
}

#endif
