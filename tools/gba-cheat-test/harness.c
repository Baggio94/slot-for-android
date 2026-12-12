// GBA cheats changed during a game, the way slot. changes them: every change
// is retro_cheat_reset, then retro_cheat_set for each cheat turned on.
//
// A Code Breaker master code hooks an instruction of the game with a
// breakpoint. mGBA's retro_cheat_reset forgot the sets without putting that
// instruction back, the next set took the breakpoint for the game's own
// instruction, and retro_run never came back (Siham, 007 NightFire,
// 3.4.0-beta5). The test ROM loops in Thumb at the hooked address.
//
// usage: harness CORE
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdbool.h>
#include <stdint.h>
#include <signal.h>
#include <unistd.h>
#include <stdarg.h>
struct retro_game_info { const char* path; const void* data; size_t size; const char* meta; };
typedef bool (*env_t)(unsigned, void*);
static bool env(unsigned cmd, void* data) {
  if (cmd == 10) return true;            // SET_PIXEL_FORMAT
  if (cmd == 9 || cmd == 31) { *(const char**)data = "."; return true; } // system/save dir
  if (cmd == 15) { return false; }        // GET_VARIABLE
  return false;
}
static void vid(const void* d, unsigned w, unsigned h, size_t p) {}
static void aud(int16_t l, int16_t r) {}
static size_t audb(const int16_t* d, size_t f) { return f; }
static void poll(void) {}
static int16_t st(unsigned a, unsigned b, unsigned c, unsigned d) { return 0; }
static int step = 0;
static void hang(int s) { printf("FAILED: frozen at change %d, retro_run never came back\n", step); _exit(1); }
#define L(n) typeof(&n) p_##n = dlsym(h, #n)
void retro_init(void); void retro_set_environment(env_t); void retro_set_video_refresh(void*);
void retro_set_audio_sample(void*); void retro_set_audio_sample_batch(void*); void retro_set_input_poll(void*);
void retro_set_input_state(void*); bool retro_load_game(const struct retro_game_info*); void retro_run(void);
void retro_cheat_reset(void); void retro_cheat_set(unsigned, bool, const char*); void* retro_get_memory_data(unsigned);
int main(int argc, char** argv) {
  setvbuf(stdout, NULL, _IONBF, 0);
  void* h = dlopen(argv[1], RTLD_NOW); if (!h) { puts(dlerror()); return 2; }
  L(retro_init); L(retro_set_environment); L(retro_set_video_refresh); L(retro_set_audio_sample);
  L(retro_set_audio_sample_batch); L(retro_set_input_poll); L(retro_set_input_state); L(retro_load_game);
  L(retro_run); L(retro_cheat_reset); L(retro_cheat_set); L(retro_get_memory_data);
  p_retro_set_environment(env); p_retro_init();
  p_retro_set_video_refresh(vid); p_retro_set_audio_sample(aud); p_retro_set_audio_sample_batch(audb);
  p_retro_set_input_poll(poll); p_retro_set_input_state(st);
  // ROM: ARM entry switches to Thumb at 0x080000C8, which loops: nop; b 0x080000C8.
  static uint8_t rom[0x40000]; memset(rom, 0, sizeof rom);
  uint32_t b0 = 0xEA00002E, a0 = 0xE28F0001, a1 = 0xE12FFF10; memcpy(rom, &b0, 4); memcpy(rom + 0xC0, &a0, 4); memcpy(rom + 0xC4, &a1, 4);
  uint16_t t0 = 0x46C0, t1 = 0xE7FD; memcpy(rom + 0xC8, &t0, 2); memcpy(rom + 0xCA, &t1, 2);
  memcpy(rom + 0xA0, "CHEATTEST   ", 12); memcpy(rom + 0xAC, "ABCD01", 6); rom[0xB2] = 0x96;
  struct retro_game_info gi = { "test.gba", rom, sizeof rom, NULL };
  if (!p_retro_load_game(&gi)) { puts("load failed"); return 2; }
  signal(SIGALRM, hang);
  const char* code = "00000000+0000+100000C8+0007+32000000+0042";   // hook at 0x080000C8, then 0x42 -> 0x02000000
  // Work RAM, to see the cheat write (a core without it is only checked for freezing).
  uint8_t* wram = p_retro_get_memory_data(2);  // SYSTEM_RAM
  if (!wram) puts("no work RAM from this core: only checking that the game runs");
  for (step = 1; step <= 3; ++step) {
    p_retro_cheat_reset();
    p_retro_cheat_set(0, true, code);
    alarm(5);
    for (int f = 0; f < 10; ++f) p_retro_run();
    alarm(0);
    printf("change %d: the game runs, the cheat wrote 0x%02x\n", step, wram ? wram[0] : 0xFF);
    if (wram && wram[0] != 0x42) { puts("FAILED: the cheat did nothing"); return 1; }
    if (wram) wram[0] = 0;
  }
  // Cheats off mid-game: the game's own instruction must be back.
  p_retro_cheat_reset();
  alarm(5); for (int f = 0; f < 10; ++f) p_retro_run(); alarm(0);
  printf("cheats off: the game runs, the cheat wrote 0x%02x\n", wram ? wram[0] : 0xFF);
  if (wram && wram[0] != 0) { puts("FAILED: the cheat stayed on"); return 1; }
  puts("OK");
  return 0;
}
