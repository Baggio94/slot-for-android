/* Minimal libretro frontend for Gambatte's Game Link over TCP, as slot.
 * links two consoles: each runs its own game at the Game Boy's pace.
 * usage: link_harness CORE.so ROM Server|Client|None PORT FRAMES
 * Runs for as long as FRAMES last on a Game Boy, so a game held up by its
 * cable shows a speed under 100 %
 * Counts, from the second second on, the bytes right (C000) and wrong (C001)
 * of the ROMs of tools/gb-link-test/roms.py. Prints them with that speed, then the longest and the mean time a
 * frame took, in microseconds. SAVE=file writes a state at the end, LOAD=file
 * starts from one. */
#include <dlfcn.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "libretro.h"

static const char* role;
static const char* port;

static void logcb(enum retro_log_level level, const char* fmt, ...) {
	(void) level; va_list ap; va_start(ap, fmt); vfprintf(stderr, fmt, ap); va_end(ap);
}
static bool env(unsigned cmd, void* data) {
	switch (cmd) {
	case RETRO_ENVIRONMENT_GET_LOG_INTERFACE:
		((struct retro_log_callback*) data)->log = logcb;
		return true;
	case RETRO_ENVIRONMENT_GET_VARIABLE: {
		struct retro_variable* v = data;
		static const char* const local[] = { "1", "2", "7", "0", "0", "0", "0", "0", "0", "0", "0", "1" };
		static const char prefix[] = "gambatte_gb_link_network_server_ip_";
		v->value = NULL;
		if (!strcmp(v->key, "gambatte_gb_link_mode")) v->value = role;
		else if (!strcmp(v->key, "gambatte_gb_link_network_port")) v->value = port;
		else if (!strncmp(v->key, prefix, sizeof(prefix) - 1)) {
			int digit = atoi(v->key + sizeof(prefix) - 1);
			if (digit >= 1 && digit <= 12) v->value = local[digit - 1];
		}
		return v->value != NULL;
	}
	case RETRO_ENVIRONMENT_GET_CAN_DUPE:
		*(bool*) data = true;
		return true;
	case RETRO_ENVIRONMENT_SET_PIXEL_FORMAT:
		return true;
	case RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE:
		*(bool*) data = false;
		return true;
	default:
		return false;
	}
}
static void video(const void* d, unsigned w, unsigned h, size_t p) { (void) d; (void) w; (void) h; (void) p; }
static void audio(int16_t l, int16_t r) { (void) l; (void) r; }
static size_t audioBatch(const int16_t* d, size_t f) { (void) d; return f; }
static void poll(void) {}
static int16_t input(unsigned p, unsigned dev, unsigned idx, unsigned id) { (void) p; (void) dev; (void) idx; (void) id; return 0; }
static int64_t now(void) {
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec * 1000000000LL + t.tv_nsec;
}

#define SYM(name) typeof(&name) p_##name = dlsym(lib, #name); if (!p_##name) { fprintf(stderr, "missing %s\n", #name); return 2; }

int main(int argc, char** argv) {
	if (argc != 6) { fprintf(stderr, "usage\n"); return 2; }
	static char mode[32];
	snprintf(mode, sizeof(mode), "%s%s", strcmp(argv[3], "None") ? "Network " : "Not Connected", strcmp(argv[3], "None") ? argv[3] : "");
	role = mode;
	port = argv[4];
	int frames = atoi(argv[5]);
	void* lib = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
	if (!lib) { fprintf(stderr, "%s\n", dlerror()); return 2; }
	SYM(retro_set_environment) SYM(retro_set_video_refresh) SYM(retro_set_audio_sample)
	SYM(retro_set_audio_sample_batch) SYM(retro_set_input_poll) SYM(retro_set_input_state)
	SYM(retro_init) SYM(retro_load_game) SYM(retro_run) SYM(retro_get_memory_data)
	SYM(retro_serialize_size) SYM(retro_serialize) SYM(retro_unserialize)
	SYM(retro_unload_game) SYM(retro_deinit)
	p_retro_set_environment(env);
	p_retro_set_video_refresh(video);
	p_retro_set_audio_sample(audio);
	p_retro_set_audio_sample_batch(audioBatch);
	p_retro_set_input_poll(poll);
	p_retro_set_input_state(input);
	p_retro_init();
	static uint8_t rom[1 << 23];
	FILE* f = fopen(argv[2], "rb");
	size_t size = f ? fread(rom, 1, sizeof(rom), f) : 0;
	if (!size) return 2;
	fclose(f);
	struct retro_game_info info = { argv[2], rom, size, NULL };
	if (!p_retro_load_game(&info)) { fprintf(stderr, "load failed\n"); return 2; }
	static uint8_t state[1 << 20];
	if (getenv("LOAD")) {
		f = fopen(getenv("LOAD"), "rb");
		size = f ? fread(state, 1, sizeof(state), f) : 0;
		if (f) fclose(f);
		if (!p_retro_unserialize(state, size)) { printf("refused %zu, own size %zu\n", size, p_retro_serialize_size()); return 3; }
	}
	int64_t due = now(), longest = 0, total = 0;
	uint8_t* wram = p_retro_get_memory_data(RETRO_MEMORY_SYSTEM_RAM);
	unsigned right = 0, wrong = 0;
	uint8_t seen[2] = { wram[0], wram[1] };
	int64_t end = due + frames * 16742706LL;
	int i = 0;
	for (; now() < end; ++i) {
		int64_t began = now();
		p_retro_run();
		int64_t took = now() - began;
		if (i >= 60) { right += (uint8_t) (wram[0] - seen[0]); wrong += (uint8_t) (wram[1] - seen[1]); }
		seen[0] = wram[0]; seen[1] = wram[1];
		total += took;
		if (i >= 120 && took > longest) longest = took;
		due += 16742706;
		int64_t left = due - now();
		if (left > 0) {
			struct timespec t = { left / 1000000000, left % 1000000000 };
			nanosleep(&t, NULL);
		} else due = now();
	}
	printf("speed=%d%% right=%u wrong=%u longest_us=%lld mean_us=%lld size=%zu\n", i * 100 / frames, right, wrong,
		(long long) longest / 1000, (long long) total / (i ? i : 1) / 1000, p_retro_serialize_size());
	if (getenv("SAVE")) {
		size = p_retro_serialize_size();
		if (!p_retro_serialize(state, size)) return 3;
		f = fopen(getenv("SAVE"), "wb");
		fwrite(state, 1, size, f);
		fclose(f);
	}
	p_retro_unload_game();
	p_retro_deinit();
	dlclose(lib);
	return 0;
}
