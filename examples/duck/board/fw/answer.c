#include "answer.h"

#include "board.h"
#include "hal.h"

/* Registers of the STM32G4 (RM0440): the pins PB0 (clock) and PB1 (select) raise interrupts of their own. */
#define REG(at) (*(volatile uint32_t *)(at))
#define RCC_APB2ENR REG(0x40021060u)
#define SYSCFG_EXTICR1 REG(0x40010008u)
#define EXTI_IMR1 REG(0x40010400u)
#define EXTI_RTSR1 REG(0x40010408u)
#define EXTI_FTSR1 REG(0x4001040Cu)
#define EXTI_PR1 REG(0x40010414u)
#define NVIC_ISER0 REG(0xE000E100u)
#define NVIC_IPR(n) (*(volatile uint8_t *)(0xE000E400u + (n)))
enum { CLOCK = 0, SELECT = 1, IRQ_CLOCK = 6, IRQ_SELECT = 7 };

static uint8_t frames[2][ANSWER_BYTES];
static volatile uint8_t fresh;
static const uint8_t *out = frames[0];
static uint16_t bit;

static void put(void) {
    hal_pin_write(BOARD_ATT_OUT, bit < 8 * ANSWER_BYTES && out[bit / 8] & 0x80 >> bit % 8);
}

void EXTI1_IRQHandler(void) {
    EXTI_PR1 = 1u << SELECT;
    out = frames[fresh];
    bit = 0;
    put();
}
void EXTI0_IRQHandler(void) {
    EXTI_PR1 = 1u << CLOCK;
    bit++;
    put();
}

void answer_start(void) {
    hal_pin_write(BOARD_ATT_OUT, false);
    hal_pin_mode(BOARD_ATT_OUT, HAL_OUT);
    hal_pin_mode(BOARD_ATT_CLK, HAL_IN_PULLDOWN);
    hal_pin_mode(BOARD_ATT_CS, HAL_IN_PULLUP);
    RCC_APB2ENR |= 1u;
    (void)RCC_APB2ENR;
    SYSCFG_EXTICR1 = (SYSCFG_EXTICR1 & ~0xFFu) | 0x11u; /* both of port B */
    EXTI_FTSR1 |= 1u << CLOCK | 1u << SELECT;
    EXTI_PR1 = 1u << CLOCK | 1u << SELECT;
    EXTI_IMR1 |= 1u << CLOCK | 1u << SELECT;
    /* Before everything else: half a period of the clock is 4 us. */
    NVIC_IPR(IRQ_CLOCK) = 0;
    NVIC_IPR(IRQ_SELECT) = 0;
    NVIC_ISER0 = 1u << IRQ_CLOCK | 1u << IRQ_SELECT;
}

void answer_give(const uint8_t frame[ANSWER_BYTES]) {
    uint8_t to = fresh ^ 1;
    for (int i = 0; i < ANSWER_BYTES; i++)
        frames[to][i] = frame[i];
    fresh = to;
}
