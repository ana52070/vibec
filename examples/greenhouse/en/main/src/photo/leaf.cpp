#include "photo/leaf.h"

#include <chrono>
#include <thread>

Photo Camera::shoot() {
    Photo p{64, 48, {}};
    p.green.assign(p.width * p.height, static_cast<unsigned char>(120 + ++count_ % 80));
    return p;
}

double leafScore(const Photo& photo) {
    std::this_thread::sleep_for(std::chrono::seconds(3));
    if (photo.green.empty()) return 0;
    double sum = 0;
    for (const auto g : photo.green) sum += g;
    return sum / photo.green.size() / 255.0;
}
