/* interp.h - what translated firmware is made of.
 *
 * For each image src/aot.rs writes C files of its own: the image, a map that
 * says for every address what is there, and functions that do what the
 * instructions do. This header and interp.c are what stays the same: the loop
 * around those functions, and an interpreter for everything they leave out -
 * code in RAM, code nobody found ahead of time, the rest of a block after an
 * interruption, instructions that raise an event.
 *
 * Before it includes one of the two, a generated file defines
 *
 *   NH_SOC                           symbol of the SoC model
 *   NH_FLASH_BASE, NH_FLASH_SIZE     memory of the chip
 *   NH_RAM_BASE, NH_RAM_SIZE
 *   NH_REGISTERS                     16 or 32
 *   NH_MULTIPLY, NH_COMPRESSED       1 if it has the extension M, C
 *
 * Where a run may end. Results must not depend on how a run is cut into pieces,
 * so run() returns only in places that the way through the program alone
 * decides, never simply because the budget is used up:
 *
 *  - in front of an instruction that calls the SoC model,
 *  - at the target of a jump that was taken,
 *  - at the start of a translated block,
 *  - in front of every instruction that belongs to no translated block.
 *
 * Costs that the table in nh_cpu.h leaves open. An instruction that raises
 * ECALL, EBREAK, ILLEGAL or a MISALIGNED counts as one without access and
 * jump, a BAD_FETCH as one of 2 bytes; none of them is counted in `retired`.
 * On a chip without C, a jump to an address that is no multiple of 4 is a
 * BAD_FETCH of that address with pc still at the jump, and costs what the other
 * events cost.
 * Costs of an instruction that calls the SoC model are counted after the call,
 * with the wait states that are in force then.
 */
#ifndef INTERP_H
#define INTERP_H

#include <string.h>

#include "nh_cpu.h"

_Static_assert(__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__, "RAM and image are read as the chip reads them");
_Static_assert(NH_RAM_BASE % 4 == 0 && NH_RAM_SIZE % 4 == 0, "words of RAM are whole");
_Static_assert(NH_FLASH_BASE % 4 == 0 && NH_FLASH_SIZE % 4 == 0, "words of the image are whole");

/* NH_SOC has to be replaced before anything is glued to it. */
#define NH_SOC_DECLARE_(soc) NH_SOC_DECLARE(soc)
#define NH_SOC_NAME_(soc, function) soc##_##function
#define NH_SOC_NAME(soc, function) NH_SOC_NAME_(soc, function)
#define NH_CALL(function) NH_SOC_NAME(NH_SOC, function)
NH_SOC_DECLARE_(NH_SOC);

#define NH_LIKELY(condition) __builtin_expect(!!(condition), 1)

/* The image, 0xff up to the end of the flash. */
extern const uint8_t nh_image_flash[NH_FLASH_SIZE];

/* For each pair of bytes of the flash: what happens when the core goes there. */
enum {
    NH_UNKNOWN = 0, /* no instruction of a translated block begins here */
    NH_INSIDE = 1,  /* one that is not the first of its block */
    /* Anything above: a block starts here. Bits 16 and up are the number of its
     * function plus one, the others the number of the block in there. */
};
extern const uint32_t nh_image_map[NH_FLASH_SIZE / 2];
/* Tests that want everything interpreted define it as NH_UNKNOWN. */
#ifndef NH_START
#define NH_START(function, block) (((function) + 1u) << 16 | (block))
#endif

/* What translated functions count with: cycles until something else is due in
 * the upper half, instructions in the lower one, so that one addition serves
 * both. c->budget holds the cycles beyond that meanwhile. */
#define NH_CYCLE ((int64_t)1 << 32)

/* Runs blocks, beginning with number `block` at c->pc, until nothing is `left` or
 * the way leads to another function. With `interpret` set, the instruction at
 * c->pc is for the interpreter, whatever is left. */
typedef struct nh_left {
    int64_t left;
    bool interpret;
} nh_left;
typedef nh_left nh_code(nh_part *p, nh_cpu *c, int64_t left, uint32_t block);
extern nh_code *const nh_image_code[];

/* Belongs to nh_image. */
void nh_image_run(nh_part *p, void *state);

static inline uint32_t nh_at(uint32_t pc) {
    uint32_t at = pc - NH_FLASH_BASE;
    return at < NH_FLASH_SIZE && at % 2 == 0 ? nh_image_map[at / 2] : (uint32_t)NH_UNKNOWN;
}

/* Where in a block an instruction stands: its address, how many instructions of
 * the block are left, itself included, and what they cost: cycles, and how
 * often wait states come on top. */
#define NH_PLACE(at, n, cycles, waits)                                                                                 \
    ((uint64_t)(at) | (uint64_t)(n) << 32 | (uint64_t)(cycles) << 40 | (uint64_t)(waits) << 48)

/* Loads and stores with everything that is not aligned RAM, and control
 * registers. A block is charged for as a whole at its start, so these take back
 * what the rest of it costs while they call the SoC model.
 *
 * `value` has NH_REFUSED set if the instruction has not been carried out,
 * because something else is due or because an event has to be raised. */
typedef struct nh_got {
    int64_t left;
    uint64_t value;
} nh_got;
#define NH_REFUSED ((uint64_t)1 << 32)
#if __has_attribute(preserve_most)
/* A rare call in the middle of a loop must not cost the loop its registers. The
 * functions themselves are not `cold`: a loop may do nothing but poll. */
#define NH_RARE __attribute__((preserve_most, noinline))
#else
#define NH_RARE __attribute__((noinline))
#endif
NH_RARE nh_got nh_image_load(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, int bytes);
NH_RARE nh_got nh_image_store(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, int bytes,
                              uint32_t value);
NH_RARE nh_got nh_image_csr(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, int csr, nh_csr_op op, uint32_t value,
                            bool write);
/* Leaves a block in front of the instruction at `place`. */
NH_RARE int64_t nh_image_undo(nh_cpu *c, int64_t left, uint64_t place);

/* Memory at any address of the host. */
typedef struct __attribute__((packed, may_alias)) nh_half {
    uint16_t v;
} nh_half;
typedef struct __attribute__((packed, may_alias)) nh_word {
    uint32_t v;
} nh_word;
#define NH_RAM1(at) (*(uint8_t *)(at))
#define NH_RAM2(at) (((nh_half *)(at))->v)
#define NH_RAM4(at) (((nh_word *)(at))->v)

/* Instructions that take more than an operator of C. */
static inline uint32_t nh_sra(uint32_t a, uint32_t b) {
    return (uint32_t)((int32_t)a >> (b & 31));
}
static inline uint32_t nh_slt(uint32_t a, uint32_t b) {
    return (int32_t)a < (int32_t)b;
}
static inline uint32_t nh_mulh(uint32_t a, uint32_t b) {
    return (uint32_t)((int64_t)(int32_t)a * (int32_t)b >> 32);
}
static inline uint32_t nh_mulhsu(uint32_t a, uint32_t b) {
    return (uint32_t)((int64_t)(int32_t)a * (int64_t)b >> 32);
}
static inline uint32_t nh_mulhu(uint32_t a, uint32_t b) {
    return (uint32_t)((uint64_t)a * b >> 32);
}
/* Division never traps: by zero it gives all ones and leaves the dividend, and
 * -2^31 / -1 gives -2^31 and leaves 0. */
static inline uint32_t nh_div(uint32_t a, uint32_t b) {
    if (b == 0)
        return UINT32_MAX;
    return b == UINT32_MAX ? 0 - a : (uint32_t)((int32_t)a / (int32_t)b);
}
static inline uint32_t nh_divu(uint32_t a, uint32_t b) {
    return b == 0 ? UINT32_MAX : a / b;
}
static inline uint32_t nh_rem(uint32_t a, uint32_t b) {
    if (b == 0)
        return a;
    return b == UINT32_MAX ? 0 : (uint32_t)((int32_t)a % (int32_t)b);
}
static inline uint32_t nh_remu(uint32_t a, uint32_t b) {
    return b == 0 ? a : a % b;
}

/* -------------------------------------------------- in translated functions
 *
 * They hold registers, `left` and `pc` in variables of their own.
 */
#define NH_ENTER                                                                                                       \
    uint8_t *const ram = NH_CALL(ram)(c);                                                                              \
    uint8_t *f2, *f8;                                                                                                  \
    uint64_t place;                                                                                                    \
    uint32_t pc = c->pc, none;                                                                                         \
    bool interpret = false;                                                                                            \
    (void)p, (void)ram, (void)f2, (void)f8, (void)place, (void)none;

#define NH_COST(n, cycles, waits) ((cycles) * NH_CYCLE - (n) + (int64_t)c->wait * ((waits) * NH_CYCLE))

#define NH_LEAVE(at)                                                                                                   \
    {                                                                                                                  \
        pc = at;                                                                                                       \
        goto leave;                                                                                                    \
    }

#define NH_FIND block = nh_at(pc);

/* A jump on a chip without C that does not hit a whole instruction. */
#define NH_WHOLE(target, at)                                                                                           \
    if ((target) & 2) {                                                                                                \
        place = at;                                                                                                    \
        goto strange;                                                                                                  \
    }

#define NH_BLOCK(at, n, cycles, waits)                                                                                 \
    if (left < NH_CYCLE)                                                                                               \
        NH_LEAVE(at)                                                                                                   \
    left -= NH_COST(n, cycles, waits);

#define NH_TAKEN left -= NH_COST(0, 2, 1);

#define NH_STACK                                                                                                       \
    if (x2 < c->sp_min)                                                                                                \
        c->sp_min = x2;

/* Whether `span` bytes from here on are aligned RAM. One comparison: turned
 * round, an offset that is not aligned becomes a huge number. */
#define NH_FITS1(offset) ((offset) < NH_RAM_SIZE)
#define NH_FITS2(offset) (((offset) >> 1 | (offset) << 31) < NH_RAM_SIZE / 2)
#define NH_FITS4(offset) (((offset) >> 2 | (offset) << 30) < NH_RAM_SIZE / 4)

/* Makes f point at `span` bytes of the stack. */
#define NH_FRAME(f, address, span, at)                                                                                 \
    {                                                                                                                  \
        uint32_t o_ = (address) - NH_RAM_BASE;                                                                         \
        if (__builtin_expect((o_ >> 2 | o_ << 30) > (NH_RAM_SIZE - (span)) / 4, 0)) {                                  \
            place = at;                                                                                                \
            goto strange;                                                                                              \
        }                                                                                                              \
        f = ram + o_;                                                                                                  \
    }

#define NH_OUT_LOAD(to, type, bytes, address, place)                                                                   \
    {                                                                                                                  \
        nh_got got_ = nh_image_load(p, c, left, place, address, bytes);                                                \
        left = got_.left;                                                                                              \
        if (got_.value & NH_REFUSED)                                                                                   \
            goto refused;                                                                                              \
        to = (uint32_t)(type)got_.value;                                                                               \
    }
#define NH_LOAD(to, type, bytes, address, place)                                                                       \
    {                                                                                                                  \
        uint32_t a_ = address, o_ = a_ - NH_RAM_BASE;                                                                  \
        if (__builtin_expect(NH_FITS##bytes(o_), 1))                                                                   \
            to = (uint32_t)(type)NH_RAM##bytes(ram + o_);                                                              \
        else                                                                                                           \
            NH_OUT_LOAD(to, type, bytes, a_, place)                                                                    \
    }

#define NH_OUT_STORE(bytes, address, from, place)                                                                      \
    {                                                                                                                  \
        nh_got got_ = nh_image_store(p, c, left, place, address, bytes, from);                                         \
        left = got_.left;                                                                                              \
        if (got_.value & NH_REFUSED)                                                                                   \
            goto refused;                                                                                              \
    }
#define NH_STORE(bytes, address, from, place)                                                                          \
    {                                                                                                                  \
        uint32_t a_ = address, o_ = a_ - NH_RAM_BASE;                                                                  \
        if (__builtin_expect(NH_FITS##bytes(o_), 1))                                                                   \
            NH_PUT##bytes(ram + o_, from);                                                                             \
        else                                                                                                           \
            NH_OUT_STORE(bytes, a_, from, place)                                                                       \
    }
#define NH_PUT1(at, from) NH_RAM1(at) = (uint8_t)(from)
#define NH_PUT2(at, from) NH_RAM2(at) = (uint16_t)(from)
#define NH_PUT4(at, from) NH_RAM4(at) = from

#define NH_CSR(to, csr, op, from, write, place)                                                                        \
    {                                                                                                                  \
        nh_got got_ = nh_image_csr(p, c, left, place, csr, op, from, write);                                           \
        left = got_.left;                                                                                              \
        if (got_.value & NH_REFUSED)                                                                                   \
            goto refused;                                                                                              \
        to = (uint32_t)got_.value;                                                                                     \
    }

#endif
