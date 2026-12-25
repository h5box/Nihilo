/* Repro 08-22: Direct-boot ESP32-C3 image that checks the ROM handoff state
 * (mstatus.MIE and INTERRUPT_CORE0_CPU_INT_THRESH_REG) at instruction 0 and
 * enables a SYSTIMER_TARGET0 vectored interrupt without writing mstatus.MIE
 * or CPU_INT_THRESH, matching esp-hal (esp-hal/src/interrupt/riscv/basic.rs).
 *
 * Espressif QEMU (real ESP32-C3 ROM): MSTATUS=00000008 THRESH=00000001 -> IRQ_OK
 * Nihilo Esp32c3Mini1:                MSTATUS=00001800 THRESH=00000000 -> no IRQ
 */
.section .text.entry, "ax"
.option norvc
.global _start
.word 0xaedb041d
.word 0xaedb041d

_start:
    /* Capture ROM handoff CSRs/registers before touching anything else */
    csrr s0, mstatus
    li t0, 0x600c2194          /* INTERRUPT_CORE0_CPU_INT_THRESH_REG */
    lw s1, 0(t0)

    /* Set stack in internal DRAM */
    li sp, 0x3fcc0000

    /* Print MSTATUS and THRESH over UART0 (already configured at 115200 by ROM) */
    li s2, 0x60000000          /* UART0_FIFO_REG */
    la a0, msg_mstat
    jal ra, puts
    mv a0, s0
    jal ra, puthex
    la a0, msg_thr
    jal ra, puts
    mv a0, s1
    jal ra, puthex
    li a0, '\r'
    sw a0, 0(s2)
    li a0, '\n'
    sw a0, 0(s2)

    /* Configure vectored mtvec, map SYSTIMER_TARGET0 (src 37) -> CPU IRQ 17,
     * priority 1, enable CPU IRQ 17 — exactly as esp-hal setup_interrupts()
     * does, without touching mstatus.MIE or CPU_INT_THRESH_REG. */
    la t0, _vectors
    ori t0, t0, 1
    csrw mtvec, t0

    li t0, 0x600c2000
    li t1, 17
    sw t1, (37 * 4)(t0)        /* SYSTIMER_TARGET0_INT_MAP_REG = 17 */
    li t1, 1
    sw t1, (0x114 + 17 * 4)(t0)/* CPU_INT_PRI_17_REG = 1 */
    li t1, (1 << 17)
    sw t1, 0x104(t0)           /* CPU_INT_ENABLE_REG = BIT(17) */

    /* Enable SYSTIMER clock in SYSTEM_PERIP_CLK_EN0_REG (bit 29) */
    li t0, 0x600c0010
    lw t1, 0(t0)
    li t2, (1 << 29)
    or t1, t1, t2
    sw t1, 0(t0)

    /* Arm SYSTIMER TARGET0 one-shot for +32000 ticks (2 ms at 16 MHz) */
    li t0, 0x60023000
    li t1, 0xC0000000          /* CLK_EN | TIMER_UNIT0_WORK_EN */
    sw t1, 0x00(t0)
    sw zero, 0x0c(t0)          /* UNIT0_LOAD_HI = 0 */
    sw zero, 0x10(t0)          /* UNIT0_LOAD_LO = 0 */
    li t1, 1
    sw t1, 0x5c(t0)            /* UNIT0_LOAD = 1 */
    sw t1, 0x6c(t0)            /* SYSTIMER_INT_CLR = BIT(0) */
    sw zero, 0x34(t0)          /* TARGET0_CONF = unit 0, oneshot */
    sw zero, 0x1c(t0)          /* TARGET0_HI = 0 */
    li t1, 32000
    sw t1, 0x20(t0)            /* TARGET0_LO = 32000 */
    li t1, 1
    sw t1, 0x50(t0)            /* COMP0_LOAD = 1 */
    li t1, 0xC1000000          /* CLK_EN | TIMER_UNIT0_WORK_EN | TARGET0_WORK_EN */
    sw t1, 0x00(t0)            /* SYSTIMER_CONF_REG */
    li t1, 1
    sw t1, 0x64(t0)            /* SYSTIMER_INT_ENA = BIT(0) */

    /* Wait for irq_handler to set s3 = 1 */
    li s3, 0
wait_irq:
    beqz s3, wait_irq

    /* Verify both IRQ fired AND ROM handed off THRESH == 1 */
    li t0, 1
    bne s1, t0, done
    la a0, msg_ok
    jal ra, puts
done:
    j done

irq_handler:
    li t0, 0x60023000
    li t1, 1
    sw t1, 0x6c(t0)            /* SYSTIMER_INT_CLR = BIT(0) */
    li s3, 1
    mret

puts:
    lbu t0, 0(a0)
    beqz t0, puts_ret
    sw t0, 0(s2)
    addi a0, a0, 1
    j puts
puts_ret:
    ret

puthex:
    li t2, 28
puthex_loop:
    srl t3, a0, t2
    andi t3, t3, 15
    li t4, 10
    blt t3, t4, 1f
    addi t3, t3, 7
1:
    addi t3, t3, '0'
    sw t3, 0(s2)
    addi t2, t2, -4
    bge t2, zero, puthex_loop
    ret

msg_mstat: .asciz "MSTATUS="
msg_thr:   .asciz " THRESH="
msg_ok:    .asciz "IRQ_OK\r\n"

.section .text.vectors, "ax"
.option norvc
.balign 256
_vectors:
    j done          /* 0: exception */
    .rept 16
    j done          /* 1..16 */
    .endr
    j irq_handler   /* 17: SYSTIMER_TARGET0 */
    .rept 14
    j done          /* 18..31 */
    .endr
