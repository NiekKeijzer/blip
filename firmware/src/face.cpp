#include "face.h"

#include <algorithm>
#include <cmath>
#include <cstdlib>

using protocol::Brow;
using protocol::Extra;
using protocol::Eyes;
using protocol::Mouth;

namespace {

constexpr float kPi = 3.14159265f;
constexpr int kWidth = 320;
constexpr int kEyeY = 104, kEyeOffset = 66, kMouthY = 178, kBrowGap = 20;
constexpr float kStroke = 9;

uint16_t rgb(uint8_t r, uint8_t g, uint8_t b) { return lgfx::color565(r, g, b); }

const uint16_t kBackground = rgb(8, 12, 22);
const uint16_t kInk = rgb(168, 244, 212);
const uint16_t kDim = rgb(70, 110, 110);
const uint16_t kHeart = rgb(255, 84, 130);
const uint16_t kGlass = rgb(28, 40, 62);

uint32_t between(uint32_t low, uint32_t high) { return low + std::rand() % (high - low + 1); }

// A thick curved line, drawn as columns. `y(u)` is its centre and `half(u)` half its thickness, for u
// from -1 (left) to 1 (right).
template <typename Y, typename Half>
void stroke(LGFX_Sprite& canvas, float cx, float width, uint16_t color, Y y, Half half) {
    const int reach = static_cast<int>(width / 2);
    if (reach < 2) return;
    for (int x = -reach; x <= reach; ++x) {
        const float u = static_cast<float>(x) / reach;
        // Steep parts need taller columns to look equally thick.
        const float step = 1.0f / reach;
        const float slope = (y(std::min(u + step, 1.0f)) - y(std::max(u - step, -1.0f))) / 2;
        const float h = half(u) * std::sqrt(1 + slope * slope);
        canvas.fillRect(static_cast<int>(cx) + x, std::lround(y(u) - h), 1, std::max(1L, std::lround(2 * h)), color);
    }
    for (const float end : {-1.0f, 1.0f}) {
        canvas.fillCircle(static_cast<int>(cx + end * reach), std::lround(y(end)), std::lround(half(end)), color);
    }
}

// Eyes that are not a simple block can't be eased into; they are swapped during a blink.
bool special(Eyes eyes) {
    return eyes == Eyes::Closed || eyes == Eyes::Happy || eyes == Eyes::Heart || eyes == Eyes::Shades;
}

}  // namespace

FaceRenderer::EyeShape FaceRenderer::eyeShape(Eyes eyes) {
    switch (eyes) {
        case Eyes::Wide: return {58, 78, 0, 0, 0};
        case Eyes::Half: return {54, 64, 0.52f, 0, 0};
        case Eyes::Slit: return {58, 58, 0.48f, 12, 0.24f};
        case Eyes::Dreamy: return {54, 60, 0.42f, -6, 0.16f};
        case Eyes::Worried: return {50, 62, 0.20f, -18, 0};
        default: return {50, 64, 0, 0, 0};
    }
}

FaceRenderer::MouthShape FaceRenderer::mouthShape(Mouth mouth) {
    switch (mouth) {
        case Mouth::Smile: return {92, 26, 0, 0, 0};
        case Mouth::Flat: return {70, 0, 0, 0, 0};
        case Mouth::Open: return {52, 0, 34, 0, 0};
        case Mouth::Wavy: return {82, 0, 0, 7, 0};
        case Mouth::Smirk: return {66, 10, 0, 0, -9};
        case Mouth::Small: return {28, 5, 0, 0, 0};
    }
    return {28, 5, 0, 0, 0};
}

FaceRenderer::BrowShape FaceRenderer::browShape(Brow brow, bool left) {
    switch (brow) {
        case Brow::None: return {0, 0, 0};
        case Brow::Raised: return left ? BrowShape{56, 12, 5} : BrowShape{0, 0, 0};
        case Brow::Angry: return {56, -8, 11};
        case Brow::Worried: return {48, 2, -11};
    }
    return {0, 0, 0};
}

void FaceRenderer::animate(uint32_t now) {
    const float seconds = std::min<uint32_t>(now - drawnAt_, 100) / 1000.0f;
    drawnAt_ = now;
    const auto ease = [seconds](float& value, float target, float speed) {
        value += (target - value) * (1 - std::exp(-speed * seconds));
    };

    // Blink now and then, and whenever the eyes have to be swapped.
    const bool swap = wanted_.eyes != eyes_ && (special(wanted_.eyes) || special(eyes_));
    if (!swap) eyes_ = wanted_.eyes;
    if (swap || (static_cast<int32_t>(now - blinkAt_) >= 0 && !special(eyes_))) {
        closing_ = true;
        blinkAt_ = now + between(2500, 6500);
    }
    openness_ = std::clamp(openness_ + (closing_ ? -12.0f : 9.0f) * seconds, 0.0f, 1.0f);
    if (closing_ && openness_ == 0) {
        closing_ = false;
        if (swap) {
            eyes_ = wanted_.eyes;
            eye_ = eyeShape(eyes_);
        }
    }

    const EyeShape eye = eyeShape(eyes_);
    ease(eye_.width, eye.width, 14);
    ease(eye_.height, eye.height, 14);
    ease(eye_.lid, eye.lid, 14);
    ease(eye_.slant, eye.slant, 14);
    ease(eye_.cheek, eye.cheek, 14);

    const MouthShape mouth = mouthShape(wanted_.mouth);
    ease(mouth_.width, mouth.width, 14);
    ease(mouth_.curve, mouth.curve, 14);
    ease(mouth_.open, mouth.open, 14);
    ease(mouth_.wave, mouth.wave, 14);
    ease(mouth_.skew, mouth.skew, 14);
    ease(spoken_, level_, 30);

    for (const bool left : {false, true}) {
        const BrowShape brow = browShape(wanted_.brow, left);
        ease(brows_[left].width, brow.width, 14);
        ease(brows_[left].lift, brow.lift, 14);
        ease(brows_[left].slant, brow.slant, 14);
    }

    if (eyes_ != Eyes::Darting) {
        gazeToX_ = gazeToY_ = 0;
    } else if (static_cast<int32_t>(now - gazeAt_) >= 0) {
        gazeToX_ = static_cast<float>(between(0, 44)) - 22;
        gazeToY_ = static_cast<float>(between(0, 20)) - 12;
        gazeAt_ = now + between(700, 2400);
    }
    ease(gazeX_, gazeToX_, 18);
    ease(gazeY_, gazeToY_, 18);
}

void FaceRenderer::drawEye(LGFX_Sprite& canvas, bool left) {
    // Blip's left is the viewer's right.
    const float cx = kWidth / 2 + (left ? kEyeOffset : -kEyeOffset) + gazeX_;
    const float cy = kEyeY + gazeY_;
    const float inner = left ? -1 : 1;  // direction towards the nose

    if (eyes_ == Eyes::Happy || eyes_ == Eyes::Closed) {
        const float bend = (eyes_ == Eyes::Happy ? -30 : 12) * openness_;
        stroke(canvas, cx, 56, kInk, [&](float u) { return cy + bend * (0.5f - u * u); },
               [](float) { return kStroke / 2; });
        return;
    }
    if (eyes_ == Eyes::Heart) {
        const float r = 17 * openness_;
        if (r < 1) return;
        canvas.fillCircle(cx - r * 0.92f, cy - r * 0.5f, r, kHeart);
        canvas.fillCircle(cx + r * 0.92f, cy - r * 0.5f, r, kHeart);
        canvas.fillTriangle(cx - r * 1.80f, cy - r * 0.02f, cx + r * 1.80f, cy - r * 0.02f, cx, cy + r * 1.95f,
                            kHeart);
        return;
    }
    if (eyes_ == Eyes::Shades) {
        const int height = std::lround(58 * openness_);
        if (height < 4) return;
        const int x = cx - 48, y = cy - 32;
        canvas.fillRoundRect(x, y, 96, height, std::min(height / 2, 20), kInk);
        if (height > 14) {
            canvas.fillRoundRect(x + 6, y + 6, 84, height - 12, std::min(height / 2 - 6, 15), kGlass);
            canvas.fillTriangle(x + 18, y + 10, x + 40, y + 10, x + 18, y + height / 2, kDim);
        }
        if (left) canvas.fillRect(kWidth / 2 - 22, y + 10, 44, 7, kInk);
        return;
    }

    const float height = std::max(kStroke * 0.7f, eye_.height * openness_);
    const float x = cx - eye_.width / 2, y = cy - height / 2;
    const int radius = std::min(eye_.width, height) / 2.3f;
    canvas.fillRoundRect(x, y, eye_.width, height, radius, kInk);

    // Eyelids are drawn over the eye in the background colour.
    if (openness_ > 0.3f) {
        const float lid = y + eye_.lid * height;
        const float innerY = lid + eye_.slant, outerY = lid - eye_.slant;
        const float innerX = cx + inner * (eye_.width / 2 + 2), outerX = cx - inner * (eye_.width / 2 + 2);
        const float top = y - 24;
        if (eye_.lid > 0.02f) {
            canvas.fillTriangle(innerX, top, outerX, top, innerX, innerY, kBackground);
            canvas.fillTriangle(outerX, top, outerX, outerY, innerX, innerY, kBackground);
        }
        const float cheek = eye_.cheek * height;
        if (cheek > 1) canvas.fillRect(x - 2, y + height - cheek, eye_.width + 4, cheek + 3, kBackground);
    }
}

void FaceRenderer::drawBrow(LGFX_Sprite& canvas, bool left) {
    const BrowShape& brow = brows_[left];
    if (brow.width < 8) return;
    const float cx = kWidth / 2 + (left ? kEyeOffset : -kEyeOffset) + gazeX_;
    const float y = kEyeY - eyeShape(eyes_).height / 2 - kBrowGap - brow.lift + eye_.lid * eye_.height * 0.6f;
    const float inner = left ? -1 : 1;
    stroke(canvas, cx, brow.width, kInk, [&](float u) { return y + brow.slant * u * inner; },
           [](float) { return kStroke / 2 - 1; });
}

void FaceRenderer::drawMouth(LGFX_Sprite& canvas) {
    const MouthShape& m = mouth_;
    const float open = m.open + spoken_ * 30;
    const float line = kStroke * std::max(0.0f, 1 - open / 24);  // an open mouth has no line at its corners
    stroke(canvas, kWidth / 2, m.width, kInk,
           [&](float u) {
               return kMouthY + m.curve * (0.5f - u * u) + m.wave * std::sin(u * 2 * kPi) + m.skew * u;
           },
           [&](float u) { return line / 2 + open / 2 * std::sqrt(std::max(0.0f, 1 - u * u)); });
}

void FaceRenderer::drawExtra(LGFX_Sprite& canvas, uint32_t now) {
    if (wanted_.extra == Extra::Zzz) {
        canvas.setTextColor(kDim);
        for (int i = 0; i < 3; ++i) {
            const float t = std::fmod(now / 3600.0f + i / 3.0f, 1.0f);
            canvas.setTextSize(1.5f + t * 2);
            canvas.drawString("z", 246 + t * 40 + 5 * std::sin(t * 9), 66 - t * 54);
        }
    } else if (wanted_.extra == Extra::Thought) {
        const float bob = 2 * std::sin(now / 600.0f);
        canvas.fillCircle(262, 58 + bob, 4, kDim);
        canvas.fillCircle(274, 44 + bob, 6, kDim);
        canvas.fillRoundRect(270, 10 + bob, 44, 24, 12, kDim);
        const int dots = now / 500 % 4;
        for (int i = 0; i < dots; ++i) canvas.fillCircle(282 + i * 10, 22 + bob, 2, kBackground);
    }
}

void FaceRenderer::draw(LGFX_Sprite& canvas, uint32_t now) {
    animate(now);
    canvas.fillScreen(kBackground);
    for (const bool left : {false, true}) {
        drawEye(canvas, left);
        drawBrow(canvas, left);
    }
    drawMouth(canvas);
    drawExtra(canvas, now);
    if (!status_.empty()) {
        canvas.setTextColor(kDim);
        canvas.setTextSize(2);
        canvas.drawString(status_.c_str(), 8, 220);
    }
}
