// Speech, notes and the microphone. The speaker and the microphones share one bus, so only one of them
// works at a time.
#pragma once
#include "protocol.h"

namespace audio {

void begin();
// Call from the main loop: switching between speaker and microphone uses the I2C bus, which has no
// locking and therefore belongs to that loop.
void update();

void setVolume(uint8_t volume);
void playNotes(std::vector<protocol::Note> notes);

// These may be called from any task.
void speechStart(protocol::SpeechStart start);
void speechData(const uint8_t* packed, size_t length);  // see adpcm.h
void speechEnd(protocol::SpeechEnd end);
void listen(bool open);
void silence();

// How loud Blip is speaking right now, from 0 to 1.
float mouthLevel();

}  // namespace audio
