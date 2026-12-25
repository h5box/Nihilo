/* startup.c - the vectors of the RP2350, and what its ROM looks for. The names of the handlers are those of the
 * maker's CMSIS header. cortex.c does the rest. */
#include "cortex.h"
#include "hal.h"

/* DS table 95 */
/* clang-format would find another layout for such a list each time. */
/* clang-format off */
#define INTERRUPTS(V)                                                                                                  \
    V(0, TIMER0_IRQ_0)                                                                                                 \
    V(1, TIMER0_IRQ_1)                                                                                                 \
    V(2, TIMER0_IRQ_2)                                                                                                 \
    V(3, TIMER0_IRQ_3) V(4, TIMER1_IRQ_0) V(5, TIMER1_IRQ_1) V(6, TIMER1_IRQ_2) V(7, TIMER1_IRQ_3)                     \
        V(8, PWM_IRQ_WRAP_0) V(9, PWM_IRQ_WRAP_1) V(10, DMA_IRQ_0) V(11, DMA_IRQ_1) V(12, DMA_IRQ_2) V(13, DMA_IRQ_3)  \
            V(14, USBCTRL_IRQ) V(15, PIO0_IRQ_0) V(16, PIO0_IRQ_1) V(17, PIO1_IRQ_0) V(18, PIO1_IRQ_1)                 \
                V(19, PIO2_IRQ_0) V(20, PIO2_IRQ_1) V(21, IO_IRQ_BANK0) V(22, IO_IRQ_BANK0_NS) V(23, IO_IRQ_QSPI)      \
                    V(24, IO_IRQ_QSPI_NS) V(25, SIO_IRQ_FIFO) V(26, SIO_IRQ_BELL) V(27, SIO_IRQ_FIFO_NS)               \
                        V(28, SIO_IRQ_BELL_NS) V(29, SIO_IRQ_MTIMECMP) V(30, CLOCKS_IRQ) V(31, SPI0_IRQ)               \
                            V(32, SPI1_IRQ) V(33, UART0_IRQ) V(34, UART1_IRQ) V(35, ADC_IRQ_FIFO) V(36, I2C0_IRQ)      \
                                V(37, I2C1_IRQ) V(38, OTP_IRQ) V(39, TRNG_IRQ) V(40, PROC0_IRQ_CTI)                    \
                                    V(41, PROC1_IRQ_CTI) V(42, PLL_SYS_IRQ) V(43, PLL_USB_IRQ) V(44, POWMAN_IRQ_POW)   \
                                        V(45, POWMAN_IRQ_TIMER) V(46, SPAREIRQ_IRQ_0) V(47, SPAREIRQ_IRQ_1)            \
                                            V(48, SPAREIRQ_IRQ_2) V(49, SPAREIRQ_IRQ_3) V(50, SPAREIRQ_IRQ_4)          \
                                                V(51, SPAREIRQ_IRQ_5)
/* clang-format on */

CORTEX_HANDLERS
#define WEAK(n, name) CORTEX_HANDLER(name##_IRQHandler);
INTERRUPTS(WEAK)

/* DS 5.9.5.1: behind the vectors stands the shortest block that makes the ROM start this program. */
#define VECTOR(n, name) [16 + n] = name##_IRQHandler,
__attribute__((section(".vectors"), used)) static const struct {
    cortex_vector vectors[16 + 52];
    uint32_t image[5];
} start = {
    .vectors = {CORTEX_VECTORS, INTERRUPTS(VECTOR)},
    .image = {0xffffded3, 0x10210142, 0x000001ff, 0, 0xab123579},
};

void cortex_begin(void) {
    hal_init();
}

void cortex_idle(void) {
    hal_idle();
}
