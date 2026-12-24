/* regs.h - addresses of registers, for tests that play the program: the address map and the lists of
 * registers of the datasheet, chapters 2 to 12. */
#ifndef REGS_H
#define REGS_H

#define BIT(n) (1u << (n))

#define SYSINFO_CHIP_ID 0x40000000u
#define CLOCKS_ 0x40010000u
#define CLK_GPOUT0_CTRL (CLOCKS_ + 0x00)
#define CLK_GPOUT0_DIV (CLOCKS_ + 0x04)
#define CLK_REF_CTRL (CLOCKS_ + 0x30)
#define CLK_REF_DIV (CLOCKS_ + 0x34)
#define CLK_REF_SELECTED (CLOCKS_ + 0x38)
#define CLK_SYS_CTRL (CLOCKS_ + 0x3c)
#define CLK_SYS_DIV (CLOCKS_ + 0x40)
#define CLK_SYS_SELECTED (CLOCKS_ + 0x44)
#define CLK_PERI_CTRL (CLOCKS_ + 0x48)
#define CLK_PERI_DIV (CLOCKS_ + 0x4c)
#define CLK_USB_CTRL (CLOCKS_ + 0x60)
#define CLK_USB_DIV (CLOCKS_ + 0x64)
#define CLK_ADC_CTRL (CLOCKS_ + 0x6c)
#define CLK_ADC_DIV (CLOCKS_ + 0x70)
#define FC0_REF_KHZ (CLOCKS_ + 0x8c)
#define FC0_INTERVAL (CLOCKS_ + 0x9c)
#define FC0_SRC (CLOCKS_ + 0xa0)
#define FC0_STATUS (CLOCKS_ + 0xa4)
#define FC0_RESULT (CLOCKS_ + 0xa8)
#define PSM_WDSEL 0x40018008u
#define RESETS_RESET 0x40020000u
#define RESETS_WDSEL 0x40020004u
#define RESETS_RESET_DONE 0x40020008u
#define IO_BANK0_ 0x40028000u
#define IO_STATUS(n) (IO_BANK0_ + 8 * (n))
#define IO_CTRL(n) (IO_BANK0_ + 4 + 8 * (n))
#define IO_INTR0 (IO_BANK0_ + 0x230)
#define IO_PROC0_INTE0 (IO_BANK0_ + 0x248)
#define IO_PROC0_INTS0 (IO_BANK0_ + 0x278)
#define PADS_GPIO(n) (0x40038004u + 4 * (n))
#define XOSC_CTRL 0x40048000u
#define XOSC_STATUS 0x40048004u
#define PLL_SYS_ 0x40050000u
#define PLL_USB_ 0x40058000u
#define UART0_ 0x40070000u
#define UART1_ 0x40078000u
#define ADC_CS 0x400a0000u
#define ADC_RESULT 0x400a0004u
#define ADC_FCS 0x400a0008u
#define ADC_FIFO 0x400a000cu
#define ADC_DIV 0x400a0010u
#define ADC_INTE 0x400a0018u
#define PWM_CSR(n) (0x400a8000u + 0x14 * (n))
#define PWM_DIV(n) (0x400a8004u + 0x14 * (n))
#define PWM_CTR(n) (0x400a8008u + 0x14 * (n))
#define PWM_CC(n) (0x400a800cu + 0x14 * (n))
#define PWM_TOP(n) (0x400a8010u + 0x14 * (n))
#define PWM_EN 0x400a80f0u
#define PWM_INTR 0x400a80f4u
#define PWM_IRQ0_INTE 0x400a80f8u
#define TIMER0_ 0x400b0000u
#define TIMER1_ 0x400b8000u
#define TIMEHW 0x00
#define TIMELW 0x04
#define TIMEHR 0x08
#define TIMELR 0x0c
#define ALARM0 0x10
#define ARMED 0x20
#define TIMERAWH 0x24
#define TIMERAWL 0x28
#define PAUSE 0x30
#define SOURCE 0x38
#define INTR 0x3c
#define INTE 0x40
#define INTS 0x48
#define WATCHDOG_CTRL 0x400d8000u
#define WATCHDOG_LOAD 0x400d8004u
#define WATCHDOG_REASON 0x400d8008u
#define WATCHDOG_SCRATCH(n) (0x400d800cu + 4 * (n))
#define ROSC_CTRL 0x400e8000u
#define POWMAN_CHIP_RESET 0x4010002cu
#define TICKS_CTRL(n) (0x40108000u + 12 * (n))
#define TICKS_CYCLES(n) (0x40108004u + 12 * (n))
#define SIO_CPUID 0xd0000000u
#define SIO_GPIO_IN 0xd0000004u
#define SIO_GPIO_OUT 0xd0000010u
#define SIO_GPIO_OUT_SET 0xd0000018u
#define SIO_GPIO_OUT_CLR 0xd0000020u
#define SIO_GPIO_OUT_XOR 0xd0000028u
#define SIO_GPIO_OE_SET 0xd0000038u
#define SIO_GPIO_OE_CLR 0xd0000040u

#endif
