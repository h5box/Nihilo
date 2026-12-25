/* stm32_io.h - instead of the file of that name in the package: the drivers run on the computer
 * that tests them, and every access to a register goes to the model. See program.h. */
#ifndef STM32_IO_H
#define STM32_IO_H

#include <stdint.h>

uint32_t io_get(uint32_t address);
void io_put(uint32_t address, uint32_t value);
uint32_t io_get16(uint32_t address);
void io_put16(uint32_t address, uint32_t value);
uint32_t io_get8(uint32_t address);
void io_put8(uint32_t address, uint32_t value);
uint32_t io_address(const volatile void *variable);
uint32_t io_irq_off(void);
void io_irq_restore(uint32_t old);
void io_sleep(void);
void io_wait(void);
void io_barrier(void);
void io_give_up(void);
void io_launch(uint32_t vectors);

#endif
