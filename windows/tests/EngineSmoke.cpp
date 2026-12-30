#include "../../crates/easysmartinput-ffi/include/easysmartinput.h"
#include <iostream>
#include <memory>
#include <string>

// The driver uses UTF-8 over pipes so Windows console code pages cannot alter paths.
int main() {
    std::string resources, profile, request;
    if (!std::getline(std::cin, resources) || !std::getline(std::cin, profile)) return 2;
    EsiBuffer error{};
    std::unique_ptr<EsiEngine, decltype(&esi_engine_destroy)> engine(
        esi_engine_create(resources.c_str(), profile.c_str(), &error), esi_engine_destroy);
    if (!engine) {
        if (!error.data) return 3;
        std::cout.write(reinterpret_cast<const char*>(error.data), static_cast<std::streamsize>(error.len));
        esi_buffer_free(error);
        return 1;
    }
    while (std::getline(std::cin, request)) {
        auto response = esi_engine_handle_event(engine.get(),
            reinterpret_cast<const unsigned char*>(request.data()), request.size());
        if (!response.data) return 4;
        std::cout.write(reinterpret_cast<const char*>(response.data),
                        static_cast<std::streamsize>(response.len)) << '\n' << std::flush;
        esi_buffer_free(response);
    }
}
