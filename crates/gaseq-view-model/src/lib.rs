use gaseq_domain::{Error, MixtureState, Unit};

pub fn display_si(value: f64, unit: Unit, digits: usize) -> String {
    format!("{:.*} {}", digits, unit.from_si(value), unit.symbol())
}

pub fn parse_to_si(input: &str, unit: Unit) -> Result<f64, Error> {
    let value = input.trim().parse::<f64>().map_err(|_| {
        Error::new(
            gaseq_domain::ErrorKind::InvalidInput,
            "expected a numeric value",
        )
    })?;
    unit.to_si(value)
}

#[derive(Debug, PartialEq, Eq)]
pub struct StateDisplay {
    pub temperature: String,
    pub pressure: String,
}

pub fn state_display(state: &MixtureState) -> StateDisplay {
    StateDisplay {
        temperature: display_si(state.temperature.si(), Unit::Kelvin, 2),
        pressure: display_si(state.pressure.si(), Unit::Bar, 5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_round_trip_preserves_value() {
        let si = parse_to_si(" 1.01325 ", Unit::Bar).unwrap();
        assert_eq!(display_si(si, Unit::Bar, 5), "1.01325 bar");
    }

    #[test]
    fn temperature_format_and_invalid_input() {
        assert_eq!(display_si(273.15, Unit::Celsius, 2), "0.00 °C");
        assert!(parse_to_si("inf", Unit::Kelvin).is_err());
        assert!(parse_to_si("bad", Unit::Kelvin).is_err());
    }
}
