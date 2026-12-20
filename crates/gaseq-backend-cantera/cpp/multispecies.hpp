#pragma once

#include "cantera/base/AnyMap.h"
#include "cantera/thermo/ThermoPhase.h"
#include "rust/cxx.h"

#include <memory>

namespace gaseq::multi {

struct Point;
struct Trial;
struct RawResult;
struct GasPoint;

class WaveGas final {
public:
    explicit WaveGas(std::shared_ptr<Cantera::ThermoPhase> phase);
    rust::Vec<rust::String> names() const;
    GasPoint evaluate(rust::Slice<const double> seed, double value, double pressure,
                      unsigned char pair, bool frozen);

private:
    std::shared_ptr<Cantera::ThermoPhase> phase_;
};

std::unique_ptr<WaveGas> make_wave_gas(rust::Str yaml, rust::Str phase_name);

class Model final {
public:
    explicit Model(Cantera::AnyMap document);
    Model(const Model&) = delete;
    Model& operator=(const Model&) = delete;

    Point run(rust::Slice<const double> amounts, const Trial& trial) const;

private:
    Cantera::AnyMap document_;
};

std::unique_ptr<Model> make_model(rust::Str yaml);
void fatal_deprecations();
void qualification_stderr();
RawResult raw_diagnostic(rust::Str gri, rust::Str graphite, unsigned char fixture,
                         bool tv, int estimate, bool gibbs);

}