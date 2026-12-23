/* waiting.c - firmware that waits in loops for whatever the chip has to offer, while
 * interrupts change under its hands what it looks at. Above all they stop the system
 * timer, set it, let it start over at a compare value and count another clock. It says on
 * PD0 that it has begun, low, and that it has ended, high. polls.c runs it. */
#include <stdbool.h>
#include <stdint.h>

#include "hal.h"
#include "regs.h"

#define REG(address) (*(volatile uint32_t *)(address))
#define HALF(address) (*(volatile uint16_t *)(address))
#define BYTE(address) (*(volatile uint8_t *)(address))

enum { STE = 1, STIE = 2, STCLK = 4, STRE = 8 };
enum { CEN = 1, UIF = 1, IDLE = 16, RXNE = 32, TC = 64, TXE = 128, EOC = 2 };
enum { PORT_C_MODES = 0x44444ff4 }; /* PC1, PC2 for I2C */
enum { DMA_EN = 1, MINC = 128, PINC = 64, WORDS = 2 << 10 | 2 << 8, MEM2MEM = 1 << 14 };

/* What startup.c asks for: this program does without the HAL. */
void hal_init(void) {}
void hal_idle(void) {}

uint32_t sum; /* of all that is seen */
static volatile uint32_t ticks, words[8];
static uint32_t seed, copy[8];

static uint32_t random(void) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    return seed ^= seed << 5;
}

static void add(uint32_t value) {
    sum = (sum << 5 | sum >> 27) ^ value;
}

/* ---------------------------------------------------- what the interrupts do */

static void change_timer(uint32_t kind, uint32_t some) {
    switch (kind) {
    case 0:
        REG(STK_CNTL) = some & 1 ? 0 - some % 4000 : some;
        break;
    case 1:
        REG(STK_CTLR) = 0;
        break;
    case 2:
        REG(STK_CTLR) = STE;
        break;
    case 3:
        REG(STK_CMPLR) = 20 + some % 3000;
        REG(STK_CTLR) = STE | STCLK | STRE;
        break;
    case 4:
        REG(STK_CMPLR) = REG(STK_CNTL) + some % 5000;
        REG(STK_CTLR) = STE | STIE | STCLK;
        break;
    case 5:
        REG(STK_SR) = 0;
        break;
    default:
        REG(STK_CTLR) = STE | STCLK;
    }
}

static void change(uint32_t kind, uint32_t some) {
    switch (kind) {
    case 0: /* 24, 12, 8 or 6 MHz */
        REG(RCC_CFGR0) = some % 4 << 4;
        break;
    case 1:
        REG(FLASH_ACTLR) = some & 1;
        break;
    case 2:
        HALF(TIM1 + CNT) = (uint16_t)(some % 1000);
        break;
    case 3:
        HALF(TIM1 + CTLR1) ^= CEN;
        break;
    case 4:
        HALF(TIM1 + PSC) = (uint16_t)(some % 50);
        break;
    case 5:
        words[some % 8] = some / 8;
        break;
    case 6:
        REG(PORT_D + BSHR) = some & 1 ? BIT(3) : BIT(16 + 3);
        break;
    case 7:
        HALF(USART_DATAR) = (uint16_t)(some & 0xff);
        break;
    case 20: /* port C without its clock, or held in reset */
        REG(RCC_APB2PCENR) = some & 1 ? ON_APB2 : ON_APB2 & ~ON_PORT_C;
        break;
    case 21:
        REG(RCC_APB2PRSTR) = some & 1 ? ON_PORT_C : 0;
        break;
    default:
        change_timer(kind & 7, some);
    }
}

__attribute__((interrupt)) void TIM2_IRQHandler(void) {
    ticks++;
    uint32_t some = random(), next = 1000 + random() % 8000;
    change(some % 22, some / 22);
    /* Last of all, so that the program gets on. */
    HALF(TIM2 + ATRLR) = (uint16_t)next;
    HALF(TIM2 + CNT) = 0;
    HALF(TIM2 + INTFR) = 0;
    add(REG(PFIC_GISR));
}

__attribute__((interrupt)) void SysTick_Handler(void) {
    uint32_t some = random();
    add(REG(STK_CNTL));
    REG(STK_SR) = 0;
    change_timer(some % 8, some / 8);
}

__attribute__((interrupt)) void EXTI7_0_IRQHandler(void) {
    REG(EXTI_INTFR) = 0xff;
    add(REG(STK_CNTL));
    change_timer(random() % 8, random());
}

/* ------------------------------------------------------------ how it waits */

static void turns(uint32_t cycles) {
    uint32_t start = REG(STK_CNTL);
    while (REG(STK_CNTL) - start < cycles)
        ;
}

static void until(uint32_t end) {
    while ((int32_t)(REG(STK_CNTL) - end) < 0)
        ;
}

/* False when it takes too long. */
static bool flagged(uint32_t address, uint32_t mask, uint32_t cycles) {
    uint32_t start = REG(STK_CNTL);
    while (!(REG(address) & mask))
        if (REG(STK_CNTL) - start > cycles)
            return false;
    return true;
}

/* Gives the rounds that are left. */
#define WAIT(condition, most)                                                                                          \
    ({                                                                                                                 \
        uint32_t n_ = most;                                                                                            \
        while (!(condition) && --n_)                                                                                   \
            ;                                                                                                          \
        n_;                                                                                                            \
    })

static void idle(uint32_t rounds) {
    while (rounds--)
        __asm__ volatile("nop");
}

static void wait_for_time(void) {
    turns(random() % 2000);
    until(REG(STK_CNTL) + random() % 2000);
    add(WAIT(REG(STK_SR) & 1, 1 + random() % 300));
    add(flagged(STK_SR, 1, random() % 1000));
    uint32_t before = REG(STK_CMPLR);
    add(WAIT(REG(STK_CMPLR) != before, 1 + random() % 1000));
    add(WAIT(!(REG(STK_CTLR) & STCLK), 1 + random() % 1000));
    uint32_t now = ticks;
    while (ticks == now)
        ;
    add(REG(PFIC_GISR)); /* the handler has looked at it last of all */
}

static void wait_for_units(void) {
    uint32_t wanted = random() % 1000;
    add(WAIT(HALF(TIM1 + CNT) >= wanted, 1 + random() % 300));
    HALF(TIM1 + INTFR) = 0;
    add(WAIT(HALF(TIM1 + INTFR) & UIF, 1 + random() % 300));
    add(flagged(TIM1 + INTFR, BIT(1) | BIT(2), random() % 2000));
    add(WAIT(REG(USART_STATR) & TXE, 1000));
    HALF(USART_DATAR) = (uint16_t)(random() & 0xff);
    add(WAIT(HALF(USART_STATR) & TC, 1 + random() % 2000));
    REG(ADC_CTLR2) = 1 | 7 << 17 | 1 << 20 | 1 << 22; /* go */
    add(WAIT(REG(ADC_STATR) & EOC, 1 + random() % 500));
    add(REG(ADC_RDATAR));
    REG(DMA_INTFCR) = 15;
    REG(DMA_CFGR(1)) = 0;
    REG(DMA_PADDR(1)) = (uint32_t)words;
    REG(DMA_MADDR(1)) = (uint32_t)copy;
    REG(DMA_CNTR(1)) = 8;
    REG(DMA_CFGR(1)) = DMA_EN | PINC | MINC | WORDS | MEM2MEM;
    add(WAIT(REG(DMA_INTFR) & 2, 100));
    add(copy[random() % 8]);
}

/* The flag of the timer and its interrupt, which nobody takes, show from the same cycle on. */
static void wait_for_both(void) {
    for (uint32_t n = 0; n < 8; n++) {
        uint32_t phase = random() % 8, most = 50 + random() % 50, flags, pending;
        add(HALF(TIM1 + INTFR));
        HALF(TIM1 + CNT) = (uint16_t)(990 + random() % 8);
        HALF(TIM1 + INTFR) = 0;
        REG(PFIC_IPRR2) = BIT(V_TIM1_UPDATE - 32);
        add(HALF(TIM1 + INTFR));
        idle(phase);
        do {
            flags = HALF(TIM1 + INTFR);
            pending = REG(PFIC_IPR2);
        } while (!(flags & UIF) && --most);
        add(flags);
        add(pending ^ most << 16);
    }
}

/* Whatever comes in at PD6 are characters, breaks and silence for the receiver. Reading the data takes
 * flags away. */
static void wait_for_line(void) {
    uint32_t seen = 0;
    for (uint32_t n = random() % 500; n--;) {
        seen += HALF(USART_STATR) & (IDLE | RXNE) ? 1 : 0;
        seen += HALF(USART_DATAR);
    }
    add(seen);
    add(WAIT(HALF(USART_STATR) & RXNE, 1 + random() % 1000));
    add(WAIT(HALF(USART_STATR) & IDLE, 1 + random() % 1000));
    add(HALF(USART_DATAR));
}

/* The bus belongs to nobody else, and nobody answers. */
static void wait_for_bus(void) {
    HALF(I2C_CTLR1) = 1 | 1 << 8;
    add(flagged(I2C_STAR1, 1, 20000));
    HALF(I2C_DATAR) = (uint16_t)(random() & 0xfe);
    add(WAIT(HALF(I2C_STAR1) & (2 | 1 << 10), 1 + random() % 3000));
    HALF(I2C_STAR1) = 0;
    HALF(I2C_CTLR1) = 1 | 1 << 9;
    add(WAIT(!(HALF(I2C_STAR2) & 2), 1 + random() % 3000));
}

static void wait_for_pads(void) {
    uint32_t before = REG(PORT_C + INDR), mask = random() % 256;
    add(WAIT(REG(PORT_C + INDR) != before, 1 + random() % 1000));
    add(flagged(PORT_C + INDR, mask, random() % 3000));
    before = REG(PORT_D + OUTDR);
    add(WAIT(REG(PORT_D + OUTDR) != before, 1 + random() % 1000));
    add(REG(PORT_C + CFGLR));
    REG(RCC_APB2PCENR) = ON_APB2;
    REG(RCC_APB2PRSTR) = 0;
    REG(PORT_C + CFGLR) = PORT_C_MODES;
}

static void wait_for_others(void) {
    BYTE(RCC_CTLR + 3) = 1; /* the PLL */
    add(WAIT(BYTE(RCC_CTLR + 3) & 2, 1 + random() % 500));
    BYTE(RCC_CTLR + 3) = 0;
    uint32_t word = random() % 8, one = BIT(random() % 28);
    add(WAIT(words[word] & one, 1 + random() % 1000));
    idle(random() % 100);
}

/* It does not wait. Others have their turns between two levels, and whatever a write changes
 * shows at once. */
static void hurry(void) {
    for (uint32_t n = random() % 20; n--;) {
        REG(PORT_D + BSHR) = BIT(3);
        REG(PORT_D + BCR) = BIT(3);
        REG(PORT_D + BSHR) = BIT(3);
        add(REG(STK_CNTL));
    }
    /* Another clock takes another current. */
    REG(RCC_CFGR0) = random() % 4 << 4;
    add(REG(STK_CNTL));
    add(REG(RCC_AHBPCENR));
    REG(RCC_AHBPCENR) = ON_SRAM;
    add(REG(RCC_AHBPCENR));
    REG(RCC_AHBPCENR) = ON_DMA | ON_SRAM;
}

/* -------------------------------------------------------------------- begin */

static void prepare(void) {
    REG(RCC_APB2PCENR) = ON_APB2;
    REG(RCC_APB1PCENR) = ON_TIM2 | ON_I2C;
    REG(RCC_AHBPCENR) = ON_DMA | ON_SRAM;
    seed = (SEED + (REG(PORT_C + INDR) & 0x99)) * 0x9e3779b9u | 1;
    REG(PORT_C + CFGLR) = PORT_C_MODES;
    HALF(TIM1 + ATRLR) = 999;
    HALF(TIM1 + PSC) = 7;
    HALF(TIM1 + CH1CVR) = 300;
    HALF(TIM1 + CH2CVR) = 700;
    HALF(TIM1 + CHCTLR1) = 6 << 4;
    HALF(TIM1 + CCER) = 1;
    HALF(TIM1 + BDTR) = 1 << 15;
    HALF(TIM1 + DMAINTENR) = 1;
    HALF(TIM1 + CTLR1) = CEN;
    HALF(USART_BRR) = 69;
    HALF(USART_CTLR1) = 1 << 13 | 1 << 3 | 1 << 2;
    REG(ADC_CTLR2) = 1;
    REG(ADC_SAMPTR2) = 7 << 21;
    REG(ADC_RSQR3) = 7;
    HALF(I2C_CTLR2) = 8;
    HALF(I2C_CKCFGR) = 40;
    REG(AFIO_EXTICR) = 0x8282; /* lines 0, 3, 4 and 7 from port C */
    REG(EXTI_FTENR) = REG(EXTI_INTENR) = 1 << 3 | 1 << 7;
    REG(STK_CTLR) = STE | STCLK;
    /* Nothing has disturbed the clocks yet. */
    for (uint32_t n = 100; n--;)
        add(REG(STK_CNTL));
    HALF(TIM2 + ATRLR) = 10000;
    HALF(TIM2 + DMAINTENR) = 1;
    HALF(TIM2 + CTLR1) = CEN;
    REG(PFIC_IENR1) = BIT(V_SYSTICK) | BIT(V_EXTI);
    REG(PFIC_IENR2) = BIT(V_TIM2 - 32);
    /* PD0, PD3 outputs, PD2 for TIM1, PD5 and PD6 for USART1, PD4 analog. */
    REG(PORT_D + CFGLR) = 0x44901941;
    __asm__ volatile("csrsi mstatus, 8");
}

int main(void) {
    prepare();
    for (uint32_t turn = 0; turn < TURNS; turn++) {
        wait_for_time();
        wait_for_units();
        wait_for_both();
        wait_for_line();
        wait_for_bus();
        wait_for_pads();
        wait_for_others();
        hurry();
        add(ticks);
    }
    __asm__ volatile("csrci mstatus, 8");
    REG(PORT_D + BSHR) = BIT(0);
    for (;;) {
    }
}
