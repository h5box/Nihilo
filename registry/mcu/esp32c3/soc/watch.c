/* watch.c - the watch on the core, which the manual calls debug assistant (TRM chapter 17) and with which ESP-IDF
 * guards the stack of each task, and the generator of random numbers (chapter 24). */

/* Offsets / 4 */
enum {
    WATCH_ENA,
    WATCH_RAW,
    WATCH_RLS,
    WATCH_CLR,
    WATCH_SP_MIN = 0x38 / 4,
    WATCH_SP_MAX,
    WATCH_SP_PC,
    WATCH_RECORDS = 0x44 / 4,
    WATCH_DEBUGGER = 0x98 / 4,
};
#define WATCH_SP (BIT(8) | BIT(9))

/* What it would have found: nothing. Where the core was at a reset is not kept, and who reads that is refused. */
static const reg watch_regs[] = {
    {WATCH_ENA, 1, PLAIN, 0, WATCH_SP, "ASSIST_DEBUG_CORE_0_INTR_ENA_REG"},
    {WATCH_RAW, 1, PLAIN, 0, 0, "ASSIST_DEBUG_CORE_0_INTR_RAW_REG"},
    {WATCH_RLS, 1, PLAIN, 0, WATCH_SP, "ASSIST_DEBUG_CORE_0_INTR_RLS_REG"},
    {WATCH_CLR, 1, ACTS, 0, ~0u, "ASSIST_DEBUG_CORE_0_INTR_CLR_REG"},
    {WATCH_SP_MIN, 2, PLAIN, 0, ~0u, "ASSIST_DEBUG_CORE_0_SP_MIN_REG and ..._MAX_REG"},
    {WATCH_SP_PC, 1, PLAIN, 0, 0, "ASSIST_DEBUG_CORE_0_SP_PC_REG"},
    {WATCH_RECORDS, 1, PLAIN, 0, 3, "ASSIST_DEBUG_CORE_0_RCD_EN_REG"},
    {WATCH_DEBUGGER, 1, PLAIN, 0, 0, "ASSIST_DEBUG_CORE_0_DEBUG_MODE_REG"},
};

static void watch_wrote(nh_part *p, uint32_t at, uint32_t value) {
    if (at == WATCH_ENA && value & WATCH_SP)
        nh_note_once(p, "the program has its stack watched (ASSIST_DEBUG): one that overflows is not found here");
}

#define GUARD "a register of SENSITIVE"
/* What memory and which units the core and the DMA may use (TRM chapter 14). It holds what is written, with the reset
 * values and the bits of ESP-IDF's sensitive_reg.h. No access is compared with it, and that is said once a program
 * sets it. */
static const reg guard_regs[] = {
    {0x0 / 4, 1, PLAIN, 0, 0x1, GUARD},          {0x4 / 4, 1, PLAIN, 0, 0xffffffff, GUARD},
    {0x8 / 4, 3, PLAIN, 0, 0x1, GUARD},          {0x14 / 4, 1, PLAIN, 0x1, 0x1, GUARD},
    {0x18 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0x1c / 4, 2, PLAIN, 0, 0xf, GUARD},
    {0x24 / 4, 2, PLAIN, 0, 0x1, GUARD},         {0x2c / 4, 1, PLAIN, 0, 0xf, GUARD},
    {0x30 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0x34 / 4, 1, PLAIN, 0x3, 0x3, GUARD},
    {0x38 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0x3c / 4, 1, PLAIN, 0, 0xff0ff, GUARD},
    {0x40 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0x44 / 4, 1, PLAIN, 0, 0xff0ff, GUARD},
    {0x48 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0x4c / 4, 1, PLAIN, 0, 0xff0ff, GUARD},
    {0x50 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0x54 / 4, 1, PLAIN, 0, 0xff0ff, GUARD},
    {0x58 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0x5c / 4, 1, PLAIN, 0, 0xff0ff, GUARD},
    {0x60 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0x64 / 4, 1, PLAIN, 0, 0xff0ff, GUARD},
    {0x68 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0x6c / 4, 1, PLAIN, 0, 0xff0ff, GUARD},
    {0x70 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0x74 / 4, 1, PLAIN, 0, 0xff0ff, GUARD},
    {0x78 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0x7c / 4, 1, PLAIN, 0, 0xff0ff, GUARD},
    {0x80 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0x84 / 4, 1, PLAIN, 0, 0x3, GUARD},
    {0x88 / 4, 2, PLAIN, 0, 0x0, GUARD},         {0x90 / 4, 1, PLAIN, 0, 0x1, GUARD},
    {0x94 / 4, 5, PLAIN, 0, 0x3fc03f, GUARD},    {0xa8 / 4, 1, PLAIN, 0, 0x1, GUARD},
    {0xac / 4, 2, PLAIN, 0, 0x1c7fff, GUARD},    {0xb4 / 4, 1, PLAIN, 0, 0x1, GUARD},
    {0xb8 / 4, 1, PLAIN, 0, 0x3, GUARD},         {0xbc / 4, 1, PLAIN, 0, 0x0, GUARD},
    {0xc0 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0xc4 / 4, 1, PLAIN, 0, 0xf0ff0ff, GUARD},
    {0xc8 / 4, 1, PLAIN, 0, 0x1, GUARD},         {0xcc / 4, 1, PLAIN, 0, 0x3, GUARD},
    {0xd0 / 4, 2, PLAIN, 0, 0x0, GUARD},         {0xd8 / 4, 1, PLAIN, 0, 0x1, GUARD},
    {0xdc / 4, 1, PLAIN, 0, 0xcf0fffff, GUARD},  {0xe0 / 4, 1, PLAIN, 0, 0xfcc30cf3, GUARD},
    {0xe4 / 4, 1, PLAIN, 0, 0x3cc0cc33, GUARD},  {0xe8 / 4, 1, PLAIN, 0, 0xfffff3fc, GUARD},
    {0xec / 4, 1, PLAIN, 0, 0xcf0fffff, GUARD},  {0xf0 / 4, 1, PLAIN, 0, 0xfcc30cf3, GUARD},
    {0xf4 / 4, 1, PLAIN, 0, 0x3cc0cc33, GUARD},  {0xf8 / 4, 1, PLAIN, 0, 0xfffff3fc, GUARD},
    {0xfc / 4, 1, PLAIN, 0, 0x3fffff, GUARD},    {0x100 / 4, 1, PLAIN, 0, 0xfff, GUARD},
    {0x104 / 4, 1, PLAIN, 0, 0x1, GUARD},        {0x108 / 4, 2, PLAIN, 0, 0x3fff, GUARD},
    {0x110 / 4, 8, PLAIN, 0, 0x3fffffff, GUARD}, {0x130 / 4, 1, PLAIN, 0, 0x1, GUARD},
    {0x134 / 4, 1, PLAIN, 0, 0x3, GUARD},        {0x138 / 4, 2, PLAIN, 0, 0x0, GUARD},
    {0x140 / 4, 1, PLAIN, 0, 0x3, GUARD},        {0x144 / 4, 2, PLAIN, 0, 0x0, GUARD},
    {0x14c / 4, 1, PLAIN, 0, 0x1, GUARD},        {0x150 / 4, 1, PLAIN, 0, 0xcf0fffff, GUARD},
    {0x154 / 4, 1, PLAIN, 0, 0xfcc30cf3, GUARD}, {0x158 / 4, 1, PLAIN, 0, 0x3cc0cc33, GUARD},
    {0x15c / 4, 1, PLAIN, 0, 0xf3fc, GUARD},     {0x160 / 4, 1, PLAIN, 0, 0x1, GUARD},
    {0x164 / 4, 1, PLAIN, 0, 0x3, GUARD},        {0x168 / 4, 2, PLAIN, 0, 0x0, GUARD},
    {0x170 / 4, 1, PLAIN, 0x1, 0x1, GUARD},
};
#undef GUARD

/* The generator of random numbers gives the same ones in each run, for a run has to be the same each time: xorshift32
 * (G. Marsaglia, 2003), another row for each device of a chain. */
static uint32_t random_word(const nh_part *p, chip *c) {
    if (!c->random)
        c->random = 0x9e3779b9u * (uint32_t)(nh_node(p) + 1);
    c->random ^= c->random << 13;
    c->random ^= c->random >> 17;
    c->random ^= c->random << 5;
    return c->random;
}
