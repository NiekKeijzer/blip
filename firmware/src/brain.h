// Wi-Fi and the WebSocket to the brain, on their own core.
#pragma once
#include <string>
#include <vector>

#include "config.h"
#include "protocol.h"

namespace brain {

enum class State { NoWifi, NoBrain, Connected };

void begin(Config config);
State state();

// These may be called from any task. Without a connection they do nothing.
void send(std::string json);
void sendAudio(const int16_t* samples, size_t count);

// Messages for the main loop, oldest first. Speech goes straight to the audio module.
std::vector<protocol::Message> receive();

}  // namespace brain
