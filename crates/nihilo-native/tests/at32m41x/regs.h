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
#define CRM_APB1RST (CRM + 0x20)
#define CRM_AHBEN1 (CRM + 0x30)
#define CRM_APB1EN (CRM + 0x40)
#define CRM_APB2EN (CRM + 0x44)
#define CRM_AHBLPEN1 (CRM + 0x50)
#define CRM_APB1LPEN (CRM + 0x60)
#define CRM_APB2LPEN (CRM + 0x64)
#define CRM_BPDC (CRM + 0x70)
#define CRM_CTRLSTS (CRM + 0x74)
#define CRM_PICLKS (CRM + 0x68)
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
#define OMODE(port) (GPIO_(port) + 0x04)
#define MUX(port, bit) (GPIO_(port) + 0x20 + 4 * ((uint32_t)(bit) / 8))

#define SCFG_EXINTC(line) (0x40013808u + 4 * ((line) / 4))
#define EXINT_INTEN 0x40013c00u
#define EXINT_POLCFG1 0x40013c08u
#define EXINT_POLCFG2 0x40013c0cu
#define EXINT_INTSTS 0x40013c14u

#define DMA_STS 0x40026000u
#define DMA_CLR 0x40026004u
#define DMA_CTRL(ch) (0x40026008u + 0x14 * ((uint32_t)(ch) - 1))
#define DMA_DTCNT(ch) (DMA_CTRL(ch) + 0x04)
#define DMA_PADDR(ch) (DMA_CTRL(ch) + 0x08)
#define DMA_MADDR(ch) (DMA_CTRL(ch) + 0x0c)
#define DMA_MUXSEL 0x40026100u
#define DMA_MUXCTRL(ch) (0x40026100u + 4 * (uint32_t)(ch))

#define TMR1 0x40010000u
#define TMR3 0x40000400u
#define TMR4 0x40000800u
#define TMR6 0x40001000u
#define TMR9 0x40014000u
#define TMR10 0x40014400u
#define TMR11 0x40014800u
#define CTRL1(t) ((t) + 0x00)
#define CTRL2(t) ((t) + 0x04)
#define STCTRL(t) ((t) + 0x08)
#define IDEN(t) ((t) + 0x0c)
#define ISTS(t) ((t) + 0x10)
#define SWEVT(t) ((t) + 0x14)
#define CM1(t) ((t) + 0x18)
#define CM2(t) ((t) + 0x1c)
#define CCTRL(t) ((t) + 0x20)
#define CVAL(t) ((t) + 0x24)
#define DIV(t) ((t) + 0x28)
#define PR(t) ((t) + 0x2c)
#define RPR(t) ((t) + 0x30)
#define CDT(t, ch) ((t) + 0x30 + 4 * (uint32_t)(ch))
#define BRK(t) ((t) + 0x44)
#define CM3(t) ((t) + 0x54)
#define C5DT(t) ((t) + 0x58)
#define C6DT(t) ((t) + 0x5c)
#define OPT2(t) ((t) + 0x60)

#define ADC1 0x40012000u
#define ADC2 0x40012100u
#define ADC_STS(a) ((a) + 0x00)
#define ADC_CTRL1(a) ((a) + 0x04)
#define ADC_CTRL2(a) ((a) + 0x08)
#define ADC_SPT1(a) ((a) + 0x0c)
#define ADC_SPT2(a) ((a) + 0x10)
#define ADC_VMHB(a) ((a) + 0x24)
#define ADC_VMLB(a) ((a) + 0x28)
#define ADC_OSQ1(a) ((a) + 0x2c)
#define ADC_OSQ3(a) ((a) + 0x34)
#define ADC_PSQ(a) ((a) + 0x38)
#define ADC_PDT(a, n) ((a) + 0x38 + 4 * (uint32_t)(n))
#define ADC_ODT(a) ((a) + 0x4c)
#define ADC_SPT3(a) ((a) + 0x50)
#define ADC_OVSP(a) ((a) + 0x80)
#define ADC_CSTS 0x40012300u
#define ADC_CCTRL 0x40012304u
#define ADC_ODTX(n, rank) (0x40012310u + 0x40 * ((uint32_t)(n) - 1) + 4 * ((uint32_t)(rank) - 1))

#define CAN1 0x40006400u

#define DEBUG_IDCODE 0xe0042000u
#define DEBUG_SER_ID 0xe0042020u

#endif
