/* drive.c - the computer reads a drive: USB Mass Storage Class, Bulk-Only Transport 1.0 (BOT), with the commands of
 * SPC-2, SBC and MMC that Windows and Linux begin with, and a file system FAT12 or FAT16 after Microsoft's
 * specification of FAT, version 1.03.
 *
 * What stands in the files of the first directory goes to the console, one after the other, and a note says which. It
 * writes nothing, and reads no other directories, no long names and no FAT32. A computer goes on asking whether the
 * medium is still there; this one does as well. */

/* Longest answer to a command. ESTIMATE: Windows and Linux give a drive tens of seconds. */
#define COMMAND (20 * NH_S)
#define NOT_YET (100 * NH_MS) /* before a drive that is not ready is asked again */
#define STILL_THERE NH_S
enum { SECTOR = 512, SECTORS = 8, COMMAND_BYTES = 31, STATUS_BYTES = 13, FATS = 32 };

/* What it wants to know, in this order */
typedef enum {
    WHO,
    IS_READY,
    FORMATS,
    CAPACITY,
    MAY_WRITE,
    START,
    CHAINS,
    NAMES,
    CONTENTS,
    PRESENT,
    WHY, /* after a command that failed */
} wish;

typedef struct drive {
    bool there;
    wish wish, failed; /* failed: which WHY is about */
    enum { COMMANDS, BRINGS, REPORTS } part;
    uint8_t command[COMMAND_BYTES], data[SECTORS * SECTOR];
    uint32_t tag;
    int asked, got;
    bool unhalts, twice; /* an endpoint has to be cleared; and was already */
    nh_time began, pause;

    uint32_t sectors;
    /* The file system: first sectors, sizes in sectors and the files that are left */
    uint32_t volume, chains, names, contents;
    int chain_sectors, name_count, cluster_sectors;
    bool sixteen;
    uint8_t chain[FATS * SECTOR];
    int chains_read, name; /* sectors; the entry that is looked at */
    uint8_t entries[SECTORS * SECTOR];
    uint32_t cluster, left, within; /* of the file: where it is, bytes, and the sector in the cluster */
    int text;                       /* so many bytes of `data` belong into the console, see computer.c */
} drive;

static uint32_t low_first(const uint8_t *b, int bytes) {
    uint32_t v = 0;
    for (int i = bytes; i--;)
        v = v << 8 | b[i];
    return v;
}
static uint32_t high_first(const uint8_t *b) {
    return (uint32_t)b[0] << 24 | (uint32_t)b[1] << 16 | (uint32_t)b[2] << 8 | b[3];
}

/* Begins a command of SCSI whose answer has `asked` bytes. */
static void order(nh_part *p, drive *d, wish wish, const uint8_t *command, int length, int asked) {
    memset(d->command, 0, sizeof d->command);
    memcpy(d->command, "USBC", 4);
    d->tag++;
    for (int i = 0; i < 4; i++) {
        d->command[4 + i] = (uint8_t)(d->tag >> 8 * i);
        d->command[8 + i] = (uint8_t)(asked >> 8 * i);
    }
    d->command[12] = asked ? 0x80 : 0;
    d->command[14] = (uint8_t)length;
    memcpy(d->command + 15, command, (size_t)length);
    d->wish = wish;
    d->part = COMMANDS;
    d->asked = asked;
    d->got = 0;
    d->twice = false;
    d->began = nh_now(p);
}

static void read_sectors(nh_part *p, drive *d, wish wish, uint32_t from, int count) {
    const uint8_t read[10] = {
        0x28,           0, (uint8_t)(from >> 24), (uint8_t)(from >> 16), (uint8_t)(from >> 8), (uint8_t)from, 0, 0,
        (uint8_t)count, 0};
    order(p, d, wish, read, sizeof read, count * SECTOR);
}

static void simple(nh_part *p, drive *d, wish wish) {
    static const struct {
        uint8_t command[10];
        int length, asked;
    } orders[] = {
        [WHO] = {{0x12, 0, 0, 0, 36}, 6, 36},
        [IS_READY] = {{0x00}, 6, 0},
        [FORMATS] = {{0x23, [8] = 0xfc}, 10, 0xfc},
        [CAPACITY] = {{0x25}, 10, 8},
        [MAY_WRITE] = {{0x1a, 0, 0x3f, 0, 0xc0}, 6, 0xc0},
        [PRESENT] = {{0x00}, 6, 0},
        [WHY] = {{0x03, 0, 0, 0, 18}, 6, 18},
    };
    order(p, d, wish, orders[wish].command, orders[wish].length, orders[wish].asked);
}

static void rest_until(nh_part *p, drive *d, wish next, nh_time length) {
    simple(p, d, next);
    d->pause = nh_now(p) + length;
    d->began = d->pause;
}

/* What a drive says of itself, with the spaces at its end taken away */
static void words(char *to, const uint8_t *from, int length) {
    int end = 0;
    for (int i = 0; i < length; i++) {
        to[i] = from[i] < ' ' || from[i] > '~' ? '?' : (char)from[i];
        if (to[i] != ' ')
            end = i + 1;
    }
    to[end] = 0;
}

static const char *starts(drive *d) {
    const uint8_t *b = d->data;
    if (b[510] != 0x55 || b[511] != 0xaa)
        return "has no 55 aa at the end of its first sector";
    if (b[0] != 0xeb && b[0] != 0xe9) {
        /* A table of partitions: the first one */
        if (d->volume || !low_first(b + 446 + 8, 4))
            return "has no file system";
        d->volume = low_first(b + 446 + 8, 4);
        return NULL;
    }
    uint32_t reserved = low_first(b + 14, 2), fats = b[16], names = low_first(b + 17, 2);
    uint32_t total = low_first(b + 19, 2), fat = low_first(b + 22, 2);
    total = total ? total : low_first(b + 32, 4);
    d->cluster_sectors = b[13];
    if (low_first(b + 11, 2) != SECTOR || !d->cluster_sectors || (d->cluster_sectors & (d->cluster_sectors - 1)))
        return "has a file system with sectors or clusters of a size that cannot be";
    if (!reserved || !fats || !fat || !names || names % 16)
        return "has a file system that is not FAT12 or FAT16";
    d->chains = d->volume + reserved;
    d->chain_sectors = (int)fat;
    d->names = d->chains + fats * fat;
    d->name_count = (int)names;
    d->contents = d->names + names / 16;
    if (d->volume + total > d->sectors || d->contents >= d->volume + total)
        return "has a file system that is larger than the drive";
    uint32_t clusters = (d->volume + total - d->contents) / (uint32_t)d->cluster_sectors;
    d->sixteen = clusters >= 4085;
    if (clusters >= 65525 || fat > FATS || names / 16 > SECTORS)
        return "has a file system that is too large for this computer";
    if (fat * SECTOR < (d->sixteen ? (clusters + 2) * 2 : ((clusters + 2) * 3 + 1) / 2))
        return "has a table of its clusters that is too short for them";
    return NULL;
}

static uint32_t next_cluster(const drive *d, uint32_t n) {
    if (d->sixteen)
        return n * 2 + 1 < sizeof d->chain ? low_first(d->chain + n * 2, 2) : 0;
    uint32_t two = n * 3 / 2 + 1 < sizeof d->chain ? low_first(d->chain + n * 3 / 2, 2) : 0;
    return n & 1 ? two >> 4 : two & 0xfff;
}

static const char *read_file(nh_part *p, drive *d) {
    uint32_t end = d->sixteen ? 0xfff8 : 0xff8;
    if (d->within == (uint32_t)d->cluster_sectors) {
        d->cluster = next_cluster(d, d->cluster);
        d->within = 0;
    }
    if (d->cluster < 2 || d->cluster >= end)
        return "has a file whose clusters end before its bytes do";
    uint32_t left = (d->left + SECTOR - 1) / SECTOR, count = (uint32_t)d->cluster_sectors - d->within;
    count = count < left ? count : left;
    count = count < SECTORS ? count : SECTORS;
    read_sectors(p, d, CONTENTS, d->contents + (d->cluster - 2) * (uint32_t)d->cluster_sectors + d->within, (int)count);
    d->within += count;
    return NULL;
}

/* The next file of the directory, or it has seen them all. */
static const char *next_file(nh_part *p, drive *d) {
    for (; d->name < d->name_count; d->name++) {
        const uint8_t *e = d->entries + 32 * d->name;
        if (!e[0])
            break;
        if (e[0] == 0xe5 || e[11] & 0x18) /* erased, a directory, the name of the volume, or a part of a long name */
            continue;
        char name[9], end[4];
        words(name, e, 8);
        words(end, e + 8, 3);
        d->left = low_first(e + 28, 4);
        d->cluster = low_first(e + 26, 2);
        d->within = 0;
        d->name++;
        nh_note(p, "a file on the drive: %s.%s, %u bytes", name, end, (unsigned)d->left);
        if (d->left)
            return read_file(p, d);
    }
    rest_until(p, d, PRESENT, STILL_THERE);
    return NULL;
}

/* A command is over; `status` is that of BOT: 0 is good. The next one follows, or it says why the drive is useless. */
static const char *carried_out(nh_part *p, drive *d, int status) {
    const uint8_t *b = d->data;
    const char *why = NULL;
    char maker[9], product[17];
    if (d->wish == WHY) {
        int key = b[2] & 15;
        if (d->failed == IS_READY && (key == 2 || key == 6)) { /* not ready; or something has changed */
            rest_until(p, d, IS_READY, NOT_YET);
            return NULL;
        }
        if (d->failed == FORMATS) {
            simple(p, d, CAPACITY);
            return NULL;
        }
        if (d->failed == MAY_WRITE) {
            read_sectors(p, d, START, 0, 1);
            return NULL;
        }
        if (d->failed == PRESENT) {
            nh_note(p, "the drive has no medium any more");
            rest_until(p, d, IS_READY, STILL_THERE);
            return NULL;
        }
        nh_note(p, "the drive fails with sense key %d, code %02x %02x", key, b[12], b[13]);
        return "refuses a command that a drive has to know";
    }
    if (status) {
        d->failed = d->wish;
        simple(p, d, WHY);
        return NULL;
    }
    int got = d->got;
    switch (d->wish) {
    case WHO:
        if (got < 36 || (b[0] & 0x1f))
            return "does not say that it is a disk";
        words(maker, b + 8, 8);
        words(product, b + 16, 16);
        nh_note(p, "a drive: %s %s", maker, product);
        simple(p, d, IS_READY);
        break;
    case IS_READY:
        simple(p, d, FORMATS);
        break;
    case FORMATS:
        simple(p, d, CAPACITY);
        break;
    case CAPACITY:
        if (got < 8 || high_first(b + 4) != SECTOR || !(high_first(b) + 1))
            return "has sectors of another size than 512 bytes";
        d->sectors = high_first(b) + 1;
        simple(p, d, MAY_WRITE);
        break;
    case MAY_WRITE:
        if (got < 4)
            return "says too little about its mode";
        nh_note(p, "the drive has %u sectors and %s", (unsigned)d->sectors,
                b[2] & 0x80 ? "can only be read" : "can be written");
        d->volume = 0;
        read_sectors(p, d, START, 0, 1);
        break;
    case START: {
        uint32_t before = d->volume;
        if ((why = starts(d)))
            break;
        d->chains_read = 0;
        if (d->volume != before)
            read_sectors(p, d, START, d->volume, 1);
        else
            read_sectors(p, d, CHAINS, d->chains, d->chain_sectors < SECTORS ? d->chain_sectors : SECTORS);
        break;
    }
    case CHAINS: {
        memcpy(d->chain + d->chains_read * SECTOR, b, (size_t)got);
        d->chains_read += got / SECTOR;
        int left = d->chain_sectors - d->chains_read;
        if (left > 0)
            read_sectors(p, d, CHAINS, d->chains + (uint32_t)d->chains_read, left < SECTORS ? left : SECTORS);
        else
            read_sectors(p, d, NAMES, d->names, d->name_count / 16);
        break;
    }
    case NAMES:
        memcpy(d->entries, b, sizeof d->entries);
        d->name = 0;
        why = next_file(p, d);
        break;
    case CONTENTS:
        d->text = d->left < (uint32_t)got ? (int)d->left : got;
        d->left -= (uint32_t)d->text;
        why = d->left ? read_file(p, d) : next_file(p, d);
        break;
    default:
        rest_until(p, d, PRESENT, STILL_THERE);
    }
    return why;
}

/* Of a command, the data or its status */
static const char *brought(nh_part *p, drive *d, const uint8_t *data, int length, int most) {
    if (d->part == BRINGS) {
        if (d->got + length > d->asked)
            return "sends more than it was asked for";
        memcpy(d->data + d->got, data, (size_t)length);
        d->got += length;
        if (length < most || d->got == d->asked)
            d->part = REPORTS;
        return NULL;
    }
    if (length != STATUS_BYTES || memcmp(data, "USBS", 4) || low_first(data + 4, 4) != d->tag || data[12] > 1)
        return "ends a command with nonsense";
    if (!data[12] && low_first(data + 8, 4) != (uint32_t)(d->asked - d->got))
        return "says wrongly how much of its answer was missing";
    if (!data[12] && d->got < d->asked && d->wish >= START && d->wish <= CONTENTS)
        return "sends less than a sector";
    return carried_out(p, d, data[12]);
}
