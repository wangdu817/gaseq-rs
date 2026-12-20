#pragma once

#include "rust/cxx.h"

#include <cstdint>
#include <memory>

namespace Cantera { class ThermoPhase; }
namespace gaseq {

struct NativeState;

class Session final {
public:
    Session();
    ~Session() noexcept;
    Session(const Session&) = delete;
    Session& operator=(const Session&) = delete;

    NativeState evaluate(rust::Slice<const double> amounts, double temperature, double pressure);
    NativeState solve(rust::Slice<const double> amounts, double seed_temp, double pressure,
                      double target, std::uint8_t pair, double rtol,
                      std::int32_t steps, std::int32_t iterations);
    void check_phase(rust::Str name) const;

private:
    std::shared_ptr<Cantera::ThermoPhase> feed_;
    std::shared_ptr<Cantera::ThermoPhase> product_;
};

rust::String version();
rust::String git_commit();
std::unique_ptr<Session> new_session();

}
