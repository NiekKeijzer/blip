// The 12 LEDs: 0-5 on the left, 6-11 on the right.
#pragma once
#include <array>

#include "protocol.h"

class Lights {
public:
    void set(protocol::Leds leds);
    void setBrightness(uint8_t brightness) { brightness_ = brightness; }
    void update(uint32_t now);

private:
    static constexpr int kCount = 12;
    static constexpr int kPerSide = 6;

    protocol::Rgb at(int led, float phase, uint32_t cycle) const;
    protocol::Rgb color(size_t index) const;

    protocol::Leds leds_{protocol::Pattern::Off, {}, 0};
    std::array<protocol::Rgb, kCount> shown_{};
    uint8_t brightness_ = 60;
    uint32_t startedAt_ = 0;
    uint32_t updatedAt_ = 0;
};
