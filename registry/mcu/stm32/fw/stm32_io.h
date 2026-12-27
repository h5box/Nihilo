/* stm32_io.h - every access of the drivers to a register, and what they ask of the core.
 *
 * Tests put a file of the same name in front of this one, which calls the model instead, and so does the
 * small form of a board. So the drivers run on the computer, and never use the address of a register in another way.
 */
#ifndef STM32_IO_H
#define STM32_IO_H

#include <stdint.h>

#ifdef NIHILO_NATIVE
#include "nh_native.h"

static inline uint32_t io_get(uint32_t address) {
    return nh_native_read(address, 4);
}
static inline void io_put(uint32_t address, uint32_t value) {
    nh_native_write(address, value, 4);
}
static inline uint32_t io_get16(uint32_t address) {
    return nh_native_read(address, 2);
}
static inline void io_put16(uint32_t address, uint32_t value) {
    nh_native_write(address, value, 2);
}
static inline uint32_t io_get8(uint32_t address) {
    return nh_native_read(address, 1);
}
static inline void io_put8(uint32_t address, uint32_t value) {
    nh_native_write(address, value, 1);
}
static inline uint32_t io_irq_off(void) {
    return nh_native_mask(1);
}
static inline void io_irq_restore(uint32_t old) {
    nh_native_mask(old);
}
static inline void io_sleep(void) {
    nh_native_sleep();
}
static inline void io_wait(void) {
    nh_native_wait();
}
static inline void io_barrier(void) {}
_Noreturn static inline uint32_t io_address(const volatile void *variable) {
    (void)variable;
    nh_native_lacks("a DMA channel for a variable of the firmware");
}
_Noreturn static inline void io_launch(uint32_t vectors) {
    (void)vectors;
    nh_native_lacks("a program that starts another one");
}
_Noreturn static inline void io_give_up(void) {
    nh_native_gives_up();
}
#else
static inline uint32_t io_get(uint32_t address) {
    return *(volatile uint32_t *)address;
}
static inline void io_put(uint32_t address, uint32_t value) {
    *(volatile uint32_t *)address = value;
}
/* Registers of data whose width the access decides, such as those of SPI */
static inline uint32_t io_get16(uint32_t address) {
    return *(volatile uint16_t *)address;
}
static inline void io_put16(uint32_t address, uint32_t value) {
    *(volatile uint16_t *)address = (uint16_t)value;
}
static inline uint32_t io_get8(uint32_t address) {
    return *(volatile uint8_t *)address;
}
static inline void io_put8(uint32_t address, uint32_t value) {
    *(volatile uint8_t *)address = (uint8_t)value;
}
/* What a DMA channel needs to know of a variable */
static inline uint32_t io_address(const volatile void *variable) {
    return (uint32_t)variable;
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
/* Sleeps until an event, which may have come since the last time already; interrupts are none. */
static inline void io_wait(void) {
    __asm__ volatile("dsb\n wfe\n isb" : : : "memory");
}
/* What was written before has arrived: a flag that is cleared, a clock that is switched on. */
static inline void io_barrier(void) {
    __asm__ volatile("dsb" : : : "memory");
}
/* Leaves for a program whose vectors stand there, with an empty stack. */
static inline void io_launch(uint32_t vectors) {
    const uint32_t *table = (const uint32_t *)vectors;
    __asm__ volatile("msr msp, %0\n bx %1" : : "r"(table[0]), "r"(table[1]) : "memory");
    __builtin_unreachable();
}
/* Does not return. */
static inline void io_give_up(void) {
    __builtin_trap();
}
#endif

#endif
