// Notices that somebody picks Blip up or shakes it. No hardware in here, so it can be tested on a computer.
#pragma once
#include <cmath>
#include <cstdint>

class LiftDetector {
public:
    // Call every 20 ms with the acceleration in g. The sensor sits in the head, so nothing counts
    // while the head moves by itself. Returns true once per lift.
    bool update(float x, float y, float z, bool headMoving, uint32_t now) {
        if (headMoving || !settled_) {
            rest_[0] = x, rest_[1] = y, rest_[2] = z;
            unrest_ = 0;
            settled_ = !headMoving;
            return false;
        }
        const float dx = x - rest_[0], dy = y - rest_[1], dz = z - rest_[2];
        const bool moved = std::sqrt(dx * dx + dy * dy + dz * dz) > kMoved;
        // About two seconds to accept a new position as normal.
        rest_[0] += dx * 0.01f, rest_[1] += dy * 0.01f, rest_[2] += dz * 0.01f;
        unrest_ += ((moved ? 1.0f : 0.0f) - unrest_) * 0.05f;

        if (unrest_ < 0.2f) lifted_ = false;
        if (lifted_ || unrest_ < kUnrest) return false;
        lifted_ = true;
        if (reported_ && now - reportedAt_ < 10000) return false;
        reported_ = true;
        reportedAt_ = now;
        return true;
    }

private:
    static constexpr float kMoved = 0.10f;   // g; typing on the same desk stays far below this
    static constexpr float kUnrest = 0.6f;   // reached after some 400 ms of movement: a bump is shorter

    float rest_[3] = {};
    float unrest_ = 0;
    bool settled_ = false, lifted_ = false, reported_ = false;
    uint32_t reportedAt_ = 0;
};
