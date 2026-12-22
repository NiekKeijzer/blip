// Blip's body. It shows, moves and plays what the brain asks for, and reports touch and sound.
// What Blip is like is decided in the brain; see SPEC.md.

#include <M5StackChan.h>
#include <WiFi.h>

#include <algorithm>
#include <cmath>

#include "audio.h"
#include "brain.h"
#include "config.h"
#include "face.h"
#include "head.h"
#include "lift.h"
#include "lights.h"

namespace {

const protocol::Face kAsleep{protocol::Eyes::Closed, protocol::Mouth::Small, protocol::Brow::None,
                             protocol::Extra::Zzz};

M5Canvas canvas(&M5.Display);
FaceRenderer face;
Lights lights;
HeadPlayer head;
LiftDetector lift;
bool configured = false;
bool connected = false;

void handle(protocol::Message& message) {
    if (auto* perform = std::get_if<protocol::Perform>(&message)) {
        if (perform->face) face.set(*perform->face);
        if (perform->leds) lights.set(std::move(*perform->leds));
        if (perform->head) head.play(std::move(*perform->head));
        if (perform->sound) audio::playNotes(std::move(*perform->sound));
    } else if (auto* settings = std::get_if<protocol::Settings>(&message)) {
        audio::setVolume(settings->volume);
        lights.setBrightness(settings->ledBrightness);
        M5.Display.setBrightness(settings->screenBrightness);
    } else if (auto* listen = std::get_if<protocol::Listen>(&message)) {
        audio::listen(listen->open);
    }
}

void followConnection() {
    const auto state = brain::state();
    const bool now = state == brain::State::Connected;
    if (now != connected) {
        connected = now;
        if (!connected) {
            audio::listen(false);
            audio::silence();
            face.set(kAsleep);
            lights.set({protocol::Pattern::Off, {}, 0});
            head.play({});
        }
    }
    face.setStatus(!configured                         ? "no config"
                   : state == brain::State::NoWifi      ? "no wi-fi"
                   : state == brain::State::NoBrain     ? "no brain"
                                                       : "");
}

void readTouch() {
    if (!connected) return;
    // Hold the screen to talk.
    const auto touch = M5.Touch.getDetail();
    if (touch.wasPressed()) audio::listen(true);
    if (touch.wasReleased()) audio::listen(false);

    if (M5StackChan.TouchSensor.wasPressed()) {
        const auto& zones = M5StackChan.TouchSensor.getIntensities();
        brain::send(protocol::touched(std::max_element(zones.begin(), zones.end()) - zones.begin()));
    }
}

// Every minute, and at once after connecting or when the power cable goes in or out.
void reportStatus(uint32_t now) {
    static uint32_t readAt = 0, sentAt = 0;
    static bool sent = false, wasOnBattery = false;
    if (!connected) {
        sent = false;
        return;
    }
    if (now - readAt < 1000) return;
    readAt = now;
    const int batteryMa = std::lround(M5StackChan.getBatteryCurrent() * 1000);
    const bool onBattery = batteryMa > 20;
    if (sent && onBattery == wasOnBattery && now - sentAt < 60000) return;
    sent = true;
    sentAt = now;
    wasOnBattery = onBattery;
    brain::send(protocol::status(std::lround(M5StackChan.getBatteryVoltage() * 1000), batteryMa, WiFi.RSSI(),
                                 std::lround(temperatureRead())));
}

void watchForLifting(uint32_t now) {
    static uint32_t readAt = 0;
    if (now - readAt < 20) return;
    readAt = now;
    float x, y, z;
    if (M5.Imu.getAccel(&x, &y, &z) && lift.update(x, y, z, head.moving(now), now)) brain::send(protocol::lifted());
}

}  // namespace

void setup() {
    M5StackChan.begin();
    M5.Display.setBrightness(80);
    canvas.setColorDepth(16);
    canvas.setPsram(true);
    canvas.createSprite(M5.Display.width(), M5.Display.height());
    audio::begin();
    if (auto config = loadConfig()) {
        configured = true;
        brain::begin(std::move(*config));
    } else {
        log_e("no usable /config.json; see README.md");
    }
}

void loop() {
    const uint32_t now = millis();
    M5StackChan.update();
    for (auto& message : brain::receive()) handle(message);
    followConnection();
    readTouch();
    audio::update();
    head.update(now);
    reportStatus(now);
    watchForLifting(now);
    lights.update(now);
    face.setMouthLevel(audio::mouthLevel());
    face.draw(canvas, now);
    canvas.pushSprite(0, 0);
    delay(5);
}
