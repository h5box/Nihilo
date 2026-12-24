/* interp.c - runs firmware: calls what src/aot.rs translated, and does the rest
 * one instruction at a time. See interp.h. */
#include "interp.h"

/* ---------------------------------------------------------------- decoding */

/* Bits `high` to `low` of v, moved to `to`. */
static uint32_t bits(uint32_t v, int high, int low, int to) {
    return (v >> low & ((2u << (high - low)) - 1)) << to;
}
/* The lowest `width` bits as a signed number. */
static uint32_t extend(uint32_t v, int width) {
    return (uint32_t)((int32_t)(v << (32 - width)) >> (32 - width));
}

/* Opcodes, with the lowest two bits that all 4-byte instructions have set. */
enum {
    LOAD = 0x03,
    FENCE = 0x0f,
    MATH_IMM = 0x13,
    AUIPC = 0x17,
    STORE = 0x23,
    MATH = 0x33,
    LUI = 0x37,
    BRANCH = 0x63,
    JALR = 0x67,
    JAL = 0x6f,
    SYSTEM = 0x73,
    EBREAK_WORD = 0x00100073,
};
enum { ADD = 0, SLL = 1, SLT = 2, SLTU = 3, XOR = 4, SR = 5, OR = 6, AND = 7 };

static uint32_t type_i(uint32_t opcode, uint32_t function, uint32_t rd, uint32_t rs1, uint32_t imm) {
    return imm << 20 | rs1 << 15 | function << 12 | rd << 7 | opcode;
}
static uint32_t type_r(uint32_t function, uint32_t rd, uint32_t rs1, uint32_t rs2) {
    return rs2 << 20 | rs1 << 15 | function << 12 | rd << 7 | MATH;
}
static uint32_t store_word(uint32_t rs2, uint32_t rs1, uint32_t imm) {
    return bits(imm, 11, 5, 25) | rs2 << 20 | rs1 << 15 | 2 << 12 | bits(imm, 4, 0, 7) | STORE;
}
static uint32_t branch_zero(uint32_t function, uint32_t rs1, uint32_t imm) {
    uint32_t high = bits(imm, 12, 12, 31) | bits(imm, 10, 5, 25);
    return high | rs1 << 15 | function << 12 | bits(imm, 4, 1, 8) | bits(imm, 11, 11, 7) | BRANCH;
}
static uint32_t jump(uint32_t rd, uint32_t imm) {
    uint32_t high = bits(imm, 20, 20, 31) | bits(imm, 10, 1, 21);
    return high | bits(imm, 11, 11, 20) | bits(imm, 19, 12, 12) | rd << 7 | JAL;
}

/* c.srli, c.srai, c.andi and the four with two registers. */
static uint32_t expand_math(uint32_t h, uint32_t rd, uint32_t rs2) {
    static const uint8_t function[4] = {ADD, XOR, OR, AND};
    uint32_t high = bits(h, 12, 12, 0), amount = bits(h, 6, 2, 0), which = bits(h, 11, 10, 0);
    if (which == 2)
        return type_i(MATH_IMM, AND, rd, rd, extend(high << 5 | amount, 6));
    if (high)
        return 0;
    if (which < 2)
        return type_i(MATH_IMM, SR, rd, rd, amount | which << 10);
    which = bits(h, 6, 5, 0);
    return type_r(function[which], rd, rd, rs2) | (which == 0 ? 1u << 30 : 0);
}

/* The 4-byte instruction that a 2-byte one stands for, 0 if there is none. */
static uint32_t expand(uint32_t h) {
    uint32_t x = 8 + bits(h, 4, 2, 0), y = 8 + bits(h, 9, 7, 0), d = bits(h, 11, 7, 0), s = bits(h, 6, 2, 0);
    uint32_t imm6 = extend(bits(h, 12, 12, 5) | s, 6), imm;
    switch ((h & 3) << 3 | h >> 13) {
    case 000: /* c.addi4spn */
        imm = bits(h, 12, 11, 4) | bits(h, 10, 7, 6) | bits(h, 6, 6, 2) | bits(h, 5, 5, 3);
        return imm ? type_i(MATH_IMM, ADD, x, 2, imm) : 0;
    case 002: /* c.lw */
    case 006: /* c.sw */
        imm = bits(h, 12, 10, 3) | bits(h, 6, 6, 2) | bits(h, 5, 5, 6);
        return h >> 13 == 2 ? type_i(LOAD, 2, x, y, imm) : store_word(x, y, imm);
    case 010: /* c.addi */
        return type_i(MATH_IMM, ADD, d, d, imm6);
    case 011: /* c.jal */
    case 015: /* c.j */
        imm = bits(h, 12, 12, 11) | bits(h, 11, 11, 4) | bits(h, 10, 9, 8) | bits(h, 8, 8, 10);
        imm |= bits(h, 7, 7, 6) | bits(h, 6, 6, 7) | bits(h, 5, 3, 1) | bits(h, 2, 2, 5);
        return jump(h >> 13 == 1, extend(imm, 12));
    case 012: /* c.li */
        return type_i(MATH_IMM, ADD, d, 0, imm6);
    case 013: /* c.addi16sp, c.lui */
        if (imm6 == 0)
            return 0;
        imm = bits(h, 12, 12, 9) | bits(h, 6, 6, 4) | bits(h, 5, 5, 6) | bits(h, 4, 3, 7) | bits(h, 2, 2, 5);
        return d == 2 ? type_i(MATH_IMM, ADD, 2, 2, extend(imm, 10)) : imm6 << 12 | d << 7 | LUI;
    case 014:
        return expand_math(h, y, x);
    case 016: /* c.beqz */
    case 017: /* c.bnez */
        imm = bits(h, 12, 12, 8) | bits(h, 11, 10, 3) | bits(h, 6, 5, 6) | bits(h, 4, 3, 1) | bits(h, 2, 2, 5);
        return branch_zero(h >> 13 & 1, y, extend(imm, 9));
    case 020: /* c.slli */
        return h >> 12 & 1 ? 0 : type_i(MATH_IMM, SLL, d, d, s);
    case 022: /* c.lwsp */
        imm = bits(h, 12, 12, 5) | bits(h, 6, 4, 2) | bits(h, 3, 2, 6);
        return d ? type_i(LOAD, 2, d, 2, imm) : 0;
    case 024: /* c.jr, c.mv, c.ebreak, c.jalr, c.add */
        if (s)
            return type_r(ADD, d, h >> 12 & 1 ? d : 0, s);
        if (d)
            return type_i(JALR, 0, h >> 12 & 1, d, 0);
        return h >> 12 & 1 ? EBREAK_WORD : 0;
    case 026: /* c.swsp */
        return store_word(s, 2, bits(h, 12, 9, 2) | bits(h, 8, 7, 6));
    default:
        return 0;
    }
}

/* ------------------------------------------------------------------ memory */

static bool in_flash(uint32_t address) {
    return address - NH_FLASH_BASE < NH_FLASH_SIZE;
}
static bool in_ram(uint32_t address) {
    return address - NH_RAM_BASE < NH_RAM_SIZE;
}

static uint32_t get(const uint8_t *from, int bytes) {
    uint32_t value = 0;
    memcpy(&value, from, (size_t)bytes);
    return value;
}
static uint32_t low(uint32_t value, int bytes) {
    return value & UINT32_MAX >> (32 - 8 * bytes);
}

static bool aligned(uint32_t address, int bytes) {
    return (address & (uint32_t)(bytes - 1)) == 0;
}

/* The cycle that c->budget stands for. */
static uint64_t present(const nh_cpu *c) {
    return (uint64_t)(c->target - c->budget);
}

/* Whether the model has said what a read gives in this cycle, except that it shows bytes of the state. */
static inline bool known_in(const nh_cpu *c, uint64_t cycle, uint32_t address, int bytes, uint32_t *value) {
    if (address == c->counter && bytes == 4) {
        *value = c->counted + (uint32_t)cycle;
        return true;
    }
    const struct nh_known *known = nh_known(c, nh_access(address, bytes));
    if (!known || cycle >= known->until)
        return false;
    *value = known->value;
    return true;
}
/* Whether it has said so in any way. */
static inline bool foreseen(const nh_cpu *c, uint64_t cycle, uint32_t address, int bytes, uint32_t *value) {
    const struct nh_shown *shown = nh_shown(c, nh_access(address, bytes));
    if (!shown)
        return known_in(c, cycle, address, bytes, value);
    *value = nh_show(c, shown);
    return true;
}

static void keep_steady(nh_cpu *c, uint64_t access, uint32_t value) {
    uint64_t now = present(c), until = c->stays < NH_NEVER - now ? now + c->stays : NH_NEVER;
    const struct nh_known *known = nh_known(c, access);
    if (!known && c->steady == NH_KNOWN)
        c->steady = 0;
    c->known[known ? known - c->known : c->steady++] = (struct nh_known){access, until, value};
}

/* Keeps what the model has said of the register that it has just read. */
static void remember(nh_cpu *c, uint32_t address, int bytes, uint32_t value) {
    if (c->counts && bytes == 4) {
        c->counter = address;
        c->counted = value - (uint32_t)present(c);
    } else if (c->showing.width) {
        uint32_t size = (uint32_t)bytes, width = c->showing.width < size ? c->showing.width : size;
        c->shown[c->shows] = (struct nh_shown){nh_access(address, bytes), c->showing.from, width};
        c->shows = (c->shows + 1) % NH_KNOWN;
    } else if (c->stays) {
        keep_steady(c, nh_access(address, bytes), value);
    }
}

NH_RARE nh_sight nh_image_look(const nh_cpu *c, uint32_t address, int bytes, uint64_t first, uint32_t length) {
    const struct nh_shown *shown = nh_shown(c, nh_access(address, bytes));
    if (shown)
        return (nh_sight){nh_show(c, shown), UINT32_MAX, true};
    const struct nh_known *known = nh_known(c, nh_access(address, bytes));
    if (known) {
        uint64_t rounds = known->until > first ? (known->until - first - 1) / length + 1 : 0;
        return (nh_sight){known->value, rounds < UINT32_MAX ? (uint32_t)rounds : UINT32_MAX, true};
    }
    if (!aligned(address, bytes) || !(in_ram(address) || in_flash(address)))
        return (nh_sight){0, 0, false};
    const uint8_t *from = in_ram(address) ? NH_CALL(ram)((void *)(uintptr_t)c) + (address - NH_RAM_BASE)
                                          : nh_image_flash + (address - NH_FLASH_BASE);
    return (nh_sight){nh_peek(from, (uint32_t)bytes), UINT32_MAX, false};
}

/* The model is asked at c->budget. */
static uint32_t answer(nh_part *p, nh_cpu *c, uint32_t address, int bytes) {
    c->stays = c->counts = c->showing.width = 0;
    return low(NH_CALL(read)(p, c, address, bytes), bytes);
}
/* The same if it has not said before what it will be. */
static inline uint32_t ask_anew(nh_part *p, nh_cpu *c, uint32_t address, int bytes) {
    uint32_t value = answer(p, c, address, bytes);
    if (c->stays || c->counts || c->showing.width)
        remember(c, address, bytes, value);
    else
        c->steady = 0; /* the read may have had an effect */
    return value;
}
static uint32_t ask(nh_part *p, nh_cpu *c, uint32_t address, int bytes) {
    uint32_t expected;
    if (!foreseen(c, present(c), address, bytes, &expected))
        return ask_anew(p, c, address, bytes);
    uint32_t value = NH_ASK ? answer(p, c, address, bytes) : expected;
    if (value != expected)
        nh_fault(p, "0x%08x reads 0x%x, not 0x%x as the model has said", address, value, expected);
    return value;
}

/* An aligned access. One to the SoC model takes place at c->budget. */
static uint32_t load(nh_part *p, nh_cpu *c, uint32_t address, int bytes) {
    if (in_flash(address))
        return get(nh_image_flash + (address - NH_FLASH_BASE), bytes);
    if (in_ram(address))
        return get(NH_CALL(ram)(c) + (address - NH_RAM_BASE), bytes);
    return ask(p, c, address, bytes);
}
static void store(nh_part *p, nh_cpu *c, uint32_t address, int bytes, uint32_t value) {
    if (in_ram(address)) {
        memcpy(NH_CALL(ram)(c) + (address - NH_RAM_BASE), &value, (size_t)bytes);
    } else {
        c->steady = 0;
        NH_CALL(write)(p, c, address, low(value, bytes), bytes);
    }
}
static uint32_t control(nh_part *p, nh_cpu *c, int csr, nh_csr_op op, uint32_t value, bool write) {
    c->steady = 0;
    return NH_CALL(csr)(p, c, csr, op, value, write);
}

/* ------------------------------------------------- on behalf of translated code */

/* The bytes of `how`. */
#define NH_BYTES(how) ((int)((how) & 7))

/* From c->budget to what a translated function counts with, and back. */
static int64_t hand_out(nh_cpu *c) {
    int64_t left = (c->budget - 1) * NH_CYCLE;
    c->budget = 0;
    c->charge = c->wait * NH_CYCLE;
    c->last = c->counted + (uint32_t)c->target - 1;
    return left;
}
static void take_back(nh_cpu *c, int64_t left) {
    c->budget = (left >> 32) + 1;
    c->retired += (uint32_t)left;
}

static uint32_t instructions(uint64_t place) {
    return place >> 32 & 0xff;
}

NH_RARE int64_t nh_image_undo(nh_cpu *c, int64_t left, uint64_t place) {
    c->pc = (uint32_t)place;
    /* Not from `left`: after a call of the SoC model it may count fewer, and
     * would borrow a cycle. */
    c->retired -= instructions(place);
    return NH_THERE(place);
}

/* Brings c->budget up to date for a call. False if it is used up and no other call of the same
 * instruction came before, or if the instruction cannot do what it wants to. */
static bool begin(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, bool possible, bool follows) {
    take_back(c, left);
    if (possible && c->budget <= 0)
        nh_core_more(p, 0, false);
    if (possible && (c->budget > 0 || follows))
        return true;
    c->pc = (uint32_t)place;
    c->retired -= instructions(place);
    return false;
}
static nh_got done(nh_cpu *c, uint64_t value) {
    return (nh_got){hand_out(c), value};
}

/* The functions that follow are in two parts: what happens most often calls nothing, or only once,
 * so that few registers have to be kept. */
static NH_RARE nh_got load_out(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how) {
    uint32_t value;
    int bytes = NH_BYTES(how);
    bool now = !NH_ASK && NH_LEFT(left);
    if (now && known_in(c, nh_cycle(c, left), address, bytes, &value))
        return (nh_got){left, value};
    if (!begin(p, c, left, place, aligned(address, bytes), how & NH_FOLLOWS))
        return done(c, NH_REFUSED);
    /* What lies in RAM or flash does not get here, and nobody had a turn since the model was found to
     * have said nothing. */
    return done(c, now ? ask_anew(p, c, address, bytes) : ask(p, c, address, bytes));
}

NH_RARE nh_got nh_image_load(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how) {
    int bytes = NH_BYTES(how);
    if (in_flash(address) &&
        (aligned(address, bytes) || (how & NH_ANYWHERE && in_flash(address + (uint32_t)bytes - 1))))
        return (nh_got){left, nh_peek(nh_image_flash + (address - NH_FLASH_BASE), (uint32_t)bytes)};
    const struct nh_shown *shown = nh_shown(c, nh_access(address, bytes));
    if (!NH_ASK && NH_LEFT(left) && shown)
        return (nh_got){left, nh_show(c, shown)};
    return load_out(p, c, left, place, address, how);
}

/* What a store does at c->budget, and what others have to do then. */
static inline void put_out(nh_part *p, nh_cpu *c, uint32_t address, uint32_t how, uint32_t value) {
    c->steady = 0;
    NH_CALL(write)(p, c, address, value, NH_BYTES(how));
    if (c->budget > 0 || how >> 8 == 0)
        return;
    uint64_t calm = (how >> 8 & 0xff) + (uint64_t)(how >> 16) * c->wait;
    /* Nothing is known of the word that counts, maybe since this store, which itself takes two cycles. */
    if (c->counter == NH_NO_COUNTER && calm > 2)
        calm = 2;
    nh_core_more(p, calm, false);
}
static NH_RARE nh_got store_out(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how,
                                uint32_t value) {
    bool possible = begin(p, c, left, place, aligned(address, NH_BYTES(how)), how & NH_FOLLOWS);
    if (possible)
        put_out(p, c, address, how, value);
    return done(c, possible ? 0 : NH_REFUSED);
}

NH_RARE nh_got nh_image_store(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how,
                              uint32_t value) {
    if (!NH_LEFT(left) || !aligned(address, NH_BYTES(how)))
        return store_out(p, c, left, place, address, how, value);
    take_back(c, left);
    put_out(p, c, address, how, value);
    return done(c, 0);
}

NH_RARE nh_got nh_image_csr(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, int csr, nh_csr_op op, uint32_t value,
                            bool write) {
    if (!begin(p, c, left, place, true, false))
        return done(c, NH_REFUSED);
    return done(c, control(p, c, csr, op, value, write));
}

NH_RARE int64_t nh_image_wait(nh_part *p, nh_cpu *c, int64_t left, uint64_t quiet, bool looks) {
    take_back(c, left);
    nh_core_more(p, quiet, looks);
    return hand_out(c);
}
NH_RARE int64_t nh_image_more(nh_part *p, nh_cpu *c, int64_t left) {
    return nh_image_wait(p, c, left, 0, false);
}

/* --------------------------------------------------------- one instruction */

typedef enum {
    STAY,   /* something else is due before this instruction */
    GO_ON,  /* with the one behind it */
    JUMPED, /* a place where run() may end */
} outcome;

/* An instruction on its way. */
typedef struct {
    uint32_t word;   /* the 4-byte form, 0 if it is none */
    uint32_t raw;    /* as it stands in memory */
    uint32_t length; /* 0 if there is nothing at this address */
    bool waits;      /* comes from flash */
} fetched;

static fetched fetch(nh_cpu *c) {
    fetched f = {0};
    uint32_t flash = c->pc - NH_FLASH_BASE, ram = c->pc - NH_RAM_BASE, room;
    const uint8_t *from;
    if (flash < NH_FLASH_SIZE) {
        from = nh_image_flash + flash;
        room = NH_FLASH_SIZE - flash;
        f.waits = true;
    } else if (ram < NH_RAM_SIZE) {
        from = NH_CALL(ram)(c) + ram;
        room = NH_RAM_SIZE - ram;
    } else {
        return f;
    }
    if (c->pc % (NH_COMPRESSED ? 2 : 4) != 0 || room < 2)
        return f;
    uint32_t length = NH_COMPRESSED && (from[0] & 3) != 3 ? 2 : 4;
    if (room < length)
        return f;
    f.length = length;
    f.raw = get(from, (int)length);
    f.word = length == 2 ? expand(f.raw) : (f.raw & 3) == 3 ? f.raw : 0;
    return f;
}

/* Wait states of the instruction itself, and of a jump on top. */
static uint32_t waits(const nh_cpu *c, fetched f, bool jump) {
    return f.waits ? c->wait * ((f.length == 4) + (uint32_t)jump) : 0;
}

static outcome event(nh_part *p, nh_cpu *c, fetched f, nh_cpu_event e, uint32_t arg) {
    if (c->budget <= 0)
        return STAY;
    bool completes = e == NH_CPU_WFI || e == NH_CPU_MRET;
    c->pc += e == NH_CPU_WFI ? f.length : 0;
    c->steady = 0;
    NH_CALL(event)(p, c, e, arg);
    c->budget -= 1 + (e == NH_CPU_MRET ? 2 : 0) + waits(c, f, e == NH_CPU_MRET);
    c->retired += completes;
    return JUMPED;
}

static uint32_t math(uint32_t function, bool other, uint32_t a, uint32_t b) {
    switch (function) {
    case ADD:
        return other ? a - b : a + b;
    case SLL:
        return a << (b & 31);
    case SLT:
        return nh_slt(a, b);
    case SLTU:
        return a < b;
    case XOR:
        return a ^ b;
    case SR:
        return other ? nh_sra(a, b) : a >> (b & 31);
    case OR:
        return a | b;
    default:
        return a & b;
    }
}

static uint32_t multiply(uint32_t function, uint32_t a, uint32_t b) {
    switch (function) {
    case 0:
        return a * b;
    case 1:
        return nh_mulh(a, b);
    case 2:
        return nh_mulhsu(a, b);
    case 3:
        return nh_mulhu(a, b);
    case 4:
        return nh_div(a, b);
    case 5:
        return nh_divu(a, b);
    case 6:
        return nh_rem(a, b);
    default:
        return nh_remu(a, b);
    }
}

static bool holds(uint32_t function, uint32_t a, uint32_t b) {
    switch (function >> 1) {
    case 0:
        return (a == b) != (function & 1);
    case 2:
        return nh_slt(a, b) != (function & 1);
    default:
        return (a < b) != (function & 1);
    }
}

/* Carries out the instruction at c->pc. */
static outcome step(nh_part *p, nh_cpu *c) {
    fetched f = fetch(c);
    if (f.length == 0) {
        f.waits = false;
        return event(p, c, f, NH_CPU_BAD_FETCH, c->pc);
    }
    uint32_t w = f.word, opcode = w & 0x7f, function = bits(w, 14, 12, 0), upper = bits(w, 31, 25, 0);
    uint32_t rd = bits(w, 11, 7, 0), rs1 = bits(w, 19, 15, 0), rs2 = bits(w, 24, 20, 0);
    uint32_t imm = extend(w >> 20, 12), next = c->pc + f.length, value = 0;
    uint32_t cycles = 1; /* without jumping and wait states */
    bool jumped = false;
    /* Which registers it names decides about RV32E, so fields it does not have
     * must not count. */
    bool has_rd = true, has_rs1 = true, has_rs2 = false, legal = true;
    switch (opcode) {
    case LUI:
    case AUIPC:
    case JAL:
        has_rs1 = false;
        break;
    case JALR:
        legal = function == 0;
        break;
    case BRANCH:
        has_rd = false;
        has_rs2 = true;
        legal = function >> 1 != 1;
        break;
    case LOAD:
        legal = function < 3 || function == 4 || function == 5;
        break;
    case STORE:
        has_rd = false;
        has_rs2 = true;
        legal = function < 3;
        break;
    case MATH_IMM:
        legal = function == SLL ? upper == 0 : function == SR ? upper == 0 || upper == 0x20 : true;
        break;
    case MATH:
        has_rs2 = true;
        legal = upper == 0 || (upper == 0x20 && (function == ADD || function == SR)) || (NH_MULTIPLY && upper == 1);
        break;
    case FENCE:
        has_rd = has_rs1 = false;
        legal = function < 2;
        break;
    case SYSTEM:
        has_rd = function != 0;
        has_rs1 = function != 0 && function < 4;
        legal = function != 4;
        break;
    default:
        legal = false;
    }
    if (NH_REGISTERS < 32)
        legal = legal && !((has_rd && rd >= 16) || (has_rs1 && rs1 >= 16) || (has_rs2 && rs2 >= 16));
    if (!legal)
        return event(p, c, f, NH_CPU_ILLEGAL, f.raw);

    uint32_t a = has_rs1 ? c->x[rs1] : 0, b = has_rs2 ? c->x[rs2] : 0;
    switch (opcode) {
    case LUI:
        value = w & 0xfffff000;
        break;
    case AUIPC:
        value = c->pc + (w & 0xfffff000);
        break;
    case JAL:
        value = next;
        imm = bits(w, 31, 31, 20) | bits(w, 19, 12, 12) | bits(w, 20, 20, 11) | bits(w, 30, 21, 1);
        next = c->pc + extend(imm, 21);
        jumped = true;
        break;
    case JALR:
        value = next;
        next = (a + imm) & ~1u;
        jumped = true;
        break;
    case BRANCH:
        jumped = holds(function, a, b);
        imm = bits(w, 31, 31, 12) | bits(w, 7, 7, 11) | bits(w, 30, 25, 5) | bits(w, 11, 8, 1);
        next = jumped ? c->pc + extend(imm, 13) : next;
        break;
    case LOAD: {
        int bytes = 1 << (function & 3);
        uint32_t address = a + imm;
        if (!aligned(address, bytes))
            return event(p, c, f, NH_CPU_LOAD_MISALIGNED, address);
        if (!in_ram(address) && !in_flash(address) && c->budget <= 0)
            return STAY;
        value = load(p, c, address, bytes);
        value = function < 2 ? extend(value, 8 * bytes) : value;
        cycles++;
        break;
    }
    case STORE: {
        int bytes = 1 << function;
        uint32_t address = a + extend(upper << 5 | rd, 12);
        if (!aligned(address, bytes))
            return event(p, c, f, NH_CPU_STORE_MISALIGNED, address);
        if (!in_ram(address) && c->budget <= 0)
            return STAY;
        store(p, c, address, bytes, b);
        cycles++;
        break;
    }
    case MATH_IMM:
        value = math(function, function == SR && upper, a, imm);
        break;
    case MATH:
        value = upper == 1 ? multiply(function, a, b) : math(function, upper != 0, a, b);
        break;
    case FENCE:
        break;
    default:
        if (function == 0) {
            switch (w) {
            case 0x00000073:
                return event(p, c, f, NH_CPU_ECALL, 0);
            case EBREAK_WORD:
                return event(p, c, f, NH_CPU_EBREAK, 0);
            case 0x30200073:
                return event(p, c, f, NH_CPU_MRET, 0);
            case 0x10500073:
                return event(p, c, f, NH_CPU_WFI, 0);
            default:
                return event(p, c, f, NH_CPU_ILLEGAL, f.raw);
            }
        }
        static const nh_csr_op does[4] = {0, NH_CSR_WRITE, NH_CSR_SET, NH_CSR_CLEAR};
        nh_csr_op op = does[function & 3];
        bool write = op == NH_CSR_WRITE || rs1 != 0;
        if (c->budget <= 0)
            return STAY;
        value = control(p, c, (int)(w >> 20), op, function < 4 ? a : rs1, write);
    }
    if (!NH_COMPRESSED && jumped && next % 4 != 0)
        return event(p, c, f, NH_CPU_BAD_FETCH, next);
    if (has_rd && rd != 0) {
        c->x[rd] = value;
        if (rd == 2 && opcode != LUI && opcode != AUIPC && value < c->sp_min)
            c->sp_min = value;
    }
    c->budget -= cycles + (jumped ? 2 : 0) + waits(c, f, jumped);
    c->retired++;
    c->pc = next;
    return jumped ? JUMPED : GO_ON;
}

/* ----------------------------------------------------------------- running */

/* Carries out at least one instruction, and goes on to the next place where
 * run() may end or a translated block begins. */
static void interpret(nh_part *p, nh_cpu *c) {
    for (;;) {
        outcome o = step(p, c);
        if (o == STAY)
            return;
        uint32_t there = nh_at(c->pc);
        if (o == GO_ON && there == NH_INSIDE)
            continue;
        if (there > NH_INSIDE || c->budget <= 0 || c->asleep)
            return;
    }
}

void nh_image_run(nh_part *p, void *state) {
    nh_cpu *c = state;
    while (c->budget > 0 && !c->asleep) {
        uint32_t where = nh_at(c->pc);
        if (where <= NH_INSIDE) {
            interpret(p, c);
            continue;
        }
        nh_left now = {hand_out(c), false};
        do {
            now = nh_image_code[nh_function_of(where) - 1](p, c, now.left, where);
            where = nh_at(c->pc);
        } while (!now.interpret && NH_LEFT(now.left) && where > NH_INSIDE);
        take_back(c, now.left);
        if (now.interpret)
            interpret(p, c);
    }
    c->charge = c->last = 0; /* how the run was cut leaves no trace */
}
