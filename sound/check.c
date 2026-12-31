/* Compares master.c with LabBand's own code (see check.sh), and tests what is new. Run: check <folder> */
#include "master.h"
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static int bad;
static void say(int ok, const char *what, double x) { printf("%s %s (%.4f)\n", ok ? "PASS" : "FAIL", what, x); bad += !ok; }
static float *load(const char *d, const char *n, long *len) { char p[600]; snprintf(p, 600, "%s/%s", d, n); FILE *f = fopen(p, "rb"); if (!f) return 0; fseek(f, 0, 2); *len = ftell(f) / 4; rewind(f); float *b = malloc(*len * 4 + 4); if (fread(b, 4, *len, f) != (size_t)*len) exit(2); fclose(f); return b; }
static float set[TP_SETTINGS];
static void plain(void) { memset(set, 0, sizeof set); set[TP_LEVEL] = set[TP_LOW] = set[TP_MID] = set[TP_HIGH] = .5f; }
static float *play(Master *m, const float *in, long n, float rate, const float *known) { float *b = malloc(n * 4); memcpy(b, in, n * 4); tp_start(m, rate); tp_set(m, set); tp_song(m, known); for (long i = 0; i < n; i += 1000) { long k = n - i < 1000 ? n - i : 1000; tp_run(m, b + i, b + i + 1, k / 2, 2); } return b; }
static double loud(const float *b, long from, long to) { double s = 0; for (long i = from; i < to; i++) s += b[i] * b[i]; return 10 * log10(s / (to - from) + 1e-12); }
static double peak(const float *b, long n) { double p = 0; for (long i = 0; i < n; i++) p = fmax(p, fabs(b[i])); return p; }
int main(int c, char **v) {
    long n, k; const char *d = v[1]; float *in = c > 1 ? load(d, "in.f32", &n) : 0; if (!in) return 2;
    Master *m = malloc(tp_size()); float look[TP_LOOK];
    for (int s = 0; s < 8; s++) for (int l = 0; l <= 10; l += 5) {
        char name[40]; snprintf(name, 40, "r%d_%d.f32", s, l); float *r = load(d, name, &k); if (!r) { printf("skipped %s\n", name); continue; }
        plain(); set[TP_MASTER] = 1; set[TP_STYLE] = s; set[TP_LEVEL] = l / 10.f;
        float *o = play(m, in, n, 48000, 0); double e = 0, t = 0; for (long i = 96000; i < n; i++) { e += (o[i] - r[i]) * (o[i] - r[i]); t += r[i] * r[i]; }
        snprintf(name, 40, "style %d at %d as LabBand, dB apart", s, l); double x = 10 * log10(e / t + 1e-20); say(x < -60, name, x); free(o); free(r);
    }
    plain(); float *o = play(m, in, n, 48000, 0); say(!memcmp(o, in, n * 4), "off leaves every bit as it is", 0); free(o); plain(); set[TP_EVEN] = 1; o = play(m, in, n, 48000, 0); say(!memcmp(o, in, n * 4), "as it comes, with only same loudness on, too", 0); free(o);
    set[TP_EQ] = 1; o = play(m, in, n, 48000, 0); tp_look(m, look); printf("look %f %f %f %f %f %f %f heard %f\n", look[0], look[1], look[2], look[3], look[4], look[5], look[6], look[7]);
    double e = 0; for (long i = 9600; i < n; i++) e = fmax(e, fabs(o[i] - in[i])); say(e < 1e-4, "flat bars change nothing", e); free(o);
    /* a tone at each bar goes up by what the bar says, less the headroom */
    static const float hz[] = { 64, 125, 250, 500, 1000, 2000, 4000, 8000 }; long tn = 96000 * 2; float *t = malloc(tn * 4);
    for (int rate = 44100; rate <= 48000; rate += 3900) for (int i = 0; i < 8; i++) { for (long j = 0; j < tn; j++) t[j] = .05f * sinf(6.2831853f * hz[i] * (j / 2) / rate); plain(); set[TP_EQ] = 1; set[TP_BARS + 1 + i] = 8; o = play(m, t, tn, rate, 0); double g = loud(o, tn / 2, tn) - loud(t, tn / 2, tn); say(fabs(g - 4) < .3, "bar at +8 dB with 4 dB of headroom", g); free(o); }
    /* all bars up on a loud song */
    plain(); set[TP_EQ] = 1; for (int i = 0; i < 10; i++) set[TP_BARS + i] = 12; float *big = malloc(n * 4); double p = peak(in, n); for (long i = 0; i < n; i++) big[i] = in[i] / p; o = play(m, big, n, 48000, 0); say(peak(o, n) <= .95, "bars up never go over the top", peak(o, n)); free(o);
    /* the same song quiet and loud, known and heard for the first time */
    double got[4]; for (int i = 0; i < 4; i++) { float *q = malloc(n * 4), g = i % 2 ? .55f : 1; for (long j = 0; j < n; j++) q[j] = in[j] * g; plain(); set[TP_MASTER] = set[TP_EVEN] = 1; o = play(m, q, n, 48000, 0); tp_look(m, look); if (i > 1) { free(o); o = play(m, q, n, 48000, look); } got[i] = loud(o, n / 4 * 3, n); free(o); free(q); }
    say(fabs(got[2] - got[3]) < .5, "known songs come out equally loud", got[2] - got[3]); say(fabs(got[0] - got[1]) < 5, "a new quiet song goes up only a little (5.2 dB apart before)", got[0] - got[1]);
    /* moving a bar and switching while a tone plays makes no jump */
    for (long j = 0; j < tn; j++) t[j] = .3f * sinf(6.2831853f * 200 * (j / 2) / 48000); plain(); tp_start(m, 48000); for (long i = 0; i < tn; i += 512) { if (i == 51200) { set[TP_EQ] = 1; set[TP_BARS + 3] = 10; tp_set(m, set); } if (i == 102400) { set[TP_MASTER] = 1; tp_set(m, set); } if (i == 153600) { set[TP_EQ] = set[TP_MASTER] = 0; tp_set(m, set); } tp_run(m, t + i, t + i + 1, 256, 2); }
    double jump = 0; for (long j = 4; j < tn; j += 2) jump = fmax(jump, fabs(t[j] - 2 * t[j - 2] + t[j - 4])); say(jump < .01, "no clicks while changing", jump);
    float bust[512]; for (int i = 0; i < 512; i++) bust[i] = NAN; plain(); set[TP_MASTER] = set[TP_EQ] = 1; tp_start(m, 48000); tp_set(m, set); tp_run(m, bust, bust + 1, 256, 2); say(peak(bust, 512) < 1 && bust[9] == bust[9], "a broken sample does no harm", bust[9]);
    float a[8] = { -14, -18, -19, -30, 10, .05f, 0, 99 }, b[8] = { -9, -14, -19, -26, 7, .1f, 0, 99 }, f[5]; tp_match(a, b, f); printf("match style %g level %g low %g mid %g high %g\n", f[0], f[1], f[2], f[3], f[4]); say(f[2] >= 0 && f[2] <= 1 && f[1] <= 1, "matching gives usable knobs", f[1]);
    /* the same song with its treble taken away gets it back when the other one is its example */
    float ex[TP_LOOK]; plain(); set[TP_EQ] = 1; free(play(m, in, n, 48000, 0)); tp_look(m, ex); float *dull = malloc(n * 4), z[2] = { 0, 0 }; for (long i = 0; i < n; i++) dull[i] = z[i % 2] += (in[i] - z[i % 2]) * .25f;
    float own[TP_LOOK]; free(play(m, dull, n, 48000, 0)); tp_look(m, own); plain(); set[TP_MASTER] = set[TP_EVEN] = 1; set[TP_STYLE] = 8; memcpy(set + TP_OTHER, ex, sizeof ex); o = play(m, dull, n, 48000, own);
    float now[TP_LOOK]; plain(); set[TP_EQ] = 1; free(play(m, o, n, 48000, 0)); tp_look(m, now); say(fabs((now[3] - now[2]) - (ex[3] - ex[2])) < fabs((own[3] - own[2]) - (ex[3] - ex[2])) - 1, "matching brings the treble nearer", (now[3] - now[2]) - (own[3] - own[2]));
    printf("%d wrong\n", bad); return !!bad;
}
