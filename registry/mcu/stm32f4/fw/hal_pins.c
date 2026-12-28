/* hal_pins.c - the pins of hal.h for the STM32F4 (RM chapter 8). RM is RM0090 Rev 23. */
#include <stm32.h>

void pins_on(void) {
    clocks_on(RCC_AHB1ENR, PORT_CLOCKS);
}

/* Two bits of a register belong to each pin. Interrupts change other pins of the port. */
static void two_bits(uint32_t address, hal_pin pin, uint32_t value) {
    uint32_t shift = 2 * (pin & 15u);
    io_change(address, 3u << shift, value << shift);
}

enum { MODE_INPUT, MODE_OUTPUT, MODE_FUNCTION, MODE_ANALOG };

static void pin_set(hal_pin pin, uint32_t mode, bool open_drain, uint32_t pull, uint32_t slew) {
    two_bits(GPIO_OSPEEDR(pin), pin, slew);
    two_bits(GPIO_PUPDR(pin), pin, pull);
    io_change(GPIO_OTYPER(pin), MASK_OF(pin), open_drain ? MASK_OF(pin) : 0);
    two_bits(GPIO_MODER(pin), pin, mode);
}

void hal_pin_mode(hal_pin pin, hal_mode mode) {
    uint32_t pull = mode == HAL_IN_PULLUP ? PULL_UP : mode == HAL_IN_PULLDOWN ? PULL_DOWN : NO_PULL;
    uint32_t as = mode == HAL_ANALOG                              ? MODE_ANALOG
                  : mode == HAL_OUT || mode == HAL_OUT_OPEN_DRAIN ? MODE_OUTPUT
                                                                  : MODE_INPUT;
    uint32_t old = io_irq_off();
    pin_set(pin, as, mode == HAL_OUT_OPEN_DRAIN, pull, 0);
    io_irq_restore(old);
}

void hal_pin_write(hal_pin pin, bool high) {
    io_put(GPIO_BSRR(pin), high ? MASK_OF(pin) : MASK_OF(pin) << 16);
}

bool hal_pin_read(hal_pin pin) {
    return io_get(GPIO_IDR(pin)) & MASK_OF(pin);
}

void pin_signal(hal_signal to, int output, int pull) {
    if (to.pin == HAL_NO_PIN)
        return;
    uint32_t shift = 4 * (to.pin & 7u), old = io_irq_off();
    io_change(GPIO_AFR(to.pin), 15u << shift, (uint32_t)to.function << shift);
    pin_set(to.pin, MODE_FUNCTION, output == OPEN_DRAIN, (uint32_t)pull, SIGNAL_DRIVE);
    io_irq_restore(old);
}
