/* Between Kotlin (Tone.kt) and the sound engine (apple/Core/Sources/Master). SPDX-License-Identifier: AGPL-3.0-or-later
 * tools/android-sound.sh makes the libraries in jniLibs. Everything comes in as direct buffers, so one call of JNI is enough and its header isn't needed. */
#include "../../../../../apple/Core/Sources/Master/master.c"

/* number 230 in JNI's table: GetDirectBufferAddress */
static void *at(void *env, void *buffer) { return buffer ? (*(void *(***)(void *, void *))env)[230](env, buffer) : 0; }
#define KOTLIN(kind, name) __attribute__((visibility("default"))) kind Java_app_trackerplayer_Native_##name

KOTLIN(int, size)(void *env, void *self) { return tp_size(); }
KOTLIN(void, start)(void *env, void *self, void *m, float rate) { tp_start(at(env, m), rate); }
KOTLIN(void, set)(void *env, void *self, void *m, void *settings) { tp_set(at(env, m), at(env, settings)); }
KOTLIN(void, song)(void *env, void *self, void *m, void *look) { tp_song(at(env, m), at(env, look)); }
KOTLIN(void, look)(void *env, void *self, void *m, void *out) { tp_look(at(env, m), at(env, out)); }
/* 16 bit in and out. `from` and `to` are places in bytes. */
KOTLIN(void, run)(void *env, void *self, void *m, void *in, int from, void *out, int to, int frames, int sides) {
    const short *a = (const short *)((char *)at(env, in) + from);
    short *b = (short *)((char *)at(env, out) + to);
    void *master = at(env, m);
    float part[512 * 2];
    while (frames > 0) {
        int n = frames < 512 ? frames : 512;
        for (int i = 0; i < n * sides; i++) part[i] = a[i] / 32768.f;
        tp_run(master, part, sides > 1 ? part + 1 : part, n, sides);
        for (int i = 0; i < n * sides; i++) {
            float x = part[i] * 32768.f;
            b[i] = x >= 32767 ? 32767 : x <= -32768 ? -32768 : (short)(x < 0 ? x - .5f : x + .5f);
        }
        a += n * sides, b += n * sides, frames -= n;
    }
}
