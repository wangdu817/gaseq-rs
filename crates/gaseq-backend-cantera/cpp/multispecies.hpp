#pragma once

#include "cantera/base/AnyMap.h"
#include "rust/cxx.h"

#include <memory>

namespace gaseq::multi {

struct Point;
struct Trial;
struct RawResult;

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
RawResult raw_diagnostic(rust::Str gri, rust::Str graphite, unsigned char fixture,
                         bool tv, int estimate, bool gibbs);

}