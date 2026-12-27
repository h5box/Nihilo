/* nh_cpu.h - between a microcontroller model and its translated firmware.
 *
 * Nihilo translates the firmware image ahead of time into C (src/aot.rs). The
 * translated code executes instructions; everything outside the core - buses,
 * interrupts, clocks - belongs to the package's SoC model.
 *
 * A SoC model is an ordinary nh_model (see nh_model.h) whose state begins with
 * an nh_cpu, plus five functions the translated code calls directly. Their
 * names start with the model symbol, so for `symbol ch32v003` they are
 * ch32v003_read(), ch32v003_write() and so on.
 *
 * Time and order. The core may run ahead of the rest of the device, but only
 * through work nobody else can see: registers, RAM, reads of the image, and
 * never by more than one basic block (at most 64 cycles). Everything else
 * happens in order:
 *
 *  - A call of _read, _write, _csr or _event takes place at the start of its
 *    instruction, and nh_now() says so. The translated code first stores
 *    `budget`, counted up to exactly this instruction. If that is not above
 *    zero, something else is due first: run() returns with `pc` at this
 *    instruction and carries it out when it is entered again. After the call it
 *    loads `budget` again, because the call may have made something due.
 *  - Interrupts are taken where the core stands when the model finds them, at
 *    most one block late: at such an instruction or at the start of a block.
 *
 *  - Where a run may stop depends on the way through the program alone, never on
 *    how the run is cut into pieces. Translated and interpreted code look at
 *    `budget` in the same places, also after a return into the middle of a block.
 *  - What is due and concerns other parts alone does not end a run: it takes place where the
 *    run could stop, and the budget grows.
 *
 * Who may touch the registers. pc, x[], asleep and the RAM are up to date in,
 * and may be changed by, power, wake, edge, stimulus and _event: run() writes
 * them back before _event and before it returns, and loads them again after
 * _event. Inside _read, _write and _csr they are not up to date: a reset, trap or
 * interrupt that arises there is remembered and carried out in a wake asked for
 * with nh_wake_at(p, nh_now(p)), which comes before the next instruction that
 * anyone else can notice. A register that _csr does not know can therefore not
 * trap; the model says nh_fault(). wake, edge and stimulus are never called while
 * _read, _write or _csr runs.
 */
#ifndef NH_CPU_H
#define NH_CPU_H

#include "nh_model.h"

/* So many registers with a steady value are remembered, and so many that show bytes of the
 * state; a loop that waits looks at one or two. */
#define NH_KNOWN 4

/* The numbers of `flags`, as in src/ops.rs. The first five are 0 or 1. NH_FLAG_C is set if a
 * subtraction did not borrow. NH_MONITOR is not 0 between an exclusive load and its store;
 * whoever enters or leaves an exception clears it. */
enum { NH_FLAG_N, NH_FLAG_Z, NH_FLAG_C, NH_FLAG_V, NH_FLAG_Q, NH_FLAG_GE, NH_FPSCR, NH_MONITOR, NH_FLAGS };

/* For `traps`: divisions by 0, and loads and stores of 2 or 4 bytes that are not aligned, which raise
 * NH_CPU_LOAD_MISALIGNED or NH_CPU_STORE_MISALIGNED */
#define NH_TRAP_DIVISION 1u
#define NH_TRAP_UNALIGNED 2u
/* A stack pointer below x[NH_LIMIT_REGISTER], which a SoC sets, where the core has limits for it. */
#define NH_TRAP_STACK 4u
#define NH_LIMIT_REGISTER 16

typedef struct nh_cpu {
    uint32_t x[32]; /* RISC-V: x[0] is always 0, RV32E uses the first sixteen.
                       Arm: r0 to r12, sp, lr, and in x[16] a limit for sp, see
                       NH_TRAP_STACK; the others stay 0 */
    uint32_t pc;
    uint32_t asleep; /* set by the SoC on WFI; cleared by nh_core_resume() */
    uint32_t s[32];  /* of a floating-point unit, by their bits */
    uint32_t flags[NH_FLAGS];
    uint32_t within;   /* what an instruction has said of those behind it, 0 for nothing: on Arm the state of
                          an IT block, bits as in EPSR.IT. A SoC keeps it over an interrupt and clears it for the
                          handler, and in a reset */
    uint32_t no_float; /* while it is not 0, the first floating-point instruction of a block raises
                          NH_CPU_FLOAT instead; set by a SoC whose unit is off or has registers to save */

    uint32_t traps; /* NH_TRAP_...: what raises an event although this core can do it; set by a SoC */

    /* The rest belongs to the runtime; a SoC that resets itself leaves it
     * alone. now = epoch + (target - budget) * period_fs / 1000, computed in 128
     * bits */
    uint64_t period_fs; /* length of a cycle in femtoseconds */
    uint32_t wait;      /* wait states of the flash, see Costs */
    nh_time epoch;      /* time of cycle 0; moves when the core wakes up or its
                           clock changes */
    int64_t target;     /* number of the cycle at which budget reaches zero */
    int64_t budget;     /* cycles until something else is due */

    /* Within one run(). The runtime sets them to UINT32_MAX and 0 before and
     * collects them afterwards, so they outlive a loss of supply. */
    uint32_t sp_min;  /* lowest value written to the stack pointer, except by
                         instructions that make half an address */
    uint32_t retired; /* instructions, without those that raised an event other
                         than WFI, WFE, CORE and MRET */

    bool watched;   /* the model sets it when a watchdog that the program has started counts */
    bool bitten;    /* the model sets it when it resets the chip because a watchdog was not fed */
    uint32_t lags;  /* see nh_core_lags() */
    int64_t charge; /* what translated code takes for a wait state */
    uint32_t last;  /* what the word that counts is in the last cycle of what is left for it */

    /* What the model has said about its registers, see nh_core_steady(). */
    uint64_t stays;   /* cycles for which the _read under way would give the same */
    uint32_t counts;  /* whether it is of a word that goes up with each cycle */
    uint32_t counted; /* what that word is in cycle 0 */
    uint64_t counter; /* its address, or NH_NO_COUNTER */
    uint32_t steady;  /* how many of these are true */
    struct nh_known {
        uint64_t access, until, value; /* until: the cycle in which it ends */
    } known[NH_KNOWN];
    uint32_t shows;  /* which of these is replaced next, see nh_core_shows() */
    uint32_t showed; /* 0 if they are all empty */
    struct nh_shown {
        uint64_t access;        /* 0 if it holds nothing */
        uint32_t from, width;   /* from: where in the state */
    } shown[NH_KNOWN], showing; /* showing: the _read under way, if it has a width */

    uint32_t cache;                            /* where in the state, see nh_core_cache(); 0 for nowhere */
    uint32_t fill;                             /* cycles for a line that is not in there */
    uint32_t data_cache, data_fill, data_wait; /* the same of nh_core_data_cache(), and its `wait` */
    int64_t bare; /* what translated code takes for a read of the flash that goes through no cache */

    uint32_t pages; /* where in the state, see nh_core_maps(); 0 for nowhere */
    uint32_t moved; /* whether they show other parts of the image than the translated code expects */

    /* See nh_flash_store() and nh_flash_waits(). */
    int64_t own;         /* from here to the pages of the flash that the program has changed; 0 if there are none */
    nh_time flash_until; /* the core has not waited for the flash yet, which is busy until then; else 0 */
} nh_cpu;

/* `access` of these: so many bytes at an address. */
static inline uint64_t nh_access(uint32_t address, int bytes) {
    return (uint64_t)bytes << 32 | address;
}

/* Costs in cycles, the same for translated and interpreted code:
 *
 *   1  every instruction, or what the package of a RISC-V chip says in `cycles`; without that
 *      a load or store takes 2, a taken branch, jal, jalr and mret 3. A load may take more if
 *      the instruction behind it needs what was read, and a load or store more if it finds no
 *      memory but a register of the chip. src/thumb.rs has the tables of Arm's cores
 * + wait  each 4-byte instruction and each taken jump, unless it runs from RAM
 * + fill  in front of an instruction in flash for each line of the cache in which it stands
 *         and that is not there, see nh_core_cache()
 * + fill  behind a load from flash, for each line that is not there either; on a chip without a
 *         cache such a load costs what one from RAM costs
 *
 * What a chip has fetched ahead is not counted, which errs on the slow side: docs/LIMITS.md,
 * "Processor", compares with a measurement.
 *
 * What a package may add for the zeros of a divisor, for an access that reaches into a second word and
 * for a jump to an instruction that does is in docs/PACKAGES.md, `cycles`.
 *
 * An instruction that calls the SoC model pays them after the call, with the wait
 * states that are in force then. One that raises ECALL, EBREAK, ILLEGAL or a
 * MISALIGNED counts as one without access and jump, a BAD_FETCH as one of 2
 * bytes, or as the jump that stands at pc without its access and jump. What a register of the
 * chip takes longer than the RAM is paid behind the call, too. */

/* With more, a block of translated code would take more than 64 cycles. */
#define NH_WAIT_MAX 4

typedef enum { NH_CSR_WRITE, NH_CSR_SET, NH_CSR_CLEAR } nh_csr_op;

typedef enum {
    NH_CPU_WFI,
    NH_CPU_MRET,
    NH_CPU_ECALL,
    NH_CPU_EBREAK,
    NH_CPU_ILLEGAL,          /* arg: the instruction */
    NH_CPU_LOAD_MISALIGNED,  /* arg: the address */
    NH_CPU_STORE_MISALIGNED, /* arg: the address */
    /* Nothing can be executed at the address in arg, and pc is there. Only a jump
     * to an address that is no multiple of 4, on a chip without compressed
     * instructions, stands itself at pc and has written no register. */
    NH_CPU_BAD_FETCH,
    /* Of cores by Arm; rt/nh_cortex.c answers them. */
    NH_CPU_WFE,    /* pc points behind it, as for WFI */
    NH_CPU_CORE,   /* Event::Core of src/ops.rs; pc points behind it */
    NH_CPU_FLOAT,  /* a floating-point instruction, see no_float; it is looked at again if pc stays */
    NH_CPU_DIVIDE, /* by 0, while NH_TRAP_DIVISION is set; nothing is written */
    NH_CPU_STACK,  /* arg: what sp would have become, while NH_TRAP_STACK is set; nothing is written */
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
 * firmware image at the address it was linked for. csr returns the old value;
 * `write` is false when the instruction only reads. For WFI, WFE and CORE, pc already points
 * behind the instruction, for all other events at it. ram points at the RAM
 * bytes inside the state; the translated code accesses them directly.
 *
 * The image never changes, except for what it says itself is for data (nh_firmware.data). What a program writes there
 * and behind the image goes through nh_flash_store().
 */
#define NH_SOC_DECLARE(soc)                                                                                            \
    uint32_t soc##_read(nh_part *p, void *state, uint32_t addr, int bytes);                                            \
    void soc##_write(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes);                               \
    uint32_t soc##_csr(nh_part *p, void *state, int csr, nh_csr_op op, uint32_t value, bool write);                    \
    void soc##_event(nh_part *p, void *state, nh_cpu_event event, uint32_t arg);                                       \
    uint8_t *soc##_ram(void *state)

/* Bytes of the flash, counted from its start: from this one up to but without that one */
typedef struct nh_range {
    uint32_t from, to;
} nh_range;

/* The firmware of one device. The translated code defines `nh_image`. */
typedef struct nh_firmware {
    const uint8_t *flash; /* image as linked, padded with 0xff to the flash size */
    uint32_t flash_base, flash_size;
    uint32_t ram_base, ram_size;
    uint32_t stack_limit; /* end of .data and .bss, whichever is higher. When
                             the stack goes below it, in the RAM or less than 64 KiB
                             below, the runtime reports the fault "the stack
                             reaches static data" */
    /* Executes until the budget is used up or the core sleeps. */
    void (*run)(nh_part *p, void *state);
    uint32_t stack;               /* the number of the stack pointer in x[] */
    size_t cache;                 /* the size of its NH_CACHE, 0 if the chip has none */
    uint32_t image_size;          /* so many bytes of the flash are the image */
    uint32_t pages;               /* so many NH_PAGE_BYTES can be written, behind the image and in `data` */
    size_t data_cache;            /* the size of the second NH_CACHE, 0 if the chip has none */
    uint8_t *(*ram)(void *state); /* <soc>_ram() */
    uint32_t stack_top;           /* where the stack begins; the RAM above is not the program's */
    uint32_t mapped;              /* bytes of a page that the program can move, 0 if there are none */
    const uint16_t *expected;     /* the pages as the translated code needs them, NH_NO_PAGE where it needs none */
    const nh_range *data;         /* parts of the image that the program may replace, whole NH_PAGE_BYTES */
    uint32_t datas;               /* so many */
    const uint8_t *loaded;        /* a program that is copied to the RAM instead: its bytes; else NULL */
    uint32_t loaded_base, loaded_size;
} nh_firmware;
#define NH_PAGE_BYTES 1024
extern const nh_firmware nh_image;

/* For the SoC model, in any callback and in the five functions. They take
 * notes like all services: no instruction runs before the callback returns.
 *
 * nh_firmware_of() is NULL for a chip nobody has programmed. */
const nh_firmware *nh_firmware_of(const nh_part *p);

/* A program writes the flash of its own chip. The bytes from `address` on are replaced at once, for this
 * device alone, and stay after a loss of the supply; what erasing and programming make of them is up to
 * the SoC. nh_firmware.flash shows what the chip was flashed with, nh_flash_load() what is there now.
 * It is a fault, and changes nothing, if the image would change outside of nh_firmware.data or more pages than the
 * package allows (`rewritable`). */
void nh_flash_store(nh_part *p, uint32_t address, const void *from, uint32_t bytes);
void nh_flash_load(const nh_part *p, uint32_t address, void *to, uint32_t bytes);
/* The flash is busy until `until`. The core waits as soon as it needs code or data from it: as soon as _write
 * returns, if the store that the SoC is told of stands in flash itself. nh_now() does not move, so the rest of
 * the callback and its alarms are as ever. nh_cpu.flash_until is 0 once the core waits: at
 * `until` it tells the model of a chip that gets nonsense instead whether that would have happened. */
void nh_flash_waits(nh_part *p, nh_time until);
/* For translated code: it needs the flash now. */
void nh_core_awaits_flash(nh_part *p);

/* The only way to change the clock or the number of wait states, which is at
 * most NH_WAIT_MAX. nh_now() does not move. Has to be called once in power(). */
void nh_core_clock(nh_part *p, uint64_t period_fs, uint32_t wait);

/* The next to go in a cache with a single set: the lines that were used least recently when somebody looked, in order,
 * and what their `used` was. One that has it still is the oldest of all, for that only grows. */
enum { NH_OLDEST = 16 };
typedef struct nh_oldest {
    uint64_t used[NH_OLDEST];
    uint16_t at[NH_OLDEST];
    uint32_t next, count;
} nh_oldest;

/* The cache of the flash that the package of the chip names with `cache`: a model keeps an
 * NH_CACHE(lines) in its state, says so in power(), and again when `fill` changes, the cycles that
 * the core waits for a line that is not there. The first time comes before nh_core_resume(). With
 * all bytes 0 it is empty. While the hardware has it switched off, `fill` is 0, and wait states
 * are given to nh_core_clock() instead.
 *
 * What stands in the cache is computed line by line, as the reference manuals say: sets of `ways`
 * lines, of which the one used least recently goes, or if the package says `oldest-first`, the one that
 * came first. With `fill` being the time for a whole line
 * the result is on the slow side, because a core goes on as soon as it has the word that it wants,
 * and a prefetch brings lines earlier. What a program reads from the flash as data goes the same
 * way, unless the package has a `data-cache` for that. While `fill` is 0, it costs the wait states
 * of nh_core_clock() for each read. */
#define NH_CACHE(lines)                                                                                                \
    struct {                                                                                                           \
        uint64_t turn, used[lines];   /* counts, when each was used */                                                 \
        uint32_t holds[lines];        /* the number of a line of the flash plus 1 */                                   \
        uint16_t likely[4 * (lines)]; /* where a line stands if it is there, by its last digits */                     \
        nh_oldest oldest;                                                                                              \
    }
#define NH_FILL_MAX 4096
void nh_core_cache(nh_part *p, void *cache, size_t size, uint32_t fill);
/* The same for a `data-cache`, which has its own switch: while that is off, `fill` is 0 and each read
 * costs `wait` more cycles, at most NH_WAIT_MAX. */
void nh_core_data_cache(nh_part *p, void *cache, size_t size, uint32_t fill, uint32_t wait);

/* The chip resets itself or is reset by a pin or a watchdog: to be called whenever that happens, as a
 * program that hung runs again after it. */
void nh_core_reset(nh_part *p);

/* For a chip whose package says `mapped`: the addresses of the flash and of its windows show it in pages of that size,
 * and `pages`, `count` of them within the state, say which page of the flash is seen in each. NH_NO_PAGE, or any that
 * the flash does not have, shows none: such an access goes to _read and _write. The model says so in power() before
 * nh_core_resume(), and again whenever one of them has changed. A program that was built for its own places is
 * translated for them. While something else stands there it is interpreted. */
#define NH_NO_PAGE UINT16_MAX
void nh_core_maps(nh_part *p, const uint16_t *pages, uint32_t count);

/* Ends sleep. The core goes on at cpu->pc, `delay` after now or after the point
 * it has already reached, whichever is later: start-up, wake-up and interrupt
 * entry take time. After power-up the core stands still until the first call. While the
 * program runs, as in _event, nh_now() moves along: only the few cycles of an exception
 * may pass there. */
void nh_core_resume(nh_part *p, nh_time delay);
/* The program has asked for a sleep in _event, and the core goes on at once because what ends it had come before: a
 * rest all the same for whoever wants to know how long the program stays away from one. */
void nh_core_passes(nh_part *p);

/* Firmware waits by reading a register again and again. A model that says, within
 * _read, what comes of asking for the same once more, saves these calls: the core
 * then finds the value by itself and leaves out whole rounds of a loop that only
 * waits, to the same cycle. Whoever says nothing is asked each time.
 *
 * nh_core_steady(): for the next `cycles` cycles of the core the same read would
 * give the same value and has no effect, as long as no function of the model other
 * than _read is called, nor _read for something that it says nothing about. With
 * NH_NEVER a value that changes by itself needs a wake-up at that time.
 *
 * nh_core_counts(p, true): this word goes up by one with each cycle of the core, and
 * reading it has no effect, until nh_core_clock(), nh_core_resume() or
 * nh_core_counts(p, false), which any function may call.
 *
 * nh_core_shows(): the value is what these 1, 2 or 4 bytes of the state hold, the lowest
 * first, whatever happens to them, and reading it has no effect, until nh_core_hides(), which
 * any function may call. */
void nh_core_steady(nh_part *p, uint64_t cycles);
void nh_core_counts(nh_part *p, bool on);
#define NH_NO_COUNTER UINT64_MAX
void nh_core_shows(nh_part *p, const void *from, int width);
void nh_core_hides(nh_part *p);

/* For each edge() the core has to stop so that its registers are up to date, though most
 * edges only change what the next read will give. A model that calls nh_core_lags() in
 * power() is told of an edge without that. In edge() it then asks nh_core_ready() before it
 * touches pc, x[], asleep or the RAM or calls a service nh_core_...(). If that is false it
 * returns with nothing done, and the same edge() comes again when the core has stopped. */
void nh_core_lags(nh_part *p);
bool nh_core_ready(nh_part *p);

#endif
