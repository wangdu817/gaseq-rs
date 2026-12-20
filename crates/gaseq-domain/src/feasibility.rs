//! Deterministic Phase I in scaled coordinates with exact primal and dual verification.
use crate::catalog::{ELEMENTS, atomic_weight};
use crate::rational::BigRational as Q;
use crate::{CatalogSpecies, Element, Error, ErrorKind, Inventory};
use std::collections::BTreeMap;

const PIVOT: f64 = 1e-12;
const MAX_PIVOTS: usize = 10_000;

pub type AtomColumn = [u32; 7];

pub fn atom_column(species: &CatalogSpecies) -> AtomColumn {
    ELEMENTS.map(|element| species.atoms.get(&element).copied().unwrap_or(0))
}

pub fn inventory_vector(inventory: &Inventory) -> [f64; 7] {
    ELEMENTS.map(|element| inventory.get(&element).map_or(0.0, |value| value.si()))
}

#[derive(Clone, Debug)]
pub struct NormalizedInventory {
    pub original: [f64; 7],
    pub per_kg: [f64; 7],
    pub original_mass_kg: f64,
    pub factor: f64,
}

pub fn normalize_inventory(original: [f64; 7], mass: f64) -> Result<NormalizedInventory, Error> {
    if !mass.is_finite() || mass <= 0.0 || original.iter().any(|x| !x.is_finite() || *x < 0.0) {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "invalid feed mass or inventory",
        ));
    }
    let factor = 1.0 / mass;
    let per_kg = original.map(|value| value / mass);
    if !factor.is_finite()
        || original
            .iter()
            .zip(per_kg)
            .any(|(&before, after)| !after.is_finite() || before > 0.0 && after == 0.0)
    {
        return Err(Error::new(
            ErrorKind::FeasibilityUncertain,
            "normalization overflow or lost positive inventory",
        ));
    }
    Ok(NormalizedInventory {
        original,
        per_kg,
        original_mass_kg: mass,
        factor,
    })
}

#[derive(Clone, Debug)]
pub struct Reduction {
    pub rows: Vec<usize>,
    pub columns: Vec<usize>,
    pub excluded: BTreeMap<usize, Vec<Element>>,
}

#[derive(Clone, Debug)]
pub struct FarkasCertificate {
    pub y: [Q; 7],
    pub column_residuals: Vec<Q>,
    pub inventory_dot: Q,
    pub provenance: &'static str,
}

impl FarkasCertificate {
    pub fn verify(&self, columns: &[AtomColumn], inventory: &[Q; 7]) -> bool {
        let residuals = columns
            .iter()
            .map(|column| dot_atoms(column, &self.y))
            .collect::<Vec<_>>();
        let inventory_dot = dot(inventory, &self.y);
        residuals.iter().all(|value| !value.is_negative())
            && inventory_dot.is_negative()
            && residuals == self.column_residuals
            && inventory_dot == self.inventory_dot
            && self.y.iter().map(Q::abs).max() == Some(Q::from(1))
    }
}

#[derive(Clone, Debug)]
pub struct FeasiblePoint {
    pub amounts: Vec<f64>,
    pub exact_amounts: Vec<Q>,
    pub reduction: Reduction,
    pub provenance: &'static str,
}

#[derive(Clone, Debug)]
pub enum Feasibility {
    Feasible(FeasiblePoint),
    Infeasible(FarkasCertificate),
}

fn uncertain(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::FeasibilityUncertain, message)
}

fn dot(a: &[Q], b: &[Q]) -> Q {
    a.iter()
        .zip(b)
        .fold(0.into(), |value, (left, right)| &value + &(left * right))
}

fn dot_atoms(column: &AtomColumn, y: &[Q; 7]) -> Q {
    column.iter().zip(y).fold(0.into(), |value, (&count, y)| {
        &value + &(&Q::from(i64::from(count)) * y)
    })
}

fn reduce(columns: &[AtomColumn], inventory: &[Q; 7]) -> Reduction {
    let rows = (0..7).filter(|&row| !inventory[row].is_zero()).collect();
    let mut result = Reduction {
        rows,
        columns: Vec::new(),
        excluded: BTreeMap::new(),
    };
    for (index, column) in columns.iter().enumerate() {
        let reasons = (0..7)
            .filter_map(|row| {
                (inventory[row].is_zero() && column[row] != 0).then_some(ELEMENTS[row])
            })
            .collect::<Vec<_>>();
        if reasons.is_empty() {
            result.columns.push(index);
        } else {
            result.excluded.insert(index, reasons);
        }
    }
    result
}

fn certificate(
    columns: &[AtomColumn],
    inventory: &[Q; 7],
    reduction: &Reduction,
    mut y: [Q; 7],
    provenance: &'static str,
) -> Result<Feasibility, Error> {
    for &index in reduction.excluded.keys() {
        let column = &columns[index];
        let separation = dot_atoms(column, &y);
        if separation.is_negative() {
            let row = (0..7)
                .find(|&row| column[row] > 0 && inventory[row].is_zero())
                .unwrap();
            y[row] = &y[row] + &(&-&separation / &Q::from(i64::from(column[row])));
        }
    }
    let norm = y.iter().map(Q::abs).max().unwrap();
    if norm.is_zero() {
        return Err(uncertain("zero Farkas multiplier"));
    }
    let y = y.map(|value| &value / &norm);
    let result = FarkasCertificate {
        column_residuals: columns.iter().map(|column| dot_atoms(column, &y)).collect(),
        inventory_dot: dot(inventory, &y),
        y,
        provenance,
    };
    if result.verify(columns, inventory) {
        Ok(Feasibility::Infeasible(result))
    } else {
        Err(uncertain(
            "Farkas reconstruction failed exact original-coordinate verification",
        ))
    }
}

trait Scalar: Clone {
    fn int(value: i64) -> Self;
    fn subtract(&self, other: &Self) -> Self;
    fn multiply(&self, other: &Self) -> Self;
    fn divide(&self, other: &Self) -> Self;
    fn cmp(&self, other: &Self) -> std::cmp::Ordering;
    fn pivot(&self) -> bool;
    fn negative(&self) -> bool;
    fn exact_zero(&self) -> bool;
}

impl Scalar for Q {
    fn int(value: i64) -> Self {
        value.into()
    }
    fn subtract(&self, other: &Self) -> Self {
        self - other
    }
    fn multiply(&self, other: &Self) -> Self {
        self * other
    }
    fn divide(&self, other: &Self) -> Self {
        self / other
    }
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        Ord::cmp(self, other)
    }
    fn pivot(&self) -> bool {
        !self.is_zero()
    }
    fn negative(&self) -> bool {
        self.is_negative()
    }
    fn exact_zero(&self) -> bool {
        self.is_zero()
    }
}

impl Scalar for f64 {
    fn int(value: i64) -> Self {
        value as f64
    }
    fn subtract(&self, other: &Self) -> Self {
        self - other
    }
    fn multiply(&self, other: &Self) -> Self {
        self * other
    }
    fn divide(&self, other: &Self) -> Self {
        self / other
    }
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.total_cmp(other)
    }
    fn pivot(&self) -> bool {
        self.abs() > PIVOT
    }
    fn negative(&self) -> bool {
        *self < -PIVOT
    }
    fn exact_zero(&self) -> bool {
        *self == 0.0
    }
}

struct Basis<N> {
    // [B^-1 M | B^-1 | B^-1 d], with M already including artificial columns.
    rows: Vec<Vec<N>>,
}

fn factor<N: Scalar>(matrix: &[Vec<N>], d: &[N], basis: &[usize]) -> Option<Basis<N>> {
    let n = matrix[0].len();
    let m = d.len();
    let mut rows: Vec<Vec<N>> = matrix
        .iter()
        .enumerate()
        .map(|(i, row)| {
            basis
                .iter()
                .map(|&j| row[j].clone())
                .chain(row.iter().cloned())
                .chain((0..m).map(|j| N::int(i64::from(i == j))))
                .chain([d[i].clone()])
                .collect()
        })
        .collect();
    for i in 0..m {
        let absolute = |value: &N| {
            if value.cmp(&N::int(0)).is_lt() {
                N::int(0).subtract(value)
            } else {
                value.clone()
            }
        };
        let pivot = (i..m).max_by(|&a, &b| absolute(&rows[a][i]).cmp(&absolute(&rows[b][i])))?;
        if !rows[pivot][i].pivot() {
            return None;
        }
        rows.swap(i, pivot);
        let divisor = rows[i][i].clone();
        for value in &mut rows[i][i..] {
            *value = value.divide(&divisor);
        }
        for r in 0..m {
            if r == i {
                continue;
            }
            let multiplier = rows[r][i].clone();
            if multiplier.exact_zero() {
                continue;
            }
            for c in i..m + n + m + 1 {
                rows[r][c] = rows[r][c].subtract(&multiplier.multiply(&rows[i][c]));
            }
        }
    }
    for row in &mut rows {
        row.drain(..m);
    }
    Some(Basis { rows })
}

fn artificial_cost<N: Scalar>(
    basis: &[usize],
    factor: &Basis<N>,
    column: usize,
    original_count: usize,
    unit_cost: i64,
) -> N {
    basis
        .iter()
        .zip(&factor.rows)
        .filter(|(basic, _)| **basic >= original_count)
        .fold(N::int(unit_cost), |cost, (_, row)| {
            cost.subtract(&row[column])
        })
}

fn simplex<N: Scalar>(
    matrix: &[Vec<N>],
    d: &[N],
    mut basis: Vec<usize>,
    original_count: usize,
    maximize: Option<usize>,
    check: &dyn Fn() -> Result<(), Error>,
) -> Result<Option<(Vec<usize>, Basis<N>)>, Error> {
    let solve = || -> Result<Option<(Vec<usize>, Basis<N>)>, Error> {
        let mut stopped = None;
        let basis_result =
            iterate_basis(matrix, d, &mut basis, original_count, maximize, &mut || {
                stopped = check().err();
                stopped.is_some()
            });
        if let Some(error) = stopped {
            Err(error)
        } else {
            Ok(basis_result.map(|factor| (basis, factor)))
        }
    };
    solve()
}

fn iterate_basis<N: Scalar>(
    matrix: &[Vec<N>],
    d: &[N],
    basis: &mut [usize],
    original_count: usize,
    maximize: Option<usize>,
    stopped: &mut dyn FnMut() -> bool,
) -> Option<Basis<N>> {
    let count = matrix[0].len();
    for pivots in 0..=MAX_PIVOTS {
        if stopped() {
            return None;
        }
        // Re-factor every basis, including degenerate pivots, to avoid accumulated tableau drift.
        let factored = factor(matrix, d, &basis)?;
        let rhs = count + d.len();
        if factored.rows.iter().any(|row| row[rhs].negative()) {
            return None;
        }
        let enter = (0..count).filter(|j| !basis.contains(j)).find(|&j| {
            let primary = artificial_cost(
                &basis,
                &factored,
                j,
                original_count,
                i64::from(j >= original_count),
            );
            primary.negative()
                || (primary.exact_zero()
                    && maximize.is_some_and(|target| {
                        let cost = N::int(-i64::from(target == j));
                        let adjusted = basis
                            .iter()
                            .position(|&basic| basic == target)
                            .map_or(cost.clone(), |row| {
                                cost.subtract(&N::int(-1).multiply(&factored.rows[row][j]))
                            });
                        adjusted.negative()
                    }))
        });
        let Some(enter) = enter else {
            return Some(factored);
        };
        if pivots == MAX_PIVOTS {
            return None;
        }
        let leave = (0..d.len())
            .filter(|&i| {
                let value = &factored.rows[i][enter];
                value.pivot() && value.cmp(&N::int(0)).is_gt()
            })
            .min_by(|&left, &right| {
                let ratio = |i: usize| factored.rows[i][rhs].divide(&factored.rows[i][enter]);
                ratio(left)
                    .cmp(&ratio(right))
                    .then_with(|| basis[left].cmp(&basis[right]))
            })?;
        basis[leave] = enter;
    }
    None
}

struct Scaled {
    matrix: Vec<Vec<Q>>,
    row_scale: Vec<Q>,
    col_scale: Vec<Q>,
    rhs: Vec<Q>,
}

impl Scaled {
    fn new(columns: &[AtomColumn], b: &[Q; 7], reduction: &Reduction) -> Self {
        let floor: Q = "1e-12".parse().unwrap();
        let one = Q::from(1);
        let row_scale: Vec<_> = reduction
            .rows
            .iter()
            .map(|&row| &one / b[row].max_ref(&floor))
            .collect();
        let rhs = reduction
            .rows
            .iter()
            .zip(&row_scale)
            .map(|(&r, scale)| &b[r] * scale)
            .collect();
        let col_scale: Vec<_> = reduction
            .columns
            .iter()
            .map(|&j| {
                let norm = reduction
                    .rows
                    .iter()
                    .zip(&row_scale)
                    .map(|(&r, scale)| scale * &Q::from(i64::from(columns[j][r])))
                    .max()
                    .unwrap();
                &one / &norm
            })
            .collect();
        let matrix = reduction
            .rows
            .iter()
            .enumerate()
            .map(|(i, &r)| {
                reduction
                    .columns
                    .iter()
                    .zip(&col_scale)
                    .map(|(&j, scale)| {
                        &(&row_scale[i] * &Q::from(i64::from(columns[j][r]))) * scale
                    })
                    .chain((0..row_scale.len()).map(|j| Q::from(i64::from(i == j))))
                    .collect()
            })
            .collect();
        Self {
            matrix,
            row_scale,
            col_scale,
            rhs,
        }
    }
}

trait MaxRef {
    fn max_ref<'a>(&'a self, other: &'a Self) -> &'a Self;
}
impl MaxRef for Q {
    fn max_ref<'a>(&'a self, other: &'a Self) -> &'a Self {
        std::cmp::max(self, other)
    }
}

fn amounts_from_basis(
    scaled: &Scaled,
    reduction: &Reduction,
    basis: &[usize],
    factor: &Basis<Q>,
    count: usize,
) -> Option<Vec<Q>> {
    let rhs = scaled.matrix[0].len() + scaled.rhs.len();
    let mut amounts = vec![Q::from(0); count];
    for (&index, row) in basis.iter().zip(&factor.rows) {
        let value = &row[rhs];
        if value.is_negative() || index >= scaled.col_scale.len() && !value.is_zero() {
            return None;
        }
        if index < scaled.col_scale.len() {
            amounts[reduction.columns[index]] = value * &scaled.col_scale[index];
        }
    }
    Some(amounts)
}

fn verify_primal(
    columns: &[AtomColumn],
    b: &[Q; 7],
    exact_amounts: &[Q],
) -> Result<Vec<f64>, Error> {
    for r in 0..7 {
        let balance = columns
            .iter()
            .zip(exact_amounts)
            .fold(Q::from(0), |acc, (column, n)| {
                &acc + &(&Q::from(i64::from(column[r])) * n)
            });
        if balance != b[r] {
            return Err(uncertain(format!("exact augmented row {} inconsistent", r)));
        }
    }
    let amounts: Vec<_> = exact_amounts.iter().map(Q::to_f64).collect();
    if amounts
        .iter()
        .zip(exact_amounts)
        .any(|(&n, q)| !n.is_finite() || n < 0.0 || (n == 0.0 && !q.is_zero()))
    {
        return Err(uncertain(
            "witness loses nonnegative amounts or positive support in f64",
        ));
    }
    let stock = b.clone().map(|x| x.to_f64());
    let mut mass = 0.0;
    let mut expected_mass = 0.0;
    for (r, element) in ELEMENTS.into_iter().enumerate() {
        let sum = columns
            .iter()
            .zip(&amounts)
            .map(|(column, n)| f64::from(column[r]) * n)
            .sum::<f64>();
        let error = (sum - stock[r]).abs();
        if !sum.is_finite()
            || !stock[r].is_finite()
            || error > 1e-12 + 1e-8 * stock[r]
            || (stock[r] > 0.0 && error / stock[r] > 1e-8)
        {
            return Err(uncertain(format!(
                "witness fails reconstructed balance for {element:?}"
            )));
        }
        mass += sum * atomic_weight(element);
        expected_mass += stock[r] * atomic_weight(element);
    }
    if !mass.is_finite()
        || !expected_mass.is_finite()
        || (mass - expected_mass).abs() > 1e-9 * expected_mass
    {
        return Err(uncertain("witness fails reconstructed mass balance"));
    }
    Ok(amounts)
}

pub fn exact_inventory(b: [f64; 7]) -> Result<[Q; 7], Error> {
    b.into_iter()
        .map(|value| {
            Q::from_f64(value)
                .map_err(|_| Error::new(ErrorKind::InvalidInput, "non-finite inventory"))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|values| values.try_into().unwrap())
}

pub fn phase_one(columns: &[AtomColumn], b: [f64; 7]) -> Result<Feasibility, Error> {
    phase_one_exact(columns, &exact_inventory(b)?)
}

pub fn phase_one_exact(columns: &[AtomColumn], b: &[Q; 7]) -> Result<Feasibility, Error> {
    phase_one_controlled(columns, b, &|| Ok(()))
}

pub(crate) fn phase_one_controlled(
    columns: &[AtomColumn],
    b: &[Q; 7],
    check: &dyn Fn() -> Result<(), Error>,
) -> Result<Feasibility, Error> {
    check()?;
    if b.iter().any(Q::is_negative) || columns.iter().any(|column| *column == [0; 7]) {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "negative inventory or atomless column",
        ));
    }
    let reduction = reduce(columns, b);
    let zero = || std::array::from_fn(|_| Q::from(0));
    if reduction.rows.is_empty() {
        return Ok(Feasibility::Feasible(FeasiblePoint {
            amounts: vec![0.0; columns.len()],
            exact_amounts: vec![Q::from(0); columns.len()],
            reduction,
            provenance: "exact zero inventory",
        }));
    }
    if let Some(&row) = reduction
        .rows
        .iter()
        .find(|&&r| reduction.columns.iter().all(|&j| columns[j][r] == 0))
    {
        let mut y = zero();
        y[row] = Q::from(-1);
        return certificate(columns, b, &reduction, y, "exact missing-carrier proof");
    }
    let scaled = Scaled::new(columns, b, &reduction);
    let n = scaled.col_scale.len();
    let m = scaled.rhs.len();
    let artificial: Vec<_> = (n..n + m).collect();
    let matrix = scaled
        .matrix
        .iter()
        .map(|row| row.iter().map(Q::to_f64).collect())
        .collect::<Vec<_>>();
    let rhs: Vec<_> = scaled.rhs.iter().map(Q::to_f64).collect();
    if let Some((basis, float_factor)) = simplex(&matrix, &rhs, artificial.clone(), n, None, check)?
    {
        let floating_objective = -artificial_cost(&basis, &float_factor, n + m + m, n, 0);
        if let Some(factored) = factor(&scaled.matrix, &scaled.rhs, &basis) {
            if floating_objective <= 1e-10 {
                if let Some(exact_amounts) =
                    amounts_from_basis(&scaled, &reduction, &basis, &factored, columns.len())
                {
                    let amounts = verify_primal(columns, b, &exact_amounts)?;
                    return Ok(Feasibility::Feasible(FeasiblePoint {
                        amounts,
                        exact_amounts,
                        reduction,
                        provenance: "scaled Bland basis, exact primal reconstruction",
                    }));
                }
            } else {
                let norm = b.iter().map(Q::to_f64).sum::<f64>();
                if let Ok(result) = dual_certificate(
                    columns,
                    b,
                    &reduction,
                    &scaled,
                    &basis,
                    &factored,
                    "scaled Bland basis, exact dual reconstruction",
                ) {
                    if let Feasibility::Infeasible(ref proof) = result {
                        if -proof.inventory_dot.to_f64() > 1e-10 * norm {
                            return Ok(result);
                        }
                    }
                }
            }
        }
    }
    let (basis, factored) = simplex(&scaled.matrix, &scaled.rhs, artificial, n, None, check)?
        .ok_or_else(|| {
            uncertain("exact Phase-I reached rank or pivot limit after floating attempt")
        })?;
    if let Some(exact_amounts) =
        amounts_from_basis(&scaled, &reduction, &basis, &factored, columns.len())
    {
        let amounts = verify_primal(columns, b, &exact_amounts)?;
        return Ok(Feasibility::Feasible(FeasiblePoint {
            amounts,
            exact_amounts,
            reduction,
            provenance: "exact Phase-I fallback",
        }));
    }
    dual_certificate(
        columns,
        b,
        &reduction,
        &scaled,
        &basis,
        &factored,
        "exact Phase-I fallback",
    )
}

fn dual_certificate(
    columns: &[AtomColumn],
    b: &[Q; 7],
    reduction: &Reduction,
    scaled: &Scaled,
    basis: &[usize],
    factored: &Basis<Q>,
    provenance: &'static str,
) -> Result<Feasibility, Error> {
    let n = scaled.col_scale.len();
    if (0..n + scaled.rhs.len())
        .any(|j| artificial_cost(basis, factored, j, n, i64::from(j >= n)).is_negative())
    {
        return Err(uncertain("reconstructed Phase-I dual is not feasible"));
    }
    let mut y = std::array::from_fn(|_| Q::from(0));
    for (i, &r) in reduction.rows.iter().enumerate() {
        y[r] = &scaled.row_scale[i]
            * &artificial_cost(basis, factored, n + scaled.rhs.len() + i, n, 0);
    }
    certificate(columns, b, reduction, y, provenance)
}

/// Establish which columns can be strictly positive, without adding artificial support.
pub fn reachable_columns(
    columns: &[AtomColumn],
    b: &[Q; 7],
    point: &FeasiblePoint,
) -> Result<Vec<usize>, Error> {
    Ok(reachable_support(columns, b, point, &[], &|| Ok(()))?.columns)
}

pub(crate) struct ReachableSupport {
    pub columns: Vec<usize>,
    pub enriched: Vec<Q>,
}

pub(crate) fn reachable_support(
    columns: &[AtomColumn],
    b: &[Q; 7],
    point: &FeasiblePoint,
    gas_columns: &[usize],
    check: &dyn Fn() -> Result<(), Error>,
) -> Result<ReachableSupport, Error> {
    let reduction = reduce(columns, b);
    if point.exact_amounts.len() != columns.len() || point.exact_amounts.iter().any(Q::is_negative)
    {
        return Err(uncertain("invalid reachability witness"));
    }
    verify_primal(columns, b, &point.exact_amounts)?;
    let mut support = ReachableSupport {
        columns: Vec::new(),
        enriched: point.exact_amounts.clone(),
    };
    if reduction.rows.is_empty() {
        return Ok(support);
    }
    let scaled = Scaled::new(columns, b, &reduction);
    let n = scaled.col_scale.len();
    let m = scaled.rhs.len();
    let mut basis = None;
    let mut witnesses = 1;
    let mut have_gas = gas_columns.iter().any(|&j| !support.enriched[j].is_zero());
    for (j, &original) in reduction.columns.iter().enumerate() {
        check()?;
        if !point.exact_amounts[original].is_zero() {
            support.columns.push(original);
            continue;
        }
        if basis.is_none() {
            let (initial, _) = simplex(
                &scaled.matrix,
                &scaled.rhs,
                (n..n + m).collect(),
                n,
                None,
                check,
            )?
            .ok_or_else(|| uncertain("reachability Phase-I basis unavailable"))?;
            basis = Some(initial);
        }
        let (max_basis, factor) = simplex(
            &scaled.matrix,
            &scaled.rhs,
            basis.as_ref().unwrap().clone(),
            n,
            Some(j),
            check,
        )?
        .ok_or_else(|| uncertain("reachability pivot limit"))?;
        let witness = amounts_from_basis(&scaled, &reduction, &max_basis, &factor, columns.len())
            .ok_or_else(|| uncertain("reachability left the exact feasible face"))?;
        if !witness[original].is_zero() {
            support.columns.push(original);
            let adds_gas = !have_gas && gas_columns.iter().any(|&k| !witness[k].is_zero());
            if n <= 64 || adds_gas {
                for (total, amount) in support.enriched.iter_mut().zip(witness) {
                    *total = &*total + &amount;
                }
                witnesses += 1;
                have_gas |= adds_gas;
            }
        }
    }
    for amount in &mut support.enriched {
        *amount = &*amount / &Q::from(witnesses);
    }
    verify_primal(columns, b, &support.enriched)?;
    Ok(support)
}
