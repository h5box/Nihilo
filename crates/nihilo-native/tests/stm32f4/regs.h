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
#define RCC_AHB1ENR (RCC_ + 0x30)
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

/* Mode of one pin, and its alternate function */
static inline void pin_mode(int port, int pin, uint32_t mode) {
    set(MODER(port), (get(MODER(port)) & ~(3u << 2 * pin)) | mode << 2 * pin);
}
static inline void pin_function(int port, int pin, uint32_t number) {
    set(AFR(port, pin), (get(AFR(port, pin)) & ~(15u << 4 * (pin % 8))) | number << 4 * (pin % 8));
    pin_mode(port, pin, 2);
}

#endif
