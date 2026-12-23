// outrein-voices: says who is speaking in a call while it goes on.
//
//   outrein-voices MODEL.gguf [--cpu]
//
// Reads 16 kHz mono float32 samples from stdin. Writes one JSON object a line:
//
//   {"ready":true}
//   {"until":12.40,"from":0.00,"turns":[[0.41,3.20,1],[3.55,7.02,2]]}
//
// `turns` are [start, end, speaker] in seconds, for every turn that ends after
// `from`, and replace what was said about that stretch before. Nothing after
// `until` has been judged yet. Speakers count from 1, in the order they first
// speak. Closing stdin settles the rest and ends the program.
//
// It is a program of its own so that a fault in here can't take Outrein down.
#include <unistd.h>

#include <algorithm>
#include <cstdio>
#include <cstring>
#include <vector>

#include "nemo_speech/diar.h"

namespace {

constexpr int kRate = 16000;
// Turns can still change this close to the end: edges move and gaps fill.
constexpr double kOpenSeconds = 30.0;

int fail(const char* what) {
    std::fprintf(stderr, "%s: %s\n", what, nemo_speech_asr_last_error());
    return 1;
}

bool report(const nemo_speech_diar_stream* stream, double seconds_per_frame) {
    size_t count = 0;
    if (nemo_speech_diar_segments(stream, nullptr, nullptr, 0, &count) != NEMO_SPEECH_ASR_OK) return false;
    std::vector<nemo_speech_diar_segment> turns(count);
    if (count > 0 &&
        nemo_speech_diar_segments(stream, nullptr, turns.data(), turns.size(), &count) != NEMO_SPEECH_ASR_OK)
        return false;
    const double until = nemo_speech_diar_frame_count(stream) * seconds_per_frame;
    const double from = std::max(0.0, until - kOpenSeconds);
    std::printf("{\"until\":%.2f,\"from\":%.2f,\"turns\":[", until, from);
    const char* comma = "";
    for (const auto& t : turns) {
        if (t.end_time <= from) continue;
        std::printf("%s[%.2f,%.2f,%d]", comma, t.start_time, t.end_time, t.speaker);
        comma = ",";
    }
    std::printf("]}\n");
    return std::fflush(stdout) == 0;
}

}  // namespace

int main(int argc, char** argv) {
    if (argc < 2) {
        std::fprintf(stderr, "usage: outrein-voices MODEL.gguf [--cpu]\n");
        return 2;
    }
    nemo_speech_diar_model_config config = {};
    config.size = sizeof(config);
    config.model_path = argv[1];
    config.gpu = argc > 2 && std::strcmp(argv[2], "--cpu") == 0 ? -1 : 0;
    // NVIDIA's "low latency" setting: about a second behind.
    config.chunk_frames = 9;
    config.right_context_frames = 4;
    config.fifo_frames = 264;
    config.spkcache_frames = 264;
    config.update_period_frames = 222;

    nemo_speech_diar_model* model = nullptr;
    if (nemo_speech_diar_create(&config, &model) != NEMO_SPEECH_ASR_OK) return fail("could not load the model");
    nemo_speech_diar_stream* stream = nullptr;
    if (nemo_speech_diar_stream_open(model, &stream) != NEMO_SPEECH_ASR_OK) return fail("could not start");
    const double seconds_per_frame = nemo_speech_diar_seconds_per_frame(model);
    std::printf("{\"ready\":true}\n");
    std::fflush(stdout);

    std::vector<float> samples(kRate);
    char* bytes = reinterpret_cast<char*>(samples.data());
    size_t held = 0;  // bytes of a sample that is still arriving
    int64_t told = 0;
    for (;;) {
        const ssize_t got = read(STDIN_FILENO, bytes + held, samples.size() * sizeof(float) - held);
        if (got <= 0) break;
        held += static_cast<size_t>(got);
        const size_t whole = held / sizeof(float);
        if (nemo_speech_diar_stream_push_f32(stream, samples.data(), whole, kRate) != NEMO_SPEECH_ASR_OK)
            return fail("could not listen");
        const size_t used = whole * sizeof(float);
        std::memmove(bytes, bytes + used, held - used);
        held -= used;
        const int64_t frames = nemo_speech_diar_frame_count(stream);
        if (frames == told) continue;
        told = frames;
        if (!report(stream, seconds_per_frame)) return fail("could not tell the turns");
    }
    if (nemo_speech_diar_stream_finish(stream) != NEMO_SPEECH_ASR_OK) return fail("could not finish");
    if (!report(stream, seconds_per_frame)) return fail("could not tell the turns");
    nemo_speech_diar_stream_close(stream);
    nemo_speech_diar_destroy(model);
    return 0;
}
