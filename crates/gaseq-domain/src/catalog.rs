//! Reader for the locked, self-contained block-YAML thermo catalog schema.
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;

use crate::thermo::{evaluate_nasa7, temperature_domain, temperature_limits};
use crate::{
    Catalog, CatalogSpecies, Element, Eos, Error, ErrorKind, MolarMass, Pressure, Temperature,
};

pub const MAX_CATALOG_BYTES: usize = 32 * 1024 * 1024;

pub const ELEMENTS: [Element; 7] = [
    Element::C,
    Element::H,
    Element::O,
    Element::N,
    Element::S,
    Element::Ar,
    Element::He,
];

pub fn atomic_weight(element: Element) -> f64 {
    match element {
        Element::C => 12.011,
        Element::H => 1.008,
        Element::O => 15.999,
        Element::N => 14.007,
        Element::S => 32.06,
        Element::Ar => 39.95,
        Element::He => 4.002602,
    }
}

#[derive(Clone, Debug)]
pub struct ThermoCatalog {
    pub catalog: Catalog,
    pub phase_id: String,
    pub default_temperature: Temperature,
    pub default_pressure: Pressure,
    pub default_mole_fractions: BTreeMap<String, f64>,
    pub condensed_density: Option<f64>,
    pub source_hash: String,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidInput, message)
}

#[derive(Debug)]
enum Node<'a> {
    Scalar(&'a str),
    Map(BTreeMap<&'a str, Node<'a>>),
    Seq(Vec<Node<'a>>),
}

impl<'a> Node<'a> {
    fn field(&self, key: &str) -> Result<&Self, Error> {
        self.map()?
            .get(key)
            .ok_or_else(|| invalid(format!("missing YAML field {key}")))
    }

    fn map(&self) -> Result<&BTreeMap<&'a str, Self>, Error> {
        match self {
            Self::Map(map) => Ok(map),
            _ => Err(invalid("expected YAML mapping")),
        }
    }

    fn keys(&self, allowed: &[&str]) -> Result<(), Error> {
        for key in self.map()?.keys() {
            if !allowed.contains(key) {
                return Err(invalid(format!("unsupported YAML field {key}")));
            }
        }
        Ok(())
    }

    fn seq(&self) -> Result<&[Self], Error> {
        match self {
            Self::Seq(seq) => Ok(seq),
            _ => Err(invalid("expected YAML sequence")),
        }
    }

    fn scalar(&self) -> Result<&'a str, Error> {
        match self {
            Self::Scalar(value) => Ok(value),
            _ => Err(invalid("expected YAML scalar")),
        }
    }

    fn number(&self) -> Result<f64, Error> {
        finite_number(self.scalar()?)
    }
}

fn finite_number(value: &str) -> Result<f64, Error> {
    value
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| invalid(format!("invalid finite number {value}")))
}

fn scalar(value: &str) -> Result<&str, Error> {
    if let Some(quote) = value
        .as_bytes()
        .first()
        .filter(|&&ch| ch == b'\'' || ch == b'"')
    {
        let inner = value
            .get(1..value.len() - 1)
            .ok_or_else(|| invalid("unterminated quote"))?;
        if value.as_bytes().last() != Some(quote)
            || inner.as_bytes().contains(quote)
            || inner.contains('\\')
        {
            return Err(invalid("unsupported quoted scalar"));
        }
        return Ok(inner);
    }
    if value.is_empty()
        || value.starts_with(['&', '*', '!', '[', '{', '|', '>', '%', '@', '`'])
        || value.contains(": ")
        || matches!(value, "---" | "...")
    {
        return Err(invalid("unsupported YAML scalar, alias or directive"));
    }
    Ok(value)
}

fn uncomment(line: &str) -> &str {
    let mut quote = None;
    let mut previous = ' ';
    for (offset, ch) in line.char_indices() {
        if quote == Some(ch) {
            quote = None;
        } else if quote.is_none() {
            if ch == '#' && previous.is_whitespace() {
                return &line[..offset];
            }
            if matches!(ch, '\'' | '"') && previous.is_whitespace() {
                quote = Some(ch);
            }
        }
        previous = ch;
    }
    line
}

fn tokenize(source: &str) -> Result<Vec<(usize, &str)>, Error> {
    let mut lines = Vec::new();
    for line in source.lines() {
        let line = uncomment(line).trim_end();
        if line.is_empty() {
            continue;
        }
        let mut body = line.trim_start_matches(' ');
        if body.starts_with('\t') {
            return Err(invalid("tab indentation in YAML"));
        }
        let mut indent = line.len() - body.len();
        // A dash followed by a compact collection starts a nested block at its own column.
        while let Some(rest) = body.strip_prefix("- ") {
            lines.push((indent, "-"));
            let next = rest.trim_start_matches(' ');
            indent += body.len() - next.len();
            body = next;
        }
        lines.push((indent, body));
    }
    Ok(lines)
}

fn mapping_entry(body: &str) -> Option<(&str, &str)> {
    body.split_once(": ")
        .or_else(|| body.strip_suffix(':').map(|key| (key, "")))
}

fn parse_block<'a>(
    lines: &[(usize, &'a str)],
    cursor: &mut usize,
    depth: usize,
) -> Result<Node<'a>, Error> {
    if depth >= 64 {
        return Err(invalid("YAML exceeds depth limit 64"));
    }
    let (indent, first) = lines[*cursor];
    if first == "-" {
        let mut entries = Vec::new();
        while lines.get(*cursor) == Some(&(indent, "-")) {
            *cursor += 1;
            entries.push(parse_child(lines, cursor, indent, depth)?);
        }
        Ok(Node::Seq(entries))
    } else if mapping_entry(first).is_some() {
        let mut entries = BTreeMap::new();
        while let Some(&(column, body)) = lines.get(*cursor) {
            if column != indent {
                break;
            }
            let (key, value) =
                mapping_entry(body).ok_or_else(|| invalid("expected mapping entry"))?;
            let key = scalar(key)?;
            if matches!(
                key,
                "reactions" | "kinetics" | "<<" | "adjacent-phases" | "transport" | "extensions"
            ) {
                return Err(invalid(format!("forbidden YAML section {key}")));
            }
            *cursor += 1;
            let value = if value.is_empty() {
                parse_child(lines, cursor, indent, depth)?
            } else {
                Node::Scalar(scalar(value.trim_start())?)
            };
            if entries.insert(key, value).is_some() {
                return Err(invalid(format!("duplicate YAML key {key}")));
            }
        }
        Ok(Node::Map(entries))
    } else {
        *cursor += 1;
        Ok(Node::Scalar(scalar(first)?))
    }
}

fn parse_child<'a>(
    lines: &[(usize, &'a str)],
    cursor: &mut usize,
    parent: usize,
    depth: usize,
) -> Result<Node<'a>, Error> {
    if lines
        .get(*cursor)
        .is_some_and(|&(column, _)| column > parent)
    {
        parse_block(lines, cursor, depth + 1)
    } else {
        Err(invalid("missing nested YAML value"))
    }
}

impl ThermoCatalog {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        let id = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| invalid("invalid catalog filename"))?;
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|file| {
                file.take(MAX_CATALOG_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
            })
            .map_err(|e| Error::new(ErrorKind::DataMismatch, format!("{}: {e}", path.display())))?;
        Self::parse(id, &bytes)
    }

    pub fn parse_verified(id: &str, bytes: &[u8], expected_sha256: &str) -> Result<Self, Error> {
        let catalog = Self::parse(id, bytes)?;
        if catalog.catalog.hash != expected_sha256 {
            return Err(Error::new(
                ErrorKind::DataMismatch,
                format!("catalog hash differs for {id}"),
            ));
        }
        Ok(catalog)
    }

    pub fn parse(id: &str, bytes: &[u8]) -> Result<Self, Error> {
        let root = Self::catalog_document(bytes)?;
        let [phase] = root.field("phases")?.seq()? else {
            return Err(invalid("expected exactly one self-contained bulk phase"));
        };
        Self::parse_phase(
            id,
            bytes,
            &root,
            phase,
            root.field("species")?.seq()?.iter(),
        )
    }

    /// Parse a self-contained catalog comprising an ideal gas and a pure graphite phase.
    pub fn parse_graphite_catalog(id: &str, bytes: &[u8]) -> Result<(Self, Self), Error> {
        let root = Self::catalog_document(bytes)?;
        let [gas, solid] = root.field("phases")?.seq()? else {
            return Err(invalid("expected one gas phase and one graphite phase"));
        };
        let solid_ids = solid.field("species")?.seq()?;
        if !matches!(solid_ids, [Node::Scalar("C(gr)")]) {
            return Err(invalid("expected pure C(gr)"));
        }
        let mut partitions = [Vec::new(), Vec::new()];
        for entry in root.field("species")?.seq()? {
            let is_solid = entry.field("name")?.scalar()? == "C(gr)";
            partitions[usize::from(is_solid)].push(entry);
        }
        let mut gas = Self::parse_phase(id, bytes, &root, gas, partitions[0].iter().copied())?;
        let solid = Self::parse_phase(id, bytes, &root, solid, partitions[1].iter().copied())?;
        if gas.catalog.eos != Eos::IdealGas
            || solid.catalog.eos != Eos::Catalog
            || gas.phase_id == solid.phase_id
            || solid.catalog.species[0].atoms != BTreeMap::from([(Element::C, 1)])
        {
            return Err(invalid(
                "expected distinct ideal-gas and pure graphite phases",
            ));
        }
        gas.catalog
            .species
            .extend_from_slice(&solid.catalog.species);
        Ok((gas, solid))
    }

    fn catalog_document(bytes: &[u8]) -> Result<Node<'_>, Error> {
        if bytes.len() > MAX_CATALOG_BYTES {
            return Err(Error::new(
                ErrorKind::ResourceLimit,
                "catalog exceeds 32 MiB",
            ));
        }
        let source = std::str::from_utf8(bytes).map_err(|_| invalid("catalog must be UTF-8"))?;
        let lines = tokenize(source)?;
        if !lines.first().is_some_and(|(indent, _)| *indent == 0) {
            return Err(invalid("expected root YAML mapping"));
        }
        let mut cursor = 0;
        let root = parse_block(&lines, &mut cursor, 0)?;
        if cursor != lines.len() {
            return Err(invalid("unconsumed YAML contents"));
        }
        root.keys(&[
            "description",
            "generator",
            "cantera-version",
            "source-sha256",
            "phases",
            "species",
        ])?;
        Ok(root)
    }

    fn parse_phase<'a, 'node>(
        id: &str,
        bytes: &[u8],
        root: &Node<'a>,
        phase: &Node<'a>,
        records: impl Iterator<Item = &'node Node<'a>>,
    ) -> Result<Self, Error>
    where
        'a: 'node,
    {
        let source_hash = root.field("source-sha256")?.scalar()?;
        if source_hash.len() != 64 || !source_hash.bytes().all(|ch| ch.is_ascii_hexdigit()) {
            return Err(invalid("invalid source SHA-256"));
        }
        phase.keys(&["name", "thermo", "elements", "species", "state"])?;
        let phase_id = phase.field("name")?.scalar()?;
        let eos = match phase.field("thermo")?.scalar()? {
            "ideal-gas" => Eos::IdealGas,
            "fixed-stoichiometry" => Eos::Catalog,
            other => return Err(invalid(format!("unsupported phase model {other}"))),
        };
        let mut elements = BTreeSet::new();
        for value in phase.field("elements")?.seq()? {
            if !elements.insert(Element::try_from(value.scalar()?)?) {
                return Err(invalid("duplicate phase element"));
            }
        }
        let mut definitions = BTreeMap::new();
        let mut names = BTreeSet::new();
        let mut condensed_density = None;
        for record in records {
            record.keys(&["name", "composition", "thermo", "equation-of-state", "note"])?;
            let name = record.field("name")?.scalar()?;
            if name.is_empty() || !names.insert(name.to_ascii_uppercase()) {
                return Err(invalid(format!("empty or colliding species ID {name}")));
            }
            let mut atoms = BTreeMap::new();
            for (&element, value) in record.field("composition")?.map()? {
                let element = Element::try_from(element)?;
                let count = value
                    .scalar()?
                    .parse::<u32>()
                    .map_err(|_| invalid("expected unsigned integer atom count"))?;
                if !elements.contains(&element) || count == 0 {
                    return Err(invalid(format!(
                        "invalid atom count or undeclared element in {name}"
                    )));
                }
                atoms.insert(element, count);
            }
            if atoms.is_empty() {
                return Err(invalid(format!("empty composition for {name}")));
            }
            let molecular_weight = MolarMass::new(
                atoms
                    .iter()
                    .map(|(&e, &n)| atomic_weight(e) * f64::from(n))
                    .sum(),
            )?;
            let thermo = record.field("thermo")?;
            thermo.keys(&[
                "model",
                "temperature-ranges",
                "data",
                "reference-pressure",
                "note",
            ])?;
            let ranges = thermo
                .field("temperature-ranges")?
                .seq()?
                .iter()
                .map(|value| Temperature::new(value.number()?))
                .collect::<Result<Vec<_>, _>>()?;
            let mut coefficients = Vec::new();
            for row in thermo.field("data")?.seq()? {
                let row = row.seq()?;
                if row.len() != 7 {
                    return Err(invalid(format!(
                        "expected seven coefficients per NASA7 segment for {name}"
                    )));
                }
                for value in row {
                    coefficients.push(value.number()?);
                }
            }
            let reference_pressure = Pressure::new(thermo.field("reference-pressure")?.number()?)?;
            let entry = CatalogSpecies {
                phase: phase_id.into(),
                id: name.into(),
                raw_name: name.into(),
                label: name.into(),
                atoms,
                molecular_weight,
                thermo_model: thermo.field("model")?.scalar()?.into(),
                ranges,
                reference_pressure,
                coefficients,
                source: source_hash.into(),
                license: "BSD-3-Clause".into(),
            };
            let volume = if eos == Eos::Catalog {
                let model = record.field("equation-of-state")?;
                model.keys(&["model", "density"])?;
                if model.field("model")?.scalar()? != "constant-volume" {
                    return Err(invalid("unsupported condensed EOS"));
                }
                let density = model
                    .field("density")?
                    .scalar()?
                    .strip_suffix(" kg/m^3")
                    .ok_or_else(|| invalid("expected density in kg/m^3"))
                    .and_then(finite_number)?;
                if density <= 0.0 || condensed_density.replace(density).is_some() {
                    return Err(invalid(
                        "expected one pure condensed species and positive density",
                    ));
                }
                Some(entry.molecular_weight.si() / density)
            } else {
                if record.map()?.contains_key("equation-of-state") {
                    return Err(invalid("unexpected per-species EOS in ideal gas"));
                }
                None
            };
            let [low, _, high] = crate::thermo::species_range(&entry)?;
            evaluate_nasa7(&entry, low, volume)?;
            evaluate_nasa7(&entry, high, volume)?;
            definitions.insert(name, entry);
        }
        let species = phase
            .field("species")?
            .seq()?
            .iter()
            .map(|name| {
                let name = name.scalar()?;
                definitions
                    .remove(name)
                    .ok_or_else(|| invalid(format!("unknown or repeated phase species {name}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if !definitions.is_empty() {
            return Err(invalid("unlisted species definitions"));
        }
        let domain = temperature_limits(&species)?;
        let bounds = (
            Temperature::new(domain.lower)?,
            Temperature::new(domain.upper)?,
        );
        let state = phase.field("state")?;
        state.keys(&["T", "P", "X"])?;
        let default_temperature = Temperature::new(state.field("T")?.number()?)?;
        let default_pressure = Pressure::new(state.field("P")?.number()?)?;
        if default_temperature.si() <= 0.0 || default_pressure.si() <= 0.0 {
            return Err(invalid("invalid default T/P"));
        }
        let mut default_mole_fractions = BTreeMap::new();
        if let Some(fractions) = state.map()?.get("X") {
            for (&name, value) in fractions.map()? {
                let value = value.number()?;
                let record = species
                    .iter()
                    .find(|record| record.id == name)
                    .ok_or_else(|| invalid(format!("unknown default-state species {name}")))?;
                if value < 0.0 {
                    return Err(invalid("negative default-state fraction"));
                }
                if value > 0.0 {
                    temperature_domain([record])?.check(default_temperature.si())?;
                }
                default_mole_fractions.insert(name.into(), value);
            }
        } else if let [record] = species.as_slice() {
            temperature_domain([record])?.check(default_temperature.si())?;
            default_mole_fractions.insert(record.id.clone(), 1.0);
        }
        let total = default_mole_fractions.values().sum::<f64>();
        if !total.is_finite() || total <= 0.0 {
            return Err(invalid("default state has no finite positive composition"));
        }
        for value in default_mole_fractions.values_mut() {
            *value /= total;
        }
        Ok(Self {
            catalog: Catalog {
                id: id.into(),
                hash: crate::sha256::hex_digest(bytes),
                dependencies: Vec::new(),
                species,
                eos,
                bounds,
            },
            phase_id: phase_id.into(),
            default_temperature,
            default_pressure,
            default_mole_fractions,
            condensed_density,
            source_hash: source_hash.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsed_graphite_catalog_preserves_standalone_thermo_coefficients() {
        let gas = ThermoCatalog::parse(
            "gas",
            include_bytes!("../../../data/catalogs/nasa21_gas.yaml"),
        )
        .unwrap();
        let (combined, graphite) = ThermoCatalog::parse_graphite_catalog(
            "w9",
            include_bytes!("../../../data/catalogs/nasa_gas_graphite_23.yaml"),
        )
        .unwrap();
        assert_eq!(combined.catalog.species.len(), 23);
        for (original, copy) in gas.catalog.species.iter().zip(&combined.catalog.species) {
            assert_eq!(original.id, copy.id);
            assert_eq!(original.coefficients, copy.coefficients);
            assert_eq!(
                original.reference_pressure.si(),
                copy.reference_pressure.si()
            );
        }
        assert_eq!(combined.catalog.species[21].id, "C3H8");
        assert_eq!(graphite.condensed_density, Some(2160.0));
        assert_eq!(graphite.catalog.species[0].id, "C(gr)");
    }
}
