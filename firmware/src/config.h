// Wi-Fi and brain address, from data/config.json. It is flashed separately: pio run -t uploadfs
#pragma once
#include <optional>
#include <string>

struct Config {
    std::string wifiName, wifiPassword, brainHost, token;
    uint16_t brainPort;
};

std::optional<Config> loadConfig();
