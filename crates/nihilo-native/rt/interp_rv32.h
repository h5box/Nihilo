/* interp_rv32.h - instructions of RV32 that stand in RAM and that nobody has seen ahead of time:
 * programs may put them together while they run. Everything else has an entry, see interp.c,
 * which includes this. */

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

/* --------------------------------------------------------- one instruction */

/* The 4-byte form is 0 if it is none. */
static fetched fetch_rv32(nh_cpu *c) {
    fetched f = {0};
    spot m = code_at(c, c->pc);
    if (!m.in)
        return f;
    uint32_t room = (m.in == IN_RAM ? NH_RAM_SIZE : NH_FLASH_SIZE) - m.from;
    f.waits = m.in == IN_FLASH;
    if (c->pc % (NH_COMPRESSED ? 2 : 4) != 0)
        return f;
    uint32_t length = NH_COMPRESSED && (stands(c, m, 1) & 3) != 3 ? 2 : 4;
    if (room < length || (NH_MAPPED && !place_at(c, c->pc, length).in))
        return f;
    f.length = length;
    f.raw = stands(c, m, (int)length);
    f.later = f.waits && !through_cache(c, m.from, length);
    f.word = length == 2 ? expand(f.raw) : (f.raw & 3) == 3 ? f.raw : 0;
    return f;
}

static uint32_t math_rv32(uint32_t function, bool other, uint32_t a, uint32_t b) {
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

/* The registers that an instruction names, 0 where it has none. */
typedef struct {
    uint32_t rd, rs1, rs2;
    bool legal;
} registers;
static registers registers_of(uint32_t w) {
    uint32_t opcode = w & 0x7f, function = bits(w, 14, 12, 0), upper = bits(w, 31, 25, 0);
    uint32_t rd = bits(w, 11, 7, 0), rs1 = bits(w, 19, 15, 0), rs2 = bits(w, 24, 20, 0);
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
    return (registers){has_rd ? rd : 0, has_rs1 ? rs1 : 0, has_rs2 ? rs2 : 0, legal};
}

/* What stands behind this one, or 0 if that is no instruction. */
static uint32_t behind(nh_cpu *c, fetched f) {
    spot m = code_at(c, c->pc + f.length);
    if (!m.in)
        return 0;
    uint32_t room = (m.in == IN_RAM ? NH_RAM_SIZE : NH_FLASH_SIZE) - m.from;
    uint32_t length = NH_COMPRESSED && (stands(c, m, 1) & 3) != 3 ? 2 : 4;
    if (room < length || (NH_MAPPED && !place_at(c, c->pc + f.length, length).in))
        return 0;
    uint32_t raw = stands(c, m, (int)length);
    return length == 2 ? expand(raw) : (raw & 3) == 3 ? raw : 0;
}

/* Carries out the instruction at c->pc. */
static outcome step_rv32(nh_part *p, nh_cpu *c) {
    fetched f = fetch_rv32(c);
    if (f.length == 0) {
        f.waits = false;
        return event(p, c, f, NH_CPU_BAD_FETCH, c->pc);
    }
    if (f.later)
        return STAY;
    uint32_t w = f.word, opcode = w & 0x7f, function = bits(w, 14, 12, 0), upper = bits(w, 31, 25, 0);
    uint32_t rd = bits(w, 11, 7, 0), rs1 = bits(w, 19, 15, 0);
    uint32_t imm = extend(w >> 20, 12), next = c->pc + f.length, value = 0;
    uint32_t cycles = 1; /* without wait states */
    bool jumped = false;
    registers has = registers_of(w);
    if (!has.legal)
        return event(p, c, f, NH_CPU_ILLEGAL, f.raw);

    uint32_t a = c->x[has.rs1], b = c->x[has.rs2];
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
        spot m = place_at(c, address, (uint32_t)bytes);
        if (!aligned(address, bytes) && !(NH_TAKES_UNALIGNED && m.in))
            return event(p, c, f, NH_CPU_LOAD_MISALIGNED, address);
        if (!can_load(p, c, m))
            return STAY;
        value = load(p, c, m, address, bytes);
        value = function < 2 ? extend(value, 8 * bytes) : value;
        cycles = NH_TAKES_LOAD;
        if (NH_TAKES_LOAD_USE && rd) {
            registers next_has = registers_of(behind(c, f));
            cycles += next_has.rs1 == rd || next_has.rs2 == rd ? NH_TAKES_LOAD_USE : 0;
        }
        break;
    }
    case STORE: {
        int bytes = 1 << function;
        uint32_t address = a + extend(upper << 5 | rd, 12);
        spot m = place_at(c, address, (uint32_t)bytes);
        if (!aligned(address, bytes) && !(NH_TAKES_UNALIGNED && m.in == IN_RAM))
            return event(p, c, f, NH_CPU_STORE_MISALIGNED, address);
        if (m.in != IN_RAM && c->budget <= 0)
            return STAY;
        store(p, c, m, address, bytes, b);
        cycles = NH_TAKES_STORE;
        break;
    }
    case MATH_IMM:
        value = math_rv32(function, function == SR && upper, a, imm);
        break;
    case MATH:
        value = upper == 1 ? multiply(function, a, b) : math_rv32(function, upper != 0, a, b);
        cycles = upper != 1 || function == 0 ? 1 : function < 4 ? NH_TAKES_MULTIPLY_HIGH : NH_TAKES_DIVIDE;
        if (NH_TAKES_DIVISOR_ZEROS && upper == 1 && function >= 4)
            cycles += NH_TAKES_DIVISOR_ZEROS * nh_zeros(b, !(function & 1));
        break;
    case FENCE:
        cycles = NH_TAKES_FENCE;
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
        /* From 0x7c0 to 0x7ff are those of the maker of the core, and 0x340 is mscratch. */
        cycles = w >> 26 == 0x7c0 >> 6 || w >> 20 == 0x340 ? 1 : NH_TAKES_CSR;
    }
    if (!NH_COMPRESSED && jumped && next % 4 != 0)
        return event(p, c, f, NH_CPU_BAD_FETCH, next);
    if (has.rd != 0) {
        c->x[rd] = value;
        if (rd == 2 && opcode != LUI && opcode != AUIPC && value < c->sp_min)
            c->sp_min = value;
    }
    if (NH_TAKES_JUMP_USE && !jumped && has.rd) {
        uint32_t jump = behind(c, f);
        cycles += (jump & 0x7f) == JALR && registers_of(jump).rs1 == rd ? NH_TAKES_JUMP_USE : 0;
    }
    if (jumped)
        cycles = opcode == BRANCH ? NH_TAKES_BRANCH : NH_TAKES_JUMP;
    c->budget -= cycles + waits(c, f, jumped) + (jumped ? nh_across(c, next) : 0);
    c->retired++;
    c->pc = next;
    return jumped ? JUMPED : GO_ON;
}
