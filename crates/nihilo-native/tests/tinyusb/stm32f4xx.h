/* The little that TinyUSB wants to know from the header of the maker, after RM0090 Rev 23 and the manual of the core.
 */
#pragma once
#include <stdint.h>

typedef enum { OTG_FS_IRQn = 67 } IRQn_Type;
#define USB_OTG_FS_PERIPH_BASE 0x50000000u
#define USB_OTG_FS_MAX_IN_ENDPOINTS 4u
#define USB_OTG_FS_MAX_OUT_ENDPOINTS 4u
#define USB_OTG_FS_TOTAL_FIFO_SIZE 1280u

extern uint32_t SystemCoreClock;

static inline void __NOP(void) {
    __asm volatile("nop");
}
static inline void NVIC_EnableIRQ(IRQn_Type n) {
    ((volatile uint32_t *)0xe000e100u)[n / 32] = 1u << n % 32;
}
static inline void NVIC_DisableIRQ(IRQn_Type n) {
    ((volatile uint32_t *)0xe000e180u)[n / 32] = 1u << n % 32;
    __asm volatile("dsb\n isb");
}
