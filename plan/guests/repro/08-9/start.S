/* Repro 08-9: minimal RP2350 XIP flash image with IMAGE_DEF at 0x10000000
 * containing PICOBIN_BLOCK_ITEM_1BS_VECTOR_TABLE (0x03) = 0x10000200,
 * matching Zephyr's rpi_pico2 layout (RP2350 Datasheet 5.9.3.1 / 5.9.5).
 * SPDX-License-Identifier: Apache-2.0 */
.syntax unified
.cpu cortex-m33
.thumb

.section .image_def, "a"
.align 2
    .word 0xffffded3          /* PICOBIN_BLOCK_MARKER_START */
    .word 0x10210142          /* ITEM_IMAGE_DEF: EXE | ARM | SECURE | RP2350 */
    .word 0x00000203          /* ITEM_VECTOR_TABLE (0x03), size = 2 words */
    .word _vectors            /* 0x10000200 (XIP flash, not copied to RAM) */
    .word 0x000003ff          /* ITEM_LAST, total = 3 words */
    .word 0x00000000          /* next block offset = 0 (self loop) */
    .word 0xab123579          /* PICOBIN_BLOCK_MARKER_END */

.section .vectors, "a"
.align 8
.global _vectors
_vectors:
    .word 0x20080000          /* initial SP (top of SRAM) */
    .word Reset_Handler + 1   /* reset vector (Thumb) */

.section .text, "ax"
.global Reset_Handler
.thumb_func
Reset_Handler:
    /* Take IO_BANK0 and PADS_BANK0 out of reset (RESETS_RESET @ 0x40020000). */
    ldr r0, =0x40020000
    ldr r1, [r0]
    ldr r2, =((1 << 6) | (1 << 9))
    bics r1, r2
    str r1, [r0]
1:
    ldr r1, [r0, #8]          /* RESETS_RESET_DONE */
    ands r1, r2
    cmp r1, r2
    bne 1b

    /* Configure GPIO25 pad (PADS_BANK0 @ 0x40038000 + 4 + 25*4 = 0x40038068): clear ISO/OD, IE=1. */
    ldr r0, =0x40038068
    movs r1, #0x56
    str r1, [r0]

    /* Set GPIO25 funcsel = 5 (SIO) at IO_BANK0_GPIO25_CTRL (0x40028000 + 25*8 + 4 = 0x400280cc). */
    ldr r0, =0x400280cc
    movs r1, #5
    str r1, [r0]

    /* Drive GPIO25 high via SIO (0xd0000000): GPIO_OUT_SET (+0x18), GPIO_OE_SET (+0x38). */
    ldr r0, =0xd0000000
    movs r1, #1
    lsls r1, r1, #25
    str r1, [r0, #0x18]
    str r1, [r0, #0x38]

2:
    wfi
    b 2b
