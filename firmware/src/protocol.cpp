#include "protocol.h"

#include <ArduinoJson.h>

#include <cstdlib>
#include <cstring>

namespace protocol {
namespace {

// The order matches the enums in protocol.h.
constexpr const char* kEyes[] = {"open",  "wide",   "half",   "slit",    "closed", "happy",
                                 "heart", "shades", "dreamy", "worried", "darting"};
constexpr const char* kMouths[] = {"smile", "flat", "open", "wavy", "smirk", "small"};
constexpr const char* kBrows[] = {"none", "raised", "angry", "worried"};
constexpr const char* kExtras[] = {"none", "zzz", "thought"};
constexpr const char* kPatterns[] = {"off",     "solid",     "pulse", "blink",   "chase",
                                     "rainbow", "heartbeat", "flash", "gradient"};
constexpr const char* kZones[] = {"front", "middle", "back"};

template <typename Enum, size_t N>
bool read(JsonVariantConst value, const char* const (&names)[N], Enum& out) {
    const char* name = value | "";
    for (size_t i = 0; i < N; ++i) {
        if (std::strcmp(name, names[i]) == 0) {
            out = static_cast<Enum>(i);
            return true;
        }
    }
    return false;
}

Rgb color(const char* text) {
    const unsigned long value = std::strtoul(text[0] == '#' ? text + 1 : text, nullptr, 16);
    return {static_cast<uint8_t>(value >> 16), static_cast<uint8_t>(value >> 8), static_cast<uint8_t>(value)};
}

std::optional<Message> parsePerform(JsonDocument& doc) {
    Perform perform;
    if (auto json = doc["face"]; !json.isNull()) {
        Face face;
        if (!read(json["eyes"], kEyes, face.eyes) || !read(json["mouth"], kMouths, face.mouth) ||
            !read(json["brow"], kBrows, face.brow) || !read(json["extra"], kExtras, face.extra)) {
            return std::nullopt;
        }
        perform.face = face;
    }
    if (auto json = doc["leds"]; !json.isNull()) {
        Leds leds;
        if (!read(json["pattern"], kPatterns, leds.pattern)) return std::nullopt;
        for (JsonVariantConst item : json["colors"].as<JsonArrayConst>()) leds.colors.push_back(color(item | ""));
        leds.periodMs = json["period_ms"] | 0;
        perform.leds = std::move(leds);
    }
    if (auto json = doc["head"]; !json.isNull()) {
        Head head;
        for (JsonVariantConst item : json["frames"].as<JsonArrayConst>()) {
            head.frames.push_back({item["yaw"].as<int16_t>(), item["pitch"].as<int16_t>(), item["ms"].as<uint16_t>()});
        }
        head.repeat = json["repeat"] | false;
        perform.head = std::move(head);
    }
    if (auto json = doc["sound"]; !json.isNull()) {
        std::vector<Note> notes;
        for (JsonVariantConst item : json.as<JsonArrayConst>()) {
            notes.push_back({item["hz"].as<uint16_t>(), item["ms"].as<uint16_t>()});
        }
        perform.sound = std::move(notes);
    }
    return perform;
}

std::string typeOnly(const char* type) { return std::string("{\"type\":\"") + type + "\"}"; }

}  // namespace

std::optional<Message> parse(const char* json, size_t length) {
    JsonDocument doc;
    if (deserializeJson(doc, json, length)) return std::nullopt;
    const char* type = doc["type"] | "";
    if (!std::strcmp(type, "perform")) return parsePerform(doc);
    if (!std::strcmp(type, "speech_start")) {
        return SpeechStart{doc["id"].as<uint32_t>(), doc["sample_rate"].as<uint32_t>()};
    }
    if (!std::strcmp(type, "speech_end")) return SpeechEnd{doc["id"].as<uint32_t>()};
    if (!std::strcmp(type, "listen")) return Listen{doc["open"].as<bool>()};
    if (!std::strcmp(type, "settings")) {
        return Settings{doc["volume"].as<uint8_t>(), doc["led_brightness"].as<uint8_t>(),
                        doc["screen_brightness"].as<uint8_t>()};
    }
    return std::nullopt;
}

std::string hello(const char* firmware, int signal) {
    return "{\"type\":\"hello\",\"protocol\":" + std::to_string(kVersion) + ",\"firmware\":\"" + firmware +
           "\",\"signal\":" + std::to_string(signal) + "}";
}

std::string touched(int zone) { return std::string("{\"type\":\"touched\",\"zone\":\"") + kZones[zone] + "\"}"; }

std::string lifted() { return typeOnly("lifted"); }

std::string status(int batteryMv, int batteryMa, int signal, int temperature) {
    return "{\"type\":\"status\",\"battery_mv\":" + std::to_string(batteryMv) +
           ",\"battery_ma\":" + std::to_string(batteryMa) + ",\"signal\":" + std::to_string(signal) +
           ",\"temperature\":" + std::to_string(temperature) + "}";
}

std::string listenStart() { return typeOnly("listen_start"); }

std::string listenEnd() { return typeOnly("listen_end"); }

std::string speechDone(uint32_t id) { return "{\"type\":\"speech_done\",\"id\":" + std::to_string(id) + "}"; }

}  // namespace protocol
