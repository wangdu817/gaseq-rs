use gaseq_app::project::ProjectCodec;
use gaseq_domain::{Error, ErrorKind};
use serde_json::Value;

pub struct DesktopProject;

fn invalid(message: impl ToString) -> Error {
    Error::new(ErrorKind::InvalidInput, message.to_string())
}

impl ProjectCodec for DesktopProject {
    type Document = Value;

    fn decode(&self, input: &str) -> Result<Value, Error> {
        let mut value: Value = serde_json::from_str(input).map_err(invalid)?;
        if value["schema_version"] == "2.0" {
            let doc = gaseq_thermo_db::load_project_json(input).map_err(invalid)?;
            if doc.catalog_hash != doc.provenance.merged_catalog_hash {
                return Err(invalid("Project provenance and catalog hashes differ"));
            }
            value["_desktop_original_schema"] = "2.0".into();
        }
        Ok(value)
    }

    fn encode(&self, value: &Value) -> Result<Vec<u8>, Error> {
        serde_json::to_vec_pretty(value).map_err(invalid)
    }

    fn schema<'a>(&self, value: &'a Value) -> &'a str {
        match value["schema_version"].as_str() {
            Some("1.0" | "2.0") => "1.0",
            Some(other) => other,
            None => "",
        }
    }

    fn catalog_hash<'a>(&self, value: &'a Value) -> Option<&'a str> {
        value["catalog_hash"].as_str()
    }
}

pub fn upgrade(document: Value, catalog: &str, options: Value) -> Result<Value, String> {
    let (provenance, names) = crate::database::provenance(catalog)?;
    let native_hash = document["catalog_hash"].clone();
    let mut upgraded =
        gaseq_thermo_db::load_project_json(&document.to_string()).map_err(|e| e.to_string())?;
    upgraded.provenance = provenance;
    let mut value: Value = serde_json::from_str(
        &gaseq_thermo_db::save_project_json_v2(&upgraded).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    value["native_catalog_hash"] = native_hash;
    value["solver_species"] = serde_json::json!(names);
    value["advanced"] = options;
    Ok(value)
}

pub fn bind(input: &str, default: &str) -> Result<(Value, String), String> {
    let mut doc = DesktopProject.decode(input).map_err(|e| e.to_string())?;
    let mut catalog = default.to_string();
    if doc["schema_version"] == "2.0" {
        let parsed = gaseq_thermo_db::load_project_json(input).map_err(|e| e.to_string())?;
        let species =
            serde_json::from_value(doc["solver_species"].clone()).map_err(|e| e.to_string())?;
        catalog = crate::database::restore(&parsed, species)?;
        doc["schema_version"] = "1.0".into();
        doc["catalog_hash"] = doc["native_catalog_hash"].clone();
    } else if doc["schema_version"] == "1.0" {
        // Match another locked builtin if a historical project identifies it.
        if let Some(id) = doc["catalog_id"].as_str() {
            if let Ok((candidate, _, _)) = crate::engine::load_catalog_raw(id) {
                if doc["catalog_hash"] == candidate.catalog.hash {
                    catalog = id.into();
                }
            }
        }
    }
    Ok((doc, catalog))
}
