use crate::{CatalogSpecies, Error, ErrorKind, GAS_CONSTANT_SI};

#[derive(Clone, Copy, Debug)]
pub struct ThermoValues {
    pub cp_molar: f64,
    pub h_molar: f64,
    pub s_molar_std: f64,
    pub g_molar_std: f64,
    pub u_molar: f64,
    pub derivative_interior: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct TemperatureDomain<'a> {
    pub lower: f64,
    pub upper: f64,
    pub lower_species: &'a str,
    pub upper_species: &'a str,
}

impl TemperatureDomain<'_> {
    pub fn check(self, temperature: f64) -> Result<(), Error> {
        if self.lower <= temperature && temperature <= self.upper {
            Ok(())
        } else {
            Err(Error::new(
                ErrorKind::OutOfRange,
                format!(
                    "T={temperature} K outside [{}, {}] K, limited by {} and {}",
                    self.lower, self.upper, self.lower_species, self.upper_species
                ),
            ))
        }
    }
}

pub fn species_range(species: &CatalogSpecies) -> Result<[f64; 3], Error> {
    let ranges: Vec<_> = species.ranges.iter().map(|t| t.si()).collect();
    match ranges.as_slice() {
        &[low, high] if 0.0 < low && low < high => Ok([low, high, high]),
        &[low, mid, high] if 0.0 < low && low < mid && mid < high => Ok([low, mid, high]),
        _ => Err(Error::new(
            ErrorKind::InvalidInput,
            format!("invalid NASA7 range for {}", species.id),
        )),
    }
}

pub fn temperature_domain<'a>(
    species: impl IntoIterator<Item = &'a CatalogSpecies>,
) -> Result<TemperatureDomain<'a>, Error> {
    let result = temperature_limits(species)?;
    result.check(result.lower)?;
    Ok(result)
}

pub(crate) fn temperature_limits<'a>(
    species: impl IntoIterator<Item = &'a CatalogSpecies>,
) -> Result<TemperatureDomain<'a>, Error> {
    let mut species = species.into_iter();
    let first = species
        .next()
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "empty temperature domain"))?;
    let [lower, _, upper] = species_range(first)?;
    let mut result = TemperatureDomain {
        lower,
        upper,
        lower_species: &first.id,
        upper_species: &first.id,
    };
    for record in species {
        let [lower, _, upper] = species_range(record)?;
        if lower > result.lower {
            result.lower = lower;
            result.lower_species = &record.id;
        }
        if upper < result.upper {
            result.upper = upper;
            result.upper_species = &record.id;
        }
    }
    Ok(result)
}

pub fn preflight_temperature<'a>(
    feed: impl IntoIterator<Item = (&'a CatalogSpecies, f64)>,
    t1: f64,
    products: impl IntoIterator<Item = &'a CatalogSpecies>,
) -> Result<TemperatureDomain<'a>, Error> {
    let feed = feed
        .into_iter()
        .filter_map(|(species, amount)| (amount > 0.0).then_some(species));
    temperature_domain(feed)?.check(t1)?;
    temperature_domain(products)
}

pub fn evaluate_nasa7(
    species: &CatalogSpecies,
    t: f64,
    molar_volume: Option<f64>,
) -> Result<ThermoValues, Error> {
    if species.thermo_model != "NASA7"
        || species.coefficients.len() != 7 * species.ranges.len().saturating_sub(1)
        || species.coefficients.iter().any(|x| !x.is_finite())
        || species.reference_pressure.si() <= 0.0
    {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            format!("invalid NASA7 record {}", species.id),
        ));
    }
    let [low, mid, high] = species_range(species)?;
    temperature_domain([species])?.check(t)?;
    let offset = if t <= mid { 0 } else { 7 };
    let [a, b, c, d, e, f, g]: [f64; 7] =
        species.coefficients[offset..offset + 7].try_into().unwrap();
    let r = GAS_CONSTANT_SI;
    let cp = r * (a + t * (b + t * (c + t * (d + t * e))));
    let h = r * (f + t * (a + t * (b / 2.0 + t * (c / 3.0 + t * (d / 4.0 + t * e / 5.0)))));
    let s = r * (a * t.ln() + t * (b + t * (c / 2.0 + t * (d / 3.0 + t * e / 4.0))) + g);
    let pv = match molar_volume {
        Some(v) if v.is_finite() && v > 0.0 => species.reference_pressure.si() * v,
        Some(_) => {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "invalid condensed molar volume",
            ));
        }
        None => r * t,
    };
    let result = ThermoValues {
        cp_molar: cp,
        h_molar: h,
        s_molar_std: s,
        g_molar_std: h - t * s,
        u_molar: h - pv,
        derivative_interior: t > low && t < high && t != mid,
    };
    if [cp, h, s, result.g_molar_std, result.u_molar]
        .iter()
        .any(|x| !x.is_finite())
    {
        return Err(Error::new(ErrorKind::OutOfRange, "non-finite NASA7 result"));
    }
    Ok(result)
}
