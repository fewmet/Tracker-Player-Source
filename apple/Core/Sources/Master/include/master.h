/* SPDX-License-Identifier: AGPL-3.0-or-later. See master.c. */
#ifndef TP_MASTER_H
#define TP_MASTER_H
#ifdef __cplusplus
extern "C" {
#endif
/** Places in the settings: whether the EQ is on, its ten bars in dB, whether mastering is on, the style 0..7 (8 = as another song sounds), the intensity 0..1, low, middle and high 0..1 (.5 = none), whether songs are made equally loud, and what was measured of that other song. */
enum { TP_EQ, TP_BARS, TP_MASTER = 11, TP_STYLE, TP_LEVEL, TP_LOW, TP_MID, TP_HIGH, TP_EVEN, TP_OTHER, TP_SETTINGS = TP_OTHER + 8 };
/** What is measured: loudness, low, middle, high, punch (dB), width 0..1, highest peak (dB), seconds of sound. */
enum { TP_LOUD, TP_L, TP_M, TP_H, TP_PUNCH, TP_WIDE, TP_PEAK, TP_HEARD, TP_LOOK };
typedef struct Master Master;
/** The memory one of these needs. */
int tp_size(void);
void tp_start(Master *m, float rate);
/** From any thread. */
void tp_set(Master *m, const float *settings);
/** Another song begins. `look` is what an earlier play measured of it, or null. From any thread. */
void tp_song(Master *m, const float *look);
/** Works on the sound in place. `step` is the distance between two samples of one side: 1, or 2 when left and right take turns. */
void tp_run(Master *m, float *l, float *r, int n, int step);
void tp_look(const Master *m, float *look);
/** The style, intensity, low, middle and high (five numbers) that bring a song nearest to another one. */
void tp_match(const float *own, const float *other, float *found);
#ifdef __cplusplus
}
#endif
#endif
