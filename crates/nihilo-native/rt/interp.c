/* interp.c - runs firmware: calls what src/aot.rs translated, and does the rest
 * one instruction at a time. See interp.h. */
#include "interp.h"

/* ------------------------------------------------------------------ memory */

typedef enum { NOWHERE, IN_FLASH, IN_RAM } memory;
/* So many bytes at an address: all in one of the two, `from` its start on. */
typedef struct {
    memory in;
    uint32_t from;
    const nh_window *beside; /* data comes from there through a window that goes around the cache; NULL: as usual */
} spot;

static uint8_t *ram_at(const nh_cpu *c, spot m) {
    return NH_CALL(ram)((void *)(uintptr_t)c) + m.from;
}
static bool all_in(uint32_t from, uint32_t size, uint32_t bytes) {
    return from < size && bytes <= size - from;
}
/* What is seen so far from the start of the addresses of the flash. What reaches into a second page is one
 * piece only if that shows what comes next. */
static inline spot seen_at(const nh_cpu *c, uint32_t from, uint32_t bytes) {
#if NH_MAPPED
    if (c->pages) {
        const uint16_t *pages = (const uint16_t *)(const void *)((const uint8_t *)c + c->pages);
        uint32_t page = pages[from / NH_MAPPED], last = pages[(from + bytes - 1) / NH_MAPPED], at = from % NH_MAPPED;
        bool there = page < NH_FLASH_SIZE / NH_MAPPED && last < NH_FLASH_SIZE / NH_MAPPED &&
                     last == page + (at + bytes - 1) / NH_MAPPED;
        return (spot){there ? IN_FLASH : NOWHERE, page * NH_MAPPED + at, NULL};
    }
#endif
    return (void)c, (void)bytes, (spot){IN_FLASH, from, NULL};
}
static inline spot flash_at(const nh_cpu *c, uint32_t address, uint32_t bytes) {
    uint32_t from = address - NH_FLASH_BASE;
    return all_in(from, NH_FLASH_SIZE, bytes) ? seen_at(c, from, bytes) : (spot){NOWHERE, from, NULL};
}
#if NH_WINDOWS
static NH_RARE spot through_windows(const nh_cpu *c, uint32_t address, uint32_t bytes) {
    static const nh_window windows[] = {NH_WINDOW_LIST};
    for (int i = 0; i < NH_WINDOWS; i++)
        if (all_in(address - windows[i].base, windows[i].size, bytes)) {
            uint32_t from = windows[i].from + (address - windows[i].base);
            spot m = windows[i].ram ? (spot){IN_RAM, from, NULL} : seen_at(c, from, bytes);
            m.beside = windows[i].no_lookup || windows[i].no_allocate ? &windows[i] : NULL;
            return m;
        }
    return (spot){NOWHERE, 0, NULL};
}
#endif
static inline spot place_at(const nh_cpu *c, uint32_t address, uint32_t bytes) {
    if (all_in(address - NH_RAM_BASE, NH_RAM_SIZE, bytes))
        return (spot){IN_RAM, address - NH_RAM_BASE, NULL};
#if NH_WINDOWS
    spot m = flash_at(c, address, bytes);
    return m.in ? m : through_windows(c, address, bytes);
#else
    return flash_at(c, address, bytes);
#endif
}

/* The same for an instruction. The RAM behind the first is for data only. */
static inline spot code_at(const nh_cpu *c, uint32_t address) {
    spot m = place_at(c, address, 2);
    return m.in == IN_RAM && m.from >= NH_RAM_SIZE ? (spot){NOWHERE, 0, NULL} : m;
}

static uint32_t get(const uint8_t *from, int bytes) {
    uint32_t value = 0;
    memcpy(&value, from, (size_t)bytes);
    return value;
}
/* What stands there now. */
static inline uint32_t stands(const nh_cpu *c, spot m, int bytes) {
#if NH_PAGES
    if (m.in == IN_FLASH && c->own) {
        uint32_t value = 0;
        nh_flash_get(&nh_image, (const nh_page *)((const uint8_t *)c + c->own), m.from, &value, (uint32_t)bytes);
        return value;
    }
#endif
    return get(m.in == IN_RAM ? ram_at(c, m) : nh_image_flash + m.from, bytes);
}
static uint32_t low(uint32_t value, int bytes) {
    return value & UINT32_MAX >> (32 - 8 * bytes);
}

/* Whether the flash is busy, and that has cost the core nothing yet. */
static inline bool flash_is_away(const nh_cpu *c) {
    return NH_PAGES && c->flash_until;
}
/* The model hears of a store, which stands at `pc`. The flash may be busy from then on: the core waits when the
 * model has returned, so that its time stands still in the callback. */
static inline void tell_store(nh_part *p, nh_cpu *c, uint32_t pc, uint32_t address, uint32_t value, int bytes) {
#if NH_MAPPED
    uint32_t was = c->moved;
#endif
    NH_CALL(write)(p, c, address, value, bytes);
    if (flash_is_away(c) && place_at(c, pc, 2).in != IN_RAM)
        nh_core_awaits_flash(p);
#if NH_MAPPED
    if (c->moved && !was && pc - NH_FLASH_BASE < NH_FLASH_SIZE)
        nh_fault(p, "0x%08x: code in flash moves the pages of the flash that the program stands in", pc);
#endif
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
static __attribute__((noinline)) void remember(nh_cpu *c, uint32_t address, int bytes, uint32_t value) {
    if (c->counts && bytes == 4) {
        c->counter = address;
        c->counted = value - (uint32_t)present(c);
    } else if (c->showing.width) {
        uint32_t size = (uint32_t)bytes, width = c->showing.width < size ? c->showing.width : size;
        c->shown[c->shows] = (struct nh_shown){nh_access(address, bytes), c->showing.from, width};
        c->shows = (c->shows + 1) % NH_KNOWN;
        c->showed = 1;
    } else if (c->stays) {
        keep_steady(c, nh_access(address, bytes), value);
    }
}

NH_RARE nh_sight nh_image_look(const nh_cpu *c, uint32_t address, int bytes, uint64_t first, uint32_t length) {
    const struct nh_shown *shown = nh_shown(c, nh_access(address, bytes));
    if (shown)
        return (nh_sight){nh_show(c, shown), UINT32_MAX, true, true};
    const struct nh_known *known = nh_known(c, nh_access(address, bytes));
    if (known) {
        uint64_t rounds = known->until > first ? (known->until - first - 1) / length + 1 : 0;
        return (nh_sight){known->value, rounds < UINT32_MAX ? (uint32_t)rounds : UINT32_MAX, true, true};
    }
    int width = bytes & ~NH_HELD;
    spot m = place_at(c, address, (uint32_t)width);
    bool costs = NH_CACHE_LINES && !(bytes & NH_HELD);
    if (!aligned(address, width) || !m.in || (m.in == IN_FLASH && (costs || flash_is_away(c))))
        return (nh_sight){0, 0, false, !m.in};
    return (nh_sight){stands(c, m, width), UINT32_MAX, false, false};
}

#if NH_CACHE_LINES
/* Uses line n of a cache, or if it has to come first and may not, does nothing. */
typedef enum { THERE, BROUGHT, AWAY } found;
/* The line of a cache with a single set that goes next: the oldest, and of several the first. */
static uint32_t oldest_of(nh_oldest *o, const uint64_t *used, uint32_t lines) {
    while (o->next < o->count) {
        uint32_t i = o->next++;
        if (used[o->at[i]] == o->used[i])
            return o->at[i];
    }
    o->count = 0;
    for (uint32_t at = 0; at < lines; at++) {
        if (o->count == NH_OLDEST && used[at] >= o->used[NH_OLDEST - 1])
            continue;
        uint32_t i = o->count < NH_OLDEST ? o->count++ : NH_OLDEST - 1;
        for (; i && used[at] < o->used[i - 1]; i--) {
            o->used[i] = o->used[i - 1];
            o->at[i] = o->at[i - 1];
        }
        o->used[i] = used[at];
        o->at[i] = (uint16_t)at;
    }
    o->next = 1;
    return o->at[0];
}
static found use_line(uint32_t *holds, uint64_t *used, uint16_t *likely, uint64_t *turn, nh_oldest *o, uint32_t lines,
                      uint32_t ways, uint32_t n, bool oldest_first, bool may_come) {
    uint32_t first = n % (lines / ways) * ways, at = 0;
    /* To the end each time: so compilers compare several at once. */
    for (uint32_t i = 0; i < ways; i++)
        at |= holds[first + i] == n + 1 ? i + 1 : 0;
    bool there = at;
    if (!there && !may_come)
        return AWAY;
    if (there) {
        at += first - 1;
    } else if (ways == lines && lines > NH_OLDEST) {
        at = oldest_of(o, used, lines);
    } else {
        at = first;
        for (uint32_t i = first; i < first + ways; i++)
            at = used[i] < used[at] ? i : at;
    }
    holds[at] = n + 1;
    if (!there || !oldest_first)
        used[at] = ++*turn;
    likely[n % (4 * lines)] = (uint16_t)at;
    return there ? THERE : BROUGHT;
}
uint32_t nh_image_fill(const nh_cpu *c, nh_lines *all, uint32_t n, bool left) {
    found f = use_line(all->holds, all->used, all->likely, &all->turn, &all->oldest, NH_CACHE_LINES, NH_CACHE_WAYS, n,
                       NH_CACHE_OLDEST, left);
    return f == AWAY ? NH_NOT_YET : f == BROUGHT ? c->fill : 0;
}

#if NH_DATA_LINES
#define NH_READ_LINE NH_DATA_LINE
static uint32_t bare_wait(const nh_cpu *c) {
    return c->data_fill ? 0 : c->data_wait;
}
static uint32_t data_fill(const nh_cpu *c) {
    return c->data_fill;
}
static found data_through(nh_cpu *c, uint32_t n, bool may_come) {
    nh_data *all = nh_data_of(c);
    return use_line(all->holds, all->used, all->likely, &all->turn, &all->oldest, NH_DATA_LINES, NH_DATA_WAYS, n,
                    NH_DATA_OLDEST, may_come);
}
#else
#define NH_READ_LINE NH_CACHE_LINE
static uint32_t bare_wait(const nh_cpu *c) {
    return c->fill ? 0 : c->wait;
}
static uint32_t data_fill(const nh_cpu *c) {
    return c->fill;
}
static found data_through(nh_cpu *c, uint32_t n, bool may_come) {
    nh_lines *all = nh_lines_of(c);
    return use_line(all->holds, all->used, all->likely, &all->turn, &all->oldest, NH_CACHE_LINES, NH_CACHE_WAYS, n,
                    NH_CACHE_OLDEST, may_come);
}
#endif
static uint32_t read_through(nh_cpu *c, const nh_window *beside, uint32_t from, uint32_t bytes) {
    bool looks = !beside || !beside->no_lookup, keeps = !beside || !beside->no_allocate;
    uint32_t cost = bare_wait(c);
    for (uint32_t n = from / NH_READ_LINE; !bare_wait(c) && n <= (from + bytes - 1) / NH_READ_LINE; n++) {
        found f = looks || keeps ? data_through(c, n, keeps) : AWAY;
        cost += f == THERE && looks ? 0 : data_fill(c);
    }
    return cost;
}
uint32_t nh_image_read(nh_cpu *c, uint32_t from, uint32_t bytes) {
    return read_through(c, NULL, from, bytes);
}
#else
static uint32_t bare_wait(const nh_cpu *c) {
    return (void)c, 0;
}
static uint32_t read_through(nh_cpu *c, const nh_window *beside, uint32_t from, uint32_t bytes) {
    return (void)c, (void)beside, (void)from, (void)bytes, 0;
}
#endif
/* What an access to memory costs beyond the first word that it reaches. */
static inline uint32_t crossing(spot m, int bytes) {
    return m.from % 4 + (uint32_t)bytes > 4 ? NH_TAKES_UNALIGNED : 0;
}
/* What a load from there costs beyond one of a word from RAM. */
static inline uint32_t reading(nh_cpu *c, spot m, int bytes) {
    return crossing(m, bytes) +
           (NH_CACHE_LINES && m.in == IN_FLASH ? read_through(c, m.beside, m.from, (uint32_t)bytes) : 0);
}
/* Fetches an instruction so far from the start of the flash. False if it has to come later. */
static bool through_cache(nh_cpu *c, uint32_t at, uint32_t length) {
#if NH_CACHE_LINES
    nh_lines *all = nh_lines_of(c);
    for (uint32_t n = at / NH_CACHE_LINE; n <= (at + length - 1) / NH_CACHE_LINE; n++) {
        uint32_t cost = nh_image_fill(c, all, n, c->budget > 0);
        c->budget -= cost == NH_NOT_YET ? 0 : cost;
        if (cost && c->budget <= 0)
            return false;
    }
#else
    (void)c, (void)at, (void)length;
#endif
    return true;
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

/* False if something else is due before a load from there: the first call of the model, or what comes
 * until the flash is ready. */
static bool can_load(nh_part *p, nh_cpu *c, spot m) {
    if (m.in == IN_FLASH && flash_is_away(c)) {
        if (c->budget > 0)
            nh_core_awaits_flash(p);
        return c->budget > 0;
    }
    return m.in || c->budget > 0;
}
/* An access that can be made, to `m` or, if that is no memory, to the SoC model at c->budget. */
static uint32_t load(nh_part *p, nh_cpu *c, spot m, uint32_t address, int bytes) {
    if (!m.in) {
        uint32_t value = ask(p, c, address, bytes);
        c->budget -= nh_unit_load(address);
        return value;
    }
    c->budget -= reading(c, m, bytes);
    return stands(c, m, bytes);
}
static void store(nh_part *p, nh_cpu *c, spot m, uint32_t address, int bytes, uint32_t value) {
    if (m.in == IN_RAM) {
        memcpy(ram_at(c, m), &value, (size_t)bytes);
        c->budget -= crossing(m, bytes);
    } else {
        c->steady = 0;
        tell_store(p, c, c->pc, address, low(value, bytes), bytes);
        c->budget -= nh_unit(address, true);
    }
}
static uint32_t control(nh_part *p, nh_cpu *c, int csr, nh_csr_op op, uint32_t value, bool write) {
    c->steady = 0;
    return NH_CALL(csr)(p, c, csr, op, value, write);
}

/* ------------------------------------------------- on behalf of translated code */

/* The bytes of `how`. */
#define NH_WIDTH(how) ((int)((how) & 7))

/* From c->budget to what a translated function counts with, and back. */
static int64_t hand_out(nh_cpu *c) {
    int64_t left = (c->budget - 1) * NH_CYCLE;
    c->budget = 0;
    c->charge = c->wait * NH_CYCLE;
    c->bare = bare_wait(c) * NH_CYCLE;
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

static uint32_t said_before(const nh_cpu *c, uint32_t pc);

NH_RARE int64_t nh_image_undo(nh_cpu *c, int64_t left, uint64_t place) {
    c->pc = (uint32_t)place;
    c->within = said_before(c, c->pc);
    /* Not from `left`: after a call of the SoC model it may count fewer, and
     * would borrow a cycle. */
    c->retired -= instructions(place);
    return NH_THERE(place);
}

/* Brings c->budget up to date for a call. False if it is used up and no other call of the same
 * instruction came before, or if the instruction cannot do what it wants to. */
static inline bool begin(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, bool possible, bool follows) {
    take_back(c, left);
    if (possible && c->budget <= 0)
        nh_core_more(p, 0, false, false);
    if (possible && (c->budget > 0 || follows))
        return true;
    c->pc = (uint32_t)place;
    c->within = said_before(c, c->pc);
    c->retired -= instructions(place);
    return false;
}
static nh_got done(nh_cpu *c, uint64_t value) {
    return (nh_got){hand_out(c), value};
}

/* The model has read or written something at c->budget. */
static nh_got answered(nh_cpu *c, uint64_t value, int32_t cost) {
    c->budget -= cost;
    return done(c, value);
}

/* The functions that follow are in two parts: what happens most often calls nothing, or only once,
 * so that few registers have to be kept. */
static inline nh_got load_out_now(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how) {
    uint32_t value;
    int bytes = NH_WIDTH(how);
    bool now = !NH_ASK && NH_LASTS(left);
    if (now && known_in(c, nh_cycle(c, left), address, bytes, &value))
        return (nh_got){left - nh_unit_load(address) * NH_CYCLE, value};
    /* The interpreter waits for a flash that is busy. */
    bool away = flash_is_away(c) && !(how & NH_FOLLOWS) && place_at(c, address, (uint32_t)bytes).in == IN_FLASH;
    if (!begin(p, c, left, place, aligned(address, bytes) && !away, how & NH_FOLLOWS))
        return done(c, NH_REFUSED);
    /* What lies in RAM or flash does not get here, and nobody had a turn since the model was found to
     * have said nothing. */
    return answered(c, now ? ask_anew(p, c, address, bytes) : ask(p, c, address, bytes), nh_unit_load(address));
}

static NH_RARE nh_got load_out(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how) {
    return load_out_now(p, c, left, place, address, how);
}

/* Whether an access of this manner may stand at any address now. */
static inline bool anywhere(const nh_cpu *c, uint32_t how) {
    return how & NH_ANYWHERE && !(c->traps & NH_TRAP_UNALIGNED);
}

/* What can be answered without a call of the model. */
static inline bool at_hand(nh_cpu *c, int64_t *left, uint32_t address, uint32_t how, uint32_t *value) {
    int bytes = NH_WIDTH(how);
    /* What lies in the RAM itself and is aligned does not get here. */
    spot m =
        NH_WINDOWS || how & NH_ANYWHERE ? place_at(c, address, (uint32_t)bytes) : flash_at(c, address, (uint32_t)bytes);
    if (m.in && (aligned(address, bytes) || anywhere(c, how))) {
        if (m.in == IN_FLASH && flash_is_away(c) && !(how & NH_FOLLOWS))
            return false;
        *left -= reading(c, m, bytes) * NH_CYCLE;
        *value = stands(c, m, bytes);
        return true;
    }
    const struct nh_shown *shown = nh_shown(c, nh_access(address, bytes));
    if (!NH_ASK && NH_LASTS(*left) && shown) {
        *value = nh_show(c, shown);
        *left -= nh_unit_load(address) * NH_CYCLE;
        return true;
    }
    return false;
}
NH_RARE nh_got nh_image_load(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how) {
    uint32_t value;
    return at_hand(c, &left, address, how, &value) ? (nh_got){left, value} : load_out(p, c, left, place, address, how);
}
static __attribute__((noinline)) nh_got poll_out(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address,
                                                 uint32_t how) {
    uint32_t value;
    return at_hand(c, &left, address, how, &value) ? (nh_got){left, value}
                                                   : load_out_now(p, c, left, place, address, how);
}
/* A round of a loop that polls does little else than this, so what nearly always comes stands in one
 * function that keeps few registers: a register of which the model has said nothing. */
nh_got nh_image_poll(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how) {
    int bytes = NH_WIDTH(how);
    bool silent = !c->steady && !c->showed && address != c->counter;
    if (NH_ASK || !NH_LASTS(left) || !silent || !aligned(address, bytes) || place_at(c, address, (uint32_t)bytes).in)
        return poll_out(p, c, left, place, address, how);
    take_back(c, left);
    c->stays = c->counts = c->showing.width = 0;
    uint32_t value = low(NH_CALL(read)(p, c, address, bytes), bytes);
    if (c->stays || c->counts || c->showing.width)
        remember(c, address, bytes, value);
    return answered(c, value, nh_unit_load(address));
}

/* What a store does at c->budget, and what others have to do then. */
static inline void put_out(nh_part *p, nh_cpu *c, uint64_t place, uint32_t address, uint32_t how, uint32_t value) {
    c->steady = 0;
    tell_store(p, c, (uint32_t)place, address, value, NH_WIDTH(how));
    if (c->budget > 0 || how >> 8 == 0)
        return;
    uint64_t calm = (how >> 8 & 0xff) + (uint64_t)(how >> 16) * c->wait;
    /* Nothing is known of the word that counts, maybe since this store, which itself takes some cycles. */
    if (c->counter == NH_NO_COUNTER && calm > NH_QUICKEST_STORE)
        calm = NH_QUICKEST_STORE;
    nh_core_more(p, calm, false, false);
}
static NH_RARE nh_got store_out(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how,
                                uint32_t value) {
    bool possible = begin(p, c, left, place, aligned(address, NH_WIDTH(how)), how & NH_FOLLOWS);
    if (possible)
        put_out(p, c, place, address, how, value);
    return possible ? answered(c, 0, nh_unit(address, true)) : done(c, NH_REFUSED);
}

NH_RARE nh_got nh_image_store(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, uint32_t address, uint32_t how,
                              uint32_t value) {
    spot m = place_at(c, address, (uint32_t)NH_WIDTH(how));
    if (m.in == IN_RAM && (aligned(address, NH_WIDTH(how)) || anywhere(c, how))) {
        memcpy(ram_at(c, m), &value, NH_WIDTH(how));
        return (nh_got){left - crossing(m, NH_WIDTH(how)) * NH_CYCLE, 0};
    }
    if (!NH_LASTS(left) || !aligned(address, NH_WIDTH(how)))
        return store_out(p, c, left, place, address, how, value);
    take_back(c, left);
    put_out(p, c, place, address, how, value);
    return answered(c, 0, nh_unit(address, true));
}

NH_RARE nh_got nh_image_csr(nh_part *p, nh_cpu *c, int64_t left, uint64_t place, int csr, nh_csr_op op, uint32_t value,
                            bool write) {
    if (!begin(p, c, left, place, true, false))
        return done(c, NH_REFUSED);
    return done(c, control(p, c, csr, op, value, write));
}

NH_RARE int64_t nh_image_wait(nh_part *p, nh_cpu *c, int64_t left, uint64_t quiet, bool looks) {
    take_back(c, left);
    nh_core_more(p, quiet, looks, quiet > 0);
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
    bool later;      /* and not yet */
} fetched;

/* Wait states of the instruction itself, and of a jump on top. */
static uint32_t waits(const nh_cpu *c, fetched f, bool jump) {
    return f.waits ? c->wait * ((f.length == 4) + (uint32_t)jump) : 0;
}

NH_RARE uint32_t nh_image_across(const nh_cpu *c, uint32_t pc) {
    spot m = place_at(c, pc, 2);
    return m.in && (stands(c, m, 1) & 3) == 3 ? NH_TAKES_ACROSS : 0;
}

/* The one that an instruction is there for. */
static outcome raise(nh_part *p, nh_cpu *c, const nh_entry *f, bool waits_too, nh_cpu_event e, uint32_t arg) {
    if (c->budget <= 0)
        return STAY;
    bool behind = e == NH_CPU_WFI || e == NH_CPU_WFE || e == NH_CPU_CORE;
    c->pc += behind ? f->length : 0;
    /* A call goes on behind itself, too. */
    c->within = behind || e == NH_CPU_ECALL ? f->after : c->within;
    c->steady = 0;
    NH_CALL(event)(p, c, e, arg);
    c->budget -= f->cycles_does + (waits_too ? f->waits_does * c->wait : 0);
    c->budget -= e == NH_CPU_MRET ? nh_across(c, c->pc) : 0;
    c->retired += behind || e == NH_CPU_MRET;
    return JUMPED;
}
/* One that comes in between. */
static outcome event(nh_part *p, nh_cpu *c, fetched f, nh_cpu_event e, uint32_t arg) {
    if (c->budget <= 0)
        return STAY;
    bool completes = e == NH_CPU_WFI || e == NH_CPU_MRET;
    c->pc += e == NH_CPU_WFI ? f.length : 0;
    c->steady = 0;
    NH_CALL(event)(p, c, e, arg);
    c->budget -= (e == NH_CPU_MRET ? NH_TAKES_JUMP : 1) + waits(c, f, e == NH_CPU_MRET);
    c->budget -= e == NH_CPU_MRET ? nh_across(c, c->pc) : 0;
    c->retired += completes;
    return JUMPED;
}

/* The instruction at c->pc wants the floating-point unit, which the model has to make ready. Then it
 * begins again. */
static outcome prepare_unit(nh_part *p, nh_cpu *c) {
    if (c->budget <= 0)
        return STAY;
    uint32_t pc = c->pc;
    c->steady = 0;
    NH_CALL(event)(p, c, NH_CPU_FLOAT, 0);
    /* A model that does nothing about it must not hold up everybody else. */
    c->budget -= c->no_float && c->pc == pc;
    return JUMPED;
}

/* The values of the registers for one instruction. */
typedef struct {
    nh_cpu *c;
    uint32_t pc;
    uint32_t temporary[NH_TEMPORARIES];
} hand;

static uint32_t *place_of(hand *h, uint32_t r) {
    return r < 32             ? &h->c->x[r]
           : r < 64           ? &h->c->s[r - 32]
           : r < NH_TEMPORARY ? &h->c->flags[r - 64]
                              : &h->temporary[r - NH_TEMPORARY];
}
static uint32_t value_of(hand *h, const nh_step *s, int i) {
    uint32_t v = s->value[i], how = s->how >> 2 * i & 3;
    return how == 0 ? *place_of(h, v) : how == 1 ? v : h->pc + v;
}

static uint32_t math(uint32_t which, uint32_t a, uint32_t b) {
    switch (which) {
    case 0:
        return a + b;
    case 1:
        return a - b;
    case 2:
        return a & b;
    case 3:
        return a | b;
    case 4:
        return a ^ b;
    case 5:
        return a << (b & 31);
    case 6:
        return a >> (b & 31);
    case 7:
        return nh_sra(a, b);
    case 8:
        return a * b;
    case 9:
        return nh_mulh(a, b);
    case 10:
        return nh_mulhsu(a, b);
    case 11:
        return nh_mulhu(a, b);
    case 12:
        return nh_div(a, b);
    case 13:
        return nh_divu(a, b);
    case 14:
        return nh_rem(a, b);
    default:
        return nh_remu(a, b);
    }
}

static bool test(uint32_t which, uint32_t a, uint32_t b) {
    switch (which >> 1) {
    case 0:
        return (a == b) != (which & 1);
    case 1:
        return nh_slt(a, b) != (which & 1);
    default:
        return (a < b) != (which & 1);
    }
}

static bool flags(uint32_t which, const uint32_t *f) {
    uint32_t n = f[NH_FLAG_N], z = f[NH_FLAG_Z], c = f[NH_FLAG_C], v = f[NH_FLAG_V];
    uint32_t is[] = {z, c, n, v, c & (z ^ 1), n ^ v ^ 1, (z | (n ^ v)) ^ 1};
    return is[which >> 1] != (which & 1);
}

static void compare(uint32_t *f, uint32_t a, uint32_t b) {
    f[NH_FLAG_N] = (a - b) >> 31;
    f[NH_FLAG_Z] = a == b;
    f[NH_FLAG_C] = a >= b;
    f[NH_FLAG_V] = ((a ^ b) & (a ^ (a - b))) >> 31;
}

/* An access as a step describes it. Whole memory only: what crosses its border is none. */
static bool reachable(const nh_cpu *c, const nh_step *s, spot m, uint32_t address, int bytes) {
    return aligned(address, bytes) ||
           (s->sub & 16 && !(c->traps & NH_TRAP_UNALIGNED) && m.in && (m.in == IN_RAM || s->kind == NH_STEP_LOAD));
}

/* Carries out the instruction at c->pc, which has an entry. */
static outcome carry_out(nh_part *p, nh_cpu *c, const nh_entry *e, bool waits_too) {
    hand h = {.c = c, .pc = c->pc};
    fetched f = {.raw = e->raw, .length = e->length, .waits = waits_too};
    uint32_t next = c->pc + e->length, cycles = e->cycles_does, waited = e->waits_does;
    bool jumped = false, began = false;
    const nh_step *s = (const nh_step *)(e + 1);
    for (const nh_step *end = s + e->steps, *first = s; s < end; s++) {
        uint32_t a = value_of(&h, s, 0), b = value_of(&h, s, 1), result;
        switch ((nh_step_kind)s->kind) {
        case NH_STEP_SET:
            result = a;
            break;
        case NH_STEP_MATH:
            result = math(s->sub, a, b);
            break;
        case NH_STEP_TEST:
            result = test(s->sub, a, b);
            break;
        case NH_STEP_COMPARE:
            compare(c->flags, a, b);
            continue;
        case NH_STEP_FLAGS:
            result = flags(s->sub, c->flags);
            break;
        case NH_STEP_CHOOSE:
            result = a ? b : value_of(&h, s, 2);
            break;
        case NH_STEP_PURE:
            result = nh_image_pure[s->sub](a, b, value_of(&h, s, 2));
            break;
        case NH_STEP_LOAD:
        case NH_STEP_STORE: {
            uint32_t address = a + b;
            int bytes = s->sub & 7;
            bool loads = s->kind == NH_STEP_LOAD;
            spot m = place_at(c, address, (uint32_t)bytes);
            if (!reachable(c, s, m, address, bytes))
                return event(p, c, f, loads ? NH_CPU_LOAD_MISALIGNED : NH_CPU_STORE_MISALIGNED, address);
            if (loads && !began && !can_load(p, c, m))
                return STAY;
            if (m.in != IN_RAM && !(loads && m.in)) {
                if (c->budget <= 0 && !began)
                    return STAY;
                began = true;
            }
            if (!loads) {
                store(p, c, m, address, bytes, value_of(&h, s, 2));
                continue;
            }
            result = load(p, c, m, address, bytes);
            if (s->sub & 8)
                result = (uint32_t)((int32_t)(result << (32 - 8 * bytes)) >> (32 - 8 * bytes));
            break;
        }
        case NH_STEP_SPECIAL:
            if (c->budget <= 0 && !began)
                return STAY;
            began = true;
            result = control(p, c, (int)b, (nh_csr_op)(s->sub & 3), a, s->sub & 4);
            break;
        case NH_STEP_WHEN:
            if (a)
                continue;
            if (s - first == 1) { /* the condition, and this */
                cycles = e->cycles;
                waited = e->waits;
            }
            goto done;
        case NH_STEP_WHOLE:
            if (a % 4 != 0)
                return event(p, c, f, NH_CPU_BAD_FETCH, a);
            continue;
        case NH_STEP_UNIT:
            if (c->no_float)
                return prepare_unit(p, c);
            continue;
        case NH_STEP_DIVISOR:
            if (a == 0 && c->traps & NH_TRAP_DIVISION)
                return event(p, c, f, NH_CPU_DIVIDE, 0);
            continue;
        case NH_STEP_LIMIT:
            if (c->traps & NH_TRAP_STACK && a + b < c->x[NH_LIMIT_REGISTER])
                return event(p, c, f, NH_CPU_STACK, a + b);
            continue;
        case NH_STEP_ZEROS:
            cycles += nh_zeros(a, s->sub) * b;
            continue;
        case NH_STEP_JUMP:
            next = a;
            jumped = true;
            continue;
        case NH_STEP_EVENT:
            return raise(p, c, e, waits_too, (nh_cpu_event)s->sub, a);
        }
        if (s->to == NH_NO_REGISTER)
            continue;
        *place_of(&h, s->to) = result;
        bool half = s->kind == NH_STEP_SET && s->how & 3; /* of an address, not a stack pointer */
        if (s->to == NH_STACK_REGISTER && !half && result < c->sp_min)
            c->sp_min = result;
    }
done:
    c->budget -= cycles + (waits_too ? waited * c->wait : 0) + (jumped ? nh_across(c, next) : 0);
    c->retired++;
    c->pc = next;
    c->within = jumped ? 0 : e->after;
    return jumped ? JUMPED : GO_ON;
}

static const nh_entry *entry_at(uint32_t place) {
    return place ? (const nh_entry *)(nh_image_words + place) : NULL;
}

/* The entry for two numbers in a table in their order; NULL if there is none. */
static const nh_entry *look_up(const uint32_t *table, uint32_t count, uint32_t first, uint32_t second) {
    uint64_t key = (uint64_t)first << 32 | second;
    for (uint32_t from = 0, to = count; from < to;) {
        uint32_t middle = from + (to - from) / 2;
        const uint32_t *line = table + (size_t)3 * middle;
        uint64_t is = (uint64_t)line[0] << 32 | line[1];
        if (is == key)
            return entry_at(line[2]);
        if (is < key)
            from = middle + 1;
        else
            to = middle;
    }
    return NULL;
}

/* The number of the halfword at pc in the tables about code in RAM, UINT32_MAX if it is in none. */
static uint32_t copied_at(uint32_t pc) {
    for (const nh_piece *s = nh_image_pieces, *end = s + nh_image_pieces_count; s < end; s++)
        if (pc - s->base < s->size)
            return s->first + (pc - s->base) / 2;
    return UINT32_MAX;
}

uint32_t nh_image_elsewhere(uint32_t pc) {
    uint32_t copied = pc % 2 ? UINT32_MAX : copied_at(pc);
    return copied != UINT32_MAX ? nh_image_copied_map[copied] : (uint32_t)NH_UNKNOWN;
}

/* What stood at an address ahead of time. */
static const nh_entry *first_entry(const nh_cpu *c, uint32_t pc) {
    uint32_t at = pc - NH_FLASH_BASE, copied;
    if (at < nh_image_size)
        return nh_moved(c) ? NULL : entry_at(nh_image_entries[at / 2]);
    return (copied = copied_at(pc)) != UINT32_MAX ? entry_at(nh_image_copied_entries[copied]) : NULL;
}
/* The same for what the instruction before it says. */
static const nh_entry *entry_for(const nh_cpu *c, uint32_t pc, uint32_t within) {
    const nh_entry *e = first_entry(c, pc);
    if (e && e->within == within)
        return e;
    return look_up(nh_image_others, nh_image_others_count, pc, within);
}
/* What is said of an instruction in the middle of a block. */
static uint32_t said_before(const nh_cpu *c, uint32_t pc) {
    const nh_entry *e = first_entry(c, pc);
    return e ? e->within : 0;
}

/* What stands in RAM at c->pc, if it is the same as it was ahead of time or stands anywhere in the
 * image. */
static const nh_entry *in_ram_now(nh_cpu *c, spot m) {
    const uint8_t *from = ram_at(c, m);
    uint32_t room = NH_RAM_SIZE - m.from;
    const nh_entry *e = entry_for(c, c->pc, c->within);
    if (e && e->length <= room && get(from, e->length) == e->raw)
        return e;
    for (uint32_t length = 2; length <= 4 && length <= room; length += 2) {
        e = look_up(nh_image_movable, nh_image_movable_count, get(from, (int)length),
                    c->within << 1 | (c->pc % 4 == 0));
        if (e && e->length == length)
            return e;
    }
    return NULL;
}

#if NH_RV32
#include "interp_rv32.h"
#else
/* An instruction of which nobody knows what it does. */
static outcome step_unknown(nh_part *p, nh_cpu *c) {
    spot m = code_at(c, c->pc);
    fetched f = {.waits = false};
    if (c->pc % 2 != 0 || !m.in)
        return event(p, c, f, NH_CPU_BAD_FETCH, c->pc);
    if (c->budget <= 0)
        return STAY;
    f.length = 2;
    f.waits = m.in == IN_FLASH;
    f.raw = stands(c, m, 2);
    if (f.waits && !through_cache(c, m.from, 2))
        return STAY;
    /* But UDF is illegal by its definition, wherever it stands. */
    if (f.raw >> 8 != 0xde && (m.in == IN_RAM || (m.from >= nh_image_size && f.raw != 0xffff)))
        nh_fault(
            p, "0x%08x: 0x%04x stands in %s but nowhere in the firmware; code that is made at run time is not modelled",
            c->pc, f.raw, f.waits ? "flash" : "RAM");
    return event(p, c, f, NH_CPU_ILLEGAL, f.raw);
}
#endif

/* Carries out the instruction at c->pc. */
static outcome step(nh_part *p, nh_cpu *c) {
    if (c->pc % 2 == 0) {
        bool usual = !NH_MAPPED && c->pc - NH_FLASH_BASE < nh_image_size;
        spot m = usual ? (spot){IN_FLASH, c->pc - NH_FLASH_BASE, NULL} : code_at(c, c->pc);
        if (m.in == IN_FLASH && flash_is_away(c))
            return STAY; /* nh_image_run() waits */
        /* Where flash is seen through a window, it is the same code. With pages that the program can move, what is
         * known ahead of time is known of addresses. */
        uint32_t known = NH_MAPPED ? c->pc : NH_FLASH_BASE + m.from;
        const nh_entry *e = m.in == IN_RAM     ? in_ram_now(c, m)
                            : m.in == IN_FLASH ? entry_for(c, known, c->within)
                                               : NULL;
        if (e && m.in == IN_FLASH && !through_cache(c, m.from, e->length))
            return STAY;
        if (e)
            return carry_out(p, c, e, m.in == IN_FLASH);
    }
#if NH_RV32
    return step_rv32(p, c);
#else
    return step_unknown(p, c);
#endif
}

/* ----------------------------------------------------------------- running */

/* Carries out at least one instruction, and goes on to the next place where
 * run() may end or a translated block begins. */
static void interpret(nh_part *p, nh_cpu *c) {
    for (;;) {
        outcome o = step(p, c);
        if (o == STAY)
            return;
        uint32_t there = nh_at(c, c->pc);
        if (o == GO_ON && there == NH_INSIDE)
            continue;
        if ((there > NH_INSIDE && !c->within) || c->budget <= 0 || c->asleep)
            return;
    }
}

void nh_image_run(nh_part *p, void *state) {
    nh_cpu *c = state;
    while (c->budget > 0 && !c->asleep) {
        if (flash_is_away(c) && code_at(c, c->pc).in == IN_FLASH) {
            nh_core_awaits_flash(p);
            continue;
        }
        uint32_t where = nh_at(c, c->pc);
        if (where <= NH_INSIDE || c->within) {
            interpret(p, c);
            continue;
        }
        nh_left now = {hand_out(c), false};
        do {
            now = nh_image_code[nh_function_of(where) - 1](p, c, now.left, where);
            where = nh_at(c, c->pc);
        } while (!now.interpret && NH_LASTS(now.left) && where > NH_INSIDE && !c->within && !flash_is_away(c));
        take_back(c, now.left);
        if (now.interpret)
            interpret(p, c);
    }
    c->charge = c->bare = c->last = 0; /* how the run was cut leaves no trace */
}
