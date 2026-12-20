#include "gaseq-backend-cantera/src/lib.rs.h"
#include "ct_compat.hpp"
#include "cantera/base/AnyMap.h"
#include "cantera/base/ctexceptions.h"
#include "cantera/base/global.h"
#include "cantera/thermo/ThermoFactory.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <mutex>
#include <numeric>
#include <stdexcept>
#include <vector>

namespace gaseq {
namespace {

constexpr const char* phase_name = "smoke-gas";
constexpr std::array species_names{"H2", "O2", "H2O", "AR"};
constexpr std::array element_names{"H", "O", "Ar"};
constexpr const char* fixture = R"yaml(
phases:
- name: smoke-gas
  thermo: ideal-gas
  elements: [H, O, Ar]
  species: [H2, O2, H2O, AR]
species:
- name: H2
  composition: {H: 2}
  thermo: {model: constant-cp, h0: 0.0 J/mol, s0: 130.68 J/mol/K, cp0: 29.0 J/mol/K,
           T-min: 200 K, T-max: 6000 K}
- name: O2
  composition: {O: 2}
  thermo: {model: constant-cp, h0: 0.0 J/mol, s0: 205.15 J/mol/K, cp0: 30.0 J/mol/K,
           T-min: 200 K, T-max: 6000 K}
- name: H2O
  composition: {H: 2, O: 1}
  thermo: {model: constant-cp, h0: -241826 J/mol, s0: 188.83 J/mol/K, cp0: 38.0 J/mol/K,
           T-min: 200 K, T-max: 6000 K}
- name: AR
  composition: {Ar: 1}
  thermo: {model: constant-cp, h0: 0.0 J/mol, s0: 154.85 J/mol/K, cp0: 20.786 J/mol/K,
           T-min: 200 K, T-max: 6000 K}
)yaml";

template<class F>
decltype(auto) guarded(F function)
{
    try {
        return function();
    } catch (const Cantera::CanteraError&) {
        throw;
    } catch (const std::exception&) {
        throw;
    } catch (...) {
        throw std::runtime_error("unknown native exception; discard session");
    }
}

std::shared_ptr<Cantera::ThermoPhase> make_phase(const Cantera::AnyMap& root)
{
    auto phase = Cantera::newThermo(root["phases"].asVector<Cantera::AnyMap>().at(0), root);
    if (!phase || phase->nSpecies() != species_names.size() ||
        phase->nElements() != element_names.size() || phase->name() != phase_name) {
        throw std::runtime_error("unexpected in-memory thermo phase shape");
    }
    return phase;
}

double set_feed(Cantera::ThermoPhase& phase, rust::Slice<const double> amounts,
                double temperature, double pressure)
{
    if (amounts.size() != species_names.size() || !std::isfinite(temperature) ||
        temperature < 200.0 || temperature > 6000.0 || !std::isfinite(pressure) || pressure <= 0.0) {
        throw std::invalid_argument("invalid feed shape or state");
    }
    std::array<double, species_names.size()> ordered{};
    for (std::size_t i = 0; i < ordered.size(); ++i) {
        if (!std::isfinite(amounts[i]) || amounts[i] < 0.0) {
            throw std::invalid_argument("invalid species amount");
        }
        ordered[compat::species_index(phase, species_names[i])] = amounts[i];
    }
    const auto kmol = std::accumulate(ordered.begin(), ordered.end(), 0.0);
    if (!(kmol > 0.0) || !std::isfinite(kmol)) {
        throw std::invalid_argument("invalid total kmol");
    }
    compat::set_mole_fractions(phase, ordered.data(), ordered.size());
    phase.setState_TP(temperature, pressure);
    return kmol;
}

NativeState snapshot(const std::shared_ptr<Cantera::ThermoPhase>& phase, double kmol)
{
    const double temperature = phase->temperature();
    const double pressure = phase->pressure();
    Cantera::MultiPhase mixture;
    compat::attach_phase(mixture, phase, kmol);
    mixture.init();
    mixture.setTemperature(temperature);
    mixture.setPressure(pressure);
    const auto index = compat::phase_index(mixture, phase_name);
    const auto actual_kmol = mixture.phaseMoles(index);
    if (actual_kmol != kmol || !(phase->molarDensity() > 0.0)) {
        throw std::runtime_error("phase amount or molar density mismatch");
    }
    const auto volume = actual_kmol / phase->molarDensity();
    if (!std::isfinite(volume) || volume <= 0.0 ||
        std::abs(mixture.volume() - volume) > 1e-10 * volume) {
        throw std::runtime_error("single-phase volume mismatch");
    }
    NativeState state{};
    state.temperature = temperature;
    state.pressure = pressure;
    state.kmol = actual_kmol;
    state.volume = volume;
    state.density = phase->density();
    state.molecular_weight = phase->meanMolecularWeight();
    state.enthalpy = phase->enthalpy_mass();
    state.internal_energy = phase->intEnergy_mass();
    state.entropy = phase->entropy_mass();
    std::vector<double> x(phase->nSpecies());
    compat::mole_fractions(*phase, x.data(), x.size());
    for (const auto name : species_names) {
        const auto k = compat::species_index(*phase, name);
        state.mole_fractions.push_back(x.at(k));
        state.mass_fractions.push_back(phase->massFraction(k));
    }
    for (const auto name : element_names) {
        const auto local = compat::element_index(*phase, name);
        const auto global = mixture.elementIndex(name, false);
        if (global == Cantera::npos || global >= mixture.nElements() ||
            mixture.elementName(global) != phase->elementName(local)) {
            throw std::runtime_error("inconsistent element index");
        }
        state.element_kmol.push_back(mixture.elementMoles(global));
    }
    return state;
}

}

Session::Session()
{
    static std::once_flag setup;
    std::call_once(setup, [] { Cantera::make_deprecation_warnings_fatal(); });
    const auto yaml = Cantera::AnyMap::fromYamlString(fixture);
    feed_ = make_phase(yaml);
    product_ = make_phase(yaml);
}

Session::~Session() noexcept = default;

NativeState Session::evaluate(rust::Slice<const double> amounts, double temperature, double pressure)
{
    return guarded([&] {
        const auto kmol = set_feed(*feed_, amounts, temperature, pressure);
        return snapshot(feed_, kmol);
    });
}

NativeState Session::solve(rust::Slice<const double> amounts, double seed_temp, double pressure,
                           double target, std::uint8_t pair, double rtol,
                           std::int32_t steps, std::int32_t iterations)
{
    return guarded([&] {
        const auto kmol = set_feed(*product_, amounts, seed_temp, pressure);
        const auto initial_mass = kmol * product_->meanMolecularWeight();
        if (!std::isfinite(target) || (pair == 0 && (target < 200.0 || target > 6000.0))) {
            throw std::invalid_argument("invalid target value");
        }
        const char* mode;
        if (pair == 0) {
            product_->setState_TP(target, pressure);
            mode = "TP";
        } else if (pair == 1) {
            product_->setState_HP(target, pressure);
            mode = "HP";
        } else {
            throw std::invalid_argument("invalid state pair");
        }
        product_->equilibrate(mode, "element_potential", rtol, steps, iterations, 0, 0);
        if (product_->temperature() < 200.0 || product_->temperature() > 6000.0) {
            throw std::runtime_error("equilibrium exceeds fixture temperature bounds");
        }
        return snapshot(product_, initial_mass / product_->meanMolecularWeight());
    });
}

void Session::check_phase(rust::Str name) const
{
    guarded([&] {
        Cantera::MultiPhase mixture;
        compat::attach_phase(mixture, feed_, 1.0);
        mixture.init();
        compat::phase_index(mixture, std::string(name.data(), name.size()));
    });
}

rust::String version()
{
    return guarded([] { return rust::String(Cantera::version()); });
}

rust::String git_commit()
{
    return guarded([] { return rust::String(Cantera::gitCommit()); });
}

std::unique_ptr<Session> new_session()
{
    return guarded([] { return std::make_unique<Session>(); });
}

}
