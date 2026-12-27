/* native.h - between native.c and an image whose program is compiled for this computer, see nh_native.h. */
#ifndef NATIVE_H
#define NATIVE_H

#include "nh_cortex.h"

typedef struct nh_native {
    void (*begin)(void);
    void (*const *handlers)(void);
    const uint32_t *handlers_count;
    /* The variables of the program, first those with a value; empty if both are NULL */
    uint8_t *data, *data_end, *bss, *bss_end;
    /* The five functions of the model of the chip, see nh_cpu.h */
    uint32_t (*read)(nh_part *p, void *state, uint32_t addr, int bytes);
    void (*write)(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes);
    uint32_t (*csr)(nh_part *p, void *state, int csr, nh_csr_op op, uint32_t value, bool write);
    void (*event)(nh_part *p, void *state, nh_cpu_event event, uint32_t arg);
} nh_native;

/* nh_firmware.run of such an image */
void nh_native_run(const nh_native *n, const nh_firmware *f, nh_part *p, void *state);

#endif
