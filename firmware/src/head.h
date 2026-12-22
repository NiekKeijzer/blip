// Plays head keyframes, always within the range the servos can safely reach.
#pragma once
#include "protocol.h"

class HeadPlayer {
public:
    void play(protocol::Head head);
    void update(uint32_t now);
    // Also true shortly after the last move, while the head still settles.
    bool moving(uint32_t now) const;

private:
    protocol::Head head_{};
    size_t next_ = 0;
    uint32_t nextAt_ = 0;
};
