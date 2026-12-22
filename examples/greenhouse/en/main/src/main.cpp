#include <chrono>
#include <string>
#include <thread>

#include "control/climate.h"
#include "control/controller.h"
#include "relay/relay.h"

int main(int argc, char** argv) {
    const std::string config_path = argc > 1 ? argv[1] : "config/greenhouse.yaml";

    Relay relay;
    relay.connect();

    Climate climate(config_path);
    climate.start();

    Controller controller(climate, relay);
    while (true) {
        controller.controlOnce();
        std::this_thread::sleep_for(std::chrono::seconds(1));
    }
}
