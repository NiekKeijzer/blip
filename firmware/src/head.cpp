#include "head.h"

#include <M5StackChan.h>

#include <algorithm>
#include <cmath>

namespace {

constexpr int kMaxYaw = 90;
// M5Stack: beyond 5-85 degrees the pitch servo can stall and be damaged permanently.
constexpr int kMinPitch = 5;
constexpr int kMaxPitch = 85;

// The library moves with a critically damped spring, and wants a speed from 0 to 1000 that it turns
// into stiffness: 10 + 640 * (speed / 1000)^2. Such a spring arrives after about 6 / sqrt(stiffness)
// seconds.
int speedFor(uint16_t ms) {
    const float omega = 6000.0f / std::max<uint16_t>(ms, 1);
    const float speed = 1000.0f * std::sqrt(std::max(0.0f, omega * omega - 10.0f) / 640.0f);
    return std::clamp(static_cast<int>(speed), 0, 1000);
}

}  // namespace

void HeadPlayer::play(protocol::Head head) {
    head_ = std::move(head);
    next_ = 0;
    nextAt_ = millis();
}

void HeadPlayer::update(uint32_t now) {
    if (next_ >= head_.frames.size() || static_cast<int32_t>(now - nextAt_) < 0) return;
    const auto& pose = head_.frames[next_];
    const int yaw = std::clamp<int>(pose.yaw, -kMaxYaw, kMaxYaw);
    const int pitch = std::clamp<int>(pose.pitch, kMinPitch, kMaxPitch);
    M5StackChan.Motion.move(yaw * 10, pitch * 10, speedFor(pose.ms));  // the library counts in 0.1 degrees
    nextAt_ = now + pose.ms;
    ++next_;
    if (head_.repeat && next_ == head_.frames.size()) next_ = 0;
}

bool HeadPlayer::moving(uint32_t now) const {
    return next_ < head_.frames.size() || static_cast<int32_t>(now - nextAt_) < 500;
}
