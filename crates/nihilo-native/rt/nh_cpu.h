/* nh_cpu.h - between a microcontroller model and its translated firmware.
 *
 * Nihilo translates the firmware image ahead of time into C (src/aot.rs). The
 * translated code runs until its cycle budget is used up; everything outside
 * the core - buses, interrupts, clocks - belongs to the package's SoC model.
 *
 * A SoC model is an ordinary nh_model (see nh_model.h) whose state begins with
 * an nh_cpu, plus five functions the translated code calls directly. Their
 * names start with the model symbol, so for `symbol ch32v003` they are
 * ch32v003_read(), ch32v003_write() and so on.
 *
 * Time inside the core. While the core runs, `budget` counts down; the current
 * time is `deadline - budget * period`. nh_now() already accounts for that, and
 * the translated code stores `budget` before every call below and reloads it
 * afterwards. Whatever a model does during such a call - waking up earlier,
 * driving a pin whose circuit then needs attention - shortens the budget by
 * itself.
 */
#ifndef NH_CPU_H
#define NH_CPU_H

#include "nh_model.h"

typedef struct nh_cpu {
    uint32_t x[32]; /* x[0] is always 0; RV32E uses the first sixteen */
    uint32_t pc;
    uint32_t asleep;    /* set by the SoC on WFI; the core stops until cleared */
    int64_t budget;     /* cycles left before the runtime takes over */
    nh_time deadline;   /* when the budget reaches zero */
    uint64_t period_fs; /* length of a cycle in femtoseconds, set by the SoC */
    uint32_t wait;      /* extra cycles per 32-bit instruction fetch */
    uint32_t sp_min;    /* lowest stack pointer so far */
    uint64_t retired;   /* instructions executed */
    uint64_t busy;      /* cycles executed */
} nh_cpu;

typedef enum { NH_CSR_WRITE, NH_CSR_SET, NH_CSR_CLEAR } nh_csr_op;

typedef enum {
    NH_CPU_WFI,
    NH_CPU_MRET,
    NH_CPU_ECALL,
    NH_CPU_EBREAK,
    NH_CPU_ILLEGAL, /* arg: the instruction */
    NH_CPU_MISALIGNED,
    NH_CPU_BAD_FETCH, /* arg: the address */
} nh_cpu_event;

/* Implemented by the SoC model, called by translated code:
 *
 *   uint32_t <soc>_read (nh_part *p, void *state, uint32_t addr, int bytes);
 *   void     <soc>_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes);
 *   uint32_t <soc>_csr  (nh_part *p, void *state, int csr, nh_csr_op op, uint32_t value, bool write);
 *   void     <soc>_event(nh_part *p, void *state, nh_cpu_event event, uint32_t arg);
 *   uint8_t *<soc>_ram  (void *state);
 *
 * read/write see every access that is neither plain RAM nor a read of the
 * firmware image. csr returns the old value. event may change pc, x[] and
 * asleep; for WFI, pc already points behind the instruction, for all others at
 * it. ram points at the RAM bytes inside the state; the translated code
 * accesses them directly.
 */
#define NH_SOC_DECLARE(soc)                                                                                            \
    uint32_t soc##_read(nh_part *p, void *state, uint32_t addr, int bytes);                                            \
    void soc##_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes);                               \
    uint32_t soc##_csr(nh_part *p, void *state, int csr, nh_csr_op op, uint32_t value, bool write);                    \
    void soc##_event(nh_part *p, void *state, nh_cpu_event event, uint32_t arg);                                       \
    uint8_t *soc##_ram(void *state)

/* The firmware of one device, provided by the translated code. */
typedef struct nh_firmware {
    const uint8_t *flash; /* image as linked, padded with 0xff to the flash size */
    uint32_t flash_base, flash_size;
    uint32_t ram_base, ram_size;
    uint32_t stack_limit; /* highest static RAM address in use; sp must stay above */
    /* Runs until the budget is gone or the core sleeps. */
    void (*run)(nh_part *p, void *state);
} nh_firmware;

/* For the SoC model. */
const nh_firmware *nh_firmware_of(const nh_part *p);

/* Lets the core execute until something else needs attention. A SoC calls this
 * whenever the core becomes runnable: after reset, after an interrupt was
 * entered, after the clock changed. The runtime then alternates between the
 * core and the rest of the device on its own. */
void nh_core_resume(nh_part *p);

#endif
