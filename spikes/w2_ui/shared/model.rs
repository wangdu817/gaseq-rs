use gaseq_backend_cantera::{CanteraFactory, SMOKE_PHASE, smoke_catalog};
use gaseq_domain::{
    Amount, BackendFactory, Budget, Chemistry, Eos, FeedPhase, FeedState, MixtureState, Pressure,
    ProductSet, Selection, SolveControl, SolverPolicy, Target, Temperature, TransportPolicy,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Clone, Serialize)]
pub struct Species {
    pub raw_name: String,
    pub label: String,
    pub label_html: String,
}

pub fn species() -> Vec<Species> {
    let known = [
        ("H2O", "H₂O", "H<sub>2</sub>O"),
        ("CH4", "CH₄", "CH<sub>4</sub>"),
        ("OH-", "OH⁻", "OH<sup>−</sup>"),
        ("H3O+", "H₃O⁺", "H<sub>3</sub>O<sup>+</sup>"),
        ("1-C4H8", "1-C₄H₈", "1-C<sub>4</sub>H<sub>8</sub>"),
        ("C(gr)", "C(gr)", "C(gr)"),
        (
            "C2H2,acetylene",
            "C₂H₂,acetylene",
            "C<sub>2</sub>H<sub>2</sub>,acetylene",
        ),
        (
            "C5H9B-C,DOOH",
            "C₅H₉B-C,DOOH",
            "C<sub>5</sub>H<sub>9</sub>B-C,DOOH",
        ),
    ];
    known
        .into_iter()
        .map(|(id, label, html)| Species {
            raw_name: id.into(),
            label: label.into(),
            label_html: html.into(),
        })
        .chain((9..=500).map(|i| {
            let name = format!("sample_{i:03}");
            Species {
                raw_name: name.clone(),
                label: name.clone(),
                label_html: name,
            }
        }))
        .collect()
}

pub fn sweep() -> Vec<[f64; 3]> {
    (0..1000)
        .map(|i| {
            let f = f64::from(i) / 999.0;
            let t = 700.0 + 1300.0 * f + 80.0 * (f * 12.0).sin();
            let oh = match i {
                220..=250 => 0.0,
                600..=645 => -2e-6,
                _ => 10_f64.powf(-8.0 + 5.0 * f + 0.5 * (f * 18.0).sin()),
            };
            [f64::from(i), t, oh]
        })
        .collect()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Case {
    pub temperature: f64,
    pub pressure: f64,
    pub amounts: [f64; 4],
}

impl Default for Case {
    fn default() -> Self {
        Self {
            temperature: 1800.0,
            pressure: 101325.0,
            amounts: [2.0, 1.0, 0.0, 7.0],
        }
    }
}
pub const IDS: [&str; 4] = ["H2", "O2", "H2O", "AR"];
pub const LABELS: [&str; 4] = ["H₂", "O₂", "H₂O", "Ar"];
pub const PROPS: [&str; 11] = [
    "T (K)",
    "P (Pa)",
    "v (m³/kg)",
    "Volume (m³)",
    "Amount (kmol)",
    "h (J/kg)",
    "u (J/kg)",
    "s (J/kg·K)",
    "MW (kg/kmol)",
    "ρ (kg/m³)",
    "Mass (kg)",
];

#[derive(Serialize)]
pub struct ResultTp {
    pub version: String,
    pub native_revision: String,
    pub catalog_hash: String,
    pub reactants: [f64; 11],
    pub products: [f64; 11],
    pub product_amounts: [f64; 4],
    pub residual_kmol: f64,
}

fn props(s: &MixtureState) -> [f64; 11] {
    [
        s.temperature.si(),
        s.pressure.si(),
        s.specific_volume.si(),
        s.volume.si(),
        s.amount.si(),
        s.enthalpy.si(),
        s.internal_energy.si(),
        s.entropy.si(),
        s.bulk_molecular_weight.si(),
        s.density.si(),
        s.mass.si(),
    ]
}

pub fn solve(case: Case) -> Result<ResultTp, String> {
    let work = || -> Result<_, gaseq_domain::Error> {
        let factory = CanteraFactory;
        let identity = factory.identity()?;
        let catalog = smoke_catalog();
        let temperature = Temperature::new(case.temperature)?;
        let pressure = Pressure::new(case.pressure)?;
        let amounts = IDS
            .into_iter()
            .zip(case.amounts)
            .map(|(id, value)| Ok((id.into(), Amount::new(value)?)))
            .collect::<Result<_, gaseq_domain::Error>>()?;
        let mut backend = factory.open(
            &catalog,
            SolverPolicy {
                relative_tolerance: 1e-10,
                max_steps: 1000,
                max_iterations: 100,
            },
        )?;
        let initial = backend.evaluate(&FeedState {
            temperature,
            pressure,
            phases: vec![FeedPhase {
                phase_id: SMOKE_PHASE.into(),
                amounts,
            }],
            streams: vec![],
            initial_velocity: None,
        })?;
        let candidates = ProductSet {
            gas_phase: SMOKE_PHASE.into(),
            selection: Selection::All,
            condensed_candidates: vec![],
            eos: Eos::IdealGas,
            transport_policy: TransportPolicy::Disabled,
        };
        backend.prepare(&candidates, &initial.element_kmol)?;
        let state = backend.solve_pair(
            &Target::Tp(temperature, pressure),
            &initial,
            &Chemistry::Equilibrium,
            &SolveControl {
                budget: Budget {
                    max_evaluations: 1,
                    max_milliseconds: 0,
                },
                cancelled: &|| false,
            },
        )?;
        let residual_kmol = initial
            .element_kmol
            .iter()
            .map(|(element, initial)| (state.element_kmol[element].si() - initial.si()).abs())
            .fold(0.0, f64::max);
        Ok(ResultTp {
            version: identity.version,
            native_revision: identity.git_commit,
            catalog_hash: catalog.hash,
            reactants: props(&initial),
            products: props(&state),
            residual_kmol,
            product_amounts: IDS.map(|id| state.phases[0].species_amounts[id].si()),
        })
    };
    work().map_err(|error| error.to_string())
}

fn escape(id: &str) -> String {
    let escaped = id
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace('\n', "\\n");
    if id.starts_with(['=', '+', '-', '@']) {
        format!("\\s{escaped}")
    } else {
        escaped
    }
}

fn unescape(id: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = id.strip_prefix("\\s").unwrap_or(id).chars();
    while let Some(ch) = chars.next() {
        out.push(if ch == '\\' {
            match chars.next() {
                Some('\\') => '\\',
                Some('t') => '\t',
                Some('r') => '\r',
                Some('n') => '\n',
                _ => return Err("Invalid TSV name escape".into()),
            }
        } else {
            ch
        });
    }
    Ok(out)
}

pub fn encode(rows: impl IntoIterator<Item = (String, f64)>) -> String {
    let mut out = String::from("raw_name\tamount_kmol\r\n");
    for (id, amount) in rows {
        out.push_str(&format!("{}\t{amount:e}\r\n", escape(&id)));
    }
    out
}

pub fn decode(s: &str) -> Result<Vec<(String, f64)>, String> {
    let mut rows = Vec::new();
    let mut names = HashSet::new();
    for (i, line) in s.lines().enumerate() {
        if i == 0 && line == "raw_name\tamount_kmol" {
            continue;
        }
        let (name, amount) = line
            .split_once('\t')
            .ok_or_else(|| format!("Line {}: expected two columns", i + 1))?;
        let name = unescape(name)?;
        if name.trim().is_empty() || !names.insert(name.clone()) {
            return Err(format!("Line {}: empty or duplicate ID", i + 1));
        }
        let amount = number(amount).map_err(|error| format!("Line {}: {error}", i + 1))?;
        rows.push((name, amount));
    }
    if rows.is_empty() {
        return Err("Paste at least one row".into());
    }
    Ok(rows)
}

pub fn number(s: &str) -> Result<f64, String> {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("Expected a finite number: {s}"))
}

pub fn preview(text: &str, original: [f64; 4]) -> Result<[f64; 4], String> {
    let mut amounts = original;
    for (id, amount) in decode(text)? {
        let index = IDS
            .iter()
            .position(|name| *name == id)
            .ok_or_else(|| format!("Unknown TP species: {id}"))?;
        if amount < 0.0 {
            return Err(format!("{id}: amount must be nonnegative"));
        }
        amounts[index] = amount;
    }
    let total = amounts.iter().sum::<f64>();
    if total <= 0.0 || !total.is_finite() {
        return Err("Expected a finite positive total".into());
    }
    Ok(amounts)
}

pub fn output() -> PathBuf {
    std::env::var_os("W2_EVIDENCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../evidence/w2"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsv_f64_bitwise_and_names() {
        let input = [
            ("C2H2,acetylene", f64::MAX),
            ("C5H9B-C,DOOH", -f64::MAX),
            ("=formula", -0.0),
            ("OH-\t\\\r\n", f64::from_bits(1)),
            ("硅", -1e-210),
        ];
        let encoded = encode(input.map(|(id, value)| (id.to_owned(), value)));
        assert!(encoded.contains("\\s=formula\t-0e0\r\n"));
        let decoded = decode(&encoded).unwrap();
        for ((name, number), (got_name, got_number)) in input.into_iter().zip(decoded) {
            assert_eq!(name, got_name);
            assert_eq!(number.to_bits(), got_number.to_bits());
        }
        assert!(decode("H2\t1\t2").is_err());
        assert!(preview("H2\t1\nO2\t-1", Case::default().amounts).is_err());
        assert!(preview("H2\t1\nH2\t2", Case::default().amounts).is_err());
        assert_eq!(
            preview("H2\t3\nO2\t0.5", Case::default().amounts).unwrap(),
            [3., 0.5, 0., 7.]
        );
    }

    #[test]
    fn live_tp() {
        let a = solve(Case::default()).unwrap();
        let b = solve(Case {
            temperature: 3600.0,
            pressure: 230000.0,
            ..Case::default()
        })
        .unwrap();
        assert_eq!(a.version, "3.2.0");
        assert!((b.products[0] - 3600.0).abs() < 1e-7);
        assert!((b.products[1] - 230000.0).abs() < 1e-6);
        assert!(a.product_amounts[2] > 1.0);
        assert_ne!(a.product_amounts, b.product_amounts);
        assert!(a.residual_kmol < 1e-8 && b.residual_kmol < 1e-8);
        println!("{}", serde_json::to_string(&[a, b]).unwrap());
    }
}
