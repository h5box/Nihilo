@ What chooses the way through a program: everything the random part of thumb_steps.rs leaves out.
@ It is entered at its start and left at its end. SMALL is defined for Armv6-M, and
@ PLAIN for Armv7-M, which has neither the GE bits nor floating point.
        .syntax unified
        .thumb
        movs r4, #3
1:      subs r4, #1
        bne 1b
        bl 2f
        b 3f
2:      push {r4, lr}
        movs r4, #9
        pop {r4, pc}
3:      adr r0, 4f
        adds r0, #1
        blx r0
        b 5f
        .balign 4
4:      mov r5, lr
        bx lr
        .balign 4
5:      adr r0, 6f
        adds r0, #1
        bx r0
        .balign 4
6:      mov r1, pc
        adds r1, #6
        mov pc, r1
        nop
        nop
        movs r2, #0
        adds r2, #4
        add pc, r2
        nop
        nop
        nop
        bl 7f
        b 8f
7:      mov pc, lr
8:      sub sp, #24
        str r0, [sp, #20]
        add r3, sp, #8
        ldr r6, [sp, #20]
        add sp, #24
        mov r7, sp
        subs r7, #7
        mov sp, r7
        mov r6, sp
.ifdef SMALL
        @ Q does not exist here, and QEMU keeps it nevertheless.
        movs r0, #0xf0
.else
        movs r0, #0xf8
.endif
        lsls r0, r0, #24
        msr apsr_nzcvq, r0
        mrs r1, apsr
        movs r0, #0
        msr apsr_nzcvq, r0
        mrs r1, apsr
        yield
        dsb
        dmb
        isb
.ifndef SMALL
        cbz r0, 1f
        nop
1:      cbnz r0, 1f
        cbnz r7, 1f
        nop
1:      movs r0, #2
        tbb [pc, r0]
2:      .byte (3f - 2b) / 2, (3f - 2b) / 2, (4f - 2b) / 2, 0
3:      nop
4:      movs r0, #1
        tbh [pc, r0, lsl #1]
2:      .hword (3f - 2b) / 2, (4f - 2b) / 2
3:      nop
4:      adr r1, 5f
        movs r0, #1
        tbb [r1, r0]
        nop
        nop
        b 6f
5:      .byte 0, 2
6:      adr.w r0, 7f + 1
        push {r0}
        ldr pc, [sp], #4
        .balign 4
7:      adr.w r0, 8f + 1
        push {r0, r1, r2}
        ldr.w pc, [sp]
        .balign 4
8:      add sp, #12
        adr.w r0, 9f + 1
        push {r0}
        push {r3, r5}
        mov r2, sp
        ldmia.w r2, {r4, r5, pc}
        .balign 4
9:      ldmdb.w r2, {r2, r8}
        add sp, #12
        ldr.w pc, 1f
        .balign 4
1:      .word there
        .thumb_func
there:  cmp r0, r0
        it eq
        beq.n 1f
        nop
1:      ite ne
        movne r0, #1
        beq.n 1f
        nop
1:      itt eq
        addeq r1, r1, #1
        bleq 2f
        b 3f
2:      itt al
        moval r0, #7
        bxal lr
3:      itete eq
        cmpeq r0, #9
        movne r1, #1
        moveq r1, #2
        movne r1, #3
        mov r2, sp
        sub r2, #64
        ldrex r3, [r2]
        adds r3, #1
        strex r0, r3, [r2]
        strex r1, r2, [r2]
        ldrexb r3, [r2]
        clrex
        strexb r1, r2, [r2]
        ldrexh r3, [r2]
        strexh r1, r2, [r2]
.ifdef LATER
        ldaex r3, [r2]
        stlex r1, r0, [r2]
        ldaexb r3, [r2]
        stlexh r1, r0, [r2]
        stlexb r1, r3, [r2]
        lda r3, [r2]
.endif
        ldr r4, [r2]
.ifndef PLAIN
        ldr r0, =0xf80f0000
        msr apsr_nzcvqg, r0
        mrs r1, apsr
        movs r0, #0
        msr apsr_g, r0
        mrs r1, apsr
        msr apsr_nzcvq, r0
        mrs r1, apsr
        ldr r0, =0xa0000000
        vmsr fpscr, r0
        vmrs apsr_nzcv, fpscr
        vmrs r0, fpscr
.endif
        ldr r0, [sp, #-32]!
        sub.w sp, sp, #7
        mov r0, sp
        str r0, [sp, #-4]
        ldr sp, [sp, #-4]
        mov r0, sp
        b 1f
        .ltorg
1:
.endif
        .balign 4
