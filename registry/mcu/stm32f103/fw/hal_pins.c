/* hal_pins.c - the pins of hal.h for the STM32F103 (RM chapter 8). RM is RM0008 Rev 9, DS the datasheet DS5319 Rev 20.
 */
#include <stm32.h>

/* The fields of AFIO_MAPR as the compiler has chosen them, 0 for those that no function asks for */
#ifndef BOARD_REMAP_SPI1
#define BOARD_REMAP_SPI1 0
#endif
#ifndef BOARD_REMAP_I2C1
#define BOARD_REMAP_I2C1 0
#endif
#ifndef BOARD_REMAP_USART1
#define BOARD_REMAP_USART1 0
#endif
#ifndef BOARD_REMAP_USART2
#define BOARD_REMAP_USART2 0
#endif
#ifndef BOARD_REMAP_USART3
#define BOARD_REMAP_USART3 0
#endif
#ifndef BOARD_REMAP_TIM1
#define BOARD_REMAP_TIM1 0
#endif
#ifndef BOARD_REMAP_TIM2
#define BOARD_REMAP_TIM2 0
#endif
#ifndef BOARD_REMAP_TIM3
#define BOARD_REMAP_TIM3 0
#endif
#ifndef BOARD_REMAP_TIM4
#define BOARD_REMAP_TIM4 0
#endif
#define REMAP                                                                                                          \
    (BOARD_REMAP_SPI1 | BOARD_REMAP_I2C1 << 1 | BOARD_REMAP_USART1 << 2 | BOARD_REMAP_USART2 << 3 |                    \
     BOARD_REMAP_USART3 << 4 | BOARD_REMAP_TIM1 << 6 | BOARD_REMAP_TIM2 << 8 | BOARD_REMAP_TIM3 << 10 |                \
     BOARD_REMAP_TIM4 << 12)
#if BOARD_CHIP_HSE_HERTZ
#define PD01_REMAP 0u
#else
#define PD01_REMAP BIT(15) /* PD0 and PD1 are pins like others */
#endif
#define ONLY_SWD (2u << 24) /* SWJ_CFG: so are PA15, PB3 and PB4 */

/* AFIO and all ports of this package. SWJ_CFG cannot be read (RM 8.4.2), so the register is written once. */
void pins_on(void) {
    clocks_on(RCC_APB2ENR, BIT(0) | BIT(2) | BIT(3) | BIT(4) | BIT(5));
    io_put(AFIO_MAPR, ONLY_SWD | PD01_REMAP | REMAP);
}

/* CNF and MODE of a pin, RM tables 17 and 18 */
enum {
    ANALOG = 0x0,
    FLOATS = 0x4,
    PULLED = 0x8, /* which way says its bit of ODR */
    AS_OPEN_DRAIN = 0x4,
    BY_PERIPHERAL = 0x8,
    MHZ_2 = 0x2,
    MHZ_50 = 0x3,
};

/* Interrupts change other pins of the port. */
static void set(hal_pin pin, uint32_t shape) {
    uint32_t shift = 4 * (pin & 7u);
    io_change(GPIO_CR(pin), 15u << shift, shape << shift);
}

/* Over an input without a pull, so that an output does not follow the bit of ODR that is about the pull. */
static void set_input(hal_pin pin, int pull) {
    set(pin, FLOATS);
    if (pull == NO_PULL)
        return;
    hal_pin_write(pin, pull == PULL_UP);
    set(pin, PULLED);
}

/* DS table 5, notes 5 and 7: PC13 to PC15 bear 2 MHz, which is enough for others too; PD0 and PD1 only know 50. */
static uint32_t slew(hal_pin pin) {
    return pin >= HAL_PD0 ? MHZ_50 : MHZ_2;
}

void hal_pin_mode(hal_pin pin, hal_mode mode) {
    uint32_t old = io_irq_off();
    if (mode == HAL_ANALOG)
        set(pin, ANALOG);
    else if (mode == HAL_OUT || mode == HAL_OUT_OPEN_DRAIN)
        set(pin, slew(pin) | (mode == HAL_OUT_OPEN_DRAIN ? AS_OPEN_DRAIN : 0));
    else
        set_input(pin, mode == HAL_IN_PULLUP ? PULL_UP : mode == HAL_IN_PULLDOWN ? PULL_DOWN : NO_PULL);
    io_irq_restore(old);
}

void hal_pin_write(hal_pin pin, bool high) {
    io_put(GPIO_BSRR(pin), high ? MASK_OF(pin) : MASK_OF(pin) << 16);
}

bool hal_pin_read(hal_pin pin) {
    return io_get(GPIO_IDR(pin)) & MASK_OF(pin);
}

/* An output has no pull here: a line that is open now and then needs a resistor on the board. */
void pin_signal(hal_signal to, int output, int pull) {
    if (to.pin == HAL_NO_PIN)
        return;
    uint32_t old = io_irq_off();
    if (output == LISTENS)
        set_input(to.pin, pull);
    else
        set(to.pin, BY_PERIPHERAL | MHZ_50 | (output == OPEN_DRAIN ? AS_OPEN_DRAIN : 0));
    io_irq_restore(old);
}
