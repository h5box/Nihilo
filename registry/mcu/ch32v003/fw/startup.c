/* startup.c - from reset to main().
 *
 * Every vector has the name WCH's own start-up code gives it. A program that needs one
 * defines a function of that name with __attribute__((interrupt)) and enables the
 * interrupt in the PFIC. Those hal.c uses are SysTick, ADC1 and USART1.
 */
#include "hal.h"

int main(void);

#define PFIC_SCTLR (*(volatile uint32_t *)0xe000ed10)
#define SYSRESET (1u << 31)

/* Exceptions, and interrupts nobody has a handler for. The device starts anew instead of
 * hanging until somebody pulls the plug; hal_reset_reason() is HAL_RESET_SOFTWARE then. */
static __attribute__((interrupt, noreturn)) void unexpected(void) {
    PFIC_SCTLR = SYSRESET;
    for (;;) {
    }
}

#define VECTOR(name) void name(void) __attribute__((weak, alias("unexpected")))
VECTOR(NMI_Handler);
VECTOR(HardFault_Handler);
VECTOR(SysTick_Handler);
VECTOR(SW_Handler);
VECTOR(WWDG_IRQHandler);
VECTOR(PVD_IRQHandler);
VECTOR(FLASH_IRQHandler);
VECTOR(RCC_IRQHandler);
VECTOR(EXTI7_0_IRQHandler);
VECTOR(AWU_IRQHandler);
VECTOR(DMA1_Channel1_IRQHandler);
VECTOR(DMA1_Channel2_IRQHandler);
VECTOR(DMA1_Channel3_IRQHandler);
VECTOR(DMA1_Channel4_IRQHandler);
VECTOR(DMA1_Channel5_IRQHandler);
VECTOR(DMA1_Channel6_IRQHandler);
VECTOR(DMA1_Channel7_IRQHandler);
VECTOR(ADC1_IRQHandler);
VECTOR(I2C1_EV_IRQHandler);
VECTOR(I2C1_ER_IRQHandler);
VECTOR(USART1_IRQHandler);
VECTOR(SPI1_IRQHandler);
VECTOR(TIM1_BRK_IRQHandler);
VECTOR(TIM1_UP_IRQHandler);
VECTOR(TIM1_TRG_COM_IRQHandler);
VECTOR(TIM1_CC_IRQHandler);
VECTOR(TIM2_IRQHandler);

/* Vectors 1 to 38, RM table 6-1; vector 0 is the jump in _start(). */
__attribute__((section(".vectors"), used)) static void (*const vectors[])(void) = {
    [2 - 1] = NMI_Handler,
    [3 - 1] = HardFault_Handler,
    [12 - 1] = SysTick_Handler,
    [14 - 1] = SW_Handler,
    [16 - 1] = WWDG_IRQHandler,
    PVD_IRQHandler,
    FLASH_IRQHandler,
    RCC_IRQHandler,
    EXTI7_0_IRQHandler,
    AWU_IRQHandler,
    DMA1_Channel1_IRQHandler,
    DMA1_Channel2_IRQHandler,
    DMA1_Channel3_IRQHandler,
    DMA1_Channel4_IRQHandler,
    DMA1_Channel5_IRQHandler,
    DMA1_Channel6_IRQHandler,
    DMA1_Channel7_IRQHandler,
    ADC1_IRQHandler,
    I2C1_EV_IRQHandler,
    I2C1_ER_IRQHandler,
    USART1_IRQHandler,
    SPI1_IRQHandler,
    TIM1_BRK_IRQHandler,
    TIM1_UP_IRQHandler,
    TIM1_TRG_COM_IRQHandler,
    TIM1_CC_IRQHandler,
    TIM2_IRQHandler,
};

/* From link.ld. */
extern uint32_t _sidata[], _sdata[], _edata[], _sbss[], _ebss[];

__attribute__((used, noreturn)) static void prepare(void) {
    const uint32_t *from = _sidata;
    for (uint32_t *to = _sdata; to < _edata;)
        *to++ = *from++;
    for (uint32_t *to = _sbss; to < _ebss;)
        *to++ = 0;
    /* QK 2.2 and 3.2: a table of addresses at 0. No nesting, and no hardware stacking,
     * because the handlers save what they use. */
    __asm__ volatile("csrw 0x804, zero\n csrw mtvec, %0" : : "r"(3));
    hal_init();
    main();
    for (;;)
        hal_idle();
}

/* Not `la`, whose first half is relative to pc and here an address in the middle of the RAM: a
 * watch on the stack pointer would take that for an overflow. */
__attribute__((naked, used)) static void reset(void) {
    __asm__("lui sp, %%hi(_estack)\n addi sp, sp, %%lo(_estack)\n j %0" : : "i"(prepare));
}

/* The core starts at 0 with this instruction. */
__attribute__((naked, used, section(".init"))) void _start(void) {
    __asm__(".option norvc\n j %0" : : "i"(reset));
}
