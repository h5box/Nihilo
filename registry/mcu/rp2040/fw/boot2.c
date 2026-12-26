/* boot2.c - the first 256 bytes of a program in the flash: the ROM copies them to the end of the RAM, checks the sum
 * in the last four and jumps there (DS 2.8.2.3.1). They set SSI so that the flash is read quickly, and go on to the
 * vectors behind them.
 *
 * The flash, a W25Q16JV, gets a command for each line of the cache, BBh, and answers on two wires with half of clk_sys,
 * 62.5 MHz: 56 clocks for eight bytes. Four wires would need its bit QE, which not all that are sold have set, and
 * reading without commands leaves the flash in a state that a reset of the chip alone does not end. The four clocks
 * for the mode bits are waited out: SD0 and SD1 are pulled to the zeros that the address ends with, and nothing goes
 * on. SD2 and SD3 are the write protection and the hold of a flash without QE, and no transfer drives them: they are
 * pulled up. */
#include <stdint.h>

/* The registers of PADS_QSPI, DS 2.19.6.4, and of SSI, DS 4.10.13. The clock gets 8 mA and quick edges, and the data
 * come in without the hysteresis, which takes time. The sum is a CRC-32 with 04C11DB7h, not reflected, of what
 * precedes; whoever changes that is told the new one by the simulation. */
__attribute__((naked, used, section(".boot2"))) void rp2040_boot2(void);
void rp2040_boot2(void) {
    __asm__(".syntax unified\n"
            "0: ldr r3, =0x40020000\n" /* PADS_QSPI */
            " movs r0, #0x21\n"
            " str r0, [r3, #4]\n" /* SCLK */
            " movs r0, #0x54\n"
            " str r0, [r3, #8]\n"  /* SD0 */
            " str r0, [r3, #12]\n" /* SD1 */
            " movs r0, #0x5a\n"
            " str r0, [r3, #16]\n"   /* SD2 */
            " str r0, [r3, #20]\n"   /* SD3 */
            " ldr r3, =0x18000000\n" /* SSI */
            " movs r1, #0\n"
            " str r1, [r3, #8]\n" /* SSIENR */
            " movs r1, #2\n"
            " str r1, [r3, #0x14]\n" /* BAUDR */
            " movs r2, #0xf0\n"
            " movs r1, #1\n"
            " str r1, [r3, r2]\n"    /* RX_SAMPLE_DLY */
            " str r1, [r3, #0x10]\n" /* SER */
            " ldr r1, =0x003f0300\n" /* two wires, words of 32 bits, a command and then reading */
            " str r1, [r3, #0]\n"    /* CTRLR0 */
            " movs r1, #0\n"
            " str r1, [r3, #4]\n" /* CTRLR1: one word */
            " movs r2, #0xf4\n"
            " ldr r1, =0xbb002219\n" /* BBh on one wire, 24 bits of address on two, 4 clocks to wait */
            " str r1, [r3, r2]\n"    /* SPI_CTRLR0 */
            " movs r1, #1\n"
            " str r1, [r3, #8]\n"
            " ldr r0, =0x10000100\n" /* the vectors */
            " ldr r1, =0xe000ed08\n" /* VTOR */
            " str r0, [r1]\n"
            " ldr r1, [r0]\n"
            " msr msp, r1\n"
            " ldr r1, [r0, #4]\n"
            " bx r1\n"
            " .align 2\n"
            " .ltorg\n"
            " .org 0b + 252\n"
            " .word 0x26174def\n");
}
