#include "program.h"

#include <stm32_io.h>

#define HANDLERS(H)                                                                                                    \
    H(DMA1_Stream0_IRQHandler, 11)                                                                                     \
    H(DMA1_Stream1_IRQHandler, 12)                                                                                     \
    H(DMA1_Stream2_IRQHandler, 13)                                                                                     \
    H(DMA1_Stream6_IRQHandler, 17)                                                                                     \
    H(DMA2_Stream1_IRQHandler, 57)                                                                                     \
    H(DMA2_Stream5_IRQHandler, 68)                                                                                     \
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

static void cut(void *arg) {
    (void)arg;
    dark = true;
    rig_off();
}
bool program_cut(void (*f)(void), nh_time t) {
    bool ended = false;
    if (!setjmp(end)) {
        at(bench_now(b) + t, cut, NULL);
        f();
        ended = true;
        run_for(t);
    }
    return ended;
}
void program_again(void) {
    dark = false;
    running = NO_HANDLER;
    run_for(NH_S);
    rig_on();
    hal_init();
}

/* The one driver whose variable the DMA reads, hal_pulses.c, fills it by io_put() alone and finds it here. */
uint32_t io_address(const volatile void *variable) {
    static const volatile void *driver;
    CHECK(!driver || driver == variable);
    driver = variable;
    return 0x20000000u;
}

void io_wait(void) {
    play(NH_CPU_WFE, 0);
    CHECK(run_until(rig_runs, 40 * NH_S));
    serve();
}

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
    bench_moves_every(b, 64); /* it is the drivers that are tested here */
    hal_init();
}
