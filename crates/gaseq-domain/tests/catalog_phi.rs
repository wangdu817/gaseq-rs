use gaseq_domain::{catalog::ThermoCatalog, phi::*, thermo::*, *};
use std::{collections::BTreeMap, path::PathBuf};

fn load(name: &str) -> ThermoCatalog {
    ThermoCatalog::load(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/catalogs")
            .join(name),
    )
    .unwrap()
}

#[test]
fn verify_four_original_catalog_hashes_and_identities() {
    let manifest = include_str!("../../../data/catalogs/CATALOG_MANIFEST.json");
    for (name, count) in [
        ("nasa21_gas.yaml", 21),
        ("nasa22_gas_he.yaml", 22),
        ("graphite_c.yaml", 1),
        ("gri30_ch4_o2_co2_h2o.yaml", 4),
    ] {
        let parsed = load(name);
        let (_, after_name) = manifest
            .split_once(&format!("\"filename\": \"{name}\""))
            .unwrap();
        let (_, hash) = after_name.split_once("\"sha256\": \"").unwrap();
        assert_eq!(parsed.catalog.hash, hash.split('"').next().unwrap());
        assert_eq!(parsed.catalog.species.len(), count);
    }
    let catalog = load("nasa22_gas_he.yaml").catalog;
    let find = |id| {
        catalog
            .species
            .iter()
            .find(|record| record.id == id)
            .unwrap()
    };
    let acetylene = find("C2H2,acetylene");
    assert_eq!(acetylene.raw_name, "C2H2,acetylene");
    assert_eq!(find("He").atoms, BTreeMap::from([(Element::He, 1)]));
    assert_eq!(find("Ar").atoms, BTreeMap::from([(Element::Ar, 1)]));
}

#[test]
fn reject_catalog_size_kinetics_aliases_bad_pressure_and_case() {
    let source = include_str!("../../../data/catalogs/nasa22_gas_he.yaml");
    for changed in [
        format!("{source}\nreactions: []"),
        source.replacen(
            "    thermo: ideal-gas",
            "    thermo: ideal-gas\n    kinetics: gas",
            1,
        ),
        source.replacen("    thermo: ideal-gas", "    thermo: *cyclic", 1),
        source.replacen("reference-pressure: 101325.0", "reference-pressure: 0", 1),
        source.replacen(
            "reference-pressure: 101325.0",
            "reference-pressure: .inf",
            1,
        ),
        source.replacen("      - He", "      - HE", 1),
        source.replacen("        - 1000.0", "        - 0.0", 1),
    ] {
        assert!(ThermoCatalog::parse("fixture", changed.as_bytes()).is_err());
    }
    assert_eq!(
        ThermoCatalog::parse("oversize", &vec![0; 32 * 1024 * 1024 + 1])
            .unwrap_err()
            .kind,
        ErrorKind::ResourceLimit
    );
}

#[test]
fn nasa_boundary_and_separate_feed_product_domains() {
    let catalog = load("nasa21_gas.yaml").catalog;
    let mut feed = catalog.species[0].clone();
    let mut products = catalog.species[1].clone();
    feed.ranges = [200.0, 400.0, 800.0]
        .into_iter()
        .map(|t| Temperature::new(t).unwrap())
        .collect();
    products.ranges = [1000.0, 2000.0, 3500.0]
        .into_iter()
        .map(|t| Temperature::new(t).unwrap())
        .collect();
    let domain =
        preflight_temperature([(&feed, 1.0), (&products, 0.0)], 300.0, [&products]).unwrap();
    assert_eq!((domain.lower, domain.upper), (1000.0, 3500.0));
    let error = preflight_temperature([(&feed, 1.0)], 300.0, [&feed, &products]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::OutOfRange);
    assert!(error.message.contains(&products.id) && error.message.contains(&feed.id));
    assert_eq!(
        preflight_temperature([(&feed, 1.0)], 900.0, [&products])
            .unwrap_err()
            .kind,
        ErrorKind::OutOfRange
    );
    for t in [1000.0, 2000.0, 3500.0] {
        let value = evaluate_nasa7(&products, t, None).unwrap();
        assert!(!value.derivative_interior);
        assert!((value.h_molar - t * value.s_molar_std - value.g_molar_std).abs() < 1e-8);
        assert!((value.h_molar - GAS_CONSTANT_SI * t - value.u_molar).abs() < 1e-8);
    }
    assert!(
        evaluate_nasa7(&products, 2001.0, None)
            .unwrap()
            .derivative_interior
    );
    assert_eq!(
        evaluate_nasa7(&products, 3500.1, None).unwrap_err().kind,
        ErrorKind::OutOfRange
    );
}

#[test]
fn additional_units_and_ideal_gas_reference_entropy() {
    for (unit, value, expected) in [
        (Unit::Atmosphere, 1.0, 101325.0),
        (Unit::Megapascal, 0.2, 200000.0),
        (Unit::Mole, 1000.0, 1.0),
        (Unit::Kilomole, 2.0, 2.0),
    ] {
        assert_eq!(unit.to_si(value).unwrap(), expected);
        assert_eq!(unit.from_si(expected), value);
    }
    let s = ideal_gas_reference_entropy(100.0, 100000.0, 101325.0).unwrap();
    assert!((s - (100.0 - GAS_CONSTANT_SI * 1.01325_f64.ln())).abs() < 1e-9);
    for p in [0.0, -1.0, f64::INFINITY, f64::NAN] {
        assert!(ideal_gas_reference_entropy(s, p, 1.0).is_err());
    }
}

fn phi_catalog() -> Catalog {
    let mut catalog = load("nasa22_gas_he.yaml").catalog;
    let template = catalog.species[0].clone();
    for (id, atoms) in [
        ("N2O", BTreeMap::from([(Element::N, 2), (Element::O, 1)])),
        (
            "CH3NO2",
            BTreeMap::from([
                (Element::C, 1),
                (Element::H, 3),
                (Element::N, 1),
                (Element::O, 2),
            ]),
        ),
    ] {
        catalog.species.push(CatalogSpecies {
            id: id.into(),
            raw_name: id.into(),
            atoms,
            ..template.clone()
        });
    }
    catalog
        .species
        .extend(load("graphite_c.yaml").catalog.species);
    catalog
}

fn amounts(parts: &[(&str, f64)]) -> SpeciesAmounts {
    parts
        .iter()
        .map(|&(id, n)| (id.into(), Amount::new(n).unwrap()))
        .collect()
}
fn feed(parts: &[(&str, f64)], streams: Vec<FeedStream>) -> FeedState {
    let phase_id = if parts == [("C(gr)", 1.0)] {
        "graphite"
    } else {
        "gas"
    };
    FeedState {
        temperature: Temperature::new(300.0).unwrap(),
        pressure: Pressure::new(101325.0).unwrap(),
        phases: vec![FeedPhase {
            phase_id: phase_id.into(),
            amounts: amounts(parts),
        }],
        streams,
        initial_velocity: None,
    }
}
fn stream(id: &str, role: StreamRole, parts: &[(&str, f64)]) -> FeedStream {
    FeedStream {
        stream_id: id.into(),
        role,
        amounts: amounts(parts),
        source: "explicit".into(),
        confirmed: true,
    }
}
fn expect(result: PhiAssessment, status: PhiStatus, value: f64) {
    assert_eq!(result.status(), status);
    assert!((result.value().unwrap() - value).abs() <= 1e-12);
}

#[test]
fn automatic_phi_stoichiometries_and_helium() {
    let catalog = phi_catalog();
    for parts in [
        &[("CH4", 1.0), ("O2", 2.0), ("N2", 7.52)][..],
        &[("NH3", 1.0), ("O2", 0.75)],
        &[("CH4", 1.0), ("N2O", 4.0)],
        &[("H2", 1.0), ("CO", 1.0), ("O2", 1.0)],
        &[("CO", 1.0), ("O2", 0.5)],
        &[("H2", 2.0), ("O2", 1.0), ("He", 7.0)],
        &[("CH4", 1.0), ("O2", 2.0), ("He", 7.52)],
        &[("CH4", 1.0), ("O2", 2.0), ("He", 7.52), ("Ar", 0.1)],
        &[("CH4", 1.0), ("O2", 2.0), ("CO2", 0.2)],
    ] {
        expect(
            assess_phi(&catalog, &feed(parts, vec![])).unwrap(),
            PhiStatus::Auto,
            1.0,
        );
    }
    for id in ["CO", "O2", "CH4", "He", "H2O2", "CH3NO2"] {
        let undefined = assess_phi(&catalog, &feed(&[(id, 1.0)], vec![])).unwrap();
        assert_eq!(undefined.status(), PhiStatus::Undefined);
        assert!(undefined.set_phi(1.0).is_err());
    }
}
#[test]
fn explicit_self_reacting_and_whole_egr_streams() {
    let catalog = phi_catalog();
    for (fuel, oxidizer, oxidizer_n) in [("CH4", "H2O2", 4.0), ("CH3NO2", "O2", 0.75)] {
        let parts = [(fuel, 1.0), (oxidizer, oxidizer_n)];
        let mut streams = vec![
            stream("f", StreamRole::Fuel, &parts[..1]),
            stream("o", StreamRole::Oxidizer, &parts[1..]),
        ];
        expect(
            assess_phi(&catalog, &feed(&parts, streams.clone())).unwrap(),
            PhiStatus::Confirmed,
            1.0,
        );
        streams[1].confirmed = false;
        let pending = assess_phi(&catalog, &feed(&parts, streams)).unwrap();
        assert_eq!(pending.status(), PhiStatus::NeedsConfirmation);
        assert!(pending.set_phi(2.0).is_err());
    }
    for (co, expected) in [(0.0, 2.0 / 2.1), (0.1, 2.0 / 2.05)] {
        let parts = [("CH4", 1.0), ("O2", 2.1), ("CO2", 0.2), ("CO", co)];
        let streams = vec![
            stream("f", StreamRole::Fuel, &parts[..1]),
            stream("o", StreamRole::Oxidizer, &[("O2", 2.0)]),
            stream("d", StreamRole::Diluent, &parts[2..3]),
            stream("egr", StreamRole::Oxidizer, &[("O2", 0.1), ("CO", co)]),
        ];
        let phi = assess_phi(&catalog, &feed(&parts, streams.clone())).unwrap();
        let preview = phi.set_phi(expected * 2.0).unwrap();
        assert!((preview[0].amounts["CH4"].si() - 2.0).abs() < 1e-12);
        for j in 1..4 {
            assert_eq!(preview[j].amounts, streams[j].amounts);
        }
        expect(phi, PhiStatus::Confirmed, expected);
    }
}
#[test]
fn nox_and_graphite_require_confirmation_and_fuel_scales_as_a_group() {
    let catalog = phi_catalog();
    for (id, q) in [
        ("NO", -0.5),
        ("NO2", -1.0),
        ("C(gr)", 1.0),
        ("H2O2", -0.5),
        ("CH3NO2", 0.75),
    ] {
        let record = catalog
            .species
            .iter()
            .find(|record| record.id == id)
            .unwrap();
        assert_eq!(oxidation_equivalent(record), q);
        if matches!(id, "NO" | "NO2" | "C(gr)") {
            assert_eq!(
                assess_phi(&catalog, &feed(&[(id, 1.0)], vec![]))
                    .unwrap()
                    .status(),
                PhiStatus::NeedsConfirmation
            );
        }
    }
    let assessment = assess_phi(
        &catalog,
        &feed(&[("H2", 1.0), ("CO", 1.0), ("O2", 1.0)], vec![]),
    )
    .unwrap();
    let preview = assessment.set_phi(0.25).unwrap();
    assert_eq!(preview[0].amounts, amounts(&[("H2", 0.25), ("CO", 0.25)]));
    assert_eq!(preview[1].amounts, amounts(&[("O2", 1.0)]));
    for target in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(assessment.set_phi(target).is_err());
    }
}
