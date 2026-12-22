// Messages exchanged with the brain. See SPEC.md section 5.
// No hardware in here, so it can be tested on a computer: pio test -e native
#pragma once
#include <cstddef>
#include <cstdint>
#include <optional>
#include <string>
#include <variant>
#include <vector>

namespace protocol {

constexpr int kVersion = 2;

enum class Eyes : uint8_t { Open, Wide, Half, Slit, Closed, Happy, Heart, Shades, Dreamy, Worried, Darting };
enum class Mouth : uint8_t { Smile, Flat, Open, Wavy, Smirk, Small };
enum class Brow : uint8_t { None, Raised, Angry, Worried };
enum class Extra : uint8_t { None, Zzz, Thought };
enum class Pattern : uint8_t { Off, Solid, Pulse, Blink, Chase, Rainbow, Heartbeat, Flash, Gradient };

struct Face {
    Eyes eyes;
    Mouth mouth;
    Brow brow;
    Extra extra;
};

struct Rgb {
    uint8_t r, g, b;
};

struct Leds {
    Pattern pattern;
    std::vector<Rgb> colors;
    uint32_t periodMs;
};

// Degrees. Yaw 0 is straight ahead, positive is Blip's left.
struct Pose {
    int16_t yaw, pitch;
    uint16_t ms;
};

struct Head {
    std::vector<Pose> frames;
    bool repeat;
};

// hz 0 is a pause.
struct Note {
    uint16_t hz, ms;
};

struct Settings {
    uint8_t volume, ledBrightness, screenBrightness;
};

// Missing parts stay as they are.
struct Perform {
    std::optional<Face> face;
    std::optional<Leds> leds;
    std::optional<Head> head;
    std::optional<std::vector<Note>> sound;
};

struct SpeechStart {
    uint32_t id, sampleRate;
};

struct SpeechEnd {
    uint32_t id;
};

struct Listen {
    bool open;
};

using Message = std::variant<Settings, Perform, SpeechStart, SpeechEnd, Listen>;

// Returns nothing for a message this firmware does not understand.
std::optional<Message> parse(const char* json, size_t length);

std::string hello(const char* firmware, int signal);  // signal: Wi-Fi strength in dBm
std::string touched(int zone);  // 0 front, 1 middle, 2 back
std::string lifted();
// Battery current is positive while it is being used and negative while charging.
std::string status(int batteryMv, int batteryMa, int signal, int temperature);
std::string listenStart();
std::string listenEnd();
std::string speechDone(uint32_t id);

}  // namespace protocol
