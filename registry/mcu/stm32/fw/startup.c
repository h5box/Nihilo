/* startup.c - from reset to main().
 *
 * Every vector has the name that ST's own start-up code gives it. A program that needs one defines a
 * function of that name and enables the interrupt in the NVIC. */
#include "stm32.h"

int main(void);

/* Exceptions, and interrupts nobody has a handler for. The device starts anew instead of hanging
 * until somebody pulls the plug; hal_reset_reason() is HAL_RESET_SOFTWARE then. */
__attribute__((used)) static void unexpected(void) {
    io_barrier();
    io_put(SCB_AIRCR, SYSRESETREQ);
    for (;;) {
    }
}

#ifdef STM32G031
/* RM0444 table 61 */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define EXCEPTIONS(V) \
    V(2, NMI_Handler) V(3, HardFault_Handler) V(11, SVC_Handler) V(14, PendSV_Handler) V(15, SysTick_Handler)
#define INTERRUPTS(V) \
    V(0, WWDG_IRQHandler) V(1, PVD_IRQHandler) V(2, RTC_TAMP_IRQHandler) V(3, FLASH_IRQHandler) \
    V(4, RCC_IRQHandler) V(5, EXTI0_1_IRQHandler) V(6, EXTI2_3_IRQHandler) V(7, EXTI4_15_IRQHandler) \
    V(9, DMA1_Channel1_IRQHandler) V(10, DMA1_Channel2_3_IRQHandler) V(11, DMA1_Ch4_5_DMAMUX1_OVR_IRQHandler) \
    V(12, ADC1_IRQHandler) V(13, TIM1_BRK_UP_TRG_COM_IRQHandler) V(14, TIM1_CC_IRQHandler) V(15, TIM2_IRQHandler) \
    V(16, TIM3_IRQHandler) V(17, LPTIM1_IRQHandler) V(18, LPTIM2_IRQHandler) V(19, TIM14_IRQHandler) \
    V(21, TIM16_IRQHandler) V(22, TIM17_IRQHandler) V(23, I2C1_IRQHandler) V(24, I2C2_IRQHandler) \
    V(25, SPI1_IRQHandler) V(26, SPI2_IRQHandler) V(27, USART1_IRQHandler) V(28, USART2_IRQHandler) \
    V(29, LPUART1_IRQHandler)
/* clang-format on */
enum { INTERRUPT_COUNT = 32 };
#define MORE(V)
#else
/* RM table 100; what stands empty there is `unexpected` here. MORE are those that only a chip of category 3
 * has, such as the STM32G474, whose TIM7 and COMP4 share theirs with others. */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define EXCEPTIONS(V) \
    V(2, NMI_Handler) V(3, HardFault_Handler) V(4, MemManage_Handler) V(5, BusFault_Handler) \
    V(6, UsageFault_Handler) V(11, SVC_Handler) V(12, DebugMon_Handler) V(14, PendSV_Handler) \
    V(15, SysTick_Handler)
#define INTERRUPTS(V) \
    V(0, WWDG_IRQHandler) V(1, PVD_PVM_IRQHandler) V(2, RTC_TAMP_LSECSS_IRQHandler) V(3, RTC_WKUP_IRQHandler) \
    V(4, FLASH_IRQHandler) V(5, RCC_IRQHandler) V(6, EXTI0_IRQHandler) V(7, EXTI1_IRQHandler) \
    V(8, EXTI2_IRQHandler) V(9, EXTI3_IRQHandler) V(10, EXTI4_IRQHandler) V(11, DMA1_Channel1_IRQHandler) \
    V(12, DMA1_Channel2_IRQHandler) V(13, DMA1_Channel3_IRQHandler) V(14, DMA1_Channel4_IRQHandler) \
    V(15, DMA1_Channel5_IRQHandler) V(16, DMA1_Channel6_IRQHandler) V(18, ADC1_2_IRQHandler) \
    V(19, USB_HP_IRQHandler) V(20, USB_LP_IRQHandler) V(21, FDCAN1_IT0_IRQHandler) V(22, FDCAN1_IT1_IRQHandler) \
    V(23, EXTI9_5_IRQHandler) V(24, TIM1_BRK_TIM15_IRQHandler) V(25, TIM1_UP_TIM16_IRQHandler) \
    V(26, TIM1_TRG_COM_TIM17_IRQHandler) V(27, TIM1_CC_IRQHandler) V(28, TIM2_IRQHandler) V(29, TIM3_IRQHandler) \
    V(30, TIM4_IRQHandler) V(31, I2C1_EV_IRQHandler) V(32, I2C1_ER_IRQHandler) V(33, I2C2_EV_IRQHandler) \
    V(34, I2C2_ER_IRQHandler) V(35, SPI1_IRQHandler) V(36, SPI2_IRQHandler) V(37, USART1_IRQHandler) \
    V(38, USART2_IRQHandler) V(39, USART3_IRQHandler) V(40, EXTI15_10_IRQHandler) V(41, RTC_Alarm_IRQHandler) \
    V(42, USBWakeUp_IRQHandler) V(43, TIM8_BRK_IRQHandler) V(44, TIM8_UP_IRQHandler) \
    V(45, TIM8_TRG_COM_IRQHandler) V(46, TIM8_CC_IRQHandler) V(49, LPTIM1_IRQHandler) V(51, SPI3_IRQHandler) \
    V(52, UART4_IRQHandler) V(54, TIM6_DAC_IRQHandler) V(55, TIM7_IRQHandler) V(56, DMA2_Channel1_IRQHandler) \
    V(57, DMA2_Channel2_IRQHandler) V(58, DMA2_Channel3_IRQHandler) V(59, DMA2_Channel4_IRQHandler) \
    V(60, DMA2_Channel5_IRQHandler) V(63, UCPD1_IRQHandler) V(64, COMP1_2_3_IRQHandler) V(65, COMP4_IRQHandler) \
    V(75, CRS_IRQHandler) V(76, SAI1_IRQHandler) V(81, FPU_IRQHandler) V(90, RNG_IRQHandler) \
    V(91, LPUART1_IRQHandler) V(92, I2C3_EV_IRQHandler) V(93, I2C3_ER_IRQHandler) V(94, DMAMUX_OVR_IRQHandler) \
    V(97, DMA2_Channel6_IRQHandler) V(100, CORDIC_IRQHandler) V(101, FMAC_IRQHandler)
#define MORE(V) \
    V(17, DMA1_Channel7_IRQHandler) V(47, ADC3_IRQHandler) V(48, FMC_IRQHandler) V(50, TIM5_IRQHandler) \
    V(53, UART5_IRQHandler) V(61, ADC4_IRQHandler) V(62, ADC5_IRQHandler) V(66, COMP7_IRQHandler) \
    V(67, HRTIM1_Master_IRQHandler) V(68, HRTIM1_TIMA_IRQHandler) V(69, HRTIM1_TIMB_IRQHandler) \
    V(70, HRTIM1_TIMC_IRQHandler) V(71, HRTIM1_TIMD_IRQHandler) V(72, HRTIM1_TIME_IRQHandler) \
    V(73, HRTIM1_FLT_IRQHandler) V(74, HRTIM1_TIMF_IRQHandler) V(77, TIM20_BRK_IRQHandler) \
    V(78, TIM20_UP_IRQHandler) V(79, TIM20_TRG_COM_IRQHandler) V(80, TIM20_CC_IRQHandler) \
    V(82, I2C4_EV_IRQHandler) V(83, I2C4_ER_IRQHandler) V(84, SPI4_IRQHandler) V(86, FDCAN2_IT0_IRQHandler) \
    V(87, FDCAN2_IT1_IRQHandler) V(88, FDCAN3_IT0_IRQHandler) V(89, FDCAN3_IT1_IRQHandler) \
    V(95, QUADSPI_IRQHandler) V(96, DMA1_Channel8_IRQHandler) V(98, DMA2_Channel7_IRQHandler) \
    V(99, DMA2_Channel8_IRQHandler)
/* clang-format on */
enum { INTERRUPT_COUNT = 102 };
#ifndef STM32G474
#undef MORE
#define MORE(V)
#endif
#endif

#ifdef NIHILO_NATIVE
/* Not every system has aliases. */
#define WEAK(n, name)                                                                                                  \
    __attribute__((weak)) void name(void) {                                                                            \
        unexpected();                                                                                                  \
    }
#else
#define WEAK(n, name) void name(void) __attribute__((weak, alias("unexpected")));
#endif
EXCEPTIONS(WEAK)
INTERRUPTS(WEAK)
MORE(WEAK)

#ifdef NIHILO_NATIVE
#define EXCEPTION(n, name) [n] = name,
#define INTERRUPT(n, name) [16 + (n)] = name,
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Winitializer-overrides"
nh_native_handler *const nh_native_handlers[16 + INTERRUPT_COUNT] = {
    [0 ... 16 + INTERRUPT_COUNT - 1] = unexpected, EXCEPTIONS(EXCEPTION) INTERRUPTS(INTERRUPT) MORE(INTERRUPT)};
#pragma clang diagnostic pop
const uint32_t nh_native_handlers_count = 16 + INTERRUPT_COUNT;

/* What the two loops of Reset_Handler() take for a word: each load and store 2 cycles, the comparison 1, the branch 2.
 */
#define FILLING 7
#define ZEROING 5

_Noreturn void nh_native_begin(void) {
#ifndef STM32G031
    io_set(SCB_CPACR, 0xfu << 20);
#endif
    nh_native_pass(FILLING * NIHILO_FILLED_WORDS + ZEROING * NIHILO_ZEROED_WORDS);
    hal_init();
    main();
    for (;;)
        hal_idle();
}
#else
/* From link.ld */
extern uint32_t _sidata[], _sdata[], _edata[], _sbss[], _ebss[], _estack[];

__attribute__((noreturn)) void Reset_Handler(void);

typedef union {
    void (*code)(void);
    void *stack;
} vector;
#define EXCEPTION(n, name) [n] = {.code = name},
#define INTERRUPT(n, name) [16 + (n)] = {.code = name},
__attribute__((section(".vectors"), used)) static const vector vectors[16 + INTERRUPT_COUNT] = {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Winitializer-overrides" /* the first line is for the gaps */
    [2 ... 16 + INTERRUPT_COUNT - 1] = {.code = unexpected},
    [0] = {.stack = _estack},
    [1] = {.code = Reset_Handler},
    EXCEPTIONS(EXCEPTION) INTERRUPTS(INTERRUPT) MORE(INTERRUPT)
#pragma clang diagnostic pop
};

void Reset_Handler(void) {
#ifndef STM32G031
    /* The floating-point unit, before any code that might use it */
    io_set(SCB_CPACR, 0xfu << 20);
    __asm__ volatile("dsb\n isb");
#endif
    const uint32_t *from = _sidata;
    for (uint32_t *to = _sdata; to < _edata;)
        *to++ = *from++;
    for (uint32_t *to = _sbss; to < _ebss;)
        *to++ = 0;
    hal_init();
    main();
    for (;;)
        hal_idle();
}
#endif
