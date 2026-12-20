// SPDX-License-Identifier: GPL-3.0-or-later
#include "libretro.h"
#include "core/nds.h"
#include "core/state/state.h"
#if DSPERATE_JIT
#include "core/cpu/jit/jit.h"
#endif
#include <cstring>
#include <memory>

namespace {
retro_environment_t env;
retro_video_refresh_t video;
retro_audio_sample_batch_t audio;
retro_audio_sample_t sample;
retro_input_poll_t poll;
retro_input_state_t input;
std::unique_ptr<ds::NDS> machine;
constexpr unsigned width = 256, height = 192, pixels = width * height;
uint32_t screens[2 * pixels];
enum Layout { Both, Reversed, Top, Bottom };
Layout layout;

void update_layout() {
    // Share Slot's existing DS setting and L2 shortcut.
    retro_variable v{"melonds_screen_layout1", nullptr};
    layout = Both;
    if (env(RETRO_ENVIRONMENT_GET_VARIABLE, &v) && v.value) {
        if (!std::strcmp(v.value, "bottom-top")) layout = Reversed;
        if (!std::strcmp(v.value, "top")) layout = Top;
        if (!std::strcmp(v.value, "bottom")) layout = Bottom;
    }
}

void read_input() {
    poll();
    // DS KEYINPUT bits followed by X and Y, in DSperate's Button order.
    constexpr unsigned ids[] = {8, 0, 2, 3, 7, 6, 4, 5, 11, 10, 9, 1};
    unsigned keys = 0;
    for (unsigned i = 0; i < 12; ++i)
        if (input(0, RETRO_DEVICE_JOYPAD, 0, ids[i])) keys |= 1u << i;
    machine->io.set_buttons(keys);
    auto pointer = [](unsigned id) { return input(0, RETRO_DEVICE_POINTER, 0, id); };
    int x = (pointer(RETRO_DEVICE_ID_POINTER_X) + 32768) * 256 / 65536;
    int y = (pointer(RETRO_DEVICE_ID_POINTER_Y) + 32768) * (layout <= Reversed ? 384 : 192) / 65536;
    if (layout == Both) y -= 192;
    bool down = layout != Top && y >= 0 && y < 192 && pointer(RETRO_DEVICE_ID_POINTER_PRESSED);
    machine->io.set_touch(down ? x : 0, down ? y : 0, down);
}
}

void retro_set_environment(retro_environment_t cb) { env = cb; }
void retro_set_video_refresh(retro_video_refresh_t cb) { video = cb; }
void retro_set_audio_sample_batch(retro_audio_sample_batch_t cb) { audio = cb; }
void retro_set_audio_sample(retro_audio_sample_t cb) { sample = cb; }
void retro_set_input_poll(retro_input_poll_t cb) { poll = cb; }
void retro_set_input_state(retro_input_state_t cb) { input = cb; }
void retro_set_controller_port_device(unsigned, unsigned) {}
unsigned retro_api_version() { return RETRO_API_VERSION; }
unsigned retro_get_region() { return RETRO_REGION_NTSC; }
void retro_get_system_info(retro_system_info* info) {
    *info = {"DSperate", "6e87946", "nds", false, false};
}
void retro_get_system_av_info(retro_system_av_info* info) {
    unsigned h = layout <= Reversed ? 384 : 192;
    *info = {{width, h, width, 384, float(width) / h}, {59.8261, 32768}};
}
void retro_init() {}
void retro_unload_game() {
#if DSPERATE_JIT
    if (machine) ds::jit::detach(*machine);
#endif
    machine.reset();
}
void retro_deinit() { retro_unload_game(); }
void retro_reset() {
    if (!machine) return;
#if DSPERATE_JIT
    if (ds::jit::has_runtime()) ds::jit::flush_all();
#endif
    machine->reset();
    machine->io.start_rtc_clock();
    machine->setup_direct_boot();
}
bool retro_load_game(const retro_game_info* game) {
    retro_unload_game();
    retro_pixel_format fmt = RETRO_PIXEL_FORMAT_XRGB8888;
    if (!game || !game->data || !env(RETRO_ENVIRONMENT_SET_PIXEL_FORMAT, &fmt)) return false;
    const char* dir = nullptr;
    env(RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY, &dir);
    auto path = [dir](const char* name) {
        return dir && *dir ? std::string(dir) + "/" + name : std::string();
    };
    auto next = std::make_unique<ds::NDS>();
    if (!next->load_bios(path("bios9.bin"), path("bios7.bin"), path("firmware.bin"))) return false;
    // Match melonDS DS without modifying the player's firmware file.
    ds::bios::UserSettings user{};
    user.language = 1; // English
    next->write_user_settings(ds::NDS::UserField::Language, user);
    auto data = static_cast<const uint8_t*>(game->data);
    if (!next->load_rom_image(std::vector<uint8_t>(data, data + game->size))) return false;
    machine = std::move(next);
    retro_reset();
#if DSPERATE_JIT
    if (!ds::jit::attach(*machine, true, true)) {
        retro_unload_game();
        return false;
    }
#endif
    update_layout();
    return true;
}
void retro_run() {
    if (!machine) return;
    bool dirty = false;
    if (env(RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE, &dirty) && dirty) {
        update_layout();
        retro_system_av_info info;
        retro_get_system_av_info(&info);
        env(RETRO_ENVIRONMENT_SET_GEOMETRY, &info.geometry);
    }
    read_input();
    machine->run_frame();
    auto& gpu = machine->gpu;
    if (layout <= Reversed) {
        std::memcpy(screens, gpu.framebuffer(layout == Reversed), pixels * 4);
        std::memcpy(screens + pixels, gpu.framebuffer(layout != Reversed), pixels * 4);
        video(screens, width, height * 2, width * 4);
    } else {
        video(gpu.framebuffer(layout == Bottom), width, height, width * 4);
    }
    int16_t buf[2048];
    while (auto n = machine->spu.take(buf, 1024)) {
        if (audio) audio(buf, n);
        else if (sample) for (size_t i = 0; i < n; ++i) sample(buf[2*i], buf[2*i+1]);
    }
}
void* retro_get_memory_data(unsigned id) {
    if (!machine) return nullptr;
    if (id == RETRO_MEMORY_SAVE_RAM) return machine->cart->sram().data();
    if (id == RETRO_MEMORY_SYSTEM_RAM) return machine->bus.main_ram.get();
    return nullptr;
}
size_t retro_get_memory_size(unsigned id) {
    if (!machine) return 0;
    if (id == RETRO_MEMORY_SAVE_RAM) return machine->cart->sram().size();
    if (id == RETRO_MEMORY_SYSTEM_RAM) return machine->bus.main_ram_size();
    return 0;
}
size_t retro_serialize_size() {
    ds::state::Writer w;
    std::string err;
    return machine && machine->save_state(w, err) ? w.data().size() : 0;
}
bool retro_serialize(void* data, size_t size) {
    ds::state::Writer w;
    std::string err;
    if (!machine || !machine->save_state(w, err) || size < w.data().size()) return false;
    std::memcpy(data, w.data().data(), w.data().size());
    return true;
}
bool retro_unserialize(const void* data, size_t size) {
    ds::state::Reader r(static_cast<const uint8_t*>(data), size);
    std::string err;
    return machine && machine->load_state(r, err);
}
bool retro_load_game_special(unsigned, const retro_game_info*, size_t) { return false; }
void retro_cheat_reset() {}
void retro_cheat_set(unsigned, bool, const char*) {}
