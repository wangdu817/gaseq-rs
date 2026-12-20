use gaseq_domain::{Element, feasibility::*, rational::BigRational};

fn column(atoms: &[(usize, u32)]) -> AtomColumn {
    let mut result = [0; 7];
    for &(index, count) in atoms {
        result[index] = count;
    }
    result
}
fn stock(c: f64, h: f64, o: f64) -> [f64; 7] {
    [c, h, o, 0.0, 0.0, 0.0, 0.0]
}
fn oxides() -> [AtomColumn; 2] {
    [column(&[(0, 1), (2, 2)]), column(&[(1, 2), (2, 1)])]
}
fn verify(columns: &[AtomColumn], b: [f64; 7]) -> FarkasCertificate {
    let Feasibility::Infeasible(proof) = phase_one(columns, b).unwrap() else {
        panic!("expected infeasible")
    };
    assert!(proof.verify(columns, &exact_inventory(b).unwrap()));
    proof
}
fn feasible(columns: &[AtomColumn], b: [f64; 7]) -> FeasiblePoint {
    let Feasibility::Feasible(point) = phase_one(columns, b).unwrap() else {
        panic!("expected feasible")
    };
    point
}

#[test]
fn carbon_hydrogen_oxygen_exact_farkas() {
    let proof = verify(&oxides(), stock(1.0, 4.0, 2.0));
    // The specification example uses oxygen coefficient 1; infinity normalization divides by 2.
    assert_eq!(
        proof.y[..3]
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["-1", "-1/4", "1/2"]
    );
    let scale = &BigRational::from(1) / &proof.y[2];
    assert_eq!(
        proof.y[..3]
            .iter()
            .map(|y| (y * &scale).to_string())
            .collect::<Vec<_>>(),
        ["-2", "-1/2", "1"]
    );
    assert_eq!((&proof.inventory_dot * &scale).to_string(), "-2");
}

#[test]
fn feasible_stoichiometric_point() {
    assert_eq!(
        feasible(&oxides(), stock(1.0, 4.0, 4.0)).amounts,
        [1.0, 2.0]
    );
}

#[test]
fn near_boundary_uses_exact_fallback() {
    let proof = verify(&oxides(), stock(1.0, 4.0, 4.0 - 1e-13));
    assert_eq!(proof.provenance, "exact Phase-I fallback");
    assert_eq!(
        (&proof.inventory_dot / &proof.y[2]).to_string(),
        "-1/10000000000000"
    );
}

#[test]
fn scale_invariance_and_one_kg_normalization() {
    for factor in [1e-9, 1e9] {
        let b = stock(factor, 4.0 * factor, 4.0 * factor);
        let point = feasible(&oxides(), b);
        assert!((point.amounts[0] / factor - 1.0).abs() < 1e-14);
        assert!((point.amounts[1] / factor - 2.0).abs() < 1e-14);
        verify(&oxides(), stock(factor, 4.0 * factor, 2.0 * factor));
        let normalized = normalize_inventory(b, factor * 80.04).unwrap();
        assert!((normalized.per_kg[0] - 1.0 / 80.04).abs() < 1e-16);
    }
}

#[test]
fn duplicate_columns_and_related_rows_verify_augmented_system() {
    let columns = [column(&[(0, 1), (1, 2)]); 2];
    let b = stock(1.0, 2.0, 0.0);
    let point = feasible(&columns, b);
    assert_eq!(point.amounts, [1.0, 0.0]);
    assert_eq!(
        reachable_columns(&columns, &exact_inventory(b).unwrap(), &point).unwrap(),
        [0, 1]
    );
    verify(&columns, stock(1.0, 2.0 + 1e-13, 0.0));
}

#[test]
fn zero_inventory_trace_and_unreachable_condensed_phase() {
    let columns = [
        column(&[(0, 1), (2, 2)]),
        column(&[(2, 2)]),
        column(&[(0, 1)]),
        column(&[(6, 1)]),
    ];
    let zero_c = [0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1e-20];
    let point = feasible(&columns, zero_c);
    assert_eq!(point.reduction.excluded[&2], [Element::C]);
    assert_eq!(point.amounts, [0.0, 1.0, 0.0, 1e-20]);
    let boundary = stock(1.0, 0.0, 2.0);
    let columns = [
        columns[0],
        column(&[(0, 1), (2, 3)]),
        column(&[(0, 1), (2, 2)]),
    ];
    let point = feasible(&columns, boundary);
    assert_eq!(point.amounts, [1.0, 0.0, 0.0]);
    assert_eq!(
        reachable_columns(&columns, &exact_inventory(boundary).unwrap(), &point).unwrap(),
        [0, 2]
    );
    // CH4 fixes the C/H boundary, leaving no carbon available for graphite.
    let columns = [column(&[(0, 1), (1, 4)]), column(&[(0, 1)])];
    let b = stock(1.0, 4.0, 0.0);
    let point = feasible(&columns, b);
    assert_eq!(
        reachable_columns(&columns, &exact_inventory(b).unwrap(), &point).unwrap(),
        [0]
    );
}

#[test]
fn helium_missing_carrier_lifts_zero_row_multiplier() {
    let mut b = stock(1.0, 4.0, 4.0);
    b[6] = 1e-30;
    let mut columns = oxides().to_vec();
    columns.push(column(&[(5, 1), (6, 1)]));
    let proof = verify(&columns, b);
    assert_eq!(proof.y[5].to_string(), "1");
    assert_eq!(proof.y[6].to_string(), "-1");
}
