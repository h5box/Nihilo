/* regs.h - addresses of registers, for tests that play the program: RM0440 table 3 and the maps of
 * registers at the end of its chapters. */
#ifndef REGS_H
#define REGS_H

#include <stdint.h>

uint32_t get(uint32_t addr);
void set(uint32_t addr, uint32_t value);

#define BIT(n) (1u << (n))

/* What rig_fast() sets, in MHz, and numbers in which the families differ */
#ifdef STM32G031
enum { MHZ = 64, AF_SPI1 = 0, AF_I2C1 = 6, IRQ_I2C1_EV = 23, IRQ_I2C1_ER = 23, IRQ_SPI1 = 25 };
enum { DMA_SPI1_RX = 16, DMA_USART1_RX = 50, DMA_CLOCKS = 1 };
#else
enum { MHZ = 170, AF_SPI1 = 5, AF_I2C1 = 4, IRQ_I2C1_EV = 31, IRQ_I2C1_ER = 32, IRQ_SPI1 = 35 };
enum { DMA_SPI1_RX = 10, DMA_USART1_RX = 24, DMA_CLOCKS = 7 };
#endif

#define RCC_ 0x40021000u
#define RCC_CR (RCC_ + 0x00)
#define RCC_CFGR (RCC_ + 0x08)
#define RCC_PLLCFGR (RCC_ + 0x0c)
#ifdef STM32G031 /* RM0444 5.4; there is one bus behind both registers of the APB. */
#define RCC_IOPENR (RCC_ + 0x34)
#define RCC_AHB1ENR (RCC_ + 0x38)
#define RCC_APB1ENR (RCC_ + 0x3c)
#define RCC_APB2ENR (RCC_ + 0x40)
#define RCC_CCIPR (RCC_ + 0x54)
#define RCC_CSR (RCC_ + 0x60)
#else
#define RCC_AHB1RSTR (RCC_ + 0x28)
#define RCC_AHB2RSTR (RCC_ + 0x2c)
#define RCC_AHB1ENR (RCC_ + 0x48)
#define RCC_AHB2ENR (RCC_ + 0x4c)
#define RCC_APB1ENR (RCC_ + 0x58)
#define RCC_CIFR (RCC_ + 0x1c)
#define RCC_CICR (RCC_ + 0x20)
#define RCC_APB2ENR (RCC_ + 0x60)
#define RCC_CCIPR (RCC_ + 0x88)
#define RCC_CSR (RCC_ + 0x94)
#endif
#define FLASH_ACR 0x40022000u
#define PWR_CR1 0x40007000u
#define PWR_SR2 0x40007014u
#define PWR_CR5 0x40007080u

#ifdef STM32G031
#define GPIO_(port) (0x50000000u + 0x400u * (uint32_t)(port))
#else
#define GPIO_(port) (0x48000000u + 0x400u * (uint32_t)(port))
#endif
enum { A, B, C, D, E, F, G };
#define MODER(port) (GPIO_(port) + 0x00)
#define OTYPER(port) (GPIO_(port) + 0x04)
#define PUPDR(port) (GPIO_(port) + 0x0c)
#define IDR(port) (GPIO_(port) + 0x10)
#define ODR(port) (GPIO_(port) + 0x14)
#define BSRR(port) (GPIO_(port) + 0x18)
#define LCKR(port) (GPIO_(port) + 0x1c)
#define AFR(port, pin) (GPIO_(port) + 0x20 + 4 * ((pin) / 8))
#define BRR(port) (GPIO_(port) + 0x28)

#define SYSCFG_EXTICR(line) (0x40010008u + 4 * ((line) / 4))
#define EXTI_IMR1 0x40010400u
#define EXTI_EMR1 0x40010404u
#define EXTI_RTSR1 0x40010408u
#define EXTI_FTSR1 0x4001040cu
#define EXTI_SWIER1 0x40010410u
#define EXTI_PR1 0x40010414u

#define TIM1 0x40012c00u
#define TIM2 0x40000000u
#define TIM3 0x40000400u
#define TIM4 0x40000800u
#define TIM6 0x40001000u
#define TIM8 0x40013400u
#define TIM14 0x40002000u
#define TIM15 0x40014000u
#define TIM16 0x40014400u
#define TIM17 0x40014800u
#define CR1(tim) ((tim) + 0x00)
#define CR2(tim) ((tim) + 0x04)
#define SMCR(tim) ((tim) + 0x08)
#define DIER(tim) ((tim) + 0x0c)
#define SR(tim) ((tim) + 0x10)
#define EGR(tim) ((tim) + 0x14)
#define CCMR(tim, channel) ((tim) + 0x18 + 4 * (((channel) - 1) / 2))
#define CCER(tim) ((tim) + 0x20)
#define CNT(tim) ((tim) + 0x24)
#define PSC(tim) ((tim) + 0x28)
#define ARR(tim) ((tim) + 0x2c)
#define RCR(tim) ((tim) + 0x30)
#define CCR(tim, channel) ((tim) + 0x30 + 4 * (channel))
#define BDTR(tim) ((tim) + 0x44)
#define CCR5(tim) ((tim) + 0x48)
#define CCMR3(tim) ((tim) + 0x50)
#define AF1(tim) ((tim) + 0x60)

#define DMA1 0x40020000u
#define DMA2 0x40020400u
#define DMA_ISR(dma) ((dma) + 0x00)
#define DMA_IFCR(dma) ((dma) + 0x04)
#define CCR_(dma, channel) ((dma) + 0x14 * (channel) - 0x0c) /* channels from 1 */
#define CNDTR(dma, channel) ((dma) + 0x14 * (channel) - 0x08)
#define CPAR(dma, channel) ((dma) + 0x14 * (channel) - 0x04)
#define CMAR(dma, channel) ((dma) + 0x14 * (channel))
#define DMAMUX(channel) (0x40020800u + 4 * (channel)) /* from 0 */
/* Which of them belongs to the first channel of DMA2, RM 13.3.2; and where the CCM SRAM ends that of the
 * system, RM 2.4. */
#ifdef STM32G031 /* has only one: the tests that use the last one take the first. */
enum { DMA2_MUX = 0 };
#undef DMA2
#define DMA2 DMA1
#elif defined BIG
enum { DMA2_MUX = 8 };
#define CCM_AGAIN 0x20018000u
#define RAM_END 0x20020000u
#else
enum { DMA2_MUX = 6 };
#define CCM_AGAIN 0x20005800u
#define RAM_END 0x20008000u
#endif

#define ADC1 0x50000000u
#define ADC2 0x50000100u
#define ADC_ISR(adc) ((adc) + 0x00)
#define ADC_IER(adc) ((adc) + 0x04)
#define ADC_CR(adc) ((adc) + 0x08)
#define ADC_CFGR(adc) ((adc) + 0x0c)
#define ADC_CFGR2(adc) ((adc) + 0x10)
#define ADC_SMPR(adc, channel) ((adc) + 0x14 + 4 * ((channel) / 10))
#define ADC_TR(adc, watchdog) ((adc) + 0x1c + 4 * (watchdog))
#define ADC_SQR(adc, n) ((adc) + 0x2c + 4 * (n))
#define ADC_DR(adc) ((adc) + 0x40)
#define ADC_JSQR(adc) ((adc) + 0x4c)
#define ADC_OFR(adc, y) ((adc) + 0x5c + 4 * (y))
#define ADC_JDR(adc, y) ((adc) + 0x7c + 4 * (y))
#define ADC_AWD2CR(adc) ((adc) + 0xa0)
#define ADC_DIFSEL(adc) ((adc) + 0xb0)
#define ADC_CALFACT(adc) ((adc) + 0xb4)
#define ADC_GCOMP(adc) ((adc) + 0xc0)
#define ADC12_CSR 0x50000300u
#define ADC12_CCR 0x50000308u
#define ADC12_CDR 0x5000030cu
#define OPAMP(i) (0x40010300u + 4 * ((i) - 1))

/* Mode of one pin, and its alternate function */
static inline void pin_mode(int port, int pin, uint32_t mode) {
    set(MODER(port), (get(MODER(port)) & ~(3u << 2 * pin)) | mode << 2 * pin);
}
static inline void pin_function(int port, int pin, uint32_t number) {
    set(AFR(port, pin), (get(AFR(port, pin)) & ~(15u << 4 * (pin % 8))) | number << 4 * (pin % 8));
    pin_mode(port, pin, 2);
}

#endif
