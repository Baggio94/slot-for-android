// Run against the adapter with DSperate's bundled wireframe homebrew.
#include "libretro.h"
#include <cassert>
#include <cstring>
#include <vector>

static const unsigned char wire[] = {
#include "wiretest_rom.inc"
};
static const char* layout = "top-bottom";
static unsigned frames, samples, last_height;
static bool env(unsigned cmd, void* arg) {
    switch (cmd) {
    case RETRO_ENVIRONMENT_SET_PIXEL_FORMAT:
        return *static_cast<retro_pixel_format*>(arg) == RETRO_PIXEL_FORMAT_XRGB8888;
    case RETRO_ENVIRONMENT_GET_VARIABLE:
        static_cast<retro_variable*>(arg)->value = layout;
        return true;
    case RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE:
        *static_cast<bool*>(arg) = true;
        return true;
    default: return false;
    }
}

int main() {
    std::vector<unsigned char> rom(0x20000);
    std::memcpy(rom.data(), wire, 512);
    std::memcpy(rom.data()+0x8000, wire+512, sizeof(wire)-512);
    std::memcpy(rom.data()+0x8400, "\xfe\xff\xff\xea", 4);
    retro_game_info game{nullptr, rom.data(), rom.size(), nullptr};
    retro_set_environment(env);
    retro_set_input_poll([]{});
    retro_set_input_state([](unsigned,unsigned,unsigned,unsigned) -> int16_t { return 0; });
    retro_set_video_refresh([](const void* p, unsigned w, unsigned h, size_t pitch) {
        assert(p && w == 256 && pitch == 1024);
        last_height = h;
        ++frames;
    });
    retro_set_audio_sample_batch([](const int16_t*, size_t n) { samples += n; return n; });
    retro_init();
    assert(retro_load_game(&game));
    for (int i = 0; i < 5; ++i) retro_run();
    assert(last_height == 384 && frames == 5 && samples > 0);
    std::vector<unsigned char> state(retro_serialize_size());
    assert(!state.empty() && retro_serialize(state.data(), state.size()));
    layout = "bottom";
    retro_run();
    assert(last_height == 192);
    assert(retro_unserialize(state.data(), state.size()));
    retro_reset();
    retro_run();
    retro_unload_game();
    assert(!retro_get_memory_size(RETRO_MEMORY_SYSTEM_RAM));
    retro_deinit();
}
