/* interp.h - what translated firmware is made of.
 *
 * For each image src/aot.rs writes C files of its own: the image, a map that
 * says for every address what is there, and functions that do what the
 * instructions do. This header and interp.c are what stays the same: the loop
 * around those functions, and an interpreter for everything they leave out -
 * code nobody found ahead of time, code in RAM that has changed, the rest of a
 * block after an interruption, instructions that raise an event.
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
 *  - in front of every instruction that belongs to no translated block of the
 *    flash.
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
    /* Anything above: translated code can be entered here. Bits 16 to 30 are the
     * number of its function plus one, the lower ones the number of the place in
     * there. */
};
/* This place is inside of a block, in front of an instruction that may call the SoC
 * model: runs end there, and interrupts return there. */
#define NH_WITHIN (1u << 31)
extern const uint32_t nh_image_map[NH_FLASH_SIZE / 2];
/* The same for the part of the RAM to which the program copies code. */
extern const uint32_t nh_image_copied_map[], nh_image_copied_base, nh_image_copied_size;
/* Tests that want everything interpreted define it as NH_UNKNOWN. */
#ifndef NH_START
#define NH_START(function, place) (((function) + 1u) << 16 | (place))
#endif
#define NH_ENTRY(function, place)                                                                                      \
    (NH_START(function, place) ? NH_START(function, place) | NH_WITHIN : (uint32_t)NH_INSIDE)
/* 1 for tests that want the SoC model asked each time and every round carried out. It
 * then has to answer as it has said (nh_core_steady() and its like). */
#ifndef NH_ASK
#define NH_ASK 0
#endif

/* What translated functions count with: cycles until something else is due in
 * the upper half, instructions in the lower one, so that one addition serves
 * both. c->budget holds the cycles beyond that meanwhile. */
#define NH_CYCLE ((int64_t)1 << 32)

/* Runs blocks, beginning at c->pc, for which the map says `where`, until nothing is
 * `left` or the way leads to another function. With `interpret` set, the
 * instruction at c->pc is for the interpreter, whatever is left. */
typedef struct nh_left {
    int64_t left;
    bool interpret;
} nh_left;
typedef nh_left nh_code(nh_part *p, nh_cpu *c, int64_t left, uint32_t where);
extern nh_code *const nh_image_code[];
static inline uint32_t nh_function_of(uint32_t where) {
    return where >> 16 & 0x7fff;
}

/* Belongs to nh_image. */
void nh_image_run(nh_part *p, void *state);

/* From whoever runs the firmware: called where a run may end, when the budget is used up
 * or will be in the next `quiet` cycles, in which the core does nothing but wait; whether
 * it `looks` at registers then, the word that counts apart. What the core does not hear of
 * takes place meanwhile. If it may go on, there is a budget afterwards. pc and x[] are not
 * up to date. */
void nh_core_more(nh_part *p, uint64_t quiet, bool looks);

static inline uint32_t nh_at(uint32_t pc) {
    uint32_t at = pc - NH_FLASH_BASE, copied = pc - nh_image_copied_base;
    if (pc % 2)
        return NH_UNKNOWN;
    if (NH_LIKELY(at < NH_FLASH_SIZE))
        return nh_image_map[at / 2];
    return copied < nh_image_copied_size ? nh_image_copied_map[copied / 2] : (uint32_t)NH_UNKNOWN;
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
/* What is left after nh_core_more(). */
NH_RARE int64_t nh_image_more(nh_part *p, nh_cpu *c, int64_t left);
NH_RARE int64_t nh_image_wait(nh_part *p, nh_cpu *c, int64_t left, uint64_t quiet, bool looks);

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
static inline uint32_t nh_peek(const uint8_t *from, uint32_t bytes) {
    return bytes == 4 ? NH_RAM4(from) : bytes == 2 ? NH_RAM2(from) : NH_RAM1(from);
}

/* The number of the cycle in which so much is left, and what the word that counts is in it. */
static inline uint64_t nh_cycle(const nh_cpu *c, int64_t left) {
    return (uint64_t)(c->target - c->budget - (left >> 32));
}
static inline uint32_t nh_count(const nh_cpu *c, int64_t left) {
    return c->counted + (uint32_t)nh_cycle(c, left);
}
/* Where in c->known stands what the model has said of a register; c->steady if nowhere. */
static inline uint32_t nh_known_at(const nh_cpu *c, uint32_t address, int bytes) {
    uint32_t i = 0;
    while (i < c->steady && (c->known[i].address != address || c->known[i].bytes != (uint64_t)bytes))
        i++;
    return i;
}
/* Whether a register shows bytes of the state, and what they hold. */
static inline bool nh_shown(const nh_cpu *c, uint32_t address, int bytes, uint32_t *value) {
    for (uint32_t i = 0; i < c->shows; i++) {
        const struct nh_shown *s = &c->shown[i];
        if (s->address == address && s->bytes == (uint32_t)bytes) {
            *value = nh_peek((const uint8_t *)c + s->from, s->width);
            return true;
        }
    }
    return false;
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
/* What is left in front of the instruction at `place`. */
#define NH_THERE(place)                                                                                                \
    (left + ((int64_t)((place) >> 40 & 0xff) + (int64_t)((place) >> 48 & 0xff) * c->wait) * NH_CYCLE)

#define NH_LEAVE(at)                                                                                                   \
    {                                                                                                                  \
        pc = at;                                                                                                       \
        goto leave;                                                                                                    \
    }

#define NH_FIND where = nh_at(pc);

/* What the rest of a block takes for granted where it is entered in its middle. */
#define NH_SURE(condition, at)                                                                                         \
    if (__builtin_expect(!(condition), 0)) {                                                                           \
        place = at;                                                                                                    \
        goto strange;                                                                                                  \
    }

/* A jump on a chip without C that does not hit a whole instruction. */
#define NH_WHOLE(target, at)                                                                                           \
    if ((target) & 2) {                                                                                                \
        place = at;                                                                                                    \
        goto strange;                                                                                                  \
    }

#define NH_BLOCK(at, n, cycles, waits)                                                                                 \
    if (__builtin_expect(left < NH_CYCLE, 0) && (left = nh_image_more(p, c, left)) < NH_CYCLE)                         \
        NH_LEAVE(at)                                                                                                   \
    left -= NH_COST(n, cycles, waits);

/* One instruction in RAM. If something else stands there by now, it is for the interpreter. */
#define NH_COPIED(at, bytes, was, cycles)                                                                              \
    if (__builtin_expect(left < NH_CYCLE, 0) && (left = nh_image_more(p, c, left)) < NH_CYCLE)                         \
        NH_LEAVE(at)                                                                                                   \
    if (__builtin_expect(NH_COPY##bytes(at) != (was), 0)) {                                                            \
        interpret = true;                                                                                              \
        NH_LEAVE(at)                                                                                                   \
    }                                                                                                                  \
    left -= NH_COST(1, cycles, 0);
#define NH_COPY2(at) (uint32_t) NH_RAM2(ram + ((at) - NH_RAM_BASE))
#define NH_COPY4(at) NH_RAM4(ram + ((at) - NH_RAM_BASE))

#define NH_TAKEN(waits) left -= NH_COST(0, 2, waits);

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
/* Whether it is the word that counts, and the model need not be asked for it. */
#define NH_COUNTS(bytes, address, place)                                                                               \
    (!NH_ASK && (bytes) == 4 && (address) == c->counter && NH_THERE(place) >= NH_CYCLE)
#define NH_LOAD(to, type, bytes, address, place)                                                                       \
    {                                                                                                                  \
        uint32_t a_ = address, o_ = a_ - NH_RAM_BASE;                                                                  \
        if (__builtin_expect(NH_FITS##bytes(o_), 1))                                                                   \
            to = (uint32_t)(type)NH_RAM##bytes(ram + o_);                                                              \
        else                                                                                                           \
            NH_OUT_LOAD(to, type, bytes, a_, place)                                                                    \
    }

/* Where that word may well be read: in a loop that waits, or at an address known ahead of time. */
#define NH_POLL(to, type, bytes, address, place)                                                                       \
    {                                                                                                                  \
        uint32_t w_ = address;                                                                                         \
        if (NH_COUNTS(bytes, w_, place))                                                                               \
            to = nh_count(c, NH_THERE(place));                                                                         \
        else                                                                                                           \
            NH_LOAD(to, type, bytes, w_, place)                                                                        \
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

/* ------------------------------------------------------ loops that only wait
 *
 * Firmware waits in loops that read registers and compare, and may count rounds.
 * src/aot/rounds.rs finds such loops and writes, at the jump back to the start,
 * what the values in there will be in the rounds to come: straight lines, if the
 * model has said so of the registers (nh_core_steady() and its like). From
 * that follows how many rounds are sure to go the same way, before the run ends too.
 * They are left out, and registers get the values that they would have had after them. If
 * there is no line for one of these, the last round is carried out instead.
 */

/* A value: now, and what is added to it with each round. */
typedef struct nh_line {
    uint32_t at, step;
} nh_line;

typedef struct nh_wait {
    uint64_t cycle;  /* the number of the one in which the next round begins */
    uint32_t length; /* of a round, in cycles */
    uint32_t rounds; /* that are sure to go the same way, as far as is known */
    bool looks;      /* at registers of the chip, see nh_core_more() */
} nh_wait;

/* Looking ahead costs as much as some rounds, so it is not done again before cycle
 * `again`. */
#define NH_WORTH (!NH_ASK && nh_cycle(c, left) >= again)
static inline nh_wait nh_ahead(const nh_cpu *c, int64_t left, uint32_t cycles, uint32_t waits) {
    return (nh_wait){nh_cycle(c, left), cycles + waits * c->wait, UINT32_MAX, false};
}
/* Leaves rounds out, at the end of all that is written about them; `last` is 1 if the last of
 * those that are sure has to be carried out. */
#define NH_SKIP(n, cycles, waits, last)                                                                                \
    if (w.rounds > 1 && left >> 32 <= (int64_t)nh_quiet(&w))                                                           \
        left = nh_image_wait(p, c, left, nh_quiet(&w), w.looks);                                                       \
    uint32_t skipped = nh_skipped(&w, left, last);                                                                     \
    left -= skipped * NH_COST(n, cycles, waits);                                                                       \
    again = w.cycle + (w.rounds ? skipped + 1ull + (last) : 16) * w.length;

/* Cycles until the rounds are over. */
static inline uint64_t nh_quiet(const nh_wait *w) {
    return (uint64_t)w->rounds * w->length;
}
static inline uint32_t nh_skipped(const nh_wait *w, int64_t left, uint32_t last) {
    if (left < NH_CYCLE)
        return 0;
    /* So many end while something is left. */
    uint32_t whole = ((uint32_t)(left >> 32) - 1) / w->length;
    uint32_t rounds = whole < w->rounds ? whole : w->rounds;
    return rounds > last ? rounds - last : 0;
}
/* What it was in the last of `rounds` rounds. */
static inline uint32_t nh_last(nh_line l, uint32_t rounds) {
    return l.at + l.step * (rounds - 1);
}

static inline nh_line nh_fixed(uint32_t v) {
    return (nh_line){v, 0};
}
static inline nh_line nh_sum(nh_line a, nh_line b) {
    return (nh_line){a.at + b.at, a.step + b.step};
}
static inline nh_line nh_difference(nh_line a, nh_line b) {
    return (nh_line){a.at - b.at, a.step - b.step};
}
static inline nh_line nh_times(nh_line a, uint32_t b) {
    return (nh_line){a.at * b, a.step * b};
}
/* For everything that does not make a line of a line. */
static inline uint32_t nh_only(nh_wait *w, nh_line l) {
    w->rounds = l.step ? 0 : w->rounds;
    return l.at;
}

/* An instruction of the round stands in RAM, and maybe it has changed. */
static inline void nh_still(nh_wait *w, uint32_t is, uint32_t was) {
    w->rounds = is == was ? w->rounds : 0;
}

/* What is read so many cycles after the start of a round holds before cycle `until`. */
static inline void nh_before(nh_wait *w, uint64_t until, uint32_t after) {
    uint64_t first = w->cycle + after, rounds = until > first ? (until - first - 1) / w->length + 1 : 0;
    w->rounds = rounds < w->rounds ? (uint32_t)rounds : w->rounds;
}

/* A load that begins so many cycles after the round. */
static inline nh_line nh_look(const nh_cpu *c, const uint8_t *ram, nh_wait *w, uint32_t address, int bytes,
                              uint32_t after) {
    uint32_t in_ram = address - NH_RAM_BASE, in_flash = address - NH_FLASH_BASE;
    if (bytes == 4 && address == c->counter)
        return (nh_line){c->counted + (uint32_t)w->cycle + after, w->length};
    uint32_t i = nh_known_at(c, address, bytes), shown;
    if (i < c->steady) {
        w->looks = true;
        nh_before(w, c->known[i].until, after);
        return nh_fixed(c->known[i].value);
    }
    if (nh_shown(c, address, bytes, &shown)) {
        w->looks = true;
        return nh_fixed(shown);
    }
    const uint8_t *from = in_ram < NH_RAM_SIZE       ? ram + in_ram
                          : in_flash < NH_FLASH_SIZE ? nh_image_flash + in_flash
                                                     : NULL;
    if (!from || address % (uint32_t)bytes != 0) {
        w->rounds = 0;
        return nh_fixed(0);
    }
    return nh_fixed(nh_peek(from, (uint32_t)bytes));
}

/* The rounds end at the latest when `l`, which is within these bounds now, leaves
 * them or passes the end of the numbers. */
static inline void nh_between(nh_wait *w, nh_line l, uint32_t low, uint32_t high) {
    if (l.step) {
        uint32_t more = l.step >> 31 ? (l.at - low) / (0 - l.step) : (high - l.at) / l.step;
        w->rounds = more < w->rounds ? more + 1 : w->rounds;
    }
}
/* They go on as long as a < b, or if not `below`, as long as a >= b. */
static inline void nh_while_below(nh_wait *w, nh_line a, nh_line b, bool below) {
    if ((a.at < b.at) != below || (a.step && b.step))
        w->rounds = 0;
    else if (a.step)
        nh_between(w, a, below ? 0 : b.at, below ? b.at - 1 : UINT32_MAX);
    else
        nh_between(w, b, below ? a.at + 1 : 0, below ? UINT32_MAX : a.at);
}
/* The same for signed numbers. */
static inline void nh_while_less(nh_wait *w, nh_line a, nh_line b, bool less) {
    nh_line half = nh_fixed(1u << 31);
    nh_while_below(w, nh_sum(a, half), nh_sum(b, half), less);
}
static inline void nh_while_equal(nh_wait *w, nh_line a, nh_line b, bool equal) {
    if ((a.at == b.at) != equal)
        w->rounds = 0;
    else
        nh_between(w, nh_difference(a, b), equal ? 0 : 1, equal ? 0 : UINT32_MAX);
}

#endif
