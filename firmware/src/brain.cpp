#include "brain.h"

#include <WebSocketsClient.h>
#include <WiFi.h>

#include <atomic>
#include <cstring>
#include <mutex>
#include <utility>

#include "audio.h"
#include "version.h"

namespace {

struct Outgoing {
    bool text;
    size_t length;
    uint8_t* data;
};

Config config;
WebSocketsClient socket;
QueueHandle_t outgoing;
std::atomic<brain::State> current{brain::State::NoWifi};

std::mutex mutex;  // guards `incoming`
std::vector<protocol::Message> incoming;

void enqueue(bool text, const void* data, size_t length) {
    if (current != brain::State::Connected) return;
    Outgoing item{text, length, static_cast<uint8_t*>(malloc(length))};
    if (!item.data) return;
    memcpy(item.data, data, length);
    if (xQueueSend(outgoing, &item, 0) != pdTRUE) free(item.data);
}

void clearOutgoing() {
    Outgoing item;
    while (xQueueReceive(outgoing, &item, 0) == pdTRUE) free(item.data);
}

void received(const char* json, size_t length) {
    auto message = protocol::parse(json, length);
    if (!message) {
        log_w("ignored: %.*s", static_cast<int>(length), json);
    } else if (auto* start = std::get_if<protocol::SpeechStart>(&*message)) {
        audio::speechStart(*start);
    } else if (auto* end = std::get_if<protocol::SpeechEnd>(&*message)) {
        audio::speechEnd(*end);
    } else {
        std::lock_guard lock(mutex);
        incoming.push_back(std::move(*message));
    }
}

void onEvent(WStype_t type, uint8_t* payload, size_t length) {
    switch (type) {
        case WStype_CONNECTED: {
            log_i("connected to the brain");
            const std::string hello = protocol::hello(kFirmwareVersion, WiFi.RSSI());
            socket.sendTXT(hello.c_str(), hello.size());
            current = brain::State::Connected;
            break;
        }
        case WStype_DISCONNECTED:
            if (current == brain::State::Connected) log_w("lost the brain");
            current = brain::State::NoBrain;
            clearOutgoing();
            break;
        case WStype_TEXT:
            received(reinterpret_cast<const char*>(payload), length);
            break;
        case WStype_BIN:
            audio::speechData(payload, length);
            break;
        default:
            break;
    }
}

void run(void*) {
    WiFi.persistent(false);
    WiFi.mode(WIFI_STA);
    WiFi.setSleep(false);  // sleeping adds audible gaps
    WiFi.setAutoReconnect(true);
    WiFi.setScanMethod(WIFI_ALL_CHANNEL_SCAN);  // the strongest access point, not the first one found
    WiFi.begin(config.wifiName.c_str(), config.wifiPassword.c_str());

    static const std::string header = "Authorization: Bearer " + config.token;
    socket.setExtraHeaders(header.c_str());
    socket.setReconnectInterval(3000);
    socket.enableHeartbeat(15000, 5000, 2);
    socket.onEvent(onEvent);
    bool begun = false;

    for (;;) {
        if (WiFi.status() != WL_CONNECTED) {
            if (current == brain::State::Connected) socket.disconnect();
            current = brain::State::NoWifi;
            vTaskDelay(pdMS_TO_TICKS(200));
            continue;
        }
        if (current == brain::State::NoWifi) {
            log_i("Wi-Fi connected, address %s, signal %d dBm", WiFi.localIP().toString().c_str(), WiFi.RSSI());
            current = brain::State::NoBrain;
        }
        if (!begun) {
            socket.begin(config.brainHost.c_str(), config.brainPort, "/robot", "");
            begun = true;
        }
        socket.loop();
        Outgoing item;
        while (xQueueReceive(outgoing, &item, 0) == pdTRUE) {
            if (item.text) {
                socket.sendTXT(item.data, item.length);
            } else {
                socket.sendBIN(item.data, item.length);
            }
            free(item.data);
        }
        vTaskDelay(pdMS_TO_TICKS(2));
    }
}

}  // namespace

namespace brain {

void begin(Config wanted) {
    config = std::move(wanted);
    outgoing = xQueueCreate(64, sizeof(Outgoing));
    xTaskCreatePinnedToCore(run, "brain", 8192, nullptr, 4, nullptr, 0);
}

State state() { return current; }

void send(std::string json) { enqueue(true, json.data(), json.size()); }

void sendAudio(const int16_t* samples, size_t count) { enqueue(false, samples, count * sizeof(int16_t)); }

std::vector<protocol::Message> receive() {
    std::lock_guard lock(mutex);
    return std::exchange(incoming, {});
}

}  // namespace brain
