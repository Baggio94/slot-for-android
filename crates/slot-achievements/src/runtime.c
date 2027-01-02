/* Small C ABI around the unmodified rcheevos runtime. The RA worker calls it,
   and the libretro thread for a console evaluated in place (the N64). */
#include "rc_runtime.h"
#include "rc_runtime_types.h"
#include <string.h>
#include <stdint.h>
#include <stddef.h>

#define SLOT_CHALLENGES 6
typedef struct {
    uint32_t challenge_count;
    uint32_t challenges[SLOT_CHALLENGES];
    uint32_t progress_id;
    char progress[32];
} slot_indicators;

typedef struct {
    const uint8_t *ram;
    const size_t *valid;
    const uint8_t *coverage;
    uint32_t console;
    uint32_t *earned;
    size_t capacity, count;
    slot_indicators *indicators;
} slot_frame;

/* The runtime's event/validation callbacks have no userdata argument. */
static _Thread_local slot_frame *current;

/* Matches COVERAGE_SIZE in lib.rs: the largest mapped space (CPS-3). */
#define SLOT_COVERAGE 0x80000

static int valid_address(uint32_t address) {
    /* The N64 is read in place: its whole RDRAM, valid[0] bytes, as the
       core lays it out (32-bit words in host order, as in RetroArch). */
    if (current->console == 2)
        return address < current->valid[0];
    /* Every console but the GBA marks the bytes its core actually mapped. */
    if (current->console != 5) {
        return address < SLOT_COVERAGE && current->coverage != NULL &&
            current->coverage[address] != 0;
    }
    size_t start;
    unsigned region;
    if (address < 0x8000) { start = 0; region = 0; }
    else if (address < 0x48000) { start = 0x8000; region = 1; }
    else { start = 0x48000; region = 2; }
    return address - start < current->valid[region];
}

static uint32_t peek(uint32_t address, uint32_t bytes, void *unused) {
    uint32_t value = 0, i;
    (void)unused;
    for (i = 0; i < bytes; ++i) {
        /* Outside the console's memory: zero, as in RetroArch. A set follows
           pointers that are empty for a while (outside a battle, on the title
           screen): that read must not hold back the other achievements. */
        if (address > UINT32_MAX - i || !valid_address(address + i))
            return 0;
        value |= ((uint32_t)current->ram[address + i]) << (8 * i);
    }
    return value;
}

static void event(const rc_runtime_event_t *ev) {
    if (ev->type == RC_RUNTIME_EVENT_ACHIEVEMENT_TRIGGERED && current->count < current->capacity)
        current->earned[current->count++] = ev->id;
    if (ev->type == RC_RUNTIME_EVENT_ACHIEVEMENT_PROGRESS_UPDATED)
        current->indicators->progress_id = ev->id;
}

size_t slot_ra_frame(rc_runtime_t *runtime, const uint8_t *ram, const size_t *valid,
                     const uint8_t *coverage, uint32_t console,
                     uint32_t *earned, size_t capacity, char *presence, size_t presence_size,
                     slot_indicators *indicators) {
    memset(indicators, 0, sizeof(*indicators));
    slot_frame frame = { ram, valid, coverage, console, earned, capacity, 0, indicators };
    current = &frame;
    rc_runtime_validate_addresses(runtime, event, valid_address);
    rc_runtime_do_frame(runtime, event, peek, NULL, NULL);
    rc_runtime_get_richpresence(runtime, presence, presence_size, peek, NULL, NULL);
    presence[presence_size - 1] = 0;
    current = NULL;
    /* Authoritative post-frame state, not a lossy UI event queue. */
    for (uint32_t i = 0; i < runtime->trigger_count; ++i) {
        const rc_runtime_trigger_t *entry = &runtime->triggers[i];
        if (entry->trigger && entry->trigger->state == RC_TRIGGER_STATE_PRIMED &&
            indicators->challenge_count < SLOT_CHALLENGES)
            indicators->challenges[indicators->challenge_count++] = entry->id;
    }
    if (indicators->progress_id)
        rc_runtime_format_achievement_measured(runtime, indicators->progress_id,
            indicators->progress, sizeof(indicators->progress));
    return frame.count;
}
