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
    NH_UNKNOWN = 0, /* belongs to no translated block */
    NH_INSIDE = 1,  /* within a translated block */
    /* Anything above: a block starts here. Bits 16 and up are the number of its
     * function plus one, the others the number of the block in there. */
};
extern const uint32_t nh_image_map[NH_FLASH_SIZE / 2];
/* Tests that want everything interpreted define it as NH_UNKNOWN. */
#ifndef NH_START
#define NH_START(function, block) (((function) + 1u) << 16 | (block))
#endif

/* Runs blocks from c->pc on until the budget is used up or the way leads out of
 * them. True if the next instruction has to be interpreted. */
typedef bool nh_code(nh_part *p, nh_cpu *c);
extern nh_code *const nh_image_code[];

/* Belongs to nh_image. */
void nh_image_run(nh_part *p, void *state);

static inline uint32_t nh_at(uint32_t pc) {
    uint32_t at = pc - NH_FLASH_BASE;
    return at < NH_FLASH_SIZE && at % 2 == 0 ? nh_image_map[at / 2] : (uint32_t)NH_UNKNOWN;
}

/* Loads and stores with everything that is not aligned RAM. The caller has
 * brought c->budget up to date. */
#if __has_attribute(preserve_most)
/* A rare call in the middle of a loop must not cost the loop its registers. */
#define NH_RARE __attribute__((preserve_most, cold))
#else
#define NH_RARE __attribute__((cold))
#endif
/* Set if the instruction has not been carried out: the budget is used up, or the
 * interpreter has to raise an event. */
#define NH_REFUSED ((uint64_t)1 << 32)
NH_RARE uint64_t nh_image_load(nh_part *p, nh_cpu *c, uint32_t address, uint32_t bytes);
NH_RARE uint64_t nh_image_store(nh_part *p, nh_cpu *c, uint32_t address, uint32_t value, uint32_t bytes);
NH_RARE uint64_t nh_image_csr(nh_part *p, nh_cpu *c, uint32_t csr, nh_csr_op op, uint32_t value, bool write);

/* Whether so many bytes at `address` are aligned RAM. One comparison: turned
 * round, an address that is not aligned becomes a huge number. */
static inline bool nh_ram1(uint32_t address) {
    return address - NH_RAM_BASE < NH_RAM_SIZE;
}
static inline bool nh_ram2(uint32_t address) {
    uint32_t at = address - NH_RAM_BASE;
    return (at >> 1 | at << 31) < NH_RAM_SIZE / 2;
}
static inline bool nh_ram4(uint32_t address) {
    uint32_t at = address - NH_RAM_BASE;
    return (at >> 2 | at << 30) < NH_RAM_SIZE / 4;
}

static inline uint32_t nh_get1(const uint8_t *from) {
    return *from;
}
static inline uint32_t nh_get2(const uint8_t *from) {
    uint16_t v;
    memcpy(&v, from, 2);
    return v;
}
static inline uint32_t nh_get4(const uint8_t *from) {
    uint32_t v;
    memcpy(&v, from, 4);
    return v;
}
static inline void nh_put1(uint8_t *to, uint32_t value) {
    *to = (uint8_t)value;
}
static inline void nh_put2(uint8_t *to, uint32_t value) {
    memcpy(to, &(uint16_t){(uint16_t)value}, 2);
}
static inline void nh_put4(uint8_t *to, uint32_t value) {
    memcpy(to, &value, 4);
}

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
 * A function holds registers and budget in variables of its own. `budget` is
 * charged for a whole block at its start. Where the exact number is needed, the
 * rest of the block from this instruction on is taken back: `n` instructions
 * that cost `cycles` and `waits` times the wait states.
 */
#define NH_ENTER                                                                                                       \
    uint8_t *const ram = NH_CALL(ram)(c);                                                                              \
    int64_t budget = c->budget;                                                                                        \
    uint32_t pc = c->pc, ran = 0, there, none;                                                                         \
    bool refused = false;                                                                                              \
    (void)ram, (void)none, (void)p;

#define NH_COST(cycles, waits) ((int64_t)((cycles) + (waits) * c->wait))

#define NH_LEAVE(at)                                                                                                   \
    do {                                                                                                               \
        pc = at;                                                                                                       \
        goto leave;                                                                                                    \
    } while (0)

#define NH_BLOCK(at, n, cycles, waits)                                                                                 \
    if (budget <= 0)                                                                                                   \
        NH_LEAVE(at);                                                                                                  \
    budget -= NH_COST(cycles, waits);                                                                                  \
    ran += n;

#define NH_TAKEN budget -= NH_COST(2, 1);

#define NH_STACK                                                                                                       \
    if (x2 < c->sp_min)                                                                                                \
        c->sp_min = x2;

/* `call` gives a value or NH_REFUSED. */
#define NH_OUTSIDE(call, at, n, cycles, waits)                                                                         \
    c->budget = budget + NH_COST(cycles, waits);                                                                       \
    uint64_t got_ = call;                                                                                              \
    if (got_ & NH_REFUSED) {                                                                                           \
        pc = at;                                                                                                       \
        ran -= n;                                                                                                      \
        goto refused;                                                                                                  \
    }                                                                                                                  \
    budget = c->budget - NH_COST(cycles, waits);

#define NH_LOAD(to, type, bytes, address, at, n, cycles, waits)                                                        \
    do {                                                                                                               \
        uint32_t a_ = address;                                                                                         \
        if (NH_LIKELY(nh_ram##bytes(a_))) {                                                                            \
            to = (uint32_t)(type)nh_get##bytes(ram + (a_ - NH_RAM_BASE));                                              \
        } else {                                                                                                       \
            NH_OUTSIDE(nh_image_load(p, c, a_, bytes), at, n, cycles, waits)                                           \
            to = (uint32_t)(type)(uint32_t)got_;                                                                       \
        }                                                                                                              \
    } while (0)

#define NH_STORE(bytes, address, value, at, n, cycles, waits)                                                          \
    do {                                                                                                               \
        uint32_t a_ = address;                                                                                         \
        if (NH_LIKELY(nh_ram##bytes(a_))) {                                                                            \
            nh_put##bytes(ram + (a_ - NH_RAM_BASE), value);                                                            \
        } else {                                                                                                       \
            NH_OUTSIDE(nh_image_store(p, c, a_, value, bytes), at, n, cycles, waits)                                   \
        }                                                                                                              \
    } while (0)

#define NH_CSR(to, csr, op, value, write, at, n, cycles, waits)                                                        \
    do {                                                                                                               \
        NH_OUTSIDE(nh_image_csr(p, c, csr, op, value, write), at, n, cycles, waits)                                    \
        to = (uint32_t)got_;                                                                                           \
    } while (0)

#endif
