use crate::{Error, ErrorKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Kelvin,
    Celsius,
    Pascal,
    Bar,
    Atmosphere,
    Megapascal,
    Mole,
    Kilomole,
    JoulePerKg,
    KilojoulePerKg,
}

impl Unit {
    pub fn to_si(self, value: f64) -> Result<f64, Error> {
        let si = match self {
            Self::Celsius => value + 273.15,
            Self::Bar => value * 100_000.0,
            Self::Atmosphere => value * 101_325.0,
            Self::Megapascal => value * 1_000_000.0,
            Self::Mole => value * 1e-3,
            Self::KilojoulePerKg => value * 1000.0,
            _ => value,
        };
        if si.is_finite() {
            Ok(si)
        } else {
            Err(Error::new(
                ErrorKind::InvalidInput,
                "non-finite converted value",
            ))
        }
    }

    pub fn from_si(self, si: f64) -> f64 {
        match self {
            Self::Celsius => si - 273.15,
            Self::Bar => si / 100_000.0,
            Self::Atmosphere => si / 101_325.0,
            Self::Megapascal => si / 1_000_000.0,
            Self::Mole => si * 1000.0,
            Self::KilojoulePerKg => si / 1000.0,
            _ => si,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Kelvin => "K",
            Self::Celsius => "°C",
            Self::Pascal => "Pa",
            Self::Bar => "bar",
            Self::Atmosphere => "atm",
            Self::Megapascal => "MPa",
            Self::Mole => "mol",
            Self::Kilomole => "kmol",
            Self::JoulePerKg => "J/kg",
            Self::KilojoulePerKg => "kJ/kg",
        }
    }
}

pub const GAS_CONSTANT_SI: f64 = 8314.46261815324;

/// Convert standard molar entropy between ideal-gas reference pressures.
pub fn ideal_gas_reference_entropy(s: f64, old: f64, new: f64) -> Result<f64, Error> {
    if ![s, old, new].iter().all(|x| x.is_finite()) || old <= 0.0 || new <= 0.0 {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "invalid ideal-gas reference state",
        ));
    }
    let ratio = new / old;
    let ln_ratio = if ratio.is_normal() {
        ratio.ln()
    } else {
        new.ln() - old.ln()
    };
    let adjusted = s - GAS_CONSTANT_SI * ln_ratio;
    if adjusted.is_finite() {
        Ok(adjusted)
    } else {
        Err(Error::new(
            ErrorKind::InvalidInput,
            "non-finite converted entropy",
        ))
    }
}
