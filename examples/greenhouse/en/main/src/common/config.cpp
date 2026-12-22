#include "common/config.h"

#include <fstream>

namespace {
std::string trim(const std::string& s) {
    const auto from = s.find_first_not_of(" \t\r");
    if (from == std::string::npos) return "";
    return s.substr(from, s.find_last_not_of(" \t\r") - from + 1);
}
}  // namespace

Config Config::fromFile(const std::string& path) {
    Config c;
    std::ifstream in(path);
    std::string line, group;
    while (std::getline(in, line)) {
        const auto colon = line.find(':');
        if (colon == std::string::npos || trim(line)[0] == '#') continue;
        const bool nested = line[0] == ' ';
        const std::string key = trim(line.substr(0, colon));
        const std::string value = trim(line.substr(colon + 1));
        if (!nested) group = key;
        if (key == "probes") c.probes = std::stoi(value);
        if (key == "zones") c.zones = std::stoi(value);
        if (key == "temperature") c.temperature = std::stod(value);
        if (key == "humidity") c.humidity = std::stod(value);
        if (key == "enabled" && group == "photo") c.photo = value == "true";
        if (key == "enabled" && group == "upload") c.upload = value == "true";
    }
    return c;
}
