#pragma once

#include "cantera/base/ct_defs.h"
#include "cantera/equil/MultiPhase.h"
#include "cantera/thermo/ThermoPhase.h"

#include <cmath>
#include <cstddef>
#include <limits>
#include <memory>
#include <stdexcept>
#include <string>

#if defined(GASEQ_CT32) == defined(GASEQ_CT40_PROBE)
#error Select exactly one Gaseq Cantera API
#endif
#if defined(GASEQ_CT40_PROBE)
#include <span>
#endif

namespace gaseq::compat {

template<class T>
class Buffer {
public:
    Buffer(T* data, std::size_t size, std::size_t expected) : data_(data), size_(size)
    {
        if (size != expected || !size || !data ||
            size > std::numeric_limits<std::size_t>::max() / sizeof(T)) {
            throw std::invalid_argument("invalid contiguous buffer");
        }
    }

    T* data() const { return data_; }
#if defined(GASEQ_CT40_PROBE)
    std::span<T> span() const { return {data_, size_}; }
#endif

private:
    T* data_;
    std::size_t size_;
};

inline void set_mole_fractions(Cantera::ThermoPhase& phase, const double* data, std::size_t size)
{
    const Buffer<const double> x(data, size, phase.nSpecies());
#if defined(GASEQ_CT40_PROBE)
    phase.setMoleFractions(x.span());
#else
    phase.setMoleFractions(x.data());
#endif
}

inline void mole_fractions(const Cantera::ThermoPhase& phase, double* data, std::size_t size)
{
    const Buffer<double> x(data, size, phase.nSpecies());
#if defined(GASEQ_CT40_PROBE)
    phase.getMoleFractions(x.span());
#else
    phase.getMoleFractions(x.data());
#endif
}

inline void attach_phase(Cantera::MultiPhase& mixture,
                         const std::shared_ptr<Cantera::ThermoPhase>& phase, double kmol,
                         bool allow_empty_condensed = false)
{
    if (!phase || !std::isfinite(kmol) || (kmol < 0.0 || (kmol == 0.0 && !allow_empty_condensed))) {
        throw std::invalid_argument("expected an owned phase and valid initial kmol");
    }
    mixture.addPhase(phase, kmol);
}

inline std::size_t element_index(const Cantera::ThermoPhase& phase, const std::string& name)
{
    const auto index = phase.elementIndex(name, false);
    if (index == Cantera::npos || index >= phase.nElements() || phase.elementName(index) != name) {
        throw std::invalid_argument("unknown exact element name");
    }
    return index;
}

inline std::size_t species_index(const Cantera::ThermoPhase& phase, const std::string& name)
{
    const auto index = phase.speciesIndex(name, false);
    if (index == Cantera::npos || index >= phase.nSpecies() || phase.speciesName(index) != name) {
        throw std::invalid_argument("unknown exact species name");
    }
    return index;
}

inline std::size_t phase_index(Cantera::MultiPhase& mixture, const std::string& name)
{
    const auto index = mixture.phaseIndex(name, true);
    if (index == Cantera::npos || index >= mixture.nPhases() || mixture.phase(index).name() != name) {
        throw std::invalid_argument("unknown exact phase name");
    }
    return index;
}

}
