#include "gaseq-backend-cantera/src/multispecies.rs.h"
#include "ct_compat.hpp"

#include "cantera/base/ctexceptions.h"
#include "cantera/base/global.h"
#include "cantera/base/logger.h"
#include "cantera/thermo/ThermoFactory.h"

#include <algorithm>
#include <numeric>
#include <utility>

namespace gaseq::multi {
namespace {

template<class Work>
auto guarded(Work work)
{
    try {
        return work();
    } catch (const Cantera::CanteraError&) {
        throw;
    } catch (const std::exception&) {
        throw;
    } catch (...) {
        throw std::runtime_error("unknown native exception; discard model");
    }
}

using Phase = std::shared_ptr<Cantera::ThermoPhase>;

Phase make_phase(const Cantera::AnyMap& definition, const Cantera::AnyMap& root)
{
    auto phase = Cantera::newThermo(definition, root);
    if (!phase || !phase->nSpecies()) {
        throw std::runtime_error("empty thermo phase");
    }
    return phase;
}

double volume(Cantera::MultiPhase& mix)
{
    double total = 0.0;
    for (std::size_t i = 0; i < mix.nPhases(); ++i) {
        total += mix.phaseMoles(i) / mix.phase(i).molarDensity();
    }
    return total;
}

PhasePoint read_phase(const Cantera::ThermoPhase& phase, double n)
{
    PhasePoint result;
    result.id = rust::String(phase.name());
    result.kmol = n;
    result.density = phase.density();
    result.mw = phase.meanMolecularWeight();
    result.volume = n / phase.molarDensity();
    result.h = phase.enthalpy_mass();
    result.u = phase.intEnergy_mass();
    result.s = phase.entropy_mass();
    result.cp = phase.cp_mass();
    result.cv = phase.cv_mass();
    std::vector<double> fractions(phase.nSpecies());
    compat::mole_fractions(phase, fractions.data(), fractions.size());
    for (std::size_t i = 0; i < fractions.size(); ++i) {
        result.names.emplace_back(phase.speciesName(i));
        result.x.push_back(fractions[i]);
        result.y.push_back(phase.massFraction(i));
    }
    return result;
}

}

WaveGas::WaveGas(Phase phase) : phase_(std::move(phase)) {}

std::unique_ptr<WaveGas> make_wave_gas(rust::Str yaml, rust::Str phase_name)
{
    return guarded([&] {
        const auto document = Cantera::AnyMap::fromYamlString(std::string(yaml));
        for (const auto& definition : document["phases"].asVector<Cantera::AnyMap>()) {
            if (definition["name"].asString() == std::string(phase_name)) {
                auto gas = make_phase(definition, document);
                if (gas->type() != "ideal-gas") {
                    throw std::invalid_argument("wave solver requires an ideal gas");
                }
                return std::make_unique<WaveGas>(std::move(gas));
            }
        }
        throw std::invalid_argument("unknown gas phase ID");
    });
}

rust::Vec<rust::String> WaveGas::names() const
{
    return guarded([&] {
        rust::Vec<rust::String> names;
        for (std::size_t i = 0; i < phase_->nSpecies(); ++i) {
            names.emplace_back(phase_->speciesName(i));
        }
        return names;
    });
}

GasPoint WaveGas::evaluate(rust::Slice<const double> seed, double value, double pressure,
                           unsigned char pair, bool frozen)
{
    return guarded([&] {
        auto& gas = *phase_;
        compat::set_mole_fractions(gas, seed.data(), seed.size());
        std::vector<double> elements(gas.nElements());
        for (std::size_t m = 0; m < elements.size(); ++m) {
            elements[m] = gas.elementalMassFraction(m);
        }
        // Reset temperature on every evaluation, including after a failed native call.
        gas.setState_TP(pair == 0 ? value : 300.0, pressure);
        const char* constraint = "TP";
        switch (pair) {
            case 0: break;
            case 1: gas.setState_HP(value, pressure, 1e-11); constraint = "HP"; break;
            case 2: gas.setState_SP(value, pressure, 1e-11); constraint = "SP"; break;
            default: throw std::invalid_argument("invalid wave state pair");
        }
        if (!frozen) {
            gas.equilibrate(constraint, "auto", 1e-11, 2000, 150);
        }
        for (std::size_t m = 0; m < elements.size(); ++m) {
            if (std::abs(gas.elementalMassFraction(m) - elements[m])
                > 1e-8 * std::max(elements[m], 1e-8)) {
                throw std::runtime_error("wave gas lost element inventory");
            }
        }
        GasPoint result;
        result.t = gas.temperature();
        result.p = gas.pressure();
        result.rho = gas.density();
        result.h = gas.enthalpy_mass();
        result.s = gas.entropy_mass();
        result.sound = gas.soundSpeed();
        result.in_range = result.t >= gas.minTemp() && result.t <= gas.maxTemp();
        std::vector<double> x(gas.nSpecies());
        compat::mole_fractions(gas, x.data(), x.size());
        for (const double fraction : x) {
            result.x.push_back(fraction);
        }
        return result;
    });
}

Model::Model(Cantera::AnyMap document) : document_(std::move(document)) {}

std::unique_ptr<Model> make_model(rust::Str yaml)
{
    return guarded([&] {
        return std::make_unique<Model>(Cantera::AnyMap::fromYamlString(std::string(yaml)));
    });
}

void qualification_stderr()
{
    class StderrLogger final : public Cantera::Logger {
    public:
        void write(const std::string& msg) override { std::cerr << msg; }
        void writeendl() override { std::cerr << std::endl; }
        void error(const std::string& msg) override { throw std::runtime_error(msg); }
    };
    guarded([] { Cantera::setLogger(std::make_unique<StderrLogger>()); });
}

void fatal_deprecations()
{
    guarded([] { Cantera::make_deprecation_warnings_fatal(); });
}

Point Model::run(rust::Slice<const double> amounts, const Trial& trial) const
{
    return guarded([&] {
        const auto& definitions = document_["phases"].asVector<Cantera::AnyMap>();
        std::vector<Phase> phases;
        std::vector<double> phase_moles;
        Cantera::MultiPhase mix;
        std::size_t offset = 0;
        double mass = 0.0;
        double condensed_volume = 0.0;
        double gas_volume = 0.0;
        double gas_moles = 0.0;
        for (const auto& definition : definitions) {
            auto phase = make_phase(definition, document_);
            const auto count = phase->nSpecies();
            if (count > amounts.size() - offset) {
                throw std::invalid_argument("short phase amount buffer");
            }
            const auto* values = amounts.data() + offset;
            const double n = std::accumulate(values, values + count, 0.0);
            const bool gas = phase->type() == "ideal-gas";
            if (std::any_of(values, values + count, [](double value) {
                return !std::isfinite(value) || value < 0.0;
            }) || !std::isfinite(n) || (gas && n <= 0.0) || (!gas && count != 1)) {
                throw std::invalid_argument("invalid phase composition");
            }
            if (n > 0.0) {
                compat::set_mole_fractions(*phase, values, count);
            }
            phase->setState_TP(trial.temperature, trial.pressure);
            if (gas) {
                gas_volume += n / phase->molarDensity();
                gas_moles += n;
            } else {
                condensed_volume += n / phase->molarDensity();
            }
            mass += n * phase->meanMolecularWeight();
            phases.push_back(std::move(phase));
            phase_moles.push_back(n);
            offset += count;
        }
        if (offset != amounts.size() || !std::isfinite(mass) || mass <= 0.0) {
            throw std::invalid_argument("invalid phase amount buffer or mass");
        }
        double pressure = trial.pressure;
        if (trial.tv) {
            const double available = trial.specific_volume * mass - condensed_volume;
            if (available <= 0.0 || gas_moles <= 0.0) {
                Point rejected;
                rejected.rejection = "TV target leaves no positive gas volume";
                return rejected;
            }
            pressure *= gas_volume / available;
        }
        for (std::size_t i = 0; i < phases.size(); ++i) {
            phases[i]->setState_TP(trial.temperature, pressure);
            compat::attach_phase(mix, phases[i], phase_moles[i],
                                 phases[i]->type() != "ideal-gas");
        }
        mix.init();
        mix.setTemperature(trial.temperature);
        mix.setPressure(pressure);
        const double before = volume(mix);
        Point result;
        if (trial.tv && (!std::isfinite(before) ||
                         std::abs(before / mass / trial.specific_volume - 1.0) > 1e-9)) {
            result.rejection = "TV preset does not reproduce target volume";
            return result;
        }
        try {
            if (trial.equilibrium) {
                const char* pair = trial.tv ? "TV" : "TP";
                switch (trial.pair) {
                    case 0: break;
                    case 1: pair = "HP"; break;
                    case 2: pair = "UV"; break;
                    case 3: pair = "SP"; break;
                    case 4: pair = "SV"; break;
                    default: throw std::invalid_argument("invalid state pair");
                }
                mix.equilibrate(pair, "vcs", trial.rtol, trial.steps,
                                trial.iterations, trial.estimate, 0);
            }
        } catch (const Cantera::CanteraError& error) {
            result.rejection = rust::String(error.what());
            return result;
        }
        result.t = mix.temperature();
        result.p = mix.pressure();
        result.initial_volume = before;
        result.volume = volume(mix);
        for (std::size_t i = 0; i < mix.nPhases(); ++i) {
            result.phases.push_back(read_phase(mix.phase(i), mix.phaseMoles(i)));
        }
        for (std::size_t i = 0; i < mix.nElements(); ++i) {
            result.elements.emplace_back(mix.elementName(i));
            result.element_kmol.push_back(mix.elementMoles(i));
        }
        return result;
    });
}

RawResult raw_diagnostic(rust::Str gri, rust::Str graphite, unsigned char fixture,
                         bool tv, int estimate, bool gibbs)
{
    return guarded([&] {
        if (fixture > 2 || estimate < -1 || estimate > 1 || (gibbs && !tv)) {
            throw std::invalid_argument("invalid raw diagnostic");
        }
        auto root = Cantera::AnyMap::fromYamlString(std::string(gri));
        auto gas = make_phase(root["phases"].asVector<Cantera::AnyMap>().at(0), root);
        std::vector<double> x(gas->nSpecies(), 0.0);
        if (fixture == 1) {
            x[compat::species_index(*gas, "CH4")] = 1.0;
            x[compat::species_index(*gas, "O2")] = 2.0;
            x[compat::species_index(*gas, "N2")] = 7.52;
        } else {
            x[compat::species_index(*gas, "H2")] = 2.0;
            x[compat::species_index(*gas, "O2")] = 1.0;
            x[compat::species_index(*gas, "AR")] = 7.0;
        }
        const double t = fixture == 0 ? 1200.0 : (fixture == 1 ? 2200.0 : 3000.0);
        constexpr double p = 101325.0;
        compat::set_mole_fractions(*gas, x.data(), x.size());
        gas->setState_TP(t, p);
        Phase solid;
        Cantera::MultiPhase mix;
        compat::attach_phase(mix, gas, 1.0);
        if (fixture == 0) {
            auto solid_root = Cantera::AnyMap::fromYamlString(std::string(graphite));
            solid = make_phase(solid_root["phases"].asVector<Cantera::AnyMap>().at(0),
                               solid_root);
            solid->setState_TP(t, p);
            compat::attach_phase(mix, solid, 0.0, true);
        }
        mix.init();
        mix.setTemperature(t);
        mix.setPressure(p);
        const double initial = volume(mix);
        mix.equilibrate(tv ? "TV" : "TP", gibbs ? "gibbs" : "vcs", 1e-9, 50000,
                        fixture == 0 ? 100 : 1, estimate, 0);
        const double final_volume = volume(mix);
        return RawResult{initial, final_volume, mix.pressure(),
                         fixture == 0 ? mix.phaseMoles(1) : 0.0};
    });
}

}