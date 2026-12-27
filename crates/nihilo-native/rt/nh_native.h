/* nh_native.h - what firmware asks of its chip when its own source is compiled for this computer.
 *
 * In the small form a firmware that uses its chip only through the drivers of the package need not run instruction
 * by instruction: main.c and the drivers are compiled for the computer, with NIHILO_NATIVE defined, and every access
 * of the drivers to a register comes here and goes to the same model of the chip. So the buses, timers, converters,
 * the flash and the interrupts are those of the full form; only what lies between two accesses is computed at once.
 *
 * The package of a chip that can do that says `native` in its section `mcu`, and
 *  - reaches registers, sleep and the interrupt mask through the functions below where NIHILO_NATIVE is defined,
 *  - defines nh_native_begin(), which does what Reset_Handler() does once the RAM is filled, and does not return. What
 * the filling takes it says with nh_native_pass(): the image as it is flashed fills NIHILO_FILLED_WORDS from flash and
 *    makes NIHILO_ZEROED_WORDS zero,
 *  - defines nh_native_handlers[], by the number of the exception, with nh_native_handlers_count.
 *
 * Time. An access takes some cycles, and so does what is computed, for each place to which the program branches: an
 * estimate, see rt/native.c. A program that waits for a register to change finds it
 * changed in the cycle in which the model changes it.
 *
 * What is not seen: a stack that is too small, and an interrupt between two instructions that are no accesses. */
#ifndef NH_NATIVE_H
#define NH_NATIVE_H

#include <stdint.h>

uint32_t nh_native_read(uint32_t address, int bytes);
void nh_native_write(uint32_t address, uint32_t value, int bytes);

/* PRIMASK: sets it, and returns what it was. */
uint32_t nh_native_mask(uint32_t masked);
/* WFI and WFE */
void nh_native_sleep(void);
void nh_native_wait(void);
/* So many cycles pass. */
void nh_native_pass(uint32_t cycles);
/* The program needs something that cannot be had in this way: ends the run and says so. */
_Noreturn void nh_native_lacks(const char *what);
/* What a processor does with an instruction that is none. */
_Noreturn void nh_native_gives_up(void);

/* Of the package */
typedef void nh_native_handler(void);
_Noreturn void nh_native_begin(void);
extern nh_native_handler *const nh_native_handlers[];
extern const uint32_t nh_native_handlers_count;

#endif
