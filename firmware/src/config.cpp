#include "config.h"

#include <ArduinoJson.h>
#include <LittleFS.h>

std::optional<Config> loadConfig() {
    if (!LittleFS.begin()) return std::nullopt;
    File file = LittleFS.open("/config.json");
    JsonDocument doc;
    if (!file || deserializeJson(doc, file)) return std::nullopt;
    Config config{doc["wifi_name"] | "", doc["wifi_password"] | "", doc["brain_host"] | "", doc["token"] | "",
                  doc["brain_port"] | uint16_t{8787}};
    if (config.wifiName.empty() || config.brainHost.empty()) return std::nullopt;
    return config;
}
