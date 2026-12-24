#include "program.h"

#include <stm32_io.h>

#define HANDLERS(H)                                                                                                    \
    H(ADC_IRQHandler, 18)                                                                                              \
    H(CAN1_RX0_IRQHandler, 20)                                                                                         \
    H(CAN1_SCE_IRQHandler, 22)                                                                                         \
    H(CAN2_RX0_IRQHandler, 64)                                                                                         \
    H(CAN2_SCE_IRQHandler, 66)                                                                                         \
    H(OTG_FS_IRQHandler, 67)                                                                                           \
    H(TIM7_IRQHandler, 55)                                                                                             \
    H(USART1_IRQHandler, 37)                                                                                           \
    H(USART2_IRQHandler, 38)                                                                                           \
    H(USART3_IRQHandler, 39)                                                                                           \
    H(UART4_IRQHandler, 52)                                                                                            \
    H(UART5_IRQHandler, 53)                                                                                            \
    H(USART6_IRQHandler, 71)                                                                                           \
    H(SysTick_Handler, -1)
#include "../bench/cortex_program.c"

uint32_t io_get16(uint32_t address) {
    takes_time();
    return get16(address);
}
void io_put16(uint32_t address, uint32_t value) {
    set16(address, value);
    takes_time();
}
uint32_t io_get8(uint32_t address) {
    takes_time();
    return get8(address);
}
void io_put8(uint32_t address, uint32_t value) {
    set8(address, value);
    takes_time();
}

void program_start(void) {
    running = NO_HANDLER;
    rig_start_with(8e6);
    hal_init();
}
