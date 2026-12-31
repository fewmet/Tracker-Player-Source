/*
 * The sound of Tracker Player: the EQ, the mastering and the levelling between songs.
 * SPDX-License-Identifier: AGPL-3.0-or-later
 *
 * The filters, the mastering styles, the band compressor, the limiter, the exciter, the width, the measuring and the
 * matching are from LabBand (https://github.com/Blueturboguy07/labband, commit 860f60c, AGPL-3.0-or-later):
 * native/core/src/bits.rs, fx.rs and lab.rs, web/packs/edit/master-sound.ts and reference.tsx.
 * LabBand's effects come from openDAW (https://github.com/andremichelle/openDAW, AGPL-3.0-or-later).
 * Changed on 2026-12-30 for Tracker Player: written in C so that one file runs in the site, on Android and on Apple's
 * systems; any sample rate; the bars, their headroom and the levelling between songs are new.
 * sound/check.sh compares it with LabBand's own code.
 */
#include "master.h"

#ifdef __wasm__
double sin(double), cos(double), pow(double, double), exp(double), log10(double), tanh(double);
#define sqrt __builtin_sqrt
#define floorf __builtin_floorf
#define fabsf __builtin_fabsf
#define fabs __builtin_fabs
void *memset(void *to, int v, unsigned long n) { unsigned char *p = to; while (n--) *p++ = (unsigned char)v; return to; }
void *memcpy(void *to, const void *from, unsigned long n) { unsigned char *p = to; const unsigned char *q = from; while (n--) *p++ = *q++; return to; }
#elif defined TP_BARE /* built without the system's headers */
double sin(double), cos(double), pow(double, double), exp(double), log10(double), tanh(double);
#define sqrt __builtin_sqrt
#define floorf __builtin_floorf
#define fabsf __builtin_fabsf
#define fabs __builtin_fabs
void *memset(void *, int, __SIZE_TYPE__);
void *memcpy(void *, const void *, __SIZE_TYPE__);
#else
#include <math.h>
#include <string.h>
#endif

#define CHUNK 64
#define BLOCKS 9000 /* 30 minutes of 0.2 s */
#define STEPS 480   /* half a dB a step, from -120 dB up */
#define TARGET -11.0f
#define QUICK .06f /* how fast a setting glides, a part of the way every 64 samples */
#define GENTLY .0008f
#define SURE 15 /* seconds of a new song before it is matched to another one */

typedef struct { double b[3], a[2], z[2][2]; int flat; } Bq;
enum { LOW, HIGH, PEAK, LOWSHELF, HIGHSHELF };

static float least(float a, float b) { return a < b ? a : b; }
static float most(float a, float b) { return a > b ? a : b; }
static float within(float x, float a, float b) { return x < a ? a : x > b ? b : x; }

/* dB to factor and back, as fast as LabBand does it */
static float db(float v) {
    union { unsigned u; float f; } p;
    float x = within(v * 0.1660964f, -100, 100), i = floorf(x), f = x - i;
    p.u = (unsigned)((int)i + 127) << 23;
    return p.f * (1 + f * (0.69304f + f * (0.24129f + f * (0.05233f + f * 0.01334f))));
}
static float to_db(float v) {
    union { float f; unsigned u; } p = { most(v, 1e-7f) }, q;
    int e = (int)(p.u >> 23) - 127;
    q.u = (p.u & 0x7fffff) | 0x3f800000;
    float m = q.f - 1;
    return 6.0206f * ((float)e + m * (1.4253f + m * (-0.6046f + m * 0.1793f)));
}
static float slow(float s, float rate) { return s <= 0 ? 1 : 1 - (float)exp(-1.0 / (s * rate)); }

static void shape(Bq *q, int kind, float hz, float width, float gain, float rate) {
    double w = 6.283185307179586 * within(hz, 10, rate * 0.479f) / rate, sn = sin(w), cs = cos(w);
    double al = sn / (2 * (double)width), g = pow(10, gain / 40.0), k = 2 * sqrt(g) * al, b0, b1, b2, a0, a1, a2;
    if (kind == LOW) { b0 = b2 = (1 - cs) / 2; b1 = 1 - cs; a0 = 1 + al; a1 = -2 * cs; a2 = 1 - al; }
    else if (kind == HIGH) { b0 = b2 = (1 + cs) / 2; b1 = -1 - cs; a0 = 1 + al; a1 = -2 * cs; a2 = 1 - al; }
    else if (kind == PEAK) { b0 = 1 + al * g; b1 = -2 * cs; b2 = 1 - al * g; a0 = 1 + al / g; a1 = -2 * cs; a2 = 1 - al / g; }
    else {
        double s = kind == LOWSHELF ? 1 : -1;
        b0 = g * ((g + 1) - s * (g - 1) * cs + k); b1 = s * 2 * g * ((g - 1) - s * (g + 1) * cs); b2 = g * ((g + 1) - s * (g - 1) * cs - k);
        a0 = (g + 1) + s * (g - 1) * cs + k; a1 = -s * 2 * ((g - 1) + s * (g + 1) * cs); a2 = (g + 1) + s * (g - 1) * cs - k;
    }
    q->b[0] = b0 / a0; q->b[1] = b1 / a0; q->b[2] = b2 / a0; q->a[0] = a1 / a0; q->a[1] = a2 / a0;
    q->flat = gain == 0 && kind >= PEAK;
}
static inline float pass(Bq *q, int c, float x) {
    double *z = q->z[c], y = q->b[0] * x + z[0];
    z[0] = q->b[1] * x - q->a[0] * y + z[1];
    z[1] = q->b[2] * x - q->a[1] * y;
    return (float)y;
}
static int idle(Bq *q) {
    if (!q->flat) return 0;
    for (int i = 0; i < 4; i++) if (fabs(q->z[i / 2][i % 2]) >= 1e-9) return 0;
    memset(q->z, 0, sizeof q->z);
    return 1;
}
/* Silence must end at nothing: numbers too small for the processor's fast way make it many times slower. */
static void calm(Bq *q, int n) { for (; n--; q++) for (int i = 0; i < 4; i++) if (fabs(q->z[i / 2][i % 2]) < 1e-25) q->z[i / 2][i % 2] = 0; }
static void calm1(float *x) { if (fabsf(*x) < 1e-25f) *x = 0; }
static void stereo(Bq *q, float *l, float *r, int n) {
    if (!idle(q)) for (int i = 0; i < n; i++) { l[i] = pass(q, 0, l[i]); r[i] = pass(q, 1, r[i]); }
}

/* LabBand's styles: low, middle, high (dB) and the place of the middle; more under 50 Hz; width (5 = as it is); how much the bands are squeezed;
   dB into the limiter at light, normal and heavy; how much of the tones is left at light; and what the style does to a song, for the matching. */
typedef struct { float eq[4], sub, wide, squeeze, push[3], soft, does[5]; } Style;
static const Style STYLES[8] = {
    /* Universal */ { { .5f, .4f, 2.2f, 1400 }, 0, 5.8f, .43f, { -2.3f, .6f, 1.2f }, 1, { .1f, 1.4f, 1, .2f, 0 } },
    /* Fire      */ { { 2.6f, -3.4f, 3.1f, 420 }, 10, 4.7f, 0, { -2.3f, -1.5f, 7.6f }, .4f, { 3.3f, .9f, .3f, .5f, 0 } },
    /* Clarity   */ { { -1.2f, -2.4f, 1.9f, 1100 }, 0, 4.9f, .15f, { -1, .8f, 3.1f }, 1, { -.1f, 2.7f, 0, -.3f, 0 } },
    /* Tape      */ { { -.5f, 2.1f, 3.4f, 370 }, 0, 5.2f, 0, { -.1f, 2, 6.4f }, 1, { -.6f, 3.5f, 2, .4f, 0 } },
    /* Natural   */ { { .3f, -1.8f, -.7f, 2600 }, 0, 6.1f, .48f, { 1, 2.2f, 10.5f }, 1, { .1f, -.9f, 1.8f, 1, 0 } },
    /* Spatial   */ { { -1.7f, 1, 2.8f, 320 }, 0, 8.4f, .21f, { -1, .8f, 4.2f }, 1, { -.7f, 3.2f, .6f, 0, 2 } },
    /* Cinematic */ { { -1.7f, -1.2f, 1.1f, 1100 }, 0, 5.4f, .17f, { -2, -.4f, 1.3f }, 1, { -.3f, 2.2f, -1.3f, -.3f, 0 } },
    /* Punch     */ { { .3f, -2.1f, 7.9f, 450 }, 6, 10, 0, { 4.8f, 8.3f, 20 }, 1, { 1.6f, 6.7f, 5.8f, 1.8f, 2 } },
};
static float push_at(const Style *s, float level) { return level < .5f ? s->push[0] + (s->push[1] - s->push[0]) * level * 2 : s->push[1] + (s->push[2] - s->push[1]) * (level - .5f) * 2; }

/* What the chain is set to. These glide, so moving a bar makes no clicks. */
enum { BAR, EQL = BAR + 10, EQM, EQH, EQHZ, SUB, BITE, WIDE, SQUEEZE, PUSH, AIR, HEAD, GOALS };

typedef struct { float thr, slope, att, rel, g, env; } Band;

struct Master {
    float rate;
    float given[TP_SETTINGS]; int told, seen;
    float next[TP_LOOK]; int songs, song;
    float now[GOALS], goal[GOALS]; int settled, fresh; float glide;
    int eq_on, master_on, even;
    float eq_mix, master_mix;           /* 0..1, how much is heard */
    Bq bar[10], tone[3], sub, bite, split[3][2], keep[3][2], side;
    Band band[4]; float post;
    Bq ex[2][1], ex_half; float ex_last[2], ex_dc[2], ex_xy[2], ex_drive, ex_post;
    float lim_g, lim_att, lim_rel, safe_g;
    float gain; int gain_ready;
    /* measuring */
    Bq ear[2], lo[2], hi[2];
    float known[TP_LOOK]; int matched; float sum, block[BLOCKS]; int in_sum, blocks;
    double e[5], frames; float top, highest; int in_top, tops[STEPS], top_count;
    float loud;
};

int tp_size(void) { return (int)sizeof(Master); }

static void forget(Master *m) {
    memset(m->ear, 0, sizeof m->ear); memset(m->lo, 0, sizeof m->lo); memset(m->hi, 0, sizeof m->hi);
    shape(&m->ear[0], HIGHSHELF, 1500, .7f, 4, m->rate); shape(&m->ear[1], HIGH, 40, .5f, 0, m->rate);
    for (int i = 0; i < 2; i++) { shape(&m->lo[i], LOW, 220, .6f, 0, m->rate); shape(&m->hi[i], HIGH, 4200, .6f, 0, m->rate); }
    m->sum = 0; m->in_sum = m->blocks = 0; memset(m->e, 0, sizeof m->e); m->frames = 0;
    m->top = 0; m->highest = 1e-6f; m->in_top = m->top_count = 0; memset(m->tops, 0, sizeof m->tops);
    m->loud = -99; m->gain_ready = 0; m->matched = 0;
}
void tp_start(Master *m, float rate) {
    memset(m, 0, sizeof *m);
    m->rate = rate; m->fresh = 1; m->glide = QUICK; m->post = 1;
    const float cross[3] = { 200, 1000, 5000 };
    for (int k = 0; k < 3; k++) for (int j = 0; j < 2; j++) { shape(&m->split[k][j], LOW, cross[k], .707f, 0, rate); shape(&m->keep[k][j], HIGH, cross[k], .707f, 0, rate); }
    shape(&m->side, LOW, 400, .707f, 0, rate);
    for (int c = 0; c < 2; c++) shape(&m->ex[c][0], HIGH, 4000, .7f, 0, rate);
    shape(&m->ex_half, LOW, 9500, .6f, 0, rate);
    m->ex_drive = db(10) * (1 + 30 / 25.0f); m->ex_post = db(-14) * (.4f + 30 / 100.0f) / (float)sqrt(m->ex_drive);
    m->lim_att = slow(.0002f, rate);
    m->lim_rel = slow(.25f, rate);
    m->given[TP_LEVEL] = m->given[TP_LOW] = m->given[TP_MID] = m->given[TP_HIGH] = .5f;
    m->gain = 0;
    forget(m);
}
void tp_set(Master *m, const float *s) {
    memcpy(m->given, s, sizeof m->given);
    __atomic_add_fetch(&m->told, 1, __ATOMIC_RELEASE);
}
void tp_song(Master *m, const float *look) {
    if (look) memcpy(m->next, look, sizeof m->next); else memset(m->next, 0, sizeof m->next);
    __atomic_add_fetch(&m->songs, 1, __ATOMIC_RELEASE);
}

/* the settings of the chain, as LabBand's masterChain makes them */
static void aim(Master *m) {
    const float *s = m->given; float *g = m->goal, up = 0;
    int style = (int)within(s[TP_STYLE], 0, 8);
    float level = within(s[TP_LEVEL], 0, 1), knob[3] = { s[TP_LOW], s[TP_MID], s[TP_HIGH] };
    if (style == 8) {
        float own[TP_LOOK], found[5];
        style = 0; m->matched = 1;
        if (m->known[TP_LOUD] != 0) memcpy(own, m->known, sizeof own); else tp_look(m, own);
        if (s[TP_OTHER] != 0 && own[TP_HEARD] >= SURE) {
            if (s[TP_EVEN] > .5f) own[TP_LOUD] = s[TP_OTHER]; /* the levelling sees to that */
            tp_match(own, s + TP_OTHER, found);
            style = (int)found[0]; level = within(found[1] + level - .5f, 0, 1);
            for (int i = 0; i < 3; i++) knob[i] += found[2 + i] - .5f;
        } else m->matched = 0;
    }
    const Style *y = &STYLES[style];
    float k = level < .5f ? y->soft + (1 - y->soft) * level * 2 : 1;
    m->eq_on = s[TP_EQ] > .5f; m->master_on = s[TP_MASTER] > .5f; m->even = s[TP_EVEN] > .5f;
    for (int i = 0; i < 10; i++) { g[BAR + i] = within(s[TP_BARS + i], -12, 12); up = most(up, g[BAR + i]); }
    g[HEAD] = -up / 2;
    for (int i = 0; i < 3; i++) g[EQL + i] = y->eq[i] * k + (within(knob[i], 0, 1) - .5f) * 12;
    g[EQHZ] = y->eq[3]; g[SUB] = y->sub * k; g[BITE] = style == 7 ? 5.2f : 0; g[AIR] = style == 3;
    g[WIDE] = y->wide; g[SQUEEZE] = y->squeeze; g[PUSH] = push_at(y, level);
    m->settled = 0;
}
static void make(Master *m) {
    static const float hz[10] = { 32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000 };
    const float *v = m->now, r = m->rate;
    for (int i = 0; i < 10; i++) shape(&m->bar[i], i == 0 ? LOWSHELF : i == 9 ? HIGHSHELF : PEAK, i == 0 ? 45 : i == 9 ? 11000 : hz[i], i == 0 || i == 9 ? .707f : 1.3f, v[BAR + i], r);
    shape(&m->tone[0], LOWSHELF, 180, .707f, v[EQL], r); shape(&m->tone[1], PEAK, v[EQHZ], .7f, v[EQM], r); shape(&m->tone[2], HIGHSHELF, 5500, .707f, v[EQH], r);
    shape(&m->sub, LOWSHELF, 50, .707f, v[SUB], r); shape(&m->bite, PEAK, 3500, 8 * (float)pow(.05, .75), v[BITE], r);
    const float thr[4] = { -18, -20, -22, -24 }, ratio[4] = { 3.5f, 2.5f, 2.5f, 2.5f };
    for (int b = 0; b < 4; b++) {
        m->band[b].thr = thr[b] * v[SQUEEZE]; m->band[b].slope = 1 - 1 / (1 + (ratio[b] - 1) * v[SQUEEZE]);
        m->band[b].att = slow((b < 2 ? 25 : 8) / 1000.0f, r); m->band[b].rel = slow(.12f, r);
    }
    m->post = db(1.5f * v[SQUEEZE]);
}

/* gated like an ear: quiet parts do not count */
static float loudness(const Master *m) {
    float first = 0, last = 0; int n = 0;
    for (int i = 0; i < m->blocks; i++) if (m->block[i] > 1e-7f) { first += m->block[i]; n++; }
    if (!n) return -99;
    first = first / n * .1f; n = 0;
    for (int i = 0; i < m->blocks; i++) if (m->block[i] > first) { last += m->block[i]; n++; }
    return n ? 10 * (float)log10(most(last / n, 1e-10f)) : -99;
}
static void measure(Master *m, const float *l, const float *r, int n) {
    int long_block = (int)(m->rate * .2f), short_block = (int)(m->rate * .05f);
    for (int i = 0; i < n; i++) {
        float a = pass(&m->ear[1], 0, pass(&m->ear[0], 0, l[i])), b = pass(&m->ear[1], 1, pass(&m->ear[0], 1, r[i]));
        m->sum += a * a + b * b;
        float mid = (l[i] + r[i]) * .5f, s = (l[i] - r[i]) * .5f;
        float low = pass(&m->lo[1], 0, pass(&m->lo[0], 0, mid)), high = pass(&m->hi[1], 0, pass(&m->hi[0], 0, mid)), w = mid - low - high;
        m->e[0] += low * low; m->e[1] += w * w; m->e[2] += high * high; m->e[3] += s * s; m->e[4] += mid * mid;
        m->top = most(m->top, most(fabsf(l[i]), fabsf(r[i])));
        if (++m->in_sum == long_block) {
            if (m->blocks < BLOCKS) { m->block[m->blocks++] = m->sum / (2 * long_block); m->loud = loudness(m); }
            m->sum = 0; m->in_sum = 0;
        }
        if (++m->in_top == short_block) {
            m->highest = most(m->highest, m->top);
            if (m->top > .002f) { int at = (int)((20 * (float)log10(m->top) + 60) * 4); m->tops[at < 0 ? 0 : at >= STEPS ? STEPS - 1 : at]++; m->top_count++; }
            m->top = 0; m->in_top = 0;
        }
    }
    m->frames += n;
}
void tp_look(const Master *m, float *o) {
    double n = m->frames < 1 ? 1 : m->frames;
    int left = m->top_count * 95 / 100, at = 0;
    while (at < STEPS - 1 && left >= m->tops[at]) left -= m->tops[at++];
    o[TP_LOUD] = m->loud;
    for (int i = 0; i < 3; i++) { double x = m->e[i] / n; o[TP_L + i] = 10 * (float)log10(x < 1e-10 ? 1e-10 : x); }
    o[TP_PUNCH] = (m->top_count ? (at + .5f) / 4 - 60 : -60) - m->loud;
    o[TP_WIDE] = (float)(m->e[3] / (m->e[3] + m->e[4] < 1e-12 ? 1e-12 : m->e[3] + m->e[4]));
    o[TP_PEAK] = 20 * (float)log10(m->highest);
    o[TP_HEARD] = m->blocks * .2f;
}

/* Every song comes to the same loudness. Until a new song has been heard for a while, what is known of it counts only partly. */
static float level(const Master *m) {
    if (!m->even) return 0;
    float loud = m->known[TP_LOUD];
    if (loud == 0) {
        float s = m->blocks * .2f, part = s / (s + 10);
        if (m->loud < -50 || s < 1.5f) return m->gain;
        return within((TARGET - m->loud) * part, -12, 2); /* a quiet beginning says little: hardly louder until the song is known */
    }
    return within(TARGET - loud, -12, 12);
}

/* LabBand's limiter for the styles: `gain` in, never over -0.5 dB out */
static void limit(Master *m, float *held, float *l, float *r, int n, float gain) {
    float thr = -.7f, knee = 5, slope = 1 - 1 / 100.0f, pre = db(gain), top = db(thr + .2f);
    for (int i = 0; i < n; i++) {
        float x = l[i] * pre, y = r[i] * pre, over = to_db(most(fabsf(x), fabsf(y))) - thr, want, g;
        if (over <= -knee / 2) want = 0; else if (over >= knee / 2) want = -over * slope; else { float d = over + knee / 2; want = -slope * d * d / (2 * knee); }
        *held += (want - *held) * (want < *held ? m->lim_att : m->lim_rel);
        g = db(*held);
        l[i] = within(x * g, -top, top); r[i] = within(y * g, -top, top);
    }
}
static float tube(float x) { return x > 0 ? 1 - (float)exp(-x) : (float)tanh(x * .8f) * .95f; }
static void air(Master *m, float *s, int c, int n, float part) {
    for (int i = 0; i < n; i++) {
        /* LabBand sends the sound through this filter twice */
        float x = pass(&m->ex[1][0], c, pass(&m->ex[0][0], c, s[i])) * m->ex_drive;
        float mid = tube((x + m->ex_last[c]) * .5f), y;
        m->ex_last[c] = x;
        pass(&m->ex_half, c, mid);
        y = pass(&m->ex_half, c, tube(x));
        float hp = y - m->ex_dc[c] + .9985f * m->ex_xy[c];
        m->ex_dc[c] = y; m->ex_xy[c] = hp;
        s[i] += hp * m->ex_post * part;
    }
}
static void squeeze(Master *m, float *l, float *r, int n) {
    for (int i = 0; i < n; i++) {
        float rest[2] = { l[i], r[i] }, out[2] = { 0, 0 };
        for (int k = 0; k < 4; k++) {
            float part[2] = { rest[0], rest[1] };
            if (k < 3) for (int c = 0; c < 2; c++) {
                part[c] = pass(&m->split[k][1], c, pass(&m->split[k][0], c, rest[c]));
                rest[c] = pass(&m->keep[k][1], c, pass(&m->keep[k][0], c, rest[c]));
            }
            Band *b = &m->band[k];
            b->env = most(most(fabsf(part[0]), fabsf(part[1])), b->env * .9995f);
            float want = -most(to_db(b->env) - b->thr, 0) * b->slope, g;
            b->g += (want - b->g) * (want < b->g ? b->att : b->rel);
            g = db(b->g);
            out[0] += part[0] * g; out[1] += part[1] * g;
        }
        l[i] = out[0] * m->post; r[i] = out[1] * m->post;
    }
}
static void widen(Master *m, float *l, float *r, int n) {
    float k = m->now[WIDE] / 5;
    for (int i = 0; i < n; i++) { float mid = (l[i] + r[i]) * .5f, s = (l[i] - r[i]) * .5f; pass(&m->side, 0, s); s *= k; l[i] = mid + s; r[i] = mid - s; }
}
static float ramp(float *mix, int want, float step) { *mix = want ? least(*mix + step, 1) : most(*mix - step, 0); return *mix * *mix * (3 - 2 * *mix); }

void tp_run(Master *m, float *l, float *r, int count, int step) {
    int told = __atomic_load_n(&m->told, __ATOMIC_ACQUIRE), songs = __atomic_load_n(&m->songs, __ATOMIC_ACQUIRE);
    if (songs != m->song) { m->song = songs; forget(m); memcpy(m->known, m->next, sizeof m->known); told = m->seen - 1; }
    if (told != m->seen) { m->seen = __atomic_load_n(&m->told, __ATOMIC_ACQUIRE); m->glide = QUICK; aim(m); }
    else if (!m->matched && m->given[TP_STYLE] > 7.5f && m->given[TP_OTHER] != 0 && m->blocks >= SURE * 5) { m->glide = GENTLY; aim(m); }
    int eq = m->eq_on || m->eq_mix > 0, master = m->master_on || m->master_mix > 0;
    if (!eq && !master) { m->fresh = 1; return; } /* off: the file as it is */
    for (int at = 0; at < count; at += CHUNK) {
        float a[CHUNK], b[CHUNK], x[CHUNK], y[CHUNK];
        int n = count - at < CHUNK ? count - at : CHUNK;
        for (int i = 0; i < n; i++) {
            float p = l[(at + i) * step], q = r[(at + i) * step];
            /* a broken sample must not stay in the filters */
            a[i] = p - p == 0 ? p : 0; b[i] = q - q == 0 ? q : 0;
        }
        if (!m->settled) {
            int same = 1;
            for (int i = 0; i < GOALS; i++) {
                float d = m->goal[i] - m->now[i];
                if (m->fresh || fabsf(d) < .002f) m->now[i] = m->goal[i]; else { m->now[i] += d * m->glide; same = 0; }
            }
            make(m);
            m->settled = same;
        }
        measure(m, a, b, n);
        if (eq) {
            memcpy(x, a, sizeof x); memcpy(y, b, sizeof y);
            for (int i = 0; i < 10; i++) stereo(&m->bar[i], x, y, n);
            float head = db(m->now[HEAD]);
            for (int i = 0; i < n; i++) { float w = ramp(&m->eq_mix, m->eq_on, 1 / (m->rate * .03f)); a[i] += (x[i] * head - a[i]) * w; b[i] += (y[i] * head - b[i]) * w; }
        }
        if (master) {
            float want = level(m), most_step = (m->known[TP_LOUD] != 0 ? 24 : 1.5f) * n / m->rate;
            if (m->fresh || (!m->gain_ready && m->known[TP_LOUD] != 0)) m->gain = want; else m->gain += within(want - m->gain, -most_step, most_step);
            m->gain_ready = 1;
            memcpy(x, a, sizeof x); memcpy(y, b, sizeof y);
            for (int i = 0; i < 3; i++) stereo(&m->tone[i], x, y, n);
            stereo(&m->sub, x, y, n); stereo(&m->bite, x, y, n);
            if (m->now[AIR] > 0) { air(m, x, 0, n, m->now[AIR]); air(m, y, 1, n, m->now[AIR]); }
            widen(m, x, y, n);
            squeeze(m, x, y, n);
            limit(m, &m->lim_g, x, y, n, m->now[PUSH] + m->gain);
            for (int i = 0; i < n; i++) { float w = ramp(&m->master_mix, m->master_on, 1 / (m->rate * .03f)); a[i] += (x[i] - a[i]) * w; b[i] += (y[i] - b[i]) * w; }
        }
        if (eq && m->master_mix < 1 && m->now[HEAD] < 0) { /* bars pulled far up must not crackle */
            float w = least(-m->now[HEAD] * 2, 1);
            memcpy(x, a, sizeof x); memcpy(y, b, sizeof y);
            limit(m, &m->safe_g, x, y, n, 0);
            for (int i = 0; i < n; i++) { a[i] += (x[i] - a[i]) * w; b[i] += (y[i] - b[i]) * w; }
        }
        m->fresh = 0;
        calm(m->bar, 10); calm(m->tone, 3); calm(&m->sub, 1); calm(&m->bite, 1); calm(m->split[0], 6); calm(m->keep[0], 6); calm(&m->side, 1);
        calm(m->ex[0], 2); calm(&m->ex_half, 1); calm(m->ear, 2); calm(m->lo, 2); calm(m->hi, 2);
        for (int i = 0; i < 4; i++) { calm1(&m->band[i].env); calm1(&m->band[i].g); }
        for (int i = 0; i < 2; i++) { calm1(&m->ex_last[i]); calm1(&m->ex_dc[i]); calm1(&m->ex_xy[i]); }
        calm1(&m->lim_g); calm1(&m->safe_g);
        for (int i = 0; i < n; i++) { l[(at + i) * step] = a[i]; r[(at + i) * step] = b[i]; }
    }
}

void tp_match(const float *own, const float *other, float *found) {
    float low = (other[TP_L] - other[TP_M]) - (own[TP_L] - own[TP_M]), high = (other[TP_H] - other[TP_M]) - (own[TP_H] - own[TP_M]);
    float loud = other[TP_LOUD] - own[TP_LOUD], flat = own[TP_PUNCH] - other[TP_PUNCH], wide = within(other[TP_WIDE] - own[TP_WIDE], 0, .3f) * 10, best = 1e30f;
    for (int s = 0; s < 8; s++) for (int i = 0; i <= 10; i++) {
        const Style *y = &STYLES[s]; const float *d = y->does;
        float more = push_at(y, i / 10.0f) - push_at(y, .5f), mid = within(-(low - d[0] + high - d[1]) / 4, -3, 3), need[3] = { low + mid - d[0], mid, high + mid - d[1] }, cost = 0, x;
        for (int k = 0; k < 3; k++) { float knob = within(need[k], -6, 6); cost += knob * knob * .15f + (need[k] - knob) * (need[k] - knob); }
        x = loud - d[2] - more * .9f; cost += x * x * .4f;
        x = flat - d[3] - more * .5f; cost += x * x * .15f;
        x = wide - d[4]; cost += x * x * .4f;
        if (cost < best) { best = cost; found[0] = (float)s; found[1] = i / 10.0f; for (int k = 0; k < 3; k++) found[2 + k] = .5f + within(need[k], -6, 6) / 12; }
    }
}
