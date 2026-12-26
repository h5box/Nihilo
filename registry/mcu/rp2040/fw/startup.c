/* startup.c - the vectors of the RP2040, and how a program begins that lies in its RAM. The names of the handlers are
 * those of the maker's CMSIS header. cortex.c does the rest. */
#include "cortex.h"
#include "hal.h"

/* DS table 80 */
/* clang-format would find another layout for such a list each time. */
/* clang-format off */
#define INTERRUPTS(V) \
    V(0, TIMER_IRQ_0) V(1, TIMER_IRQ_1) V(2, TIMER_IRQ_2) V(3, TIMER_IRQ_3) \
    V(4, PWM_IRQ_WRAP) V(5, USBCTRL_IRQ) V(6, XIP_IRQ) V(7, PIO0_IRQ_0) \
    V(8, PIO0_IRQ_1) V(9, PIO1_IRQ_0) V(10, PIO1_IRQ_1) V(11, DMA_IRQ_0) \
    V(12, DMA_IRQ_1) V(13, IO_IRQ_BANK0) V(14, IO_IRQ_QSPI) V(15, SIO_IRQ_PROC0) \
    V(16, SIO_IRQ_PROC1) V(17, CLOCKS_IRQ) V(18, SPI0_IRQ) V(19, SPI1_IRQ) \
    V(20, UART0_IRQ) V(21, UART1_IRQ) V(22, ADC_IRQ_FIFO) V(23, I2C0_IRQ) \
    V(24, I2C1_IRQ) V(25, RTC_IRQ)
/* clang-format on */

CORTEX_HANDLERS
#define WEAK(n, name) CORTEX_HANDLER(name##_IRQHandler);
INTERRUPTS(WEAK)

#define VECTOR(n, name) [16 + n] = name##_IRQHandler,
__attribute__((section(".vectors"), used)) static const cortex_vector vectors[16 + 26] = {CORTEX_VECTORS,
                                                                                          INTERRUPTS(VECTOR)};

/* DS 2.8.4.3: the ROM jumps to the lowest address of a program that it has put into the RAM. There this stands, and
 * only rp2040-ram.ld takes it. */
__attribute__((naked, used, section(".ramstart"))) void rp2040_ram_start(void);
void rp2040_ram_start(void) {
    __asm__(".syntax unified\n"
            " ldr r0, =_vectors\n"
            " ldr r1, =0xe000ed08\n" /* VTOR */
            " str r0, [r1]\n"
            " ldr r1, [r0]\n"
            " msr msp, r1\n"
            " ldr r1, [r0, #4]\n"
            " bx r1\n"
            " .align 2\n"
            " .ltorg");
}

void cortex_begin(void) {
    hal_init();
}

void cortex_idle(void) {
    hal_idle();
}
