#pragma once
#include "control/climate.h"
#include "relay/relay.h"

class Controller {
public:
    Controller(Climate& climate, Relay& relay) : climate_(climate), relay_(relay) {}
    void controlOnce();

private:
    Climate& climate_;
    Relay& relay_;
};
