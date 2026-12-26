/* regs.h - addresses of registers, for tests that play the program: tables 1-3 and 4-1 of the reference manual and the
 * maps of registers of its chapters. */
#ifndef REGS_H
#define REGS_H

#include <stdint.h>

uint32_t get(uint32_t addr);
void set(uint32_t addr, uint32_t value);

#define BIT(n) (1u << (n))

#define CRM 0x40023800u
#define CRM_CTRL (CRM + 0x00)
#define CRM_PLLCFG (CRM + 0x04)
#define CRM_CFG (CRM + 0x08)
#define CRM_CLKINT (CRM + 0x0c)
#define CRM_AHBEN1 (CRM + 0x30)
#define CRM_APB1EN (CRM + 0x40)
#define CRM_APB2EN (CRM + 0x44)
#define CRM_AHBLPEN1 (CRM + 0x50)
#define CRM_APB1LPEN (CRM + 0x60)
#define CRM_APB2LPEN (CRM + 0x64)
#define CRM_BPDC (CRM + 0x70)
#define CRM_CTRLSTS (CRM + 0x74)
#define CRM_MISC1 (CRM + 0xa0)
#define CRM_MISC2 (CRM + 0xa4)
#define PWC_CTRL 0x40007000u
#define PWC_LDOOV 0x40007010u

#define FLASH_PSR 0x40023c00u
#define FLASH_UNLOCK 0x40023c04u
#define FLASH_STS 0x40023c0cu
#define FLASH_CTRL 0x40023c10u
#define FLASH_ADDR 0x40023c14u

#define GPIO_(port) (0x40020000u + 0x400u * (uint32_t)(port))
enum { A, B, C, F = 5 };
#define CFGR(port) (GPIO_(port) + 0x00)
#define PULL(port) (GPIO_(port) + 0x0c)
#define IDT(port) (GPIO_(port) + 0x10)
#define ODT(port) (GPIO_(port) + 0x14)
#define SCR(port) (GPIO_(port) + 0x18)
#define CLR(port) (GPIO_(port) + 0x28)
#define TOGR(port) (GPIO_(port) + 0x2c)

#define SCFG_EXINTC(line) (0x40013808u + 4 * ((line) / 4))
#define EXINT_INTEN 0x40013c00u
#define EXINT_POLCFG1 0x40013c08u
#define EXINT_POLCFG2 0x40013c0cu
#define EXINT_INTSTS 0x40013c14u

#define DEBUG_IDCODE 0xe0042000u
#define DEBUG_SER_ID 0xe0042020u

#endif
