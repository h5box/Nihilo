/* regs.h - addresses of registers, for tests that play the program: RM0090 table 1 and the maps of
 * registers at the end of its chapters. */
#ifndef REGS_H
#define REGS_H

#include <stdint.h>

uint32_t get(uint32_t addr);
void set(uint32_t addr, uint32_t value);

#define BIT(n) (1u << (n))

#define RCC_ 0x40023800u
#define RCC_CR (RCC_ + 0x00)
#define RCC_PLLCFGR (RCC_ + 0x04)
#define RCC_CFGR (RCC_ + 0x08)
#define RCC_CIR (RCC_ + 0x0c)
#define RCC_AHB1RSTR (RCC_ + 0x10)
#define RCC_APB2RSTR (RCC_ + 0x24)
#define RCC_AHB2RSTR (RCC_ + 0x14)
#define RCC_AHB1ENR (RCC_ + 0x30)
#define RCC_AHB2ENR (RCC_ + 0x34)
#define RCC_APB1ENR (RCC_ + 0x40)
#define RCC_APB2ENR (RCC_ + 0x44)
#define RCC_BDCR (RCC_ + 0x70)
#define RCC_CSR (RCC_ + 0x74)
#define FLASH_ACR 0x40023c00u
#define PWR_CR 0x40007000u
#define PWR_CSR 0x40007004u

#define GPIO_(port) (0x40020000u + 0x400u * (uint32_t)(port))
enum { A, B, C, D, E, F, G, H };
#define MODER(port) (GPIO_(port) + 0x00)
#define OTYPER(port) (GPIO_(port) + 0x04)
#define PUPDR(port) (GPIO_(port) + 0x0c)
#define IDR(port) (GPIO_(port) + 0x10)
#define ODR(port) (GPIO_(port) + 0x14)
#define BSRR(port) (GPIO_(port) + 0x18)
#define LCKR(port) (GPIO_(port) + 0x1c)
#define AFR(port, pin) (GPIO_(port) + 0x20 + 4 * ((pin) / 8))

#define SYSCFG_EXTICR(line) (0x40013808u + 4 * ((line) / 4))
#define EXTI_IMR 0x40013c00u
#define EXTI_EMR 0x40013c04u
#define EXTI_RTSR 0x40013c08u
#define EXTI_FTSR 0x40013c0cu
#define EXTI_SWIER 0x40013c10u
#define EXTI_PR 0x40013c14u

#define TIM1 0x40010000u
#define TIM2 0x40000000u
#define TIM3 0x40000400u
#define TIM4 0x40000800u
#define TIM5 0x40000c00u
#define TIM6 0x40001000u
#define TIM7 0x40001400u
#define TIM8 0x40010400u
#define TIM9 0x40014000u
#define TIM10 0x40014400u
#define TIM11 0x40014800u
#define TIM12 0x40001800u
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
#define CCR(tim, channel) ((tim) + 0x30 + 4 * (uint32_t)(channel))
#define BDTR(tim) ((tim) + 0x44)
#define DCR(tim) ((tim) + 0x48)
#define OR(tim) ((tim) + 0x50)

#define DMA1 0x40026000u
#define DMA2 0x40026400u
#define DMA_ISR(dma, stream) ((dma) + 4 * ((stream) / 4))
#define DMA_IFCR(dma, stream) ((dma) + 8 + 4 * ((stream) / 4))
#define DMA_CR(dma, stream) ((dma) + 0x10 + 0x18 * (stream))
#define DMA_NDTR(dma, stream) ((dma) + 0x14 + 0x18 * (stream))
#define DMA_PAR(dma, stream) ((dma) + 0x18 + 0x18 * (stream))
#define DMA_MAR(dma, stream, which) ((dma) + 0x1c + 0x18 * (stream) + 4 * (which))
#define DMA_FCR(dma, stream) ((dma) + 0x24 + 0x18 * (stream))

#define ADC(n) (0x40012000u + 0x100 * ((n) - 1))
#define ADC_SR(n) (ADC(n) + 0x00)
#define ADC_CR1(n) (ADC(n) + 0x04)
#define ADC_CR2(n) (ADC(n) + 0x08)
#define ADC_SMPR1(n) (ADC(n) + 0x0c)
#define ADC_SMPR2(n) (ADC(n) + 0x10)
#define ADC_JOFR(n, k) (ADC(n) + 0x10 + 4 * (k))
#define ADC_HTR(n) (ADC(n) + 0x24)
#define ADC_LTR(n) (ADC(n) + 0x28)
#define ADC_SQR1(n) (ADC(n) + 0x2c)
#define ADC_SQR2(n) (ADC(n) + 0x30)
#define ADC_SQR3(n) (ADC(n) + 0x34)
#define ADC_JSQR(n) (ADC(n) + 0x38)
#define ADC_JDR(n, k) (ADC(n) + 0x38 + 4 * (k))
#define ADC_DR(n) (ADC(n) + 0x4c)
#define ADC_CSR 0x40012300u
#define ADC_CCR 0x40012304u

/* Mode of one pin, and its alternate function */
static inline void pin_mode(int port, int pin, uint32_t mode) {
    set(MODER(port), (get(MODER(port)) & ~(3u << 2 * pin)) | mode << 2 * pin);
}
static inline void pin_function(int port, int pin, uint32_t number) {
    set(AFR(port, pin), (get(AFR(port, pin)) & ~(15u << 4 * (pin % 8))) | number << 4 * (pin % 8));
    pin_mode(port, pin, 2);
}

#endif
