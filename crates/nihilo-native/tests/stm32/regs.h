/* regs.h - addresses of registers, for tests that play the program: RM0440 table 3 and the maps of
 * registers at the end of its chapters. */
#ifndef REGS_H
#define REGS_H

#define BIT(n) (1u << (n))

#define RCC_ 0x40021000u
#define RCC_CR (RCC_ + 0x00)
#define RCC_CFGR (RCC_ + 0x08)
#define RCC_PLLCFGR (RCC_ + 0x0c)
#define RCC_AHB1RSTR (RCC_ + 0x28)
#define RCC_AHB2RSTR (RCC_ + 0x2c)
#define RCC_AHB1ENR (RCC_ + 0x48)
#define RCC_AHB2ENR (RCC_ + 0x4c)
#define RCC_APB1ENR (RCC_ + 0x58)
#define RCC_APB2ENR (RCC_ + 0x60)
#define RCC_CCIPR (RCC_ + 0x88)
#define RCC_CSR (RCC_ + 0x94)
#define FLASH_ACR 0x40022000u
#define PWR_CR1 0x40007000u
#define PWR_SR2 0x40007014u
#define PWR_CR5 0x40007080u

#define GPIO_(port) (0x48000000u + 0x400u * (uint32_t)(port))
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

#endif
