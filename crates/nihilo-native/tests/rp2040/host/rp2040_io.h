/* rp2040_io.h - instead of the file of that name in the package: the drivers run on the computer
 * that tests them, and every access to a register goes to the model. See program.h. */
#ifndef RP2040_IO_H
#define RP2040_IO_H

#include <stdint.h>

uint32_t io_get(uint32_t address);
void io_put(uint32_t address, uint32_t value);
uint32_t io_irq_off(void);
void io_irq_restore(uint32_t old);
void io_sleep(void);
void io_barrier(void);
void io_give_up(void);
uint32_t io_address(const uint8_t *page); /* 256 bytes, copied now */
typedef uint32_t io_rom_function;
io_rom_function io_rom_find(const char *code);
uint32_t io_rom_call(io_rom_function f, uint32_t a, uint32_t b, uint32_t c, uint32_t d);

#endif
