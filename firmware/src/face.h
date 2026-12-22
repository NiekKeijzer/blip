// Draws Blip's face. Eases between expressions, blinks, and moves the mouth with the voice.
#pragma once
#include <M5GFX.h>

#include <string>

#include "protocol.h"

class FaceRenderer {
public:
    void set(const protocol::Face& face) { wanted_ = face; }
    // How loud Blip is speaking right now, from 0 to 1.
    void setMouthLevel(float level) { level_ = level; }
    // A small line at the bottom, for problems. Empty hides it.
    void setStatus(std::string status) { status_ = std::move(status); }
    void draw(LGFX_Sprite& canvas, uint32_t now);

private:
    struct EyeShape {
        float width, height;
        float lid;     // part covered from above, 0 to 1
        float slant;   // pixels; positive lowers the inner corner (angry), negative the outer (worried)
        float cheek;   // part covered from below, 0 to 1
    };
    struct MouthShape {
        float width, curve, open, wave, skew;
    };
    struct BrowShape {
        float width, lift, slant;
    };

    static EyeShape eyeShape(protocol::Eyes eyes);
    static MouthShape mouthShape(protocol::Mouth mouth);
    static BrowShape browShape(protocol::Brow brow, bool left);

    void animate(uint32_t now);
    void drawEye(LGFX_Sprite& canvas, bool left);
    void drawBrow(LGFX_Sprite& canvas, bool left);
    void drawMouth(LGFX_Sprite& canvas);
    void drawExtra(LGFX_Sprite& canvas, uint32_t now);

    protocol::Face wanted_{protocol::Eyes::Closed, protocol::Mouth::Small, protocol::Brow::None,
                           protocol::Extra::Zzz};
    protocol::Eyes eyes_ = protocol::Eyes::Closed;  // changes while the eyes are shut
    EyeShape eye_ = eyeShape(protocol::Eyes::Closed);
    MouthShape mouth_ = mouthShape(protocol::Mouth::Small);
    BrowShape brows_[2] = {{0, 0, 0}, {0, 0, 0}};
    float openness_ = 1;  // blinking
    bool closing_ = false;
    float gazeX_ = 0, gazeY_ = 0, gazeToX_ = 0, gazeToY_ = 0;
    float level_ = 0, spoken_ = 0;
    std::string status_;
    uint32_t blinkAt_ = 0, gazeAt_ = 0, drawnAt_ = 0;
};
