/* Plays a song (f32, 48 kHz, stereo) through the engine as on its first play and as when it is known, and prints the levels every few seconds. */
#include "../apple/Core/Sources/Master/master.c"
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
static double rms(const float *b, long n) { double s = 1e-12; for (long i = 0; i < n; i++) s += b[i] * b[i]; return 10 * log10(s / n); }
int main(int c, char **v) {
    FILE *f = fopen(v[1], "rb"); fseek(f, 0, 2); long n = ftell(f) / 4; rewind(f); float *in = malloc(n * 4), *o = malloc(n * 4); if (!fread(in, 4, n, f)) return 1;
    Master *m = malloc(tp_size()); float set[TP_SETTINGS] = { 0 }, look[TP_LOOK]; set[TP_MASTER] = set[TP_EVEN] = 1; set[TP_LEVEL] = set[TP_LOW] = set[TP_MID] = set[TP_HIGH] = .5f;
    if (c > 2) set[TP_STYLE] = atoi(v[2]);
    for (int turn = 0; turn < 2; turn++) {
        memcpy(o, in, n * 4); tp_start(m, 48000); tp_set(m, set); tp_song(m, turn ? look : 0); printf(turn ? "known  " : "first  "); clock_t t = clock();
        for (long i = 0; i < n; i += 960) { long k = n - i < 960 ? n - i : 960; tp_run(m, o + i, o + i + 1, k / 2, 2); if (i % (96000 * 15) == 0 && i) printf("%+5.1f(%5.1f>%5.1f)", m->gain, rms(in + i - 96000 * 5, 96000 * 5), rms(o + i - 96000 * 5, 96000 * 5)); }
        double p = 0; for (long i = 0; i < n; i++) p = fmax(p, fabs(o[i])); tp_look(m, look); printf("\n       loud %.1f, all of it %.1f > %.1f, top %.3f, %.0f times faster than it plays\n", look[0], rms(in, n), rms(o, n), p, n / 96000. / ((double)(clock() - t) / CLOCKS_PER_SEC));
    }
    static float quiet[96000]; double most_ = 0, first = 0; for (int s = 0; s < 40; s++) { memset(quiet, 0, sizeof quiet); clock_t t = clock(); tp_run(m, quiet, quiet + 1, 48000, 2); double d = (double)(clock() - t) / CLOCKS_PER_SEC; if (!s) first = d; most_ = fmax(most_, d); } printf("       silence after it: %.1f ms a second at first, at most %.1f\n", first * 1000, most_ * 1000);
}
