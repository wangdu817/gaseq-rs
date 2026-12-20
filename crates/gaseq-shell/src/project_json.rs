use gaseq_app::project::{ProjectCodec, SCHEMA};
use gaseq_domain::*;
use serde_json::{Value as J, json};

pub struct JsonProject;

fn invalid(field: &str) -> Error {
    Error::new(
        ErrorKind::InvalidInput,
        format!("invalid project field {field}"),
    )
}

fn text<'a>(value: &'a J, field: &str) -> Result<&'a str, Error> {
    value[field].as_str().ok_or_else(|| invalid(field))
}

fn number(value: &J, field: &str) -> Result<f64, Error> {
    value[field]
        .as_f64()
        .filter(|x| x.is_finite())
        .ok_or_else(|| invalid(field))
}

fn integer<T: std::str::FromStr>(value: &J, field: &str) -> Result<T, Error> {
    text(value, field)?.parse().map_err(|_| invalid(field))
}

fn array<'a>(value: &'a J, field: &str) -> Result<&'a [J], Error> {
    value[field]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| invalid(field))
}

fn enum_field<T: Copy>(v: &J, field: &str, variants: &[(&str, T)]) -> Result<T, Error> {
    let input = text(v, field)?;
    variants
        .iter()
        .find(|(name, _)| *name == input)
        .map(|(_, item)| *item)
        .ok_or_else(|| invalid(field))
}

fn amounts(v: &J) -> Result<SpeciesAmounts, Error> {
    v.as_object()
        .ok_or_else(|| invalid("amounts"))?
        .iter()
        .map(|(id, n)| {
            let n = n
                .as_f64()
                .filter(|n| *n >= 0.0 && n.is_finite())
                .ok_or_else(|| invalid("amounts"))?;
            Ok((id.clone(), Amount::new(n)?))
        })
        .collect()
}

fn amounts_json(values: &SpeciesAmounts) -> J {
    J::Object(
        values
            .iter()
            .map(|(id, n)| (id.clone(), json!(n.si())))
            .collect(),
    )
}

impl ProjectCodec for JsonProject {
    type Document = J;

    fn decode(&self, utf8: &str) -> Result<J, Error> {
        let document: J = serde_json::from_str(utf8)
            .map_err(|e| Error::new(ErrorKind::InvalidInput, e.to_string()))?;
        if text(&document, "schema_version")? == SCHEMA {
            validate(&document)?;
        }
        Ok(document)
    }

    fn encode(&self, document: &J) -> Result<Vec<u8>, Error> {
        validate(document)?;
        serde_json::to_vec_pretty(document)
            .map_err(|e| Error::new(ErrorKind::InvalidInput, e.to_string()))
    }

    fn schema<'a>(&self, document: &'a J) -> &'a str {
        document["schema_version"].as_str().unwrap_or("")
    }

    fn catalog_hash<'a>(&self, document: &'a J) -> Option<&'a str> {
        document["catalog_hash"].as_str()
    }
}

fn validate(document: &J) -> Result<(), Error> {
    problem(document)?;
    let units = document["display_units"]
        .as_object()
        .ok_or_else(|| invalid("display_units"))?;
    if units
        .values()
        .any(|unit| unit.as_str().is_none_or(str::is_empty))
    {
        return Err(invalid("display_units"));
    }
    let snapshot = &document["result_snapshot"];
    if !snapshot.is_null() {
        if text(snapshot, "catalog_hash")? != text(document, "catalog_hash")? {
            return Err(Error::new(
                ErrorKind::DataMismatch,
                "result snapshot catalog differs",
            ));
        }
        integer::<u64>(snapshot, "revision")?;
        text(snapshot, "input_hash")?;
        if number(snapshot, "temperature")? <= 0.0 || number(snapshot, "pressure")? <= 0.0 {
            return Err(invalid("snapshot T/P"));
        }
        parse_phases(snapshot)?;
    }
    Ok(())
}

fn parse_phases(document: &J) -> Result<Vec<FeedPhase>, Error> {
    array(document, "phases")?
        .iter()
        .map(|phase| {
            Ok(FeedPhase {
                phase_id: text(phase, "phase_id")?.into(),
                amounts: amounts(&phase["amounts"])?,
            })
        })
        .collect()
}

pub fn problem(document: &J) -> Result<ProblemSpec, Error> {
    if text(document, "schema_version")? != SCHEMA {
        return Err(Error::new(
            ErrorKind::Unsupported,
            "only 1.0 projects can be interpreted",
        ));
    }
    integer::<u64>(document, "revision")?;
    let f = &document["feed"];
    let p = &document["products"];
    let t = &document["target"];
    let temperature = Temperature::new(number(f, "temperature")?)?;
    let pressure = Pressure::new(number(f, "pressure")?)?;
    if temperature.si() <= 0.0 || pressure.si() <= 0.0 {
        return Err(invalid("feed T/P"));
    }
    let phases = parse_phases(f)?;
    let streams = array(f, "streams")?
        .iter()
        .map(|stream| {
            Ok(FeedStream {
                stream_id: text(stream, "stream_id")?.into(),
                role: enum_field(
                    stream,
                    "role",
                    &[
                        ("Fuel", StreamRole::Fuel),
                        ("Oxidizer", StreamRole::Oxidizer),
                        ("Diluent", StreamRole::Diluent),
                        ("Other", StreamRole::Other),
                    ],
                )?,
                amounts: amounts(&stream["amounts"])?,
                source: text(stream, "source")?.into(),
                confirmed: stream["confirmed"]
                    .as_bool()
                    .ok_or_else(|| invalid("confirmed"))?,
            })
        })
        .collect::<Result<_, Error>>()?;
    let ids = |value: &J, field| -> Result<Vec<String>, Error> {
        array(value, field)?
            .iter()
            .map(|s| s.as_str().map(str::to_owned).ok_or_else(|| invalid(field)))
            .collect()
    };
    let selection = match text(&p["selection"], "kind")? {
        "All" => Selection::All,
        "Only" => {
            let selected = ids(&p["selection"], "ids")?;
            if selected.is_empty()
                || selected
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    != selected.len()
            {
                return Err(invalid("selection.ids"));
            }
            Selection::Only(selected)
        }
        _ => return Err(invalid("selection.kind")),
    };
    let target = match text(t, "kind")? {
        "TP" => Target::Tp(
            Temperature::new(number(t, "temperature")?)?,
            Pressure::new(number(t, "pressure")?)?,
        ),
        "HP" => Target::Hp(
            SpecificEnergy::new(number(t, "enthalpy")?)?,
            Pressure::new(number(t, "pressure")?)?,
        ),
        "UV" => Target::Uv(
            SpecificEnergy::new(number(t, "internal_energy")?)?,
            SpecificVolume::new(number(t, "specific_volume")?)?,
        ),
        "SP" => Target::Sp(
            SpecificEntropy::new(number(t, "entropy")?)?,
            Pressure::new(number(t, "pressure")?)?,
        ),
        "SV" => Target::Sv(
            SpecificEntropy::new(number(t, "entropy")?)?,
            SpecificVolume::new(number(t, "specific_volume")?)?,
        ),
        _ => return Err(invalid("target.kind")),
    };
    let chemistry = &document["chemistry"];
    let origin = &document["origin_of_targets"];
    let policy = &document["solver_policy"];
    let tolerances = &document["tolerances"];
    let budget = &document["budget"];
    Ok(ProblemSpec {
        schema_version: SCHEMA.into(),
        id: text(document, "id")?.into(),
        page: text(document, "page")?.into(),
        revision: text(document, "revision")?.into(),
        catalog_hash: text(document, "catalog_hash")?.into(),
        feed: FeedState {
            temperature,
            pressure,
            phases,
            streams,
            initial_velocity: if f["initial_velocity"].is_null() {
                None
            } else {
                Some(Velocity::new(number(f, "initial_velocity")?)?)
            },
        },
        products: ProductSet {
            gas_phase: text(p, "gas_phase")?.into(),
            selection,
            condensed_candidates: ids(p, "condensed_candidates")?,
            eos: enum_field(
                p,
                "eos",
                &[("IdealGas", Eos::IdealGas), ("Catalog", Eos::Catalog)],
            )?,
            transport_policy: enum_field(
                p,
                "transport_policy",
                &[
                    ("Disabled", TransportPolicy::Disabled),
                    ("Explicit", TransportPolicy::Explicit),
                ],
            )?,
        },
        target,
        chemistry: match text(chemistry, "kind")? {
            "Equilibrium" => Chemistry::Equilibrium,
            "Frozen" => Chemistry::Frozen(text(chemistry, "snapshot_id")?.into()),
            _ => return Err(invalid("chemistry.kind")),
        },
        origin_of_targets: match text(origin, "kind")? {
            "Feed" => TargetOrigin::Feed,
            "Explicit" => TargetOrigin::Explicit,
            "Reference" => TargetOrigin::Reference(text(origin, "id")?.into()),
            _ => return Err(invalid("origin_of_targets.kind")),
        },
        solver_policy: SolverPolicy {
            relative_tolerance: number(policy, "relative_tolerance")?,
            max_steps: integer(policy, "max_steps")?,
            max_iterations: integer(policy, "max_iterations")?,
        },
        tolerances: Tolerances {
            inventory: number(tolerances, "inventory")?,
            targets: number(tolerances, "targets")?,
        },
        budget: Budget {
            max_evaluations: integer(budget, "max_evaluations")?,
            max_milliseconds: integer(budget, "max_milliseconds")?,
        },
    })
}

/// Create a project from the typed gas-core state, preserving the extension object.
pub fn document(
    spec: &ProblemSpec,
    display_units: J,
    extensions: J,
    outcome: Option<&gaseq_app::transfer::ProductSnapshot>,
) -> Result<J, Error> {
    if spec.schema_version != SCHEMA {
        return Err(invalid("schema_version"));
    }
    if [
        spec.solver_policy.relative_tolerance,
        spec.tolerances.inventory,
        spec.tolerances.targets,
    ]
    .iter()
    .any(|v| !v.is_finite())
    {
        return Err(invalid("policy or tolerance"));
    }
    let target = match &spec.target {
        Target::Tp(t, p) => json!({"kind":"TP","temperature":t.si(),"pressure":p.si()}),
        Target::Hp(h, p) => json!({"kind":"HP","enthalpy":h.si(),"pressure":p.si()}),
        Target::Uv(u, v) => json!({"kind":"UV","internal_energy":u.si(),"specific_volume":v.si()}),
        Target::Sp(s, p) => json!({"kind":"SP","entropy":s.si(),"pressure":p.si()}),
        Target::Sv(s, v) => json!({"kind":"SV","entropy":s.si(),"specific_volume":v.si()}),
        _ => {
            return Err(Error::new(
                ErrorKind::Unsupported,
                "wave projects are outside the gas core",
            ));
        }
    };
    let chemistry = match &spec.chemistry {
        Chemistry::Equilibrium => json!({"kind":"Equilibrium"}),
        Chemistry::Frozen(id) => json!({"kind":"Frozen","snapshot_id":id}),
    };
    let origin = match &spec.origin_of_targets {
        TargetOrigin::Explicit => json!({"kind":"Explicit"}),
        TargetOrigin::Feed => json!({"kind":"Feed"}),
        TargetOrigin::Reference(id) => json!({"kind":"Reference","id":id}),
    };
    let selection = match &spec.products.selection {
        Selection::All => json!({"kind":"All"}),
        Selection::Only(ids) => json!({"kind":"Only","ids":ids}),
    };
    let snapshot = if let Some(snapshot) = outcome {
        if snapshot.is_stale(spec) {
            return Err(Error::new(
                ErrorKind::Stale,
                "cannot persist a current snapshot from an earlier revision",
            ));
        }
        let state = &snapshot.checked().state;
        json!({"catalog_hash":spec.catalog_hash,"revision":spec.revision,
               "input_hash":gaseq_app::transfer::input_hash(spec),
               "temperature":state.temperature.si(),"pressure":state.pressure.si(),
               "phases":state.phases.iter().map(|p| json!({"phase_id":p.id,"amounts":amounts_json(&p.species_amounts)})).collect::<Vec<_>>()})
    } else {
        J::Null
    };
    let mut document = extensions
        .as_object()
        .cloned()
        .ok_or_else(|| invalid("extensions"))?;
    let known = json!({
        "schema_version":SCHEMA,"id":spec.id,"page":spec.page,"revision":spec.revision,"catalog_hash":spec.catalog_hash,
        "display_units":display_units,"result_snapshot":snapshot,
        "feed":{"temperature":spec.feed.temperature.si(),"pressure":spec.feed.pressure.si(),
                "initial_velocity":spec.feed.initial_velocity.map(Velocity::si),
                "phases":spec.feed.phases.iter().map(|p| json!({"phase_id":p.phase_id,"amounts":amounts_json(&p.amounts)})).collect::<Vec<_>>(),
                "streams":spec.feed.streams.iter().map(|s| json!({"stream_id":s.stream_id,"role":format!("{:?}",s.role),
                "amounts":amounts_json(&s.amounts),"source":s.source,"confirmed":s.confirmed})).collect::<Vec<_>>()},
        "products":{"gas_phase":spec.products.gas_phase,"selection":selection,"condensed_candidates":spec.products.condensed_candidates,
                    "eos":format!("{:?}",spec.products.eos),"transport_policy":format!("{:?}",spec.products.transport_policy)},
        "target":target,"chemistry":chemistry,"origin_of_targets":origin,
        "solver_policy":{"relative_tolerance":spec.solver_policy.relative_tolerance,"max_steps":spec.solver_policy.max_steps.to_string(),
                         "max_iterations":spec.solver_policy.max_iterations.to_string()},
        "tolerances":{"inventory":spec.tolerances.inventory,"targets":spec.tolerances.targets},
        "budget":{"max_milliseconds":spec.budget.max_milliseconds.to_string(),
                  "max_evaluations":spec.budget.max_evaluations.to_string()}
    });
    document.extend(known.as_object().unwrap().clone());
    let document = J::Object(document);
    validate(&document)?;
    Ok(document)
}
