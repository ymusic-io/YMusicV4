#include "mse_host.h"
#include "mse_caps.h"
#include "mse_ffmpeg.h"
#include "audio_fx.h"
#include "vpresent.h"

#include <limits.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#if defined(__APPLE__)
#include <AudioToolbox/AudioToolbox.h>
#include <dispatch/dispatch.h>
#define MSE_AQ 1
#elif defined(__linux__) && !defined(__ANDROID__)
#include "aq_pulse.h"
#define MSE_AQ 1
#elif defined(_WIN32)
#include <windows.h>
#include "aq_winmm.h"
#define MSE_AQ 1
#endif
#ifdef __APPLE__
#include <TargetConditionals.h>
#include <mach/mach_time.h>
#include <os/log.h>
#include <sys/sysctl.h>
#include <sys/types.h>
#include "mse_vt_present.h"
#endif
#ifdef __ANDROID__
#include <android/native_window.h>
#endif

#if defined(MSE_AQ) || defined(__ANDROID__)
#define MSE_DAC 1
#define DAC_CHECKPOINTS 8
/* Handover holds cover queue latency, not a wall clock that ran away while audio was missing. */
#define DAC_HANDOVER_MAX_S 0.5
#define DAC_START_WAIT_NS 2e9
/* Audio the ring holds before the device starts. */
#define DAC_START_MS 160
#endif
#ifdef __ANDROID__
#define DAC_FIRST_REPORT_NS 1e9
/* Longest the clock runs ahead of the sink's last position report. */
#define DAC_EXTRAPOLATE_S 0.05
#endif

/* Audio plays this far past the end of buffered video, then waits for it: a short video gap keeps
   the sound going, a long one stalls playback so the picture catches up (Chrome waits at once). */
#define VIDEO_LEAD_S 0.25
/* Once waiting, audio resumes when video is buffered this far past the clock, not frame by frame.
   A wait that begins soon after the last one ended doubles it (a link slower than the stream would
   otherwise play a second, stall, play a second); a wait right after a seek starts on less. */
#define VIDEO_START_S 0.5
#define VIDEO_RESUME_S 2.0
#define VIDEO_RESUME_MAX_S 8.0
#define VIDEO_RESTARVE_NS 20e9

static void (*g_js_event)(const char *name);

void mse_host_set_js_event(void (*fn)(const char *name))
{
    g_js_event = fn;
}

struct MseHost {
    pthread_mutex_t mu;
    /* Guards the av pointer for callers off the JS thread (reset frees and replaces it), and vp.
       Reset holds it across MediaCodec teardown, which can take seconds: UI readouts only try-lock it. */
    pthread_mutex_t av_mu;
    /* State changes (play, pause, seek, rest, appended media) wake both loops. Timed waits use cv_clock. */
    pthread_cond_t cv;
    /* busy / vbusy dropping to 0, for wait_idle: the loops' own passes never wake each other. */
    pthread_cond_t idle_cv;
#ifndef __APPLE__
    clockid_t cv_clock;
#endif
    /* Bumped by every append and end of stream: a decode pass that saw it change does not wait. */
    unsigned fed;
    pthread_t dec;
    pthread_t vdec;
    int started;
    int released;
    int playing;
    int busy;
    int vbusy;
    int gate;
    int eos;
    int ended_sent;
    double hold;
    double origin_ns;
    double seek_base;
    double yt_dur;
    /* dec_loop only: the clock at the last trim_played. */
    double trimmed_at;
    MseAv *av;
    VPresenter *vp;
#ifdef __APPLE__
    /* iOS: the presenter wrapping `window`. av_mu. */
    VPresenter *layer_vp;
#endif
    MsePcmFn on_pcm;
    MseProgressFn on_prog;
    void *user;
    void *window;
    int vw;
    int vh;
    /* Atomic, not under mu: the UI thread polls it and must never wait on the decode lock. */
    atomic_int frames;
    /* The last mse_host_dropped_frames answer, repeated while av_mu is busy. */
    atomic_int dropped_seen;
    double vpts;
    int rate;
    int ch;
    float speed;
    int64_t samples_played;
    int64_t samples_pulled;
    /* When audio started waiting for video data (now_ns), 0 while it is not. */
    double v_starve_ns;
    double v_starve_end_ns;
    double v_resume_s;
    /* Where playback last started from (a seek target). */
    double v_start_t;
    /* Video woke from rest and has not reached the clock yet: audio plays on while it catches up. */
    int v_wake;
    /* Rest reasons: JS audio-only (__mseRestVideo) and the shell's picture-hidden. The decoder sleeps
       while either holds. rest_mu is outermost: never taken under mu, av_mu or the MseAv lock. */
    pthread_mutex_t rest_mu;
    int rest_js;
    int rest_hidden;
    AudioFx *fx;
    int16_t *fx_pcm;
    size_t fx_pcm_n;
#ifdef MSE_DAC
    uint8_t *ring;
    int ring_cap;
    int ring_r;
    int ring_w;
    int ring_n;
    /* Bumped by every ring flush; a chunk pulled before a flush must not be written after it. */
    unsigned ring_gen;
    int aq_started;
    int aq_buf_bytes;
    int flushing;
    double dac_tick_ns;
    /* dec_loop only, no lock: end of its last fill pass while playing; 0 after a paused wait. */
    double fill_end_ns;
    double fill_gap_logged_ns;
    /* Last clock handed out, and whether it came from the audio device (see dac_handover). */
    double clk_last;
    int clk_dac;
    double flush_ns;
    /* Device frames since the last ring flush: dac_pos audible (Android: the sink's report;
       AudioQueue: handed to the queue), dac_polled read out of the ring. samples_played is
       dac_pos - dac_base. */
    int64_t dac_pos;
    int64_t dac_base;
    int64_t dac_polled;
    /* PCM is stretched before the ring, so a rate change takes effect at the frame where the old
       rate's audio ends: device frames before dac_cp_edge[i] play at dac_cp_speed[i]. */
    int64_t dac_cp_edge[DAC_CHECKPOINTS];
    double dac_cp_speed[DAC_CHECKPOINTS];
    int dac_cp_n;
    /* Set by every ring flush: the first PCM written after it puts seek_base at its own pts. */
    int pcm_anchor;
    /* Media time the last chunk written to the ring ends at; -1 after a flush. mu. */
    double pulled_end;
    /* The audio stream ended (endOfStream, all of it played) while the media runs on: the clock
       continues on wall time instead of freezing at the last sample. */
    int audio_out;
#endif
#ifdef MSE_AQ
    AudioQueueRef aq;
    /* Pending fade-out pause (see aq_fade_fire). */
    struct AqFadeJob *aq_fade;
#endif
#ifdef __ANDROID__
    /* The ring is drained by the Kotlin AudioSink thread (MseAudioOutput) through mse_host_dac_*.
       dac_* positions are sink output frames since the last ring flush. */
    int dac_attached;
    int dac_live;
    /* audio_done, refreshed by the decode loop: the poll must not touch av (mse_host_reset swaps it). */
    int dac_drain;
    int dac_pending;
    /* The track's own buffer: decoding must run that far past the clock or a full-buffer start never comes. */
    double dac_buffer_s;
    double dac_start_ns;
    int64_t dac_written;
    _Atomic int dac_session;
#endif
};

static int16_t *fx_scratch(MseHost *h, int frames, int ch)
{
    size_t n;
    int16_t *p;
    if (frames <= 0 || ch <= 0)
        return NULL;
    n = (size_t)frames * (size_t)ch * sizeof(int16_t);
    if (h->fx_pcm && h->fx_pcm_n >= n)
        return h->fx_pcm;
    p = (int16_t *)realloc(h->fx_pcm, n);
    if (!p)
        return NULL;
    h->fx_pcm = p;
    h->fx_pcm_n = n;
    return p;
}

static void host_stretch(MseHost *h, int16_t **pcm, int *frames, int ch, int rate)
{
    int16_t *tmp;
    int nout, cap;
    if (!h->fx || !*pcm || *frames <= 0)
        return;
    audio_fx_set_rate(h->fx, rate);
    cap = *frames * 4 + 1024;
    if (cap < *frames)
        cap = *frames;
    tmp = fx_scratch(h, cap, ch);
    if (!tmp)
        return;
    nout = audio_fx_stretch(h->fx, *pcm, *frames, tmp, cap, ch);
    *pcm = tmp;
    *frames = nout;
}

static double now_ns(void)
{
#ifdef __APPLE__
    static mach_timebase_info_data_t tb;
    static int init;
    if (!init) {
        mach_timebase_info(&tb);
        init = 1;
    }
    return (double)mach_absolute_time() * (double)tb.numer / (double)tb.denom;
#else
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec * 1e9 + (double)ts.tv_nsec;
#endif
}

/* mu held. Relative on Apple and monotonic where the cv allows it: a wall clock set back must not
   stretch the wait. */
static void host_wait_ms(MseHost *h, int ms)
{
    struct timespec until;
#ifdef __APPLE__
    until.tv_sec = ms / 1000;
    until.tv_nsec = (long)(ms % 1000) * 1000000L;
    pthread_cond_timedwait_relative_np(&h->cv, &h->mu, &until);
#else
    clock_gettime(h->cv_clock, &until);
    until.tv_nsec += (long)ms * 1000000L;
    until.tv_sec += until.tv_nsec / 1000000000L;
    until.tv_nsec %= 1000000000L;
    pthread_cond_timedwait(&h->cv, &h->mu, &until);
#endif
}

/* New media for the decode loop, which may be waiting for it. */
static void host_fed(MseHost *h)
{
    pthread_mutex_lock(&h->mu);
    h->fed++;
    pthread_cond_broadcast(&h->cv);
    pthread_mutex_unlock(&h->mu);
}

static double media_dur(MseHost *h)
{
    double d = mse_av_duration(h->av);
    if (h->yt_dur > d)
        d = h->yt_dur;
    return d;
}

static double play_speed(MseHost *h)
{
    float s = h->speed;
    if (s <= 0.f)
        return 1;
    if (s < 0.25f)
        return 0.25;
    if (s > 4.f)
        return 4;
    return (double)s;
}

#ifdef MSE_DAC
/* h->mu held. Media seconds of `frames` device frames past dac_base. */
static double dac_media_s(MseHost *h, double frames, double sp)
{
    double t = 0, at = 0;
    int i;
    if (h->rate <= 0)
        return 0;
    for (i = 0; i < h->dac_cp_n; i++) {
        double end = (double)(h->dac_cp_edge[i] - h->dac_base);
        if (end <= at)
            continue;
        if (frames <= end)
            return t + (frames - at) * h->dac_cp_speed[i] / (double)h->rate;
        t += (end - at) * h->dac_cp_speed[i] / (double)h->rate;
        at = end;
    }
    return t + (frames - at) * sp / (double)h->rate;
}

/* h->mu held. Fold checkpoints the audible position has passed into seek_base. */
static void dac_cp_fold(MseHost *h, int64_t audible)
{
    while (h->dac_cp_n > 0 && audible >= h->dac_cp_edge[0]) {
        if (h->rate > 0 && h->dac_cp_edge[0] > h->dac_base) {
            h->seek_base += (double)(h->dac_cp_edge[0] - h->dac_base) / (double)h->rate * h->dac_cp_speed[0];
            h->dac_base = h->dac_cp_edge[0];
        }
        h->dac_cp_n--;
        memmove(h->dac_cp_edge, h->dac_cp_edge + 1, (size_t)h->dac_cp_n * sizeof(h->dac_cp_edge[0]));
        memmove(h->dac_cp_speed, h->dac_cp_speed + 1, (size_t)h->dac_cp_n * sizeof(h->dac_cp_speed[0]));
    }
    h->samples_played = h->dac_pos > h->dac_base ? h->dac_pos - h->dac_base : 0;
}

/* h->mu held. The caller moved seek_base to the media time `keep` frames before dac_pos. */
static void dac_rebase(MseHost *h, int64_t keep)
{
    int i, w = 0;
    h->dac_base = h->dac_pos - keep;
    h->samples_played = keep;
    for (i = 0; i < h->dac_cp_n; i++) {
        if (h->dac_cp_edge[i] > h->dac_base) {
            h->dac_cp_edge[w] = h->dac_cp_edge[i];
            h->dac_cp_speed[w] = h->dac_cp_speed[i];
            w++;
        }
    }
    h->dac_cp_n = w;
}

#ifdef MSE_AQ
/* Frames handed to the AudioQueue that have not reached the speaker: ~4 buffers. */
static int64_t aq_latency_frames(MseHost *h)
{
    int fb = h->ch > 0 ? h->ch * 2 : 4;
    int one = h->aq_buf_bytes > 0 ? h->aq_buf_bytes / fb : (int)(0.02 * h->rate);
    return (int64_t)one * 4;
}

/* Wall seconds the device has played since the last callback handed it a buffer, up to one buffer. */
static double aq_tick_extra_s(MseHost *h)
{
    double one = 0.02, extra;
    if (h->dac_tick_ns <= 0)
        return 0;
    if (h->aq_buf_bytes > 0 && h->ch > 0 && h->rate > 0)
        one = (double)h->aq_buf_bytes / (double)(h->rate * h->ch * 2);
    extra = (now_ns() - h->dac_tick_ns) / 1e9;
    if (extra > one)
        extra = one;
    return extra > 0 ? extra : 0;
}
#endif
#endif

#ifdef MSE_DAC
/* h->mu held. Wall time → audio clock never steps back (Media3 DefaultMediaClock): while the
   device clock is behind what was already handed out, hold there until it catches up. */
static double dac_handover(MseHost *h, double dac)
{
    if (!h->clk_dac) {
        if (h->playing && dac < h->clk_last && dac > h->clk_last - DAC_HANDOVER_MAX_S)
            return h->clk_last;
        h->clk_dac = 1;
    }
    return dac;
}
#endif

#ifdef __ANDROID__
/* h->mu held. Wall seconds played since the sink's last position report, up to DAC_EXTRAPOLATE_S. */
static double sink_tick_extra_s(MseHost *h)
{
    double extra;
    if (!h->playing || h->dac_tick_ns <= 0)
        return 0;
    extra = (now_ns() - h->dac_tick_ns) / 1e9;
    if (extra > DAC_EXTRAPOLATE_S)
        extra = DAC_EXTRAPOLATE_S;
    return extra > 0 ? extra : 0;
}
#endif

/* h->mu held. Do not take MseAv locks: the DAC callback/poll needs h->mu, and
   MediaCodec configure holds a->mu for tens of ms (audio-only → Auto). */
/* Caller holds mu. */
static void rebase_hold(MseHost *h, double t)
{
    h->hold = t;
    h->origin_ns = now_ns();
#ifdef MSE_DAC
    h->seek_base = t;
#ifdef MSE_AQ
    /* t is the audible position: behind it sit the frames the queue still holds, ahead of the last
       tick the extrapolated ones. Both stay counted and the tick stays, so the clock carries on
       from t instead of losing a queue (or banking the extrapolation) per rebase. */
    dac_rebase(h, aq_latency_frames(h) - (int64_t)(aq_tick_extra_s(h) * h->rate));
#else
    /* t already carries the extrapolation past the sink's last report: count it as played. */
    dac_rebase(h, -(int64_t)(sink_tick_extra_s(h) * h->rate));
#endif
#endif
}

/* h->mu held. Linear play stays inside leftover, `keep` behind its end (the live head of what we have) so
   SABR can fetch and parse the next second before we empty. */
static double linear_cap(MseHost *h, double first, double last, int has_video)
{
    double span = last - first, keep;
    /* VOD catching the real end — not live leftover past a stale
       MediaSource duration (log23 recreate: yt_dur=17253, vf to 17266). */
    /* Audio-only leftover often ends ~0.5–1s before yt_dur (fake-144
       cover is 0..dur; audio last is short). 0.5s was too tight. */
    int near_eos = h->yt_dur > 0 && last + 1.5 >= h->yt_dur && last <= h->yt_dur + 0.75;
    /* Audio-only (no C video) must play to audio last or the clock freezes
       1s early and SABR audio never appends (log2: clock=570.884). */
    if (near_eos || !has_video)
        return last;
    /* Live leftover is often ~2s. Keep 1s video readahead on long
       VOD; 0.35s on a short live window so we do not starve-empty. */
    keep = span >= 4.0 ? 1.0 : 0.35;
    return span > keep ? last - keep : last;
}

static double clock_with_span(MseHost *h, int have, double first, double last, int has_video)
{
    double t, hold;
    int out = 0;

    hold = h->hold < 0 ? 0 : h->hold;
    t = hold;
    have = have && last > first;
    /* Seek/hold outside leftover: keep currentTime at the seek so JS/SABR
       fetch that time. Clamping to `last` jumped the playhead to the
       buffered edge, then stalled (iOS) until leftover grew. */
    if (have)
        out = (hold > last + 0.25) || (hold + 0.25 < first);
    if (out || !have) {
        /* Empty leftover, or hold outside leftover: do not run the gold
           clock. Chrome currentTime stays at the seek until buffered
           covers it (log34: clock 0→6s with mse=[a: v:]). */
        if (h->playing)
            h->origin_ns = now_ns();
        t = hold;
#ifdef MSE_DAC
        h->clk_dac = 0;
#endif
    } else {
        int wait_audio = 0;
        int dac_clock = 0;
#ifdef MSE_DAC
        /* After a flush, a stream with audio holds the clock until the device starts (Chrome keeps
           currentTime until audio covers it) rather than running ahead on wall time: the audio
           would start behind it. A device that never starts falls back to wall time. */
        wait_audio = h->rate > 0 && !h->aq_started && !h->audio_out &&
                     now_ns() - h->flush_ns < DAC_START_WAIT_NS;
        /* Audio held back for video has not started the device either: the clock waits with it,
           however long the video takes. */
        if (h->rate > 0 && !h->aq_started && !h->audio_out && h->v_starve_ns > 0)
            wait_audio = 1;
#endif
        if (wait_audio && h->playing)
            h->origin_ns = now_ns();
        else if (h->playing && h->origin_ns > 0)
            t += (now_ns() - h->origin_ns) / 1e9 * play_speed(h);
#ifdef MSE_DAC
        /* Audio is the master clock while the DAC is running (Chrome
           AudioRendererImpl). Wall time was winning after sink-delay
           subtract because dac < wall, so video stayed ~100ms early. */
#ifdef __ANDROID__
        /* The sink reports what has left the speaker. Until its first report the clock holds at the
           start (the AudioTrack is still filling); a sink that never reports falls back to wall time. */
        if (h->aq_started && h->rate > 0 && !h->audio_out &&
            (h->dac_live || now_ns() - h->dac_start_ns < DAC_FIRST_REPORT_NS)) {
            double sp = play_speed(h);
            double dac = h->seek_base + dac_media_s(h, (double)h->samples_played, sp);
            /* Wall time stands still while the clock holds, so a sink that never reports falls back
               from the held position instead of a second ahead of it. */
            if (!h->dac_live && h->playing)
                h->origin_ns = now_ns();
            dac += sink_tick_extra_s(h) * sp;
            t = dac_handover(h, dac);
            dac_clock = 1;
        } else {
            h->clk_dac = 0;
        }
#else
        if (h->aq_started && h->rate > 0 && h->samples_played > 0 && !h->audio_out) {
            double sp = play_speed(h);
            double dac = h->seek_base +
                         dac_media_s(h, (double)(h->samples_played - aq_latency_frames(h)), sp);
            dac += aq_tick_extra_s(h) * sp;
            t = dac_handover(h, dac);
            dac_clock = 1;
        } else {
            h->clk_dac = 0;
        }
#endif
#endif
        /* A wall clock rebases on clamp, or wall time accrues through the wait and the next chunk is
           recv-late. A device clock must not: the device plays on what it holds, and a rebase drops that
           audio from the clock for good. The decode loop stops audio at the cap instead. */
        if (have) {
            double cap = linear_cap(h, first, last, has_video);
            if (t < first)
                t = first;
            else if (t > cap) {
                t = cap;
                if (!dac_clock)
                    rebase_hold(h, cap);
            }
        }
    }
    /* Live leftover grows past a snapshot duration. Chrome duration is
       Infinity; clamping currentTime there freezes the playhead (log23). */
    if (h->yt_dur > 0 && t > h->yt_dur && (!have || last <= h->yt_dur + 0.75))
        t = h->yt_dur;
    if (t < 0)
        t = 0;
#ifdef MSE_DAC
    h->clk_last = t;
#endif
    return t;
}

static double hold_of(MseHost *h)
{
    double hold;
    pthread_mutex_lock(&h->mu);
    hold = h->hold;
    pthread_mutex_unlock(&h->mu);
    return hold < 0 ? 0 : hold;
}

static double host_clock(MseHost *h)
{
    double first = 0, last = 0, t;
    int have, has_v;
    have = mse_av_span(h->av, hold_of(h), &first, &last);
    has_v = mse_av_has_video(h->av);
    pthread_mutex_lock(&h->mu);
    t = clock_with_span(h, have, first, last, has_v);
    pthread_mutex_unlock(&h->mu);
    return t;
}

/* The clock holds at `hold` once leftover no longer covers it, so dropping the head of leftover
   while playing must first move `hold` to the playhead or currentTime snaps back to it. */
static void hold_at_playhead(MseHost *h)
{
    double t = host_clock(h);
    pthread_mutex_lock(&h->mu);
    if (h->playing && h->hold < t)
        rebase_hold(h, t);
    pthread_mutex_unlock(&h->mu);
}

/* Played media this far behind the playhead leaves the buffer, as Shaka's bufferBehind: the quota
   GC alone keeps everything up to 150 MiB of video. A backward seek past it refetches. */
#define MSE_KEEP_BEHIND_S 30.0
#define MSE_TRIM_EVERY_S 5.0

static void trim_played(MseHost *h, double clock)
{
    double before = clock - MSE_KEEP_BEHIND_S;
    if (before <= 0 || (clock >= h->trimmed_at && clock - h->trimmed_at < MSE_TRIM_EVERY_S))
        return;
    h->trimmed_at = clock;
    hold_at_playhead(h);
    mse_av_evict_before(h->av, 1, before, SIZE_MAX);
    mse_av_evict_before(h->av, 0, before, SIZE_MAX);
}

#ifdef MSE_DAC
static int frame_bytes(MseHost *h)
{
    return h->ch > 0 ? h->ch * 2 : 4;
}

static void ring_write(MseHost *h, const uint8_t *p, int n)
{
    while (n > 0) {
        int space, chunk;
        /* Do not wait while holding mu — AudioQueue cannot drain then. */
        if (h->ring_n >= h->ring_cap || h->released || h->flushing)
            return;
        space = h->ring_cap - h->ring_n;
        chunk = n < space ? n : space;
        if (h->ring_w + chunk > h->ring_cap) {
            int first = h->ring_cap - h->ring_w;
            memcpy(h->ring + h->ring_w, p, (size_t)first);
            memcpy(h->ring, p + first, (size_t)(chunk - first));
            h->ring_w = chunk - first;
        } else {
            memcpy(h->ring + h->ring_w, p, (size_t)chunk);
            h->ring_w += chunk;
        }
        h->ring_n += chunk;
        p += chunk;
        n -= chunk;
    }
}

static int ring_read(MseHost *h, uint8_t *p, int n, int color)
{
    int got = 0;
    int fb = frame_bytes(h);
    if (fb > 1)
        n -= n % fb;
    while (got < n && h->ring_n > 0) {
        int chunk = n - got;
        if (chunk > h->ring_n)
            chunk = h->ring_n;
        if (h->ring_r + chunk > h->ring_cap) {
            int first = h->ring_cap - h->ring_r;
            memcpy(p + got, h->ring + h->ring_r, (size_t)first);
            memcpy(p + got + first, h->ring, (size_t)(chunk - first));
            h->ring_r = chunk - first;
        } else {
            memcpy(p + got, h->ring + h->ring_r, (size_t)chunk);
            h->ring_r += chunk;
        }
        h->ring_n -= chunk;
        got += chunk;
    }
    if (color && got > 0 && h->fx && h->ch > 0) {
        int fb = frame_bytes(h);
        if (fb > 0)
            audio_fx_color(h->fx, (int16_t *)p, got / fb, h->ch);
    }
    return got;
}

/* h->mu held. Drops queued PCM; the DAC must drop what it holds of the old generation too. */
static void ring_flush(MseHost *h)
{
    h->pulled_end = -1;
    h->ring_r = h->ring_w = h->ring_n = 0;
    h->ring_gen++;
    h->flush_ns = now_ns();
    h->dac_pos = h->dac_base = h->dac_polled = 0;
    h->dac_cp_n = 0;
    h->pcm_anchor = 1;
    h->audio_out = 0;
#ifdef __ANDROID__
    h->dac_live = 0;
    h->dac_drain = 0;
    h->dac_pending = 0;
    h->dac_written = 0;
#endif
}

#ifdef MSE_AQ
static void aq_callback(void *user, AudioQueueRef q, AudioQueueBufferRef buf)
{
    MseHost *h = (MseHost *)user;
    int n = 0;
    int cap;
    int live;
    pthread_mutex_lock(&h->mu);
    cap = h->aq_buf_bytes > 0 ? h->aq_buf_bytes : (int)buf->mAudioDataBytesCapacity;
    if (cap > (int)buf->mAudioDataBytesCapacity)
        cap = (int)buf->mAudioDataBytesCapacity;
    /* Always EnqueueBuffer. Returning without it leaves the buffer outstanding
       and AudioQueueStop(true) in aq_kill blocks ~20s (src="" MSE recycle). */
    if (h->released || h->flushing || !h->aq) {
        pthread_mutex_unlock(&h->mu);
        memset(buf->mAudioData, 0, (size_t)cap);
        buf->mAudioDataByteSize = (UInt32)cap;
        AudioQueueEnqueueBuffer(q, buf, 0, NULL);
        return;
    }
    /* Not gated on playing: the queue still calls back about one buffer after AudioQueuePause, and that
     * buffer plays right after the ones already queued on resume. Silence there was a ~43 ms hole
     * ~100 ms into every resume; the ring's next audio is what belongs in it. */
    live = h->ring != NULL;
    if (live)
        n = ring_read(h, (uint8_t *)buf->mAudioData, cap, 1);
    if (n > 0 && h->rate > 0 && h->ch > 0) {
        h->dac_polled += n / frame_bytes(h);
        h->dac_pos += n / frame_bytes(h);
        dac_cp_fold(h, h->dac_pos - aq_latency_frames(h));
        h->dac_tick_ns = now_ns();
    }
    pthread_mutex_unlock(&h->mu);
    if (n <= 0) {
        memset(buf->mAudioData, 0, (size_t)cap);
        n = cap;
    }
    buf->mAudioDataByteSize = (UInt32)n;
    AudioQueueEnqueueBuffer(q, buf, 0, NULL);
}

/*
 * AudioQueuePause / Start cut the waveform mid-cycle, which clicks. Pause ramps the queue volume to 0 and
 * pauses it AQ_FADE_PAUSE_NS later from a dispatch job; play and every (re)start ramp back up. The job is
 * ref-counted (MseHost + dispatch) and cancelled before the queue is resumed, flushed or disposed, so it
 * never pauses a queue it no longer owns. Lock order: job->mu, then h->mu.
 */
#define AQ_FADE_S 0.015
#define AQ_FADE_PAUSE_NS (25 * 1000 * 1000)
#define AQ_STALL_NS 1e9

typedef struct AqFadeJob {
    pthread_mutex_t mu;
    int refs;
    int cancelled;
    MseHost *h;
    AudioQueueRef aq;
} AqFadeJob;

static void aq_fade_release_locked(AqFadeJob *j)
{
    int last = --j->refs == 0;
    pthread_mutex_unlock(&j->mu);
    if (last) {
        pthread_mutex_destroy(&j->mu);
        free(j);
    }
}

/* Under h->mu: detach the pending job; pass it to aq_fade_cancel after unlocking. */
static AqFadeJob *aq_fade_take(MseHost *h)
{
    AqFadeJob *j = h->aq_fade;
    h->aq_fade = NULL;
    return j;
}

static void aq_fade_cancel(AqFadeJob *j)
{
    if (!j)
        return;
    pthread_mutex_lock(&j->mu);
    j->cancelled = 1;
    aq_fade_release_locked(j);
}

static void aq_fade_fire(void *ctx)
{
    AqFadeJob *j = (AqFadeJob *)ctx;
    pthread_mutex_lock(&j->mu);
    if (!j->cancelled) {
        MseHost *h = j->h;
        int owned;
        pthread_mutex_lock(&h->mu);
        owned = h->aq_fade == j;
        if (owned)
            h->aq_fade = NULL;
        pthread_mutex_unlock(&h->mu);
        AudioQueuePause(j->aq);
        if (owned)
            j->refs--;
    }
    aq_fade_release_locked(j);
}

/* Start (or keep running) at volume 0 and ramp up, so a resume never starts mid-waveform. */
static void aq_start_faded(AudioQueueRef aq, int running)
{
    if (!running) {
        AudioQueueSetParameter(aq, kAudioQueueParam_VolumeRampTime, 0);
        AudioQueueSetParameter(aq, kAudioQueueParam_Volume, 0);
        AudioQueueStart(aq, NULL);
    }
    AudioQueueSetParameter(aq, kAudioQueueParam_VolumeRampTime, AQ_FADE_S);
    AudioQueueSetParameter(aq, kAudioQueueParam_Volume, 1);
}

static int start_aq(MseHost *h, int rate, int ch)
{
    AudioStreamBasicDescription fmt;
    AudioQueueRef aq = NULL;
    uint8_t *ring = NULL;
    int i, buf_bytes, cap;
    if (h->aq)
        return 0;
    memset(&fmt, 0, sizeof(fmt));
    fmt.mSampleRate = rate;
    fmt.mFormatID = kAudioFormatLinearPCM;
    fmt.mFormatFlags = kLinearPCMFormatFlagIsSignedInteger | kLinearPCMFormatFlagIsPacked |
                       kAudioFormatFlagsNativeEndian;
    fmt.mBytesPerPacket = (UInt32)(ch * 2);
    fmt.mFramesPerPacket = 1;
    fmt.mBytesPerFrame = (UInt32)(ch * 2);
    fmt.mChannelsPerFrame = (UInt32)ch;
    fmt.mBitsPerChannel = 16;
    cap = rate * ch * 2; /* 1s */
    buf_bytes = 2048 * ch * 2;
    pthread_mutex_unlock(&h->mu);
    if (AudioQueueNewOutput(&fmt, aq_callback, h, NULL, kCFRunLoopCommonModes, 0, &aq) != 0) {
        pthread_mutex_lock(&h->mu);
        return -1;
    }
    ring = (uint8_t *)calloc(1, (size_t)cap);
    if (!ring) {
        AudioQueueDispose(aq, true);
        pthread_mutex_lock(&h->mu);
        return -1;
    }
    pthread_mutex_lock(&h->mu);
    if (h->aq || h->released) {
        pthread_mutex_unlock(&h->mu);
        free(ring);
        AudioQueueDispose(aq, true);
        pthread_mutex_lock(&h->mu);
        return 0;
    }
    h->aq = aq;
    h->rate = rate;
    h->ch = ch;
    h->ring = ring;
    h->ring_cap = cap;
    ring_flush(h);
    h->aq_buf_bytes = buf_bytes;
    pthread_mutex_unlock(&h->mu);
    for (i = 0; i < 4; i++) {
        AudioQueueBufferRef buf;
        if (AudioQueueAllocateBuffer(aq, (UInt32)buf_bytes, &buf) != 0)
            break;
        memset(buf->mAudioData, 0, buf->mAudioDataBytesCapacity);
        buf->mAudioDataByteSize = (UInt32)buf_bytes;
        AudioQueueEnqueueBuffer(aq, buf, 0, NULL);
    }
    pthread_mutex_lock(&h->mu);
    return 0;
}
#endif

#ifdef __ANDROID__
/* h->mu held. Format change: a fresh ring the sink re-configures for (it sees the new gen). */
static int dac_setup(MseHost *h, int rate, int ch)
{
    int cap = rate * ch * 2; /* 1s */
    uint8_t *ring = (uint8_t *)calloc(1, (size_t)cap);
    if (!ring)
        return -1;
    free(h->ring);
    h->ring = ring;
    h->ring_cap = cap;
    h->rate = rate;
    h->ch = ch;
    h->aq_started = 0;
    h->aq_buf_bytes = 2048 * ch * 2;
    ring_flush(h);
    return 0;
}
#endif

static int ring_ms(MseHost *h)
{
    int bps;
    if (h->rate <= 0 || h->ch <= 0)
        return 0;
    bps = h->rate * h->ch * 2;
    if (bps <= 0)
        return 0;
    return (int)((int64_t)h->ring_n * 1000 / bps);
}
#endif

static void maybe_notify_ended(MseHost *h)
{
    int playing;
    void (*fn)(const char *name);
    if (!h)
        return;
    pthread_mutex_lock(&h->mu);
    playing = h->playing && !h->ended_sent;
    pthread_mutex_unlock(&h->mu);
    if (!playing)
        return;
    if (!mse_host_ended(h))
        return;
    pthread_mutex_lock(&h->mu);
    if (h->ended_sent || !h->playing) {
        pthread_mutex_unlock(&h->mu);
        return;
    }
    h->ended_sent = 1;
    pthread_mutex_unlock(&h->mu);
    fn = g_js_event;
    if (fn)
        fn("mse_ended");
    mse_critf(MSE_LOG_INFO, "mse ended notify");
}

static void *vid_loop(void *arg)
{
    MseHost *h = (MseHost *)arg;
    while (1) {
        double clock, dur;
        int w = 0, ht = 0;
        double pts = 0;
        pthread_mutex_lock(&h->mu);
        h->vbusy = 0;
        pthread_cond_broadcast(&h->idle_cv);
        for (;;) {
            while (!h->released && (!h->playing || h->gate))
                pthread_cond_wait(&h->cv, &h->mu);
            if (h->released) {
                pthread_mutex_unlock(&h->mu);
                return NULL;
            }
            pthread_mutex_unlock(&h->mu);
            /* v_rest is on a->mu. Do not nest under h->mu: rest-off's
               mc_close holds a->mu and the DAC needs h->mu. */
            if (!mse_av_video_rested(h->av)) {
                pthread_mutex_lock(&h->mu);
                if (h->released) {
                    pthread_mutex_unlock(&h->mu);
                    return NULL;
                }
                if (!h->playing || h->gate)
                    continue;
                break;
            }
            pthread_mutex_lock(&h->mu);
            if (h->released) {
                pthread_mutex_unlock(&h->mu);
                return NULL;
            }
            if (!h->playing || h->gate)
                continue;
            pthread_cond_wait(&h->cv, &h->mu);
        }
        h->vbusy = 1;
        pthread_mutex_unlock(&h->mu);
        clock = host_clock(h);
        dur = mse_av_duration(h->av);

        if (mse_av_pull_video(h->av, clock, &w, &ht, &pts) > 0) {
            pthread_mutex_lock(&h->mu);
            h->vw = w;
            h->vh = ht;
            h->vpts = pts;
            pthread_mutex_unlock(&h->mu);
            atomic_fetch_add_explicit(&h->frames, 1, memory_order_relaxed);
        }

        if (h->on_prog)
            h->on_prog(h->user, clock, dur, w, ht);
        maybe_notify_ended(h);
        {
            struct timespec sl;
            sl.tv_sec = 0;
            sl.tv_nsec = 4 * 1000 * 1000;
            nanosleep(&sl, NULL);
        }
    }
}

static int audio_done(MseHost *h);

#ifdef MSE_DAC
enum { STARVE_NONE, STARVE_BEGIN, STARVE_END };

/* h->mu held. How far audio may be pulled while video is buffered to `end` (have = video present). */
static double video_bound(MseHost *h, double clock, double until, int have, double end, int *event)
{
    int done = !have || h->eos || (h->yt_dur > 0 && end + 1.5 >= h->yt_dur);
    *event = STARVE_NONE;
    if (h->v_wake) {
        if (!have || end < clock)
            return until;
        h->v_wake = 0;
    }
    if (h->v_starve_ns > 0) {
        if (!done && end < clock + h->v_resume_s)
            return clock;
        *event = STARVE_END;
        return until;
    }
    if (done || end + VIDEO_LEAD_S >= until)
        return until;
    if (end + VIDEO_LEAD_S <= clock) {
        double now = now_ns();
        if (clock < h->v_start_t + 1.0)
            h->v_resume_s = VIDEO_START_S;
        else if (h->v_starve_end_ns > 0 && now - h->v_starve_end_ns < VIDEO_RESTARVE_NS) {
            double next = h->v_resume_s * 2;
            h->v_resume_s = next < VIDEO_RESUME_S ? VIDEO_RESUME_S : next > VIDEO_RESUME_MAX_S ? VIDEO_RESUME_MAX_S : next;
        } else
            h->v_resume_s = VIDEO_RESUME_S;
        h->v_starve_ns = now;
        *event = STARVE_BEGIN;
        return clock;
    }
#ifdef MSE_DAC
    /* Video ending just past the clock must still let the device start. */
    if (!h->aq_started && end + VIDEO_LEAD_S < clock + DAC_START_MS / 1000.0)
        return clock + DAC_START_MS / 1000.0 < until ? clock + DAC_START_MS / 1000.0 : until;
#endif
    return end + VIDEO_LEAD_S;
}
#endif

#ifdef MSE_DAC
/* Media3 hands the clock to wall time when the audio renderer has read its stream to the end but
   the period runs on (DefaultMediaClock, ExoPlayer #1874): a shorter audio track must not freeze
   the video at its last sample. Only after endOfStream; a SABR starve stays waiting. */
static void audio_out_check(MseHost *h)
{
    int out;
    double t;
    if (mse_av_audio_pending(h->av))
        return;
    pthread_mutex_lock(&h->mu);
    out = h->playing && h->eos && h->aq_started && !h->audio_out && h->ring && h->ring_n <= 0;
#ifdef __ANDROID__
    out = out && !h->dac_pending;
#endif
    pthread_mutex_unlock(&h->mu);
    if (!out)
        return;
    t = host_clock(h);
    pthread_mutex_lock(&h->mu);
    if (h->playing && h->eos && !h->audio_out && h->ring_n <= 0) {
        h->hold = t;
        h->origin_ns = now_ns();
        h->audio_out = 1;
    }
    pthread_mutex_unlock(&h->mu);
}
#endif

#ifdef MSE_AQ
static void aq_kill(MseHost *h);

/* A queue that stops calling back (route change, audio server restart, a vendor bug) freezes the
   clock with audio waiting in the ring. Media3 resets an output stuck this way after 200 ms; the
   queue's own callback cadence is coarser, so wait 1 s, then reopen it from where playback is. */
static void aq_watchdog(MseHost *h)
{
    double t;
    pthread_mutex_lock(&h->mu);
    if (!h->playing || !h->aq || !h->aq_started || h->flushing || h->aq_fade || h->ring_n <= 0 ||
        h->dac_tick_ns <= 0 || now_ns() - h->dac_tick_ns < AQ_STALL_NS) {
        pthread_mutex_unlock(&h->mu);
        return;
    }
    h->dac_tick_ns = now_ns();
    pthread_mutex_unlock(&h->mu);
    t = host_clock(h);
    mse_critf(MSE_LOG_WARN, "mse audio queue stalled with audio queued, reopening at %.3f", t);
    aq_kill(h);
    pthread_mutex_lock(&h->mu);
    h->hold = t;
    h->seek_base = t;
    h->origin_ns = now_ns();
    ring_flush(h);
    pthread_mutex_unlock(&h->mu);
}
#endif

#ifdef MSE_DAC
#define FILL_GAP_LOG_MS 150.0
#define FILL_GAP_LOW_RING_MS 100
/* A pass pulls up to `until` (the clock plus the lead, which counts the device's buffer too, so the
   ring alone says little). Between passes the loop sleeps until FILL_BATCH_S more can be pulled, at
   most FILL_WAIT_MAX_MS (the watchdog, the ended check and the clock's trims run once a pass). Short
   of `until` it polls: briefly while pulls still land, slower while it waits for media (an append
   wakes it at once). */
#define FILL_RING_FULL_MS 400
#define FILL_BATCH_S 0.1
#define FILL_WAIT_MAX_MS 100
#define FILL_POLL_MS 5
#define FILL_STARVED_MS 20
#define FILL_PULLS_MAX 8

/* h->mu held. `filled` is the pass's pull count, `until` how far it could pull. */
static int fill_wait_ms(MseHost *h, int filled, double until)
{
    int ring = ring_ms(h);
    double wait_s;
    int ms;
    if (h->ended_sent)
        return FILL_WAIT_MAX_MS;
    if (filled >= FILL_PULLS_MAX)
        return 1;
    if (ring >= FILL_RING_FULL_MS)
        wait_s = ring / 1000.0 - (FILL_RING_FULL_MS / 1000.0 - FILL_BATCH_S);
    else if (h->pulled_end >= 0 && h->pulled_end >= until - FILL_BATCH_S)
        wait_s = (h->pulled_end + FILL_BATCH_S - until) / play_speed(h);
    else
        return filled > 0 ? FILL_POLL_MS : FILL_STARVED_MS;
    ms = (int)(wait_s * 1000.0);
    return ms < FILL_POLL_MS ? FILL_POLL_MS : ms > FILL_WAIT_MAX_MS ? FILL_WAIT_MAX_MS : ms;
}

/* At a pass end. Passes run at most FILL_WAIT_MAX_MS apart, so a long gap that left the ring nearly
   empty is this thread starved or stuck while the device ran out of audio. */
static void log_fill_gap(MseHost *h, int ring_at_wake)
{
    double now = now_ns(), gap = h->fill_end_ns > 0 ? (now - h->fill_end_ns) / 1e6 : 0;
    h->fill_end_ns = now;
    if (gap < FILL_GAP_LOG_MS || ring_at_wake >= FILL_GAP_LOW_RING_MS)
        return;
    if (now - h->fill_gap_logged_ns < 10e9)
        return;
    h->fill_gap_logged_ns = now;
    mse_critf(MSE_LOG_WARN, "mse audio fill gap %.0fms ring=%dms", gap, ring_at_wake);
}
#endif

static void *dec_loop(void *arg)
{
    MseHost *h = (MseHost *)arg;
    while (1) {
        double clock;
        int16_t *pcm = NULL;
        int frames = 0, rate = 0, ch = 0;
        double pts = 0;
        unsigned fed;
        int wait_ms = 2;
#ifdef MSE_DAC
        int filled;
        int ring_at_wake;
        double pass_until;
        double span_first = 0, span_last = 0;
        int span_have, span_video;
#ifdef MSE_AQ
        AudioQueueRef start_q = NULL;
#endif
#endif
        pthread_mutex_lock(&h->mu);
        h->busy = 0;
        pthread_cond_broadcast(&h->idle_cv);
        while (!h->released && (!h->playing || h->gate)) {
#ifdef MSE_DAC
            h->fill_end_ns = 0;
#endif
            pthread_cond_wait(&h->cv, &h->mu);
        }
        if (h->released) {
            pthread_mutex_unlock(&h->mu);
            return NULL;
        }
        h->busy = 1;
        fed = h->fed;
#ifdef MSE_DAC
        ring_at_wake = ring_ms(h);
#endif
        pthread_mutex_unlock(&h->mu);
        clock = host_clock(h);
        trim_played(h, clock);

#ifdef MSE_DAC
        span_have = mse_av_span(h->av, hold_of(h), &span_first, &span_last) && span_last > span_first;
        span_video = mse_av_has_video(h->av);
        /* Own thread: a late 4K GOP must not starve AudioQueue. */
        filled = 0;
        pass_until = clock;
        while (filled < FILL_PULLS_MAX) {
            int want;
            int dac = 0;
            int in_frames;
            unsigned gen;
            double lead = 0.35;
            double until;
            double from = clock;
            double vend = 0, starved_ms = 0, resume_s;
            int vhave = mse_av_video_end(h->av, &vend);
            int starve, device_runs;
            pthread_mutex_lock(&h->mu);
            want = ring_ms(h) < FILL_RING_FULL_MS;
            gen = h->ring_gen;
            /* The lead is output time: the device queue sits on top of it, and at 2x it covers
               twice the media. */
#ifdef __ANDROID__
            lead += h->dac_buffer_s;
#endif
#ifdef MSE_AQ
            if (h->rate > 0)
                lead += (double)aq_latency_frames(h) / (double)h->rate;
#endif
            lead *= play_speed(h);
            until = clock + lead;
#ifdef __ANDROID__
            /* Until the sink reports playout the clock holds, and a streaming AudioTrack starts only
               once full: decode as far as ring + sink take (Media3 feeds until handleBuffer refuses). */
            if (!h->dac_live)
                until = clock + 3600.0;
            /* A track that has not reported yet may still be opening (a hung audioserver takes
               seconds) while the clock runs on wall time: the audio behind that clock is what the
               track plays first, and the clock steps back to it once the sink reports. */
            if (h->aq_started && !h->dac_live && from > h->seek_base)
                from = h->seek_base;
#endif
            until = video_bound(h, clock, until, vhave, vend, &starve);
            /* The clock holds at the cap while the device runs (clock_with_span): audio past it would
               play ahead of the picture. */
#ifdef __ANDROID__
            device_runs = h->dac_live;
#else
            device_runs = h->aq_started;
#endif
            if (span_have && device_runs) {
                double cap = linear_cap(h, span_first, span_last, span_video);
                if (until > cap)
                    until = cap;
            }
            if (starve == STARVE_END) {
                h->v_starve_end_ns = now_ns();
                starved_ms = (h->v_starve_end_ns - h->v_starve_ns) / 1e6;
                h->v_starve_ns = 0;
            }
            resume_s = h->v_resume_s;
            pthread_mutex_unlock(&h->mu);
            if (starve == STARVE_BEGIN)
                mse_critf(MSE_LOG_INFO, "mse-v starve: audio waits for video buffered to %.3f clock=%.3f resume=+%.1fs",
                          vend, clock, resume_s);
            else if (starve == STARVE_END)
                mse_critf(MSE_LOG_INFO, "mse-v starve over after %.0f ms: video buffered to %.3f clock=%.3f",
                          starved_ms, vend, clock);
            pass_until = until;
            /* Not even up to `until`: a pull takes packets up to 80 ms past it, and that creeps the clock. */
            if (!want || until <= clock)
                break;
            pcm = NULL;
            if (mse_av_pull_audio(h->av, from, until, &pcm, &frames, &rate, &ch, &pts) <= 0 || !pcm)
                break;
            in_frames = frames;
            host_stretch(h, &pcm, &frames, ch, rate);
            if (frames <= 0) {
                pcm = NULL;
                filled++;
                continue;
            }
            {
                int nbytes = frames * ch * (int)sizeof(int16_t);
                        pthread_mutex_lock(&h->mu);
#ifdef MSE_AQ
                if (h->aq && (h->rate != rate || h->ch != ch)) {
                    AudioQueueRef old = h->aq;
                    AqFadeJob *fade = aq_fade_take(h);
                    h->aq = NULL;
                    h->aq_started = 0;
                    free(h->ring);
                    h->ring = NULL;
                    pthread_mutex_unlock(&h->mu);
                    aq_fade_cancel(fade);
                    AudioQueueStop(old, true);
                    AudioQueueDispose(old, true);
                    pthread_mutex_lock(&h->mu);
                }
                if (!h->aq && rate > 0 && ch > 0)
                    start_aq(h, rate, ch);
                dac = h->aq != NULL;
#endif
#ifdef __ANDROID__
                if (h->dac_attached && rate > 0 && ch > 0 &&
                    (!h->ring || h->rate != rate || h->ch != ch)) {
                    /* The chunk was pulled for this format: it opens the new generation. */
                    int fresh = gen == h->ring_gen;
                    if (dac_setup(h, rate, ch) == 0 && fresh)
                        gen = h->ring_gen;
                }
                dac = h->dac_attached && h->ring != NULL;
#endif
                h->samples_pulled += frames;
                if (dac && !h->flushing && gen == h->ring_gen) {
                    /* The audio clock starts at the first sample's own time, not the seek target
                       (Media3 takes startMediaTimeUs from the first buffer): a seek lands up to a
                       frame early, and a reopened queue resumes past the audio its ring lost. */
                    if (h->pcm_anchor && h->dac_polled == 0) {
                        h->seek_base = pts;
                        h->pcm_anchor = 0;
                    }
                    ring_write(h, (const uint8_t *)pcm, nbytes);
                    if (rate > 0)
                        h->pulled_end = pts + (double)in_frames / rate;
                }
                if (dac && !h->aq_started && ring_ms(h) >= DAC_START_MS) {
                    h->aq_started = 1;
                    dac_rebase(h, 0);
                    h->dac_tick_ns = 0;
#ifdef MSE_AQ
                    start_q = h->aq;
#endif
#ifdef __ANDROID__
                    h->dac_start_ns = now_ns();
#endif
                }
                pthread_mutex_unlock(&h->mu);
            }
            pcm = NULL;
            filled++;
        }
#ifdef MSE_AQ
        if (start_q)
            aq_start_faded(start_q, 0);
#endif
#else
        if (mse_av_pull_audio(h->av, clock, clock + 0.35, &pcm, &frames, &rate, &ch, &pts) > 0 && pcm) {
            int nbytes;
            host_stretch(h, &pcm, &frames, ch, rate);
            if (h->fx && frames > 0)
                audio_fx_color(h->fx, pcm, frames, ch);
            if (frames > 0) {
                nbytes = frames * ch * (int)sizeof(int16_t);
                if (h->on_pcm)
                    h->on_pcm(h->user, rate, ch, pcm, nbytes);
                pthread_mutex_lock(&h->mu);
                h->samples_pulled += frames;
                pthread_mutex_unlock(&h->mu);
            }
        }
#endif

#ifdef MSE_AQ
        aq_watchdog(h);
#endif
#ifdef MSE_DAC
        audio_out_check(h);
#endif
#ifdef __ANDROID__
        {
            int done = audio_done(h);
            pthread_mutex_lock(&h->mu);
            h->dac_drain = done;
            pthread_mutex_unlock(&h->mu);
        }
#endif
        maybe_notify_ended(h);
#ifdef MSE_DAC
        log_fill_gap(h, ring_at_wake);
#endif
        /* Never 0: pull_audio returning 0 with packets still pending was while(true){}. idle_cv
           first, so a seek waiting for this loop does not sit out the wait. */
        pthread_mutex_lock(&h->mu);
#ifdef MSE_DAC
        wait_ms = fill_wait_ms(h, filled, pass_until);
#endif
        h->busy = 0;
        pthread_cond_broadcast(&h->idle_cv);
        if (!h->released && h->playing && !h->gate && h->fed == fed)
            host_wait_ms(h, wait_ms);
        pthread_mutex_unlock(&h->mu);
    }
}

#ifdef __APPLE__
static MseHost *g_ios_host;
void mse_ios_log(const char *msg);
#endif

MseHost *mse_host_create(void)
{
    MseHost *h = (MseHost *)calloc(1, sizeof(MseHost));
    if (!h)
        return NULL;
    mse_caps_start();
    pthread_mutex_init(&h->mu, NULL);
    pthread_mutex_init(&h->av_mu, NULL);
    pthread_mutex_init(&h->rest_mu, NULL);
#ifdef __APPLE__
    pthread_cond_init(&h->cv, NULL);
#else
    {
        pthread_condattr_t attr;
        pthread_condattr_init(&attr);
        h->cv_clock = CLOCK_REALTIME;
#ifndef _WIN32
        /* winpthreads takes the deadline as wall time whatever the attribute says. */
        if (pthread_condattr_setclock(&attr, CLOCK_MONOTONIC) == 0)
            h->cv_clock = CLOCK_MONOTONIC;
#endif
        pthread_cond_init(&h->cv, &attr);
        pthread_condattr_destroy(&attr);
    }
#endif
    pthread_cond_init(&h->idle_cv, NULL);
    h->av = mse_av_create();
    h->fx = audio_fx_create();
    h->speed = 1.f;
    h->playing = 0;
    h->vpts = -1;
#ifdef MSE_DAC
    h->pulled_end = -1;
#endif
    if (!h->av) {
        free(h);
        return NULL;
    }
#ifdef __APPLE__
    g_ios_host = h;
#endif
    return h;
}

#ifdef MSE_DAC
#ifdef MSE_AQ
/* video.src swap: Pause+Flush left in-flight callbacks free to Enqueue old PCM. */
static void aq_kill(MseHost *h)
{
    AudioQueueRef aq;
    uint8_t *ring;
    AqFadeJob *fade;
    pthread_mutex_lock(&h->mu);
    h->flushing = 1;
    h->aq_started = 0;
    fade = aq_fade_take(h);
    aq = h->aq;
    h->aq = NULL;
    ring = h->ring;
    h->ring = NULL;
    h->ring_cap = h->ring_r = h->ring_w = h->ring_n = 0;
    h->ring_gen++;
    pthread_cond_broadcast(&h->cv);
    pthread_mutex_unlock(&h->mu);
    aq_fade_cancel(fade);
    if (aq) {
        AudioQueueStop(aq, false);
        AudioQueueDispose(aq, true);
    }
    free(ring);
    pthread_mutex_lock(&h->mu);
    h->flushing = 0;
    pthread_cond_broadcast(&h->cv);
    pthread_mutex_unlock(&h->mu);
}
#endif

static void aq_pause_flush(MseHost *h)
{
#ifdef MSE_AQ
    AudioQueueRef aq;
    AqFadeJob *fade;
#endif
    pthread_mutex_lock(&h->mu);
    h->flushing = 1;
    h->aq_started = 0;
    ring_flush(h);
    pthread_cond_broadcast(&h->cv);
#ifdef MSE_AQ
    aq = h->aq;
    fade = aq_fade_take(h);
#endif
    pthread_mutex_unlock(&h->mu);
#ifdef MSE_AQ
    aq_fade_cancel(fade);
    if (aq) {
        AudioQueuePause(aq);
        AudioQueueFlush(aq);
    }
#endif
    pthread_mutex_lock(&h->mu);
    h->flushing = 0;
    pthread_cond_broadcast(&h->cv);
    pthread_mutex_unlock(&h->mu);
}
#endif

static void wait_idle(MseHost *h)
{
    while ((h->busy || h->vbusy) && !h->released)
        pthread_cond_wait(&h->idle_cv, &h->mu);
}

void mse_host_destroy(MseHost *h)
{
    VPresenter *vp;
#ifdef __APPLE__
    VPresenter *layer_vp;
#endif
    if (!h)
        return;
    pthread_mutex_lock(&h->mu);
    h->released = 1;
    h->playing = 0;
#ifdef MSE_DAC
    h->flushing = 1;
#endif
    pthread_cond_broadcast(&h->cv);
    pthread_cond_broadcast(&h->idle_cv);
    pthread_mutex_unlock(&h->mu);
    if (h->started) {
        pthread_join(h->dec, NULL);
        pthread_join(h->vdec, NULL);
    }
#ifdef __APPLE__
    if (g_ios_host == h)
        g_ios_host = NULL;
#endif
#ifdef MSE_AQ
    pthread_mutex_lock(&h->mu);
    {
        AqFadeJob *fade = aq_fade_take(h);
        pthread_mutex_unlock(&h->mu);
        aq_fade_cancel(fade);
    }
    if (h->aq) {
        AudioQueueStop(h->aq, true);
        AudioQueueDispose(h->aq, true);
        h->aq = NULL;
    }
#endif
#ifdef MSE_DAC
    free(h->ring);
    h->ring = NULL;
#endif
#ifdef __ANDROID__
    mse_av_set_window(h->av, NULL);
    if (h->window)
        ANativeWindow_release((ANativeWindow *)h->window);
    h->window = NULL;
#endif
    pthread_mutex_lock(&h->av_mu);
    vp = h->vp;
    h->vp = NULL;
#ifdef __APPLE__
    layer_vp = h->layer_vp;
    h->layer_vp = NULL;
    h->window = NULL;
#endif
    mse_av_destroy(h->av);
    h->av = NULL;
    pthread_mutex_unlock(&h->av_mu);
    vpresent_unbind(vp, h);
    vpresent_release(vp);
#ifdef __APPLE__
    vpresent_detach(layer_vp);
    vpresent_release(layer_vp);
#endif
    audio_fx_destroy(h->fx);
    free(h->fx_pcm);
    pthread_mutex_destroy(&h->av_mu);
    pthread_mutex_destroy(&h->rest_mu);
    pthread_mutex_destroy(&h->mu);
    pthread_cond_destroy(&h->cv);
    pthread_cond_destroy(&h->idle_cv);
    free(h);
}

void mse_host_bind_presenter(MseHost *h, VPresenter *p)
{
    VPresenter *old;
    if (!h)
        return;
    /* Before the decoder sees it, so its first frame is not dropped. */
    vpresent_bind(p, h);
    vpresent_retain(p);
    pthread_mutex_lock(&h->av_mu);
    old = h->vp;
    h->vp = p;
    mse_av_set_presenter(h->av, p, h);
    pthread_mutex_unlock(&h->av_mu);
    if (old != p)
        vpresent_unbind(old, h);
    vpresent_release(old);
}

/* A reference to the bound presenter, or NULL. */
static VPresenter *host_presenter(MseHost *h)
{
    VPresenter *vp;
    pthread_mutex_lock(&h->av_mu);
    vp = h->vp;
    vpresent_retain(vp);
    pthread_mutex_unlock(&h->av_mu);
    return vp;
}

void mse_host_set_video_surface(MseHost *h, void *window)
{
    void *old;
#ifdef __APPLE__
    VPresenter *p = NULL, *old_vp;
#endif
    if (!h)
        return;
    pthread_mutex_lock(&h->mu);
    old = h->window;
    h->window = window;
    pthread_mutex_unlock(&h->mu);
#ifdef __ANDROID__
    pthread_mutex_lock(&h->av_mu);
    mse_av_set_window(h->av, window);
    pthread_mutex_unlock(&h->av_mu);
    if (old)
        ANativeWindow_release((ANativeWindow *)old);
#elif defined(__APPLE__)
    if (window == old)
        return;
    if (window) {
        p = vpresent_create_vt_layer(window, NULL);
        if (!p)
            mse_critf(MSE_LOG_WARN, "mse-v no presenter for layer %p", window);
    }
    pthread_mutex_lock(&h->av_mu);
    old_vp = h->layer_vp;
    h->layer_vp = p;
    pthread_mutex_unlock(&h->av_mu);
    mse_host_bind_presenter(h, p);
    vpresent_detach(old_vp);
    vpresent_release(old_vp);
#else
    (void)window;
    (void)old;
#endif
}

void mse_host_set_sinks(MseHost *h, MsePcmFn on_pcm, MseProgressFn on_prog, void *user)
{
    if (!h)
        return;
    pthread_mutex_lock(&h->mu);
    h->on_pcm = on_pcm;
    h->on_prog = on_prog;
    h->user = user;
    pthread_mutex_unlock(&h->mu);
}

static void ensure_thread(MseHost *h)
{
    if (h->started)
        return;
    h->started = 1;
    pthread_create(&h->dec, NULL, dec_loop, h);
    pthread_create(&h->vdec, NULL, vid_loop, h);
}

void mse_host_play(MseHost *h)
{
    double dur, clock;
#ifdef MSE_AQ
    AudioQueueRef aq = NULL;
    AqFadeJob *fade;
    int started;
#endif
    if (!h)
        return;
    dur = mse_av_duration(h->av);
    {
        double first = 0, last = 0;
        int have = mse_av_span(h->av, hold_of(h), &first, &last);
        int has_v = mse_av_has_video(h->av);
        pthread_mutex_lock(&h->mu);
        clock = clock_with_span(h, have, first, last, has_v);
    }
    if (h->eos && dur > 0 && clock >= dur - 0.05) {
        h->hold = 0;
        h->seek_base = 0;
        h->eos = 0;
        h->ended_sent = 0;
#ifdef MSE_DAC
        h->audio_out = 0;
        dac_rebase(h, 0);
        h->dac_cp_n = 0;
        h->aq_started = 0;
        h->dac_tick_ns = 0;
#endif
#ifdef __ANDROID__
        ring_flush(h);
#endif
        pthread_mutex_unlock(&h->mu);
        mse_av_seek(h->av, 0);
        pthread_mutex_lock(&h->mu);
    }
    if (!h->playing) {
        h->origin_ns = now_ns();
        h->playing = 1;
#ifdef __ANDROID__
        /* No extrapolation from a report taken while paused: the track restarts from that position. */
        h->dac_tick_ns = 0;
#elif defined(MSE_AQ)
        /* The stall watchdog times from the resume, not from the last callback before the pause. */
        if (h->dac_tick_ns > 0)
            h->dac_tick_ns = now_ns();
#endif
    }
    ensure_thread(h);
    pthread_cond_broadcast(&h->cv);
#ifdef MSE_AQ
    aq = h->aq;
    started = h->aq_started;
    fade = aq_fade_take(h);
#endif
    pthread_mutex_unlock(&h->mu);
#ifdef MSE_AQ
    /* A pause still fading out never stopped the queue: just ramp back up from where it is. */
    aq_fade_cancel(fade);
    if (aq && started)
        aq_start_faded(aq, fade != NULL);
#endif
}

void mse_host_pause(MseHost *h)
{
    double t;
#ifdef MSE_AQ
    AudioQueueRef aq;
#endif
    if (!h)
        return;
    t = host_clock(h);
    /* Stop the device before clearing playing: a callback that sees playing == 0 while the device still
     * runs enqueues silence, which then plays ahead of the music on resume (an audible gap). */
#ifdef MSE_AQ
    {
        AqFadeJob *prev, *job = NULL;
        pthread_mutex_lock(&h->mu);
        aq = h->aq;
        prev = aq_fade_take(h);
        if (aq && h->playing && h->aq_started) {
            job = (AqFadeJob *)calloc(1, sizeof(AqFadeJob));
            if (job) {
                pthread_mutex_init(&job->mu, NULL);
                job->refs = 2;
                job->h = h;
                job->aq = aq;
                h->aq_fade = job;
            }
        }
        pthread_mutex_unlock(&h->mu);
        aq_fade_cancel(prev);
        if (job) {
            AudioQueueSetParameter(aq, kAudioQueueParam_VolumeRampTime, AQ_FADE_S);
            AudioQueueSetParameter(aq, kAudioQueueParam_Volume, 0);
            dispatch_after_f(dispatch_time(DISPATCH_TIME_NOW, AQ_FADE_PAUSE_NS),
                             dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), job, aq_fade_fire);
        } else if (aq) {
            AudioQueuePause(aq);
        }
    }
#endif
    pthread_mutex_lock(&h->mu);
    if (h->playing) {
        h->hold = t;
        h->playing = 0;
    }
    pthread_cond_broadcast(&h->cv);
    pthread_mutex_unlock(&h->mu);
}

static void seek_common(MseHost *h, double seconds)
{
    double prev;
    mse_logf("mse seek t=%.3f", seconds);
    pthread_mutex_lock(&h->mu);
    prev = h->playing ? 0 : (h->hold < 0 ? 0 : h->hold);
    pthread_mutex_unlock(&h->mu);
    if (h->playing)
        prev = host_clock(h);
#ifdef MSE_DAC
    /* Far seek: Pause+Flush leaves the same AudioQueue; in-flight buffers
       are the previous playhead (~0.5s smash after a few jumps). */
    if (seconds > prev + 1.0 || prev > seconds + 1.0) {
#ifdef MSE_AQ
        aq_kill(h);
#else
        aq_pause_flush(h);
#endif
    } else {
        aq_pause_flush(h);
    }
#endif
    pthread_mutex_lock(&h->mu);
    h->gate = 1;
    pthread_cond_broadcast(&h->cv);
    wait_idle(h);
    if (h->fx)
        audio_fx_reset(h->fx);
    h->hold = seconds;
    h->seek_base = seconds;
    h->origin_ns = now_ns();
    h->eos = 0;
    h->ended_sent = 0;
    h->v_starve_ns = 0;
    h->v_starve_end_ns = 0;
    h->v_start_t = seconds;
    h->v_wake = 0;
#ifdef MSE_DAC
    h->samples_played = 0;
    h->aq_started = 0;
    h->dac_tick_ns = 0;
    ring_flush(h);
#endif
    h->vpts = -1;
    pthread_mutex_unlock(&h->mu);
    mse_av_seek(h->av, seconds);
    pthread_mutex_lock(&h->mu);
    h->gate = 0;
    pthread_cond_broadcast(&h->cv);
    pthread_mutex_unlock(&h->mu);
}

void mse_host_reset(MseHost *h)
{
    MseAv *old_av;
    if (!h)
        return;
#ifdef MSE_DAC
#ifdef MSE_AQ
    aq_kill(h);
#endif
#endif
    pthread_mutex_lock(&h->mu);
    h->playing = 0;
    h->gate = 1;
    pthread_cond_broadcast(&h->cv);
    wait_idle(h);
    if (h->fx)
        audio_fx_reset(h->fx);
    h->gate = 0;
    h->hold = 0;
    h->seek_base = 0;
    h->yt_dur = 0;
    h->origin_ns = 0;
    h->eos = 0;
    h->ended_sent = 0;
    h->vw = 0;
    h->vh = 0;
#ifdef MSE_DAC
    h->samples_played = 0;
    h->aq_started = 0;
    h->dac_tick_ns = 0;
    ring_flush(h);
#endif
    h->vpts = -1;
    pthread_mutex_lock(&h->av_mu);
    old_av = h->av;
    h->av = mse_av_create();
    /* The new MseAv keeps the window (Android: MediaCodec opens after load) and the presenter. */
#ifdef __ANDROID__
    mse_av_set_window(h->av, h->window);
#endif
    mse_av_set_presenter(h->av, h->vp, h);
    pthread_mutex_unlock(&h->av_mu);
    pthread_cond_broadcast(&h->cv);
    pthread_mutex_unlock(&h->mu);
    /* The new MseAv starts awake; JS re-rests it for audio-only after the load, the shell's reason stays. */
    pthread_mutex_lock(&h->rest_mu);
    h->rest_js = 0;
    if (h->rest_hidden)
        mse_av_retire_decoder(mse_av_rest_video(h->av, 1, 0)); /* a fresh MseAv has no decoder yet */
    pthread_mutex_unlock(&h->rest_mu);
    /* Outside the locks: MediaCodec can take seconds to stop, and the UI thread's surface calls wait on them.
       Still on this thread, so the next load can't race the old codec for the surface. */
    mse_av_destroy(old_av);
}

int mse_host_paused(MseHost *h)
{
    int p;
    if (!h)
        return 1;
    pthread_mutex_lock(&h->mu);
    p = !h->playing;
    pthread_mutex_unlock(&h->mu);
    return p;
}

/* 2 (HAVE_CURRENT_DATA) while audio waits for video: the element's buffered ranges can already
   cover the playhead then, and only the host knows playback is held. */
int mse_host_ready_state(MseHost *h)
{
    double d;
    int starving;
    if (!h)
        return 0;
    pthread_mutex_lock(&h->mu);
    starving = h->v_starve_ns > 0;
    pthread_mutex_unlock(&h->mu);
    if (starving)
        return 2;
    d = mse_av_duration(h->av);
    if (d > 0)
        return 4;
    return 1;
}

double mse_host_current_time(MseHost *h)
{
    if (!h)
        return 0;
    return host_clock(h);
}

void mse_host_set_current_time(MseHost *h, double seconds)
{
    double now, d;
    if (!h)
        return;
    if (seconds < 0)
        seconds = 0;
    now = host_clock(h);
    pthread_mutex_lock(&h->mu);
    d = seconds - now;
    if (d < 0)
        d = -d;
    pthread_mutex_unlock(&h->mu);
    if (d < 0.05)
        return;
    seek_common(h, seconds);
}

double mse_host_duration(MseHost *h)
{
    if (!h)
        return 0;
    return media_dur(h);
}

void mse_host_set_duration(MseHost *h, double seconds)
{
    if (!h)
        return;
    pthread_mutex_lock(&h->mu);
    if (seconds <= 0)
        h->yt_dur = 0;
    else if (seconds > h->yt_dur)
        h->yt_dur = seconds;
    pthread_mutex_unlock(&h->mu);
}

/* All audio has been handed to the DAC and the stream is over; what the DAC still holds is not checked. */
static int audio_done(MseHost *h)
{
    int eos, ring_empty, near_dur, out = 0;
    double last, yt_dur;
    if (!h)
        return 0;
    if (mse_av_audio_pending(h->av))
        return 0;
    last = mse_av_duration(h->av);
    pthread_mutex_lock(&h->mu);
    eos = h->eos;
    yt_dur = h->yt_dur;
#ifdef MSE_DAC
    ring_empty = !h->ring || h->ring_n <= 0;
    out = h->audio_out;
#else
    ring_empty = 1;
#endif
    pthread_mutex_unlock(&h->mu);
    if (!ring_empty)
        return 0;
    /* A seek also empties the ring while the rest of the media is buffered: the playhead must be
       there. Past the end of a shorter audio track the wall clock plays the video out. */
    if (host_clock(h) + (out ? 0.05 : 1.0) < last)
        return 0;
    /* Same window as clock_with_span near_eos. Miller skips endOfStream on
       VOD audio-only (40=1 + fake 144p); last ≈ duration is Chrome's other
       IsEnded path. SABR starve (last ≪ yt_dur) stays waiting. */
    near_dur = yt_dur > 0 && last + 1.5 >= yt_dur && last <= yt_dur + 0.75;
    return eos || near_dur;
}

int mse_host_ended(MseHost *h)
{
#ifdef __ANDROID__
    int pending;
#endif
    if (!audio_done(h))
        return 0;
#ifdef __ANDROID__
    pthread_mutex_lock(&h->mu);
    pending = h->dac_attached && h->dac_pending;
    pthread_mutex_unlock(&h->mu);
    if (pending)
        return 0;
#endif
    return 1;
}

void mse_host_end_of_stream(MseHost *h)
{
    if (!h)
        return;
    pthread_mutex_lock(&h->mu);
    h->eos = 1;
    pthread_mutex_unlock(&h->mu);
    host_fed(h);
    maybe_notify_ended(h);
}

int mse_host_video_size(MseHost *h, int *w, int *ht)
{
    if (!h || !w || !ht)
        return 0;
    pthread_mutex_lock(&h->mu);
    *w = h->vw;
    *ht = h->vh;
    pthread_mutex_unlock(&h->mu);
    return *w > 0 && *ht > 0;
}

int mse_host_copy_frame(MseHost *h, uint8_t *dst, int cap, int *w, int *ht, int *gen)
{
    VPresenter *vp;
    int n;
    if (!h)
        return 0;
    vp = host_presenter(h);
    /* Little-endian XRGB ints are BGRA bytes. */
    n = vpresent_snapshot(vp, (uint32_t *)dst, dst && cap > 0 ? cap / 4 : 0, w, ht);
    vpresent_release(vp);
    if (gen)
        *gen = atomic_load(&h->frames);
    return n > 0 && n <= INT_MAX / 4 ? n * 4 : 0;
}

int mse_host_video_failure(MseHost *h, char *out, int cap)
{
    int failed;
    if (!h)
        return 0;
    if (pthread_mutex_trylock(&h->av_mu) != 0)
        return 0;
    failed = mse_av_video_failure(h->av, out, cap);
    pthread_mutex_unlock(&h->av_mu);
    return failed;
}

int mse_host_frames(MseHost *h)
{
    if (!h)
        return 0;
    return atomic_load_explicit(&h->frames, memory_order_relaxed);
}

void mse_host_video_quality(MseHost *h, int *total, int *dropped)
{
    int shown = 0, late = 0;
    if (h) {
        pthread_mutex_lock(&h->av_mu);
        mse_av_video_quality(h->av, &shown, &late);
        pthread_mutex_unlock(&h->av_mu);
    }
    *total = shown + late;
    *dropped = late;
}

int mse_host_dropped_frames(MseHost *h)
{
    int shown, dropped;
    if (!h)
        return 0;
    /* Callers sum the deltas, and a count going down reads as a new load: busy repeats, never 0. */
    if (pthread_mutex_trylock(&h->av_mu) != 0)
        return atomic_load_explicit(&h->dropped_seen, memory_order_relaxed);
    mse_av_video_quality(h->av, &shown, &dropped);
    pthread_mutex_unlock(&h->av_mu);
    atomic_store_explicit(&h->dropped_seen, dropped, memory_order_relaxed);
    return dropped;
}

void mse_host_video_decoder(MseHost *h, char *out, int cap)
{
    out[0] = 0;
    if (!h)
        return;
    if (pthread_mutex_trylock(&h->av_mu) != 0)
        return;
    mse_av_video_decoder(h->av, out, cap);
    pthread_mutex_unlock(&h->av_mu);
}

#ifdef __ANDROID__
int mse_host_audio_session(MseHost *h)
{
    return h ? atomic_load(&h->dac_session) : 0;
}

void mse_host_dac_attach(MseHost *h, int attached)
{
    if (!h)
        return;
    pthread_mutex_lock(&h->mu);
    h->dac_attached = attached;
    if (!attached) {
        h->aq_started = 0;
        ring_flush(h);
        atomic_store(&h->dac_session, 0);
    }
    pthread_cond_broadcast(&h->cv);
    pthread_mutex_unlock(&h->mu);
}

int mse_host_dac_poll(MseHost *h, uint8_t *dst, int cap, int wait_ms, int state[MSE_DAC_STATE_N])
{
    int n = 0, run, ch;
    if (!h)
        return -1;
    pthread_mutex_lock(&h->mu);
    /* Only paused waits here, for play. */
    if (wait_ms > 0 && !h->released && !h->playing && h->dac_attached)
        host_wait_ms(h, wait_ms);
    if (h->released) {
        pthread_mutex_unlock(&h->mu);
        return -1;
    }
    run = h->playing && h->aq_started && h->ring && !h->flushing;
    if (run && dst && cap > 0)
        n = ring_read(h, dst, cap, 0);
    if (n > 0) {
        /* Until the sink's next report: the chunk is out of the ring but not in the track yet. */
        h->dac_pending = 1;
        h->dac_polled += n / frame_bytes(h);
    }
    ch = h->ch;
    state[MSE_DAC_GEN] = (int)h->ring_gen;
    state[MSE_DAC_RATE] = h->rate;
    state[MSE_DAC_CH] = h->ch;
    state[MSE_DAC_RUN] = run;
    state[MSE_DAC_DRAIN] = h->dac_drain && h->ring_n <= 0;
    pthread_mutex_unlock(&h->mu);
    if (n > 0 && h->fx && ch > 0)
        audio_fx_color(h->fx, (int16_t *)dst, n / (ch * 2), ch);
    return n;
}

void mse_host_dac_report(MseHost *h, int gen, int64_t position, int64_t written, int pending, int64_t buffer_us)
{
    if (!h)
        return;
    pthread_mutex_lock(&h->mu);
    if (buffer_us > 0)
        h->dac_buffer_s = (double)buffer_us / 1e6;
    if ((unsigned)gen == h->ring_gen) {
        h->dac_written = written;
        h->dac_pending = pending;
    }
    if ((unsigned)gen == h->ring_gen && position >= 0) {
        h->dac_pos = position;
        dac_cp_fold(h, position);
        if (h->aq_started) {
            h->dac_tick_ns = now_ns();
            if (position > 0)
                h->dac_live = 1;
        }
    }
    pthread_mutex_unlock(&h->mu);
}

void mse_host_dac_session(MseHost *h, int session)
{
    if (h)
        atomic_store(&h->dac_session, session);
}
#endif

int64_t mse_host_samples_played(MseHost *h)
{
    int64_t n;
    if (!h)
        return 0;
    pthread_mutex_lock(&h->mu);
    n = h->samples_pulled;
    pthread_mutex_unlock(&h->mu);
    return n;
}

#define MSE_MIB ((size_t)1024 * 1024)

/* Chromium demuxer_memory_limit: default 12/150, medium 5/80, low 2/30, very-low 1/15. */
static size_t phys_mib(void)
{
#ifdef __APPLE__
    uint64_t mem = 0;
    size_t len = sizeof(mem);
    if (sysctlbyname("hw.memsize", &mem, &len, NULL, 0) != 0 || mem == 0)
        return 8192;
    return (size_t)(mem / MSE_MIB);
#elif defined(_WIN32)
    MEMORYSTATUSEX ms;
    ms.dwLength = sizeof(ms);
    if (!GlobalMemoryStatusEx(&ms) || ms.ullTotalPhys == 0)
        return 4096;
    return (size_t)(ms.ullTotalPhys / MSE_MIB);
#else
    long pages = sysconf(_SC_PHYS_PAGES);
    long psz = sysconf(_SC_PAGE_SIZE);
    if (pages <= 0 || psz <= 0)
        return 4096;
    return (size_t)(((uint64_t)pages * (uint64_t)psz) / MSE_MIB);
#endif
}

static void mse_quota_caps(size_t *audio, size_t *video)
{
    static size_t a, v;
    static int once;
    size_t mib;
    if (once) {
        *audio = a;
        *video = v;
        return;
    }
    mib = phys_mib();
    /* Chrome Android: <=512 Go very-low; IsLowEndDevice (~1GiB) low;
       PartialLowEndModeOn3GbDevices medium; else default. */
    if (mib <= 512) {
        a = 1 * MSE_MIB;
        v = 15 * MSE_MIB;
    } else if (mib <= 1024) {
        a = 2 * MSE_MIB;
        v = 30 * MSE_MIB;
    } else if (mib <= 3072) {
        a = 5 * MSE_MIB;
        v = 80 * MSE_MIB;
    } else {
        a = 12 * MSE_MIB;
        v = 150 * MSE_MIB;
    }
    once = 1;
    mse_critf(MSE_LOG_INFO, "mse quota class ram=%zuMiB audio=%zu video=%zu", mib, a, v);
    *audio = a;
    *video = v;
}

int mse_host_prepare_append(MseHost *h, int audio, int n)
{
    size_t cap, have, qa, qv;
    double t;
    if (!h)
        return 0;
    if (n <= 0)
        return 1;
    mse_quota_caps(&qa, &qv);
    cap = audio ? qa : qv;
    have = mse_av_leftover_bytes(h->av, audio);
    if (have + (size_t)n <= cap)
        return 1;
    t = mse_host_current_time(h);
    hold_at_playhead(h);
    mse_av_evict_before(h->av, audio, t - 1.0, have + (size_t)n - cap);
    have = mse_av_leftover_bytes(h->av, audio);
    if (have + (size_t)n <= cap)
        return 1;
    mse_av_evict_ahead(h->av, audio, t + 1.0, have + (size_t)n - cap);
    have = mse_av_leftover_bytes(h->av, audio);
    mse_logf("mse gc ahead a=%d have=%zu need=%d cap=%zu clock=%.3f", audio, have, n, cap, t);
    if (have + (size_t)n <= cap)
        return 1;
    mse_critf(MSE_LOG_WARN, "mse quota a=%d have=%zu need=%d cap=%zu clock=%.3f", audio, have, n,
              cap, t);
    return 0;
}

int mse_host_append(MseHost *h, int audio, const uint8_t *p, int n, double ts_off, double win_start, double win_end)
{
    MseAvIngest r;
    if (!h || !p)
        return 0;
    if (n <= 0)
        return 1;
    r = mse_av_append(h->av, audio, p, n, ts_off, win_start, win_end);
    host_fed(h);
    mse_logf(
            "mse append a=%d bytes=%d n=%d init=%d first=%.3f last=%.3f tsOff=%.3f win=%.3g..%.3g clock=%.3f",
            audio, n, r.n, r.is_init, r.first, r.last, ts_off, win_start, win_end,
            mse_host_current_time(h));
    return r.n >= 0 ? 1 : 0;
}

static void show_black(MseHost *h)
{
    VPresenter *vp = host_presenter(h);
    vpresent_flush(vp, h);
    vpresent_release(vp);
}

void mse_host_remove(MseHost *h, int audio, double start, double end)
{
    double pairs[2];
    if (!h)
        return;
    hold_at_playhead(h);
    mse_av_remove(h->av, audio, start, end);
    /* Audio-only (or a full video wipe) — stop showing the last decoded frame. */
    if (!audio && mse_av_buffered(h->av, 0, pairs, 1) <= 0) {
        show_black(h);
        pthread_mutex_lock(&h->mu);
        h->vw = 0;
        h->vh = 0;
        pthread_mutex_unlock(&h->mu);
    }
}

void mse_host_abort(MseHost *h, int audio)
{
    if (h)
        mse_av_abort(h->av, audio);
}

void mse_host_change_type(MseHost *h, int audio)
{
    if (h)
        mse_av_change_type(h->av, audio);
}

/* rest_mu held. Returns the decoder to retire once rest_mu is released (see mse_av_rest_video). */
static void *apply_rest(MseHost *h)
{
    int on = h->rest_js || h->rest_hidden;
    double clock = host_clock(h);
    void *retired = mse_av_rest_video(h->av, on, clock);
    pthread_mutex_lock(&h->mu);
    h->v_wake = !on;
    pthread_cond_broadcast(&h->cv);
    pthread_mutex_unlock(&h->mu);
    if (on)
        show_black(h);
    return retired;
}

/* Each rest reason has one caller thread (JS: the engine thread; hidden: the shell's serial rest thread), and
   only the thread that put the decoder to rest can lift its own reason, so a retired decoder is always
   stopped before the window can take a new one. */
void mse_host_rest_video(MseHost *h, int on)
{
    void *retired;
    if (!h)
        return;
    pthread_mutex_lock(&h->rest_mu);
    h->rest_js = on ? 1 : 0;
    retired = apply_rest(h);
    pthread_mutex_unlock(&h->rest_mu);
    mse_av_retire_decoder(retired);
}

void mse_host_set_video_hidden(MseHost *h, int hidden)
{
    void *retired = NULL;
    if (!h)
        return;
    pthread_mutex_lock(&h->rest_mu);
    hidden = hidden ? 1 : 0;
    if (h->rest_hidden != hidden) {
        h->rest_hidden = hidden;
        retired = apply_rest(h);
    }
    pthread_mutex_unlock(&h->rest_mu);
    mse_av_retire_decoder(retired);
}

int mse_host_buffered(MseHost *h, int audio, double *pairs, int max_pairs)
{
    if (!h)
        return 0;
    return mse_av_buffered(h->av, audio, pairs, max_pairs);
}

void mse_host_set_volume(MseHost *h, float vol)
{
    if (h && h->fx)
        audio_fx_set_volume(h->fx, vol);
}

float mse_host_playback_rate(MseHost *h)
{
    if (!h)
        return 1.f;
    return h->speed > 0.f ? h->speed : 1.f;
}

void mse_host_set_speed(MseHost *h, float speed, float tempo)
{
    float old;
    if (!h)
        return;
    if (speed < 0.25f)
        speed = 0.25f;
    if (speed > 4.f)
        speed = 4.f;
    if (tempo < 0.25f)
        tempo = 0.25f;
    if (tempo > 4.f)
        tempo = 4.f;
    pthread_mutex_lock(&h->mu);
    old = h->speed > 0.f ? h->speed : 1.f;
    if (old == speed) {
        if (h->fx)
            audio_fx_set_speed(h->fx, tempo);
        pthread_mutex_unlock(&h->mu);
        return;
    }
    h->speed = speed;
#ifdef MSE_DAC
    /* What is still queued (ring + device) was stretched at the old rate and plays at it. */
    {
        int64_t edge = h->dac_polled + (h->ch > 0 ? h->ring_n / frame_bytes(h) : 0);
        int64_t audible = h->dac_pos;
#ifdef MSE_AQ
        audible -= aq_latency_frames(h);
#endif
        if (edge > audible && edge > h->dac_base) {
            if (h->dac_cp_n < DAC_CHECKPOINTS) {
                h->dac_cp_edge[h->dac_cp_n] = edge;
                h->dac_cp_speed[h->dac_cp_n] = (double)old;
                h->dac_cp_n++;
            } else {
                /* Full: widen the last span to the new edge at its frame-weighted speed, so the
                   media time across it stays exact. */
                int last = DAC_CHECKPOINTS - 1;
                int64_t from = h->dac_cp_edge[last - 1];
                double kept = (double)(h->dac_cp_edge[last] - from);
                double added = (double)(edge - h->dac_cp_edge[last]);
                if (kept < 0)
                    kept = 0;
                if (kept + added > 0)
                    h->dac_cp_speed[last] = (kept * h->dac_cp_speed[last] + added * (double)old) / (kept + added);
                h->dac_cp_edge[last] = edge;
            }
        }
    }
#else
    if (h->origin_ns > 0) {
        double n = now_ns();
        h->origin_ns = n - (n - h->origin_ns) * (double)old / (double)speed;
    }
#endif
    if (h->fx)
        audio_fx_set_speed(h->fx, tempo);
    pthread_mutex_unlock(&h->mu);
}

void mse_host_set_pitch(MseHost *h, float pitch)
{
    if (h && h->fx)
        audio_fx_set_pitch(h->fx, pitch);
}

void mse_host_set_eq(MseHost *h, const float bands_db[10])
{
    if (h && h->fx)
        audio_fx_set_eq(h->fx, bands_db);
}

void mse_host_set_bass(MseHost *h, float db)
{
    if (h && h->fx)
        audio_fx_set_bass(h->fx, db);
}

void mse_host_set_preamp(MseHost *h, float db)
{
    if (h && h->fx)
        audio_fx_set_preamp(h->fx, db);
}

void mse_host_set_virtualizer(MseHost *h, float width)
{
    if (h && h->fx)
        audio_fx_set_virtualizer(h->fx, width);
}

/* Frames colored at the DAC pull but still queued ahead of the playhead (same model as the clock). */
static int vis_delay_frames(MseHost *h)
{
    int delay = 0;
#ifdef MSE_DAC
    pthread_mutex_lock(&h->mu);
#ifdef __ANDROID__
    if (h->aq_started && h->dac_written > h->dac_pos)
        delay = (int)(h->dac_written - h->dac_pos);
#else
    if (h->aq_started && h->rate > 0 && h->aq_buf_bytes > 0) {
        int one = h->aq_buf_bytes / frame_bytes(h);
        int nbufs = 4;
        int extra = 0;
        if (h->dac_tick_ns > 0)
            extra = (int)((now_ns() - h->dac_tick_ns) / 1e9 * h->rate);
        if (extra > one)
            extra = one;
        delay = one * nbufs - (extra > 0 ? extra : 0);
    }
#endif
    pthread_mutex_unlock(&h->mu);
#endif
    return delay;
}

int mse_host_pcm_levels(MseHost *h, float *out, int n)
{
    if (!h || !h->fx)
        return 0;
    return audio_fx_levels(h->fx, out, n, vis_delay_frames(h));
}

int mse_host_pcm_wave(MseHost *h, float *out, int n)
{
    if (!h || !h->fx)
        return 0;
    return audio_fx_wave(h->fx, out, n, vis_delay_frames(h));
}

void mse_ios_log(const char *msg)
{
    if (!msg)
        return;
    mse_critf(MSE_LOG_INFO, "%s", msg);
#ifdef __APPLE__
    os_log_with_type(os_log_create("com.ymusic.mse", "v"), OS_LOG_TYPE_INFO, "%{public}s", msg);
#endif
}

#ifdef __APPLE__
void mse_ios_park_video(void)
{
    if (!g_ios_host || !g_ios_host->av)
        return;
    mse_ios_log("mse-v park");
    mse_av_park_video(g_ios_host->av);
}

void mse_ios_recover_playback(void)
{
    void *layer;
    double clock;
    if (!g_ios_host || !g_ios_host->av)
        return;
    layer = g_ios_host->window;
    if (mse_av_video_resting(g_ios_host->av)) {
        mse_ios_log("mse-v recover-skip audio-only rest");
        return;
    }
    /* Enqueue still succeeds on a frozen background layer, so picture-ok is
       true after a failed PiP leave. Parked sessions must unpark anyway. */
    if (!mse_av_video_parked(g_ios_host->av) && mse_vt_picture_ok(layer)) {
        mse_ios_log("mse-v recover-skip picture-ok");
        return;
    }
    mse_ios_log("mse-v recover bg-unpark");
    clock = host_clock(g_ios_host);
    mse_av_recover_display(g_ios_host->av, clock);
}
#endif
