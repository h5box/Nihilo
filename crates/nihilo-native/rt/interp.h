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
 *   NH_PAGES                         how many pages of the flash the program may change
 *   NH_MAPPED                        bytes of a page that it may move, see nh_core_maps(), or 0
 *   NH_RAM_BASE, NH_RAM_SIZE
 *   NH_WINDOWS                       how many windows there are to the same bytes at other addresses, and to
 *                                    a RAM for data, whose bytes the model keeps behind the others,
 *   NH_WINDOW_LIST                   and if any, nh_window for each
 *   NH_CACHE_LINES, NH_CACHE_LINE, NH_CACHE_WAYS  of the cache of the flash: how many lines
 *                                    or 0, bytes of each, and in how many places one can stand
 *   NH_CACHE_OLDEST                  1 if what came first goes first, 0 if what was used least recently
 *   NH_DATA_LINES, NH_DATA_LINE, NH_DATA_WAYS  the same of the one for data alone, if there is one
 *   NH_DATA_OLDEST
 *   NH_TAKES_UNALIGNED               cycles more for an access that reaches into a second word
 *   NH_MAP_SIZE                      bytes from the start of the flash that hold anything
 *   NH_STACK_REGISTER                number of the stack pointer
 *
 * and for RISC-V, whose instructions interp_rv32.h decodes in RAM:
 *
 *   NH_RV32                          1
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
 */
#ifndef INTERP_H
#define INTERP_H

#include <string.h>

#include "nh_cpu.h"
#include "nh_flash.h"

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
extern const uint32_t nh_image_map[NH_MAP_SIZE / 2];
/* The same for the parts of the RAM to which the program copies code: those of all parts are one after
 * the other, `first` is where those of a part begin. */
typedef struct nh_piece {
    uint32_t base, size, first;
} nh_piece;
extern const nh_piece nh_image_pieces[];
extern const uint32_t nh_image_pieces_count, nh_image_copied_map[];
/* A window through which a part of the flash or of the RAM is seen: `from` counts from its start. */
typedef struct nh_window {
    uint32_t base, size, from;
    bool ram, no_lookup, no_allocate; /* the last two: data that is read there goes around the cache */
} nh_window;
/* Tests that want everything interpreted define it as NH_UNKNOWN. */
#ifndef NH_START
#define NH_START(function, block) (((function) + 1u) << 16 | (block))
#endif
/* 1 for tests that want the SoC model asked each time and every round carried out. It
 * then has to answer as it has said (nh_core_steady() and its like). */
#ifndef NH_ASK
#define NH_ASK 0
#endif

/* What each instruction does, for the interpreter. src/aot/table.rs writes it from the same operations
 * that the translated functions are made of, for all halfwords of the image and for the code
 * that the program copies to RAM.
 *
 * An entry is a head and so many steps. */
typedef struct nh_entry {
    uint8_t length; /* in bytes */
    uint8_t steps;
    uint8_t within;                  /* for which `within` of nh_cpu it is, */
    uint8_t after;                   /* and what that is behind it */
    uint8_t cycles, waits;           /* if its guard does not hold */
    uint8_t cycles_does, waits_does; /* and if it does, or if there is none */
    uint32_t raw;                    /* the instruction itself */
} nh_entry;
typedef struct nh_step {
    uint32_t kind : 8; /* nh_step_kind */
    uint32_t to : 8;   /* a register as in src/ops.rs, or NH_NO_REGISTER */
    uint32_t sub : 10; /* which one of its kind */
    uint32_t how : 6;  /* two bits for each value: 0 register, 1 constant, 2 so far behind the instruction */
    uint32_t value[3];
} nh_step;
_Static_assert(sizeof(nh_entry) == 12 && sizeof(nh_step) == 16, "as src/aot/table.rs lays them out");
#define NH_NO_REGISTER 0xffu
/* Where temporaries begin in there, and how many there are, one for conditions included. */
enum { NH_TEMPORARY = 72, NH_TEMPORARIES = 25 };
typedef enum {
    NH_STEP_SET,
    NH_STEP_MATH,    /* sub: the number in ops::Math */
    NH_STEP_TEST,    /* sub: == != < >= and the last two without signs */
    NH_STEP_COMPARE, /* N Z C V */
    NH_STEP_FLAGS,   /* sub: eq hs mi vs hi ge gt, and in bit 0 whether the opposite is meant */
    NH_STEP_CHOOSE,  /* value: a condition, then what for 1 and what for 0 */
    NH_STEP_PURE,    /* sub: which function of nh_image_pure */
    NH_STEP_LOAD,    /* value: base and distance; sub: bytes, 8 if signed, 16 if it need not be aligned */
    NH_STEP_STORE,   /* the same, and then what is stored */
    NH_STEP_SPECIAL, /* value: value, number; sub: nh_csr_op, and 4 if it writes */
    NH_STEP_WHEN,    /* value: a condition for all that follows */
    NH_STEP_WHOLE,   /* value: an address that has to be a multiple of 4 */
    NH_STEP_UNIT,    /* the floating-point unit has to be there, see no_float */
    NH_STEP_DIVISOR, /* value: what a division that follows divides by, see traps */
    NH_STEP_LIMIT,   /* value: base and distance of what the stack pointer is about to be, see traps */
    NH_STEP_ZEROS,   /* value: one, and the cycles for each zero in front of it; sub: whether it has a sign */
    NH_STEP_JUMP,
    NH_STEP_EVENT, /* sub: nh_cpu_event */
} nh_step_kind;
extern const uint32_t nh_image_words[];   /* all entries, one after the other */
extern const uint32_t nh_image_entries[]; /* by halfwords of the image, where in there; 0 for none */
extern const uint32_t nh_image_size;      /* bytes of the image */
extern const uint32_t nh_image_copied_entries[];
/* What else an instruction may be, by what the one before it says: address, `within`, entry. In order. */
extern const uint32_t nh_image_others[], nh_image_others_count;
/* The entries of instructions that do the same wherever they stand, for code that comes to RAM in
 * another way: bits, 1 if at a multiple of 4 and twice `within`, entry. In order. */
extern const uint32_t nh_image_movable[], nh_image_movable_count;
typedef uint32_t nh_pure(uint32_t a, uint32_t b, uint32_t c);
extern nh_pure *const nh_image_pure[];

/* What translated functions count with: cycles until something else is due, less
 * one, in the upper half, and instructions in the lower one, so that one addition
 * serves both and the sign tells whether anything is left. Nobody hands out more
 * than 1 << 30 cycles at a time. c->budget is 0 meanwhile. */
#define NH_CYCLE ((int64_t)1 << 32)
#define NH_LASTS(left) ((left) >= 0)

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
    return where >> 16;
}

/* Belongs to nh_image. */
void nh_image_run(nh_part *p, void *state);

/* From whoever runs the firmware: called where a run may end, when the budget is used up
 * or will be in the next `quiet` cycles, in which the core does nothing but wait; whether
 * it `looks` at registers then, the word that counts apart. What the core does not hear of
 * takes place meanwhile. If it may go on, there is a budget afterwards. pc and x[] are not
 * up to date, and c->retired counts the rest of a block already. `rounds`: it waits in a loop of which it can go
 * through the same rounds another time, so it may be told to leave instead. */
void nh_core_more(nh_part *p, uint64_t quiet, bool looks, bool rounds);

/* Loads and stores with everything that is not aligned RAM, and control
 * registers. A block is charged for as a whole at its start, so the caller takes back
 * what the rest of it costs before (NH_THERE) and pays for it after (NH_REST), when the
 * model may have changed the wait states.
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

/* Whether something else stands at the addresses of the flash than what was found there ahead of time. */
static inline bool nh_moved(const nh_cpu *c) {
    return NH_MAPPED && c->moved;
}
/* The same as nh_at() for code outside of the flash. */
NH_RARE uint32_t nh_image_elsewhere(uint32_t pc);
static inline uint32_t nh_at(const nh_cpu *c, uint32_t pc) {
    uint32_t at = pc - NH_FLASH_BASE;
    if (NH_LIKELY(at < NH_MAP_SIZE && pc % 2 == 0))
        return nh_moved(c) ? (uint32_t)NH_UNKNOWN : nh_image_map[at / 2];
    return nh_image_elsewhere(pc);
}

/* Where in a block an instruction stands: its address, how many instructions of
 * the block are left, itself included, and what they cost: cycles, and how
 * often wait states come on top. */
#define NH_PLACE(at, n, cycles, waits)                                                                                 \
    ((uint64_t)(at) | (uint64_t)(n) << 32 | (uint64_t)(cycles) << 40 | (uint64_t)(waits) << 48)

/* The manner of an access, as part of `how`: it need not be aligned unless `traps` says so; another one of the same
 * instruction came before, so that this one takes place whatever else is due. */
#define NH_ANYWHERE 0x40u
#define NH_FOLLOWS 0x80u
/* `how`: the number of bytes, and the manner. */
NH_RARE nh_got nh_image_load(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how);
/* The same in a loop that does little else than ask: its caller has hardly any registers to lose. */
#define NH_AWAITED 0x20u
nh_got nh_image_poll(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how);
/* `how`: NH_CALM too. `value` has no bits beyond the bytes. */
NH_RARE nh_got nh_image_store(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how,
                              uint32_t value);
/* From the start of a store to that of the next instruction that anybody outside of the core
 * could notice, a read of the word that counts left aside: cycles, and how often wait states
 * come on top, both at the least. A store often makes something due for other parts. If they
 * have all their turns until then at once, the core does not have to stop for each. Nothing if
 * the stack may grow before the next place where a run may end: nobody has a turn before that. */
#define NH_CALM(cycles, waits) ((uint32_t)(cycles) << 8 | (uint32_t)(waits) << 16)
NH_RARE nh_got nh_image_csr(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, int csr, nh_csr_op op, uint32_t value,
                            bool write);
/* Leaves a block in front of the instruction at `place`. */
NH_RARE int64_t nh_image_undo(nh_cpu *c, int64_t left, uint64_t place);
/* What is left after nh_core_more(). */
NH_RARE int64_t nh_image_more(nh_part *p, nh_cpu *c, int64_t left);
NH_RARE int64_t nh_image_wait(nh_part *p, nh_cpu *c, int64_t left, uint64_t quiet, bool looks);

/* Memory at any address of the host. */
typedef struct __attribute__((packed, may_alias)) nh_halfword {
    uint16_t v;
} nh_halfword;
typedef struct __attribute__((packed, may_alias)) nh_word {
    uint32_t v;
} nh_word;
typedef struct __attribute__((packed, may_alias)) nh_words {
    uint64_t v;
} nh_words;
#define NH_RAM1(at) (*(uint8_t *)(at))
#define NH_RAM2(at) (((nh_halfword *)(at))->v)
#define NH_RAM4(at) (((nh_word *)(at))->v)
static inline uint32_t nh_peek(const uint8_t *from, uint32_t bytes) {
    return bytes == 4 ? NH_RAM4(from) : bytes == 2 ? NH_RAM2(from) : NH_RAM1(from);
}

/* The number of the cycle in which so much is left, and what the word that counts is in it. */
static inline uint64_t nh_cycle(const nh_cpu *c, int64_t left) {
    return (uint64_t)(c->target - 1 - (left >> 32));
}
static inline uint32_t nh_count(const nh_cpu *c, int64_t left) {
    return c->last - (uint32_t)(left >> 32);
}
/* What the model has said of a register, NULL if nothing. */
static inline const struct nh_known *nh_known(const nh_cpu *c, uint64_t access) {
    for (const struct nh_known *k = c->known, *end = k + c->steady; k < end; k++)
        if (k->access == access)
            return k;
    return NULL;
}
/* The same if it shows bytes of the state, which stand at the end of the result. */
static inline const struct nh_shown *nh_shown(const nh_cpu *c, uint64_t access) {
    if (!c->showed)
        return NULL;
    for (const struct nh_shown *s = c->shown, *end = s + NH_KNOWN; s < end; s++)
        if (s->access == access)
            return s;
    return NULL;
}
static inline uint32_t nh_show(const nh_cpu *c, const struct nh_shown *s) {
    return nh_peek((const uint8_t *)c + s->from, s->width);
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
/* The zeros in front of the highest one, of the amount if it is `sign`ed. */
/* What a jump to pc takes more: to an instruction of 4 bytes that begins in the middle of a word. */
NH_RARE uint32_t nh_image_across(const nh_cpu *c, uint32_t pc);
static inline int64_t nh_across(const nh_cpu *c, uint32_t pc) {
    return NH_TAKES_ACROSS && pc % 4 == 2 ? nh_image_across(c, pc) : 0;
}

static inline uint32_t nh_zeros(uint32_t value, bool sign) {
    uint32_t amount = sign && value >> 31 ? 0 - value : value;
    return amount ? (uint32_t)__builtin_clz(amount) : 32;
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
#if NH_CACHE_LINES
typedef NH_CACHE(NH_CACHE_LINES) nh_lines;
static inline nh_lines *nh_lines_of(nh_cpu *c) {
    return (nh_lines *)(void *)((uint8_t *)c + c->cache);
}
#if NH_DATA_LINES
typedef NH_CACHE(NH_DATA_LINES) nh_data;
static inline nh_data *nh_data_of(nh_cpu *c) {
    return (nh_data *)(void *)((uint8_t *)c + c->data_cache);
}
#define NH_DATA                                                                                                        \
    nh_data *const data_lines = nh_data_of(c);                                                                         \
    uint32_t data_line = UINT32_MAX;                                                                                   \
    (void)data_lines, (void)data_line;
#define NH_DATA_ANEW data_line = UINT32_MAX;
#else
#define NH_DATA
#define NH_DATA_ANEW
#define data_lines lines
#define data_line line
#endif
/* Of one of the two: whether a line is there, as far as can be told at once, and that it is used. */
#define NH_LIKELY_AT(all, n) (all)->likely[(n) % (sizeof(all)->likely / sizeof *(all)->likely)]
#define NH_HOLDS(all, n) ((all)->holds[NH_LIKELY_AT(all, n)] == (n) + 1)
/* Where the oldest line goes first, it does not matter which was used. */
#define NH_USED(all, n) (void)((all)->used[NH_LIKELY_AT(all, n)] = ++(all)->turn)
#if NH_CACHE_OLDEST
#define NH_USED_CODE(all, n) (void)0
#else
#define NH_USED_CODE NH_USED
#endif
#if NH_DATA_LINES ? NH_DATA_OLDEST : NH_CACHE_OLDEST
#define NH_USED_DATA(all, n) (void)0
#else
#define NH_USED_DATA NH_USED
#endif
/* Puts a line where one goes: what that costs, 0 if it was there. If it was not and nothing is `left`,
 * it does not come yet. */
#define NH_NOT_YET UINT32_MAX
NH_RARE uint32_t nh_image_fill(const nh_cpu *c, nh_lines *all, uint32_t n, bool left);

/* A function whose code is all in RAM needs none. `line` is the one that was used last, unless the model
 * has had a turn since. */
#define NH_LINES                                                                                                       \
    nh_lines *const lines = nh_lines_of(c);                                                                            \
    uint32_t line = UINT32_MAX;                                                                                        \
    (void)lines, (void)line;                                                                                           \
    NH_DATA
#define NH_LINES_ANEW                                                                                                  \
    line = UINT32_MAX;                                                                                                 \
    NH_DATA_ANEW
#define NH_USE(n)                                                                                                      \
    NH_USED_CODE(lines, n);                                                                                            \
    line = n;
#define NH_USE_DATA(n)                                                                                                 \
    NH_USED_DATA(data_lines, n);                                                                                       \
    data_line = n;
/* What so many bytes at a place of the flash cost that are read as data. */
NH_RARE uint32_t nh_image_read(nh_cpu *c, uint32_t from, uint32_t bytes);
/* The same for those at `from`, all of them in line n. */
#define NH_READ(n, from, bytes)                                                                                        \
    if (c->bare) {                                                                                                     \
        left -= c->bare;                                                                                               \
    } else if (data_line != (n)) {                                                                                     \
        if (NH_LIKELY(NH_HOLDS(data_lines, n)))                                                                        \
            NH_USED_DATA(data_lines, n);                                                                               \
        else                                                                                                           \
            left -= nh_image_read(c, from, bytes) * NH_CYCLE;                                                          \
        data_line = n;                                                                                                 \
    }
/* The instruction at `at` is fetched from this line. A run may end in front of it if the line has to
 * come, so that the core does not get far ahead. */
#define NH_LINE(n, at)                                                                                                 \
    if (line != (n)) {                                                                                                 \
        if (NH_LIKELY(NH_HOLDS(lines, n))) {                                                                           \
            NH_USED_CODE(lines, n);                                                                                    \
        } else {                                                                                                       \
            uint32_t cost_ = nh_image_fill(c, lines, n, NH_LASTS(NH_THERE(at)));                                       \
            left -= cost_ == NH_NOT_YET ? 0 : (int64_t)cost_ * NH_CYCLE;                                               \
            if (cost_ && !NH_LASTS(NH_THERE(at))) {                                                                    \
                place = at;                                                                                            \
                goto missed;                                                                                           \
            }                                                                                                          \
        }                                                                                                              \
        line = n;                                                                                                      \
    }
#else
#define NH_LINES
#define NH_LINES_ANEW
#endif

#define NH_ENTER                                                                                                       \
    uint8_t *const ram = NH_CALL(ram)(c);                                                                              \
    uint8_t *f0, *f1;                                                                                                  \
    uint64_t place;                                                                                                    \
    uint32_t pc = c->pc, none;                                                                                         \
    bool interpret = false;                                                                                            \
    NH_LINES(void) p, (void)ram, (void)f0, (void)f1, (void)place, (void)none;

#define NH_COST(n, cycles, waits) ((cycles) * NH_CYCLE - (n) + (waits) * c->charge)
/* What the block costs from the instruction at `place` on, and what is left in front of that. */
#define NH_REST(place) ((int64_t)((place) >> 40 & 0xff) * NH_CYCLE + (int64_t)((place) >> 48 & 0xff) * c->charge)
#define NH_THERE(place) (left + NH_REST(place))

/* In front of an instruction of which the one before says something, for which nothing is translated. */
#define NH_LEAVE_WITHIN(at, says)                                                                                      \
    {                                                                                                                  \
        c->within = says;                                                                                              \
        interpret = nh_at(c, at) == NH_INSIDE;                                                                         \
        NH_LEAVE(at)                                                                                                   \
    }
#define NH_LEAVE(at)                                                                                                   \
    {                                                                                                                  \
        pc = at;                                                                                                       \
        goto leave;                                                                                                    \
    }

/* Goes to where a run may end: the start of a block, or what a register points to. All that
 * comes with it stands in one place of the function, NH_FIND, or it would take long to compile. */
#define NH_GO(to)                                                                                                      \
    {                                                                                                                  \
        pc = to;                                                                                                       \
        goto go;                                                                                                       \
    }
#define NH_FIND(function)                                                                                              \
    if (!NH_LASTS(left) && !NH_LASTS(left = nh_image_more(p, c, left)))                                                \
        goto leave;                                                                                                    \
    if (pc - NH_FLASH_BASE >= NH_MAP_SIZE || pc % 2)                                                                   \
        goto leave; /* what called this looks further */                                                               \
    where = nh_image_map[(pc - NH_FLASH_BASE) / 2];                                                                    \
    if (nh_function_of(where) != (function))                                                                           \
        goto leave;

/* A jump on a chip without C that does not hit a whole instruction. */
#define NH_WHOLE(target, at)                                                                                           \
    if ((target) & 2) {                                                                                                \
        place = at;                                                                                                    \
        goto strange;                                                                                                  \
    }

/* A floating-point instruction while the unit is off or has registers to save. */
#define NH_UNIT(at)                                                                                                    \
    if (__builtin_expect(c->no_float != 0, 0)) {                                                                       \
        place = at;                                                                                                    \
        goto strange;                                                                                                  \
    }

/* A division by 0 while the model wants to hear of it. */
#define NH_DIVISOR(value, at)                                                                                          \
    if (__builtin_expect((value) == 0, 0) && c->traps & NH_TRAP_DIVISION) {                                            \
        place = at;                                                                                                    \
        goto strange;                                                                                                  \
    }

/* The stack pointer goes below its limit while the model watches that. */
#define NH_LIMIT(value, at)                                                                                            \
    if (__builtin_expect(c->traps & NH_TRAP_STACK, 0) && (value) < c->x[NH_LIMIT_REGISTER]) {                          \
        place = at;                                                                                                    \
        goto strange;                                                                                                  \
    }

#define NH_BLOCK(at, n, cycles, waits)                                                                                 \
    if (__builtin_expect(!NH_LASTS(left), 0))                                                                          \
        NH_GO(at)                                                                                                      \
    left -= NH_COST(n, cycles, waits);

/* A block in RAM. If it is not `still` what it was, it is for the interpreter. */
#define NH_COPIED(at, still)                                                                                           \
    if (__builtin_expect(!NH_LASTS(left), 0))                                                                          \
        NH_GO(at)                                                                                                      \
    if (__builtin_expect(!(still), 0)) {                                                                               \
        interpret = true;                                                                                              \
        NH_LEAVE(at)                                                                                                   \
    }
/* What stands so far into the RAM */
#define NH_COPY8(at) (((nh_words *)(ram + (at)))->v)
/* One of its instructions that may change those behind it: also for the interpreter. */
#define NH_ALONE(at)                                                                                                   \
    {                                                                                                                  \
        place = at;                                                                                                    \
        goto strange;                                                                                                  \
    }
/* The same if so many bytes from an address on belong to the block. */
#define NH_APART(address, span, start, end, at)                                                                        \
    if (__builtin_expect((address) - (start) + (span) - 1 < (end) - (start) + (span) - 1, 0))                          \
    NH_ALONE(at)
#define NH_COPY2(at) (uint32_t) NH_RAM2(ram + (at))
#define NH_COPY4(at) NH_RAM4(ram + (at))

/* The guard of an instruction holds, and it takes so much longer. */
#define NH_TAKEN(cycles, waits) left -= NH_COST(0, cycles, waits);

#define NH_STACK(sp)                                                                                                   \
    if (sp < c->sp_min)                                                                                                \
        c->sp_min = sp;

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

/* What a load or a store at a register of the chip takes beyond one in RAM: by the bus of its address if the package
 * tells them apart (`bus`), and there it may be less than nothing. */
#define NH_UNITS (NH_BUSES || NH_UNIT_LOAD)
#if NH_BUSES
typedef struct nh_bus {
    uint32_t base, bytes;
    int32_t load, store;
} nh_bus;
static inline int32_t nh_unit(uint32_t address, bool store) {
    static const nh_bus buses[] = {NH_BUS_LIST};
    for (uint32_t i = 0; i < NH_BUSES; i++)
        if (address - buses[i].base < buses[i].bytes)
            return store ? buses[i].store : buses[i].load;
    return store ? NH_UNIT_STORE : NH_UNIT_LOAD;
}
#else
static inline int32_t nh_unit(uint32_t address, bool store) {
    return (void)address, store ? NH_UNIT_STORE : NH_UNIT_LOAD;
}
#endif
static inline int32_t nh_unit_load(uint32_t address) {
    return nh_unit(address, false);
}

#define NH_OUT(call, place)                                                                                            \
    nh_got got_ = call;                                                                                                \
    NH_LINES_ANEW                                                                                                      \
    left = got_.left;                                                                                                  \
    if (got_.value & NH_REFUSED)                                                                                       \
        goto refused;                                                                                                  \
    left -= NH_REST(place);
#define NH_OUT_LOAD(to, type, bytes, address, place, manner)                                                           \
    {                                                                                                                  \
        NH_OUT((manner) & NH_AWAITED ? nh_image_poll(p, c, NH_THERE(place), place, address, (bytes) | (manner))        \
                                     : nh_image_load(p, c, NH_THERE(place), place, address, (bytes) | (manner)),       \
               place)                                                                                                  \
        to = (uint32_t)(type)got_.value;                                                                               \
    }
/* Whether it is the word that counts, and the model need not be asked for it. */
#define NH_COUNTS(bytes, address, place)                                                                               \
    (!NH_ASK && (bytes) == 4 && (address) == c->counter && NH_LASTS(NH_THERE(place)))
#define NH_TELL(to, place)                                                                                             \
    {                                                                                                                  \
        to = nh_count(c, NH_THERE(place));                                                                             \
        left -= nh_unit_load(c->counter) * NH_CYCLE;                                                                   \
    }
#define NH_LOAD(to, type, bytes, address, place, manner)                                                               \
    {                                                                                                                  \
        uint32_t a_ = address, o_ = a_ - NH_RAM_BASE;                                                                  \
        if (__builtin_expect(NH_FITS##bytes(o_), 1))                                                                   \
            to = (uint32_t)(type)NH_RAM##bytes(ram + o_);                                                              \
        else if (NH_COUNTS(bytes, a_, place))                                                                          \
            NH_TELL(to, place)                                                                                         \
        else                                                                                                           \
            NH_OUT_LOAD(to, type, bytes, a_, place, manner)                                                            \
    }

/* The same where that word is likely: in a loop that waits, or at an address known ahead of time. */
#define NH_POLL(to, type, bytes, address, place, manner)                                                               \
    {                                                                                                                  \
        uint32_t w_ = address;                                                                                         \
        if (NH_COUNTS(bytes, w_, place))                                                                               \
            NH_TELL(to, place)                                                                                         \
        else                                                                                                           \
            NH_LOAD(to, type, bytes, w_, place, manner)                                                                \
    }

#define NH_OUT_STORE(bytes, address, from, place, calm, manner)                                                        \
    {                                                                                                                  \
        NH_OUT(                                                                                                        \
            nh_image_store(p, c, NH_THERE(place), place, address, (bytes) | (calm) | (manner), NH_LOW##bytes(from)),   \
            place)                                                                                                     \
    }
#define NH_STORE(bytes, address, from, place, calm, manner)                                                            \
    {                                                                                                                  \
        uint32_t a_ = address, o_ = a_ - NH_RAM_BASE;                                                                  \
        if (__builtin_expect(NH_FITS##bytes(o_), 1))                                                                   \
            NH_PUT##bytes(ram + o_, from);                                                                             \
        else                                                                                                           \
            NH_OUT_STORE(bytes, a_, from, place, calm, manner)                                                         \
    }
#define NH_LOW1(from) (uint8_t)(from)
#define NH_LOW2(from) (uint16_t)(from)
#define NH_LOW4(from) from
#define NH_PUT1(at, from) NH_RAM1(at) = (uint8_t)(from)
#define NH_PUT2(at, from) NH_RAM2(at) = (uint16_t)(from)
#define NH_PUT4(at, from) NH_RAM4(at) = from

#define NH_CSR(to, csr, op, from, write, place)                                                                        \
    {                                                                                                                  \
        NH_OUT(nh_image_csr(p, c, NH_THERE(place), place, csr, op, from, write), place)                                \
        to = (uint32_t)got_.value;                                                                                     \
    }

/* ------------------------------------------------------ loops that only wait
 *
 * Firmware waits in loops that read registers and compare, and may count rounds.
 * src/aot/rounds.rs finds such loops and writes, where a round begins, what the
 * values in there will be in the rounds to come: straight lines, if the model
 * has said so of the registers (nh_core_steady() and its like). From
 * that follows how many rounds are sure to go the same way, before the run ends too.
 * They are left out, and registers get the values that they would have had after them. If
 * there is no line for one of these, the last round is carried out instead.
 */

/* A value: now, and what is added to it with each round. Both are numbers of 32 bits; each has
 * a word of its own because compilers would keep the two in one register. */
typedef struct nh_line {
    uint64_t at, step;
} nh_line;
static inline nh_line nh_line_of(uint32_t at, uint32_t step) {
    return (nh_line){at, step};
}

typedef struct nh_wait {
    int64_t left;    /* where the next round begins */
    uint32_t length; /* of a round, in cycles */
    uint32_t rounds; /* that are sure to go the same way, as far as is known */
    uint32_t units;  /* cycles so far that loads took longer, or less, because they found no memory */
    bool looks;      /* at registers of the chip, see nh_core_more() */
} nh_wait;

/* Looking ahead costs as much as some rounds. If it was in vain, it is not done in the next
 * `pause` ones, and twice as many after the next time in vain. A loop begins with registers of
 * which the model has said nothing yet, so the first pause is short. `units` is how many cycles the
 * loads of a round take on top because they go to registers of the chip, as far as is known: that shows when it is
 * looked at, and if it was another number, that was in vain. It counts modulo 2^32, for it may be less than nothing. */
typedef struct nh_again {
    uint32_t pause, next, units;
} nh_again;
#define NH_AT_ONCE ((nh_again){0, 1, 0})

static inline nh_wait nh_ahead(const nh_cpu *c, int64_t left, uint32_t cycles, uint32_t waits, nh_again again) {
    uint32_t length = cycles + waits * c->wait + again.units;
    if (length - 1 >= 1u << 16)
        __builtin_unreachable(); /* it is a small number and not 0 */
    return (nh_wait){left, length, UINT32_MAX, 0, false};
}

static inline bool nh_worth(nh_again *again) {
    if (again->pause) {
        again->pause--;
        return false;
    }
    return !NH_ASK;
}
static inline nh_again nh_in_vain(nh_again again) {
    return (nh_again){again.next, again.next < 16 ? 2 * again.next : 16, again.units};
}
#define NH_WORTH(again) nh_worth(&(again))

/* Leaves rounds out, at the end of all that is written about them; `last` is 1 if the last of
 * those that are sure has to be carried out. */
#define NH_SKIP(n, cycles, waits, last, again)                                                                         \
    uint32_t skipped = 0;                                                                                              \
    if (NH_UNITS && w.units != again.units) {                                                                          \
        again.units = w.units;                                                                                         \
        w.rounds = 0;                                                                                                  \
    }                                                                                                                  \
    if (w.rounds > (last)) {                                                                                           \
        int64_t quiet = (int64_t)((uint64_t)w.rounds * w.length);                                                      \
        if (NH_LIKELY(left >> 32 >= quiet)) {                                                                          \
            skipped = w.rounds - (last);                                                                               \
        } else {                                                                                                       \
            left = nh_image_wait(p, c, left, (uint64_t)quiet, w.looks);                                                \
            skipped = nh_skipped(&w, left, last);                                                                      \
        }                                                                                                              \
        left -= skipped * (NH_COST(n, cycles, waits) + (int32_t)again.units * NH_CYCLE);                               \
    }                                                                                                                  \
    again = w.rounds ? (nh_again){0, 1, again.units} : nh_in_vain(again);

/* As many of them as end while something is left. */
static inline uint32_t nh_skipped(const nh_wait *w, int64_t left, uint32_t last) {
    if (!NH_LASTS(left))
        return 0;
    uint32_t whole = (uint32_t)(left >> 32) / w->length;
    uint32_t rounds = whole < w->rounds ? whole : w->rounds;
    return rounds > last ? rounds - last : 0;
}
/* What it was in the last of `rounds` rounds. */
static inline uint32_t nh_last(nh_line l, uint32_t rounds) {
    return (uint32_t)l.at + (uint32_t)l.step * (rounds - 1);
}

static inline nh_line nh_fixed(uint32_t v) {
    return nh_line_of(v, 0);
}
static inline nh_line nh_sum(nh_line a, nh_line b) {
    return nh_line_of((uint32_t)(a.at + b.at), (uint32_t)(a.step + b.step));
}
static inline nh_line nh_difference(nh_line a, nh_line b) {
    return nh_line_of((uint32_t)(a.at - b.at), (uint32_t)(a.step - b.step));
}
static inline nh_line nh_times(nh_line a, uint32_t b) {
    return nh_line_of((uint32_t)a.at * b, (uint32_t)a.step * b);
}
/* For everything that does not make a line of a line. */
static inline uint32_t nh_only(nh_wait *w, nh_line l) {
    w->rounds = l.step ? 0 : w->rounds;
    return (uint32_t)l.at;
}

/* An instruction of the round stands in RAM, and maybe it has changed. */
static inline void nh_still(nh_wait *w, uint32_t is, uint32_t was) {
    w->rounds = is == was ? w->rounds : 0;
}

/* What a load finds in the rounds to come, except for the word that counts. */
typedef struct nh_sight {
    uint32_t value;
    uint32_t rounds; /* that are sure to find it */
    bool looks;
    bool unit; /* it is no memory */
} nh_sight;
/* Beside the number of bytes: if they are in flash, their lines are among those that the round uses. */
#define NH_HELD 0x100
/* `first`: the cycle in which the next one begins; `length`: from one to the next. */
NH_RARE nh_sight nh_image_look(const nh_cpu *c, uint32_t address, int bytes, uint64_t first, uint32_t length);

/* A load that begins so many cycles after the round. */
static inline nh_line nh_look(const nh_cpu *c, nh_wait *w, uint32_t address, int bytes, uint32_t after) {
    after += w->units;
    if (bytes == 4 && address == c->counter) {
        w->units += (uint32_t)nh_unit_load(address);
        return nh_line_of(nh_count(c, w->left) + after, w->length);
    }
    nh_sight s = nh_image_look(c, address, bytes, nh_cycle(c, w->left) + after, w->length);
    w->rounds = s.rounds < w->rounds ? s.rounds : w->rounds;
    w->looks = w->looks || s.looks;
    w->units += s.unit ? (uint32_t)nh_unit_load(address) : 0;
    return nh_fixed(s.value);
}

/* The rounds end at the latest when `l`, which is within these bounds now, leaves
 * them or passes the end of the numbers. */
static inline void nh_between(nh_wait *w, nh_line l, uint32_t low, uint32_t high) {
    uint32_t at = (uint32_t)l.at, step = (uint32_t)l.step;
    if (step) {
        uint32_t more = step >> 31 ? (at - low) / (0 - step) : (high - at) / step;
        w->rounds = more < w->rounds ? more + 1 : w->rounds;
    }
}
/* They go on as long as a < b, or if not `below`, as long as a >= b. */
static inline void nh_while_below(nh_wait *w, nh_line a, nh_line b, bool below) {
    if ((a.at < b.at) != below || (a.step && b.step))
        w->rounds = 0;
    else if (a.step)
        nh_between(w, a, below ? 0 : (uint32_t)b.at, below ? (uint32_t)b.at - 1 : UINT32_MAX);
    else
        nh_between(w, b, below ? (uint32_t)a.at + 1 : 0, below ? UINT32_MAX : (uint32_t)a.at);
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

/* They go on as long as this stays what it was. */
static inline void nh_while(nh_wait *w, bool is, bool was) {
    w->rounds = is == was ? w->rounds : 0;
}
/* 1 or 0, and the rounds end when that changes: whether the two are equal and so on, or if not
 * `as_is`, whether they are not. */
static inline nh_line nh_if_equal(nh_wait *w, nh_line a, nh_line b, bool as_is) {
    bool now = a.at == b.at;
    nh_while_equal(w, a, b, now);
    return nh_fixed(now == as_is);
}
static inline nh_line nh_if_below(nh_wait *w, nh_line a, nh_line b, bool as_is) {
    bool now = a.at < b.at;
    nh_while_below(w, a, b, now);
    return nh_fixed(now == as_is);
}
static inline nh_line nh_if_less(nh_wait *w, nh_line a, nh_line b, bool as_is) {
    bool now = (int32_t)(uint32_t)a.at < (int32_t)(uint32_t)b.at;
    nh_while_less(w, a, b, now);
    return nh_fixed(now == as_is);
}
/* The flags that a - b leaves. */
static inline void nh_compared(nh_wait *w, nh_line a, nh_line b, nh_line *n, nh_line *z, nh_line *c, nh_line *v) {
    uint32_t less = (uint32_t)nh_if_less(w, a, b, true).at;
    *n = nh_if_less(w, nh_difference(a, b), nh_fixed(0), true);
    *z = nh_if_equal(w, a, b, true);
    *c = nh_if_below(w, a, b, false);
    *v = nh_fixed(less ^ (uint32_t)n->at); /* a < b is N != V */
}

#endif
