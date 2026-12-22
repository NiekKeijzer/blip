#include "lights.h"

#include <M5StackChan.h>

#include <algorithm>
#include <cmath>

using protocol::Pattern;
using protocol::Rgb;

namespace {

Rgb scaled(Rgb c, float level) {
    return {static_cast<uint8_t>(c.r * level), static_cast<uint8_t>(c.g * level), static_cast<uint8_t>(c.b * level)};
}

Rgb mixed(Rgb a, Rgb b, float t) {
    return {static_cast<uint8_t>(a.r + (b.r - a.r) * t), static_cast<uint8_t>(a.g + (b.g - a.g) * t),
            static_cast<uint8_t>(a.b + (b.b - a.b) * t)};
}

// 0 at the ends of the cycle, 1 halfway.
float wave(float phase) { return 0.5f - 0.5f * std::cos(phase * 2.0f * static_cast<float>(M_PI)); }

Rgb rainbow(float hue) {
    const auto channel = [hue](float offset) {
        const float distance = std::fabs(std::fmod(hue + offset, 1.0f) * 6.0f - 3.0f) - 1.0f;
        return static_cast<uint8_t>(255.0f * std::clamp(distance, 0.0f, 1.0f));
    };
    return {channel(0.0f), channel(2.0f / 3.0f), channel(1.0f / 3.0f)};
}

}  // namespace

void Lights::set(protocol::Leds leds) {
    leds_ = std::move(leds);
    startedAt_ = millis();
}

Rgb Lights::color(size_t index) const {
    return leds_.colors.empty() ? Rgb{255, 255, 255} : leds_.colors[index % leds_.colors.size()];
}

Rgb Lights::at(int led, float phase, uint32_t cycle) const {
    const int position = led % kPerSide;
    switch (leds_.pattern) {
        case Pattern::Off:
            return {0, 0, 0};
        case Pattern::Solid:
            return color(0);
        case Pattern::Pulse:
            return scaled(color(cycle), 0.12f + 0.88f * wave(phase));
        case Pattern::Blink:  // a single LED
            return led == 0 && phase < 0.5f ? color(0) : Rgb{0, 0, 0};
        case Pattern::Chase: {
            float behind = phase * kPerSide - position;
            if (behind < 0) behind += kPerSide;
            const Rgb base = leds_.colors.size() > 1 ? color(1) : scaled(color(0), 0.08f);
            return mixed(base, color(0), std::max(0.0f, 1.0f - behind / 3.0f));
        }
        case Pattern::Rainbow:
            return rainbow(phase + static_cast<float>(position) / kPerSide);
        case Pattern::Heartbeat: {
            const float first = std::max(0.0f, 1.0f - std::fabs(phase - 0.10f) / 0.10f);
            const float second = std::max(0.0f, 1.0f - std::fabs(phase - 0.32f) / 0.12f) * 0.7f;
            return scaled(color(0), std::max({0.06f, first, second}));
        }
        case Pattern::Flash:
            return phase < 0.5f ? color(0) : Rgb{0, 0, 0};
        case Pattern::Gradient:
            return mixed(color(0), color(1), wave(phase + static_cast<float>(position) / (2 * kPerSide)));
    }
    return {0, 0, 0};
}

void Lights::update(uint32_t now) {
    if (now - updatedAt_ < 40) return;
    updatedAt_ = now;
    const uint32_t period = std::max<uint32_t>(leds_.periodMs, 1);
    const uint32_t elapsed = now - startedAt_;
    const float phase = static_cast<float>(elapsed % period) / period;

    bool changed = false;
    for (int led = 0; led < kCount; ++led) {
        const Rgb c = scaled(at(led, phase, elapsed / period), brightness_ / 255.0f);
        if (c.r != shown_[led].r || c.g != shown_[led].g || c.b != shown_[led].b) {
            shown_[led] = c;
            M5StackChan.setRgbColor(led, c.r, c.g, c.b);
            changed = true;
        }
    }
    if (changed) M5StackChan.refreshRgb();
}
