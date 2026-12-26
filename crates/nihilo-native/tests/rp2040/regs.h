/* regs.h - addresses of registers, for tests that play the program: the address map and the lists of
 * registers of the datasheet, chapters 2 to 4. */
#ifndef REGS_H
#define REGS_H

#define BIT(n) (1u << (n))

#define SYSINFO_CHIP_ID 0x40000000u
#define CLOCKS_ 0x40008000u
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
#define CLK_USB_CTRL (CLOCKS_ + 0x54)
#define CLK_USB_DIV (CLOCKS_ + 0x58)
#define CLK_ADC_CTRL (CLOCKS_ + 0x60)
#define CLK_ADC_DIV (CLOCKS_ + 0x64)
#define FC0_REF_KHZ (CLOCKS_ + 0x80)
#define FC0_INTERVAL (CLOCKS_ + 0x90)
#define FC0_SRC (CLOCKS_ + 0x94)
#define FC0_STATUS (CLOCKS_ + 0x98)
#define FC0_RESULT (CLOCKS_ + 0x9c)
#define PSM_WDSEL 0x40010008u
#define PSM_BUT_OSCILLATORS (0x1ffff & ~(BIT(0) | BIT(1)))
#define NVIC_PENDING(irq) (0xe000e200u + 4 * ((irq) / 32))
#define RESETS_RESET 0x4000c000u
#define RESETS_WDSEL 0x4000c004u
#define RESETS_RESET_DONE 0x4000c008u
#define IO_BANK0_ 0x40014000u
#define IO_STATUS(n) (IO_BANK0_ + 8 * (n))
#define IO_CTRL(n) (IO_BANK0_ + 4 + 8 * (n))
#define IO_INTR0 (IO_BANK0_ + 0x0f0)
#define IO_PROC0_INTE0 (IO_BANK0_ + 0x100)
#define IO_PROC0_INTS0 (IO_BANK0_ + 0x120)
#define PADS_GPIO(n) (0x4001c004u + 4 * (n))
#define XOSC_CTRL 0x40024000u
#define XOSC_STATUS 0x40024004u
#define PLL_SYS_ 0x40028000u
#define PLL_USB_ 0x4002c000u
#define SPI0_ 0x4003c000u
#define UART0_ 0x40034000u
#define UART1_ 0x40038000u
#define ADC_CS 0x4004c000u
#define ADC_RESULT 0x4004c004u
#define ADC_FCS 0x4004c008u
#define ADC_FIFO 0x4004c00cu
#define ADC_DIV 0x4004c010u
#define ADC_INTE 0x4004c018u
#define PWM_CSR(n) (0x40050000u + 0x14 * (n))
#define PWM_DIV(n) (0x40050004u + 0x14 * (n))
#define PWM_CTR(n) (0x40050008u + 0x14 * (n))
#define PWM_CC(n) (0x4005000cu + 0x14 * (n))
#define PWM_TOP(n) (0x40050010u + 0x14 * (n))
#define PWM_EN 0x400500a0u
#define PWM_INTR 0x400500a4u
#define PWM_IRQ0_INTE 0x400500a8u
#define TIMER0_ 0x40054000u
#define TIMEHW 0x00
#define TIMELW 0x04
#define TIMEHR 0x08
#define TIMELR 0x0c
#define ALARM0 0x10
#define ARMED 0x20
#define TIMERAWH 0x24
#define TIMERAWL 0x28
#define PAUSE 0x30
#define INTR 0x34
#define INTE 0x38
#define INTS 0x40
#define CHIP_RESET 0x40064008u
#define WATCHDOG_TICK 0x4005802cu
#define WATCHDOG_CTRL 0x40058000u
#define WATCHDOG_LOAD 0x40058004u
#define WATCHDOG_REASON 0x40058008u
#define WATCHDOG_SCRATCH(n) (0x4005800cu + 4 * (n))
#define ROSC_CTRL 0x40060000u
#define SIO_CPUID 0xd0000000u
#define SIO_GPIO_IN 0xd0000004u
#define SIO_GPIO_OUT 0xd0000010u
#define SIO_GPIO_OUT_SET 0xd0000014u
#define SIO_GPIO_OUT_CLR 0xd0000018u
#define SIO_GPIO_OUT_XOR 0xd000001cu
#define SIO_GPIO_OE_SET 0xd0000024u
#define SIO_GPIO_OE_CLR 0xd0000028u

/* PIO, DS 3.7 */
#define PIO(n) (0x50200000u + 0x100000 * (n))
enum {
    PIO_CTRL = 0x00,
    PIO_FSTAT = 0x04,
    PIO_FDEBUG = 0x08,
    PIO_FLEVEL = 0x0c,
    PIO_TXF = 0x10,
    PIO_RXF = 0x20,
    PIO_IRQ = 0x30,
    PIO_IRQ_FORCE = 0x34,
    PIO_BYPASS = 0x38,
    PIO_PADOUT = 0x3c,
    PIO_PADOE = 0x40,
    PIO_CFGINFO = 0x44,
    PIO_CODE = 0x48,
    SM_CLKDIV = 0xc8,
    SM_EXECCTRL = 0xcc,
    SM_SHIFTCTRL = 0xd0,
    SM_ADDR = 0xd4,
    SM_INSTR = 0xd8,
    SM_PINCTRL = 0xdc,
    SM_STRIDE = 0x18,
    PIO_INTR = 0x128,
    PIO_INTE0 = 0x12c,
    PIO_INTF0 = 0x130,
    PIO_INTS0 = 0x134,
    PIO_INTE1 = 0x138,
};

#endif
