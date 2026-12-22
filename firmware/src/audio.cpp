#include "audio.h"

#include <M5Unified.h>
#include <esp_heap_caps.h>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <mutex>

#include "adpcm.h"
#include "brain.h"

namespace {

constexpr uint32_t kMicRate = 16000;
constexpr size_t kMicSamples = 512;       // 32 ms
constexpr size_t kSpeechSamples = 1024;   // 43 ms at 24 kHz
constexpr size_t kBufferSize = 480000;    // 10 seconds at 24 kHz
constexpr size_t kStartWith = 24000;      // 500 ms, to survive a hiccup in the Wi-Fi
constexpr uint8_t kSpeechChannel = 0;
constexpr uint8_t kNoteChannel = 1;

// Guards everything below. The audio task holds it briefly on every round; the main loop holds it
// while it switches between speaker and microphone.
std::mutex mutex;

struct Speech {
    uint8_t* buffer = nullptr;
    size_t readAt = 0, size = 0;
    adpcm::Decoder decoder;
    uint32_t id = 0, rate = 24000;
    bool active = false;    // audio is expected or still in the buffer
    bool started = false;   // playback has begun
    bool complete = false;  // the brain has sent everything
} speech;

int16_t speechBlocks[3][kSpeechSamples];
size_t speechBlock = 0;

std::vector<protocol::Note> notes;
size_t noteAt = 0;
uint32_t nextNoteAt = 0;

int16_t micBlocks[2][kMicSamples];
size_t micBlock = 0;
size_t micQueued = 0;

bool listening = false;
std::atomic<bool> wantListening{false};
std::atomic<float> loudness{0};

void stopSpeech() {
    speech.active = speech.started = speech.complete = false;
    speech.size = 0;
    loudness = 0;
}

void feedSpeech() {
    if (!speech.active) return;
    // When the Wi-Fi cannot keep up, one pause to refill sounds better than playing every scrap at once.
    if (!speech.complete && speech.size < sizeof(speechBlocks[0])) speech.started = false;
    if (!speech.started) {
        loudness = 0;
        if (speech.size < kStartWith && !speech.complete) return;
        speech.started = true;
    }
    if (speech.size < 2) {
        loudness = 0;
        if (speech.complete && M5.Speaker.isPlaying(kSpeechChannel) == 0) {
            brain::send(protocol::speechDone(speech.id));
            stopSpeech();
        }
        return;
    }
    // Two blocks can be queued; the third is the one being filled.
    if (M5.Speaker.isPlaying(kSpeechChannel) >= 2) return;
    int16_t* block = speechBlocks[speechBlock];
    speechBlock = (speechBlock + 1) % 3;
    const size_t bytes = std::min(speech.size & ~size_t{1}, sizeof(speechBlocks[0]));
    const size_t untilEnd = std::min(bytes, kBufferSize - speech.readAt);
    memcpy(block, speech.buffer + speech.readAt, untilEnd);
    memcpy(reinterpret_cast<uint8_t*>(block) + untilEnd, speech.buffer, bytes - untilEnd);
    speech.readAt = (speech.readAt + bytes) % kBufferSize;
    speech.size -= bytes;

    const size_t samples = bytes / 2;
    float energy = 0;
    for (size_t i = 0; i < samples; ++i) energy += static_cast<float>(block[i]) * block[i];
    loudness = std::min(1.0f, std::sqrt(energy / samples) / 6000.0f);
    M5.Speaker.playRaw(block, samples, speech.rate, false, 1, kSpeechChannel);
}

void feedNotes() {
    if (noteAt >= notes.size() || static_cast<int32_t>(millis() - nextNoteAt) < 0) return;
    const auto note = notes[noteAt++];
    if (note.hz > 0) M5.Speaker.tone(note.hz, note.ms, kNoteChannel, true);
    nextNoteAt = millis() + note.ms;
}

void readMicrophone() {
    // Blocks are filled in the order they were queued; one that is no longer queued is ready.
    if (micQueued == 2 && M5.Mic.isRecording() < 2) {
        brain::sendAudio(micBlocks[micBlock], kMicSamples);
        --micQueued;
    }
    while (micQueued < 2) {
        const size_t next = micQueued == 0 ? 0 : micBlock;
        if (!M5.Mic.record(micBlocks[next], kMicSamples, kMicRate)) return;
        micBlock = 1 - next;
        ++micQueued;
    }
}

void run(void*) {
    for (;;) {
        {
            std::lock_guard lock(mutex);
            if (listening) {
                readMicrophone();
            } else {
                feedSpeech();
                feedNotes();
            }
        }
        vTaskDelay(pdMS_TO_TICKS(5));
    }
}

}  // namespace

namespace audio {

void begin() {
    speech.buffer = static_cast<uint8_t*>(heap_caps_malloc(kBufferSize, MALLOC_CAP_SPIRAM));
    M5.Mic.end();
    M5.Speaker.begin();
    xTaskCreatePinnedToCore(run, "audio", 6144, nullptr, 5, nullptr, 1);
}

void update() {
    if (wantListening == listening) return;
    std::lock_guard lock(mutex);
    if (!listening) {
        stopSpeech();
        notes.clear();
        M5.Speaker.stop();
        M5.Speaker.end();
        M5.Mic.begin();
        micBlock = micQueued = 0;
        listening = true;
        brain::send(protocol::listenStart());
    } else {
        listening = false;
        M5.Mic.end();
        M5.Speaker.begin();
        brain::send(protocol::listenEnd());
    }
}

void setVolume(uint8_t volume) { M5.Speaker.setVolume(volume); }

void playNotes(std::vector<protocol::Note> wanted) {
    std::lock_guard lock(mutex);
    if (listening) return;
    notes = std::move(wanted);
    noteAt = 0;
    nextNoteAt = millis();
}

void speechStart(protocol::SpeechStart start) {
    std::lock_guard lock(mutex);
    if (listening || !speech.buffer) return;
    stopSpeech();
    speech.id = start.id;
    speech.rate = start.sampleRate;
    speech.readAt = 0;
    speech.decoder = {};
    speech.active = true;
}

void speechData(const uint8_t* packed, size_t length) {
    std::lock_guard lock(mutex);
    // Audio for a line that was interrupted may still be on its way; it is dropped here.
    if (!speech.active || speech.complete) return;
    length = std::min(length, (kBufferSize - speech.size) / 4);  // a byte becomes two samples
    for (size_t i = 0; i < length; ++i) {
        for (const int16_t sample : {speech.decoder.next(packed[i] >> 4), speech.decoder.next(packed[i] & 15)}) {
            memcpy(speech.buffer + (speech.readAt + speech.size) % kBufferSize, &sample, sizeof(sample));
            speech.size += sizeof(sample);
        }
    }
}

void speechEnd(protocol::SpeechEnd end) {
    std::lock_guard lock(mutex);
    if (speech.active && speech.id == end.id) speech.complete = true;
}

void listen(bool open) { wantListening = open; }

void silence() {
    std::lock_guard lock(mutex);
    stopSpeech();
    notes.clear();
}

float mouthLevel() { return loudness; }

}  // namespace audio
