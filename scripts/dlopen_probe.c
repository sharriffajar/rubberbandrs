#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void *RubberBandState;
typedef int RubberBandOptions;

typedef RubberBandState (*fn_new)(unsigned int, unsigned int, RubberBandOptions, double, double);
typedef void (*fn_delete)(RubberBandState);
typedef void (*fn_reset)(RubberBandState);
typedef int (*fn_get_engine_version)(const void *);
typedef unsigned int (*fn_get_channel_count)(const void *);
typedef void (*fn_set_time_ratio)(RubberBandState, double);
typedef double (*fn_get_time_ratio)(const void *);
typedef void (*fn_set_pitch_scale)(RubberBandState, double);
typedef double (*fn_get_pitch_scale)(const void *);
typedef void (*fn_set_formant_scale)(RubberBandState, double);
typedef double (*fn_get_formant_scale)(const void *);
typedef unsigned int (*fn_get_samples_required)(const void *);
typedef unsigned int (*fn_get_latency)(const void *);
typedef unsigned int (*fn_get_start_delay)(const void *);
typedef unsigned int (*fn_get_preferred_start_pad)(const void *);
typedef void (*fn_process)(RubberBandState, const float *const *, unsigned int, int);
typedef int (*fn_available)(const void *);
typedef unsigned int (*fn_retrieve)(const void *, float *const *, unsigned int);

static const char *const REQUIRED_SYMBOLS[] = {
    "rubberband_new",
    "rubberband_delete",
    "rubberband_reset",
    "rubberband_get_engine_version",
    "rubberband_get_channel_count",
    "rubberband_study",
    "rubberband_process",
    "rubberband_available",
    "rubberband_retrieve",
    "rubberband_get_samples_required",
    "rubberband_get_latency",
    "rubberband_get_start_delay",
    "rubberband_get_preferred_start_pad",
    "rubberband_calculate_stretch",
    "rubberband_set_time_ratio",
    "rubberband_get_time_ratio",
    "rubberband_set_pitch_scale",
    "rubberband_get_pitch_scale",
    "rubberband_set_formant_scale",
    "rubberband_get_formant_scale",
    "rubberband_set_expected_input_duration",
    "rubberband_set_max_process_size",
    "rubberband_get_process_size_limit",
    "rubberband_set_key_frame_map",
    "rubberband_set_transients_option",
    "rubberband_set_detector_option",
    "rubberband_set_phase_option",
    "rubberband_set_formant_option",
    "rubberband_set_pitch_option",
    "rubberband_set_debug_level",
    "rubberband_set_default_debug_level",
};

static const char *const FORBIDDEN_LIBS[] = {
    "libfftw3",
    "libsamplerate",
    "libstdc++",
};

static int check_maps(int allow_forbidden) {
    FILE *fp = fopen("/proc/self/maps", "r");
    if (!fp) {
        perror("fopen /proc/self/maps");
        return 1;
    }
    char line[4096];
    int violations = 0;
    while (fgets(line, sizeof(line), fp)) {
        for (size_t i = 0; i < sizeof(FORBIDDEN_LIBS) / sizeof(FORBIDDEN_LIBS[0]); ++i) {
            if (strstr(line, FORBIDDEN_LIBS[i]) != NULL) {
                if (allow_forbidden) {
                    printf("  [info] loaded %s\n", FORBIDDEN_LIBS[i]);
                } else {
                    fprintf(stderr, "  [FAIL] forbidden dependency loaded: %s -> %s", FORBIDDEN_LIBS[i], line);
                    violations++;
                }
            }
        }
    }
    fclose(fp);
    return violations;
}

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "Usage: %s <path-to-librubberband.so.2> [--allow-forbidden]\n", argv[0]);
        return 2;
    }
    const char *path = argv[1];
    int allow_forbidden = (argc >= 3 && strcmp(argv[2], "--allow-forbidden") == 0);

    void *handle = dlopen(path, RTLD_NOW | RTLD_LOCAL);
    if (!handle) {
        fprintf(stderr, "dlopen failed for %s: %s\n", path, dlerror());
        return 1;
    }

    size_t nsyms = sizeof(REQUIRED_SYMBOLS) / sizeof(REQUIRED_SYMBOLS[0]);
    for (size_t i = 0; i < nsyms; ++i) {
        dlerror();
        void *sym = dlsym(handle, REQUIRED_SYMBOLS[i]);
        const char *err = dlerror();
        if (!sym || err) {
            fprintf(stderr, "Missing symbol: %s (%s)\n", REQUIRED_SYMBOLS[i], err ? err : "null");
            dlclose(handle);
            return 1;
        }
    }
    printf("OK: resolved all %zu rubberband_* symbols from %s\n", nsyms, path);

    fn_new p_new = (fn_new)dlsym(handle, "rubberband_new");
    fn_delete p_del = (fn_delete)dlsym(handle, "rubberband_delete");
    fn_get_engine_version p_ver = (fn_get_engine_version)dlsym(handle, "rubberband_get_engine_version");
    fn_get_channel_count p_ch = (fn_get_channel_count)dlsym(handle, "rubberband_get_channel_count");
    fn_get_time_ratio p_gtr = (fn_get_time_ratio)dlsym(handle, "rubberband_get_time_ratio");
    fn_get_pitch_scale p_gps = (fn_get_pitch_scale)dlsym(handle, "rubberband_get_pitch_scale");
    fn_get_formant_scale p_gfs = (fn_get_formant_scale)dlsym(handle, "rubberband_get_formant_scale");
    fn_get_samples_required p_req = (fn_get_samples_required)dlsym(handle, "rubberband_get_samples_required");
    fn_get_latency p_lat = (fn_get_latency)dlsym(handle, "rubberband_get_latency");
    fn_get_start_delay p_sd = (fn_get_start_delay)dlsym(handle, "rubberband_get_start_delay");
    fn_get_preferred_start_pad p_pad = (fn_get_preferred_start_pad)dlsym(handle, "rubberband_get_preferred_start_pad");
    fn_process p_proc = (fn_process)dlsym(handle, "rubberband_process");
    fn_available p_avail = (fn_available)dlsym(handle, "rubberband_available");
    fn_retrieve p_ret = (fn_retrieve)dlsym(handle, "rubberband_retrieve");

    /* ProcessRealTime = 1 */
    RubberBandState st = p_new(44100, 2, 1, 1.25, 1.0);
    if (!st) {
        fprintf(stderr, "rubberband_new returned NULL\n");
        dlclose(handle);
        return 1;
    }

    printf("  engine_version=%d channels=%u time_ratio=%.3f pitch_scale=%.3f formant_scale=%.3f\n",
           p_ver(st), p_ch(st), p_gtr(st), p_gps(st), p_gfs(st));
    printf("  samples_required=%u latency=%u start_delay=%u preferred_start_pad=%u\n",
           p_req(st), p_lat(st), p_sd(st), p_pad(st));

    /* Smoke process 2048 samples of zeros with final=1 */
    float buf0[2048] = {0};
    float buf1[2048] = {0};
    const float *in_ptrs[2] = {buf0, buf1};
    p_proc(st, in_ptrs, 2048, 1);
    int avail = p_avail(st);
    unsigned int total_out = 0;
    float out0[1024], out1[1024];
    float *out_ptrs[2] = {out0, out1};
    while (p_avail(st) > 0) {
        unsigned int got = p_ret(st, out_ptrs, 1024);
        if (got == 0) break;
        total_out += got;
    }
    printf("  smoke_avail_initial=%d total_retrieved=%u\n", avail, total_out);
    p_del(st);

    int violations = check_maps(allow_forbidden);
    dlclose(handle);
    if (violations > 0) {
        fprintf(stderr, "FAIL: %d forbidden library violation(s) detected in /proc/self/maps\n", violations);
        return 1;
    }
    printf("OK: /proc/self/maps dependency check passed\n");
    return 0;
}
