use crate::{ApiResult, Problem, timestamp, utc};
use anyhow::Result;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::OnceLock};

pub struct Contract {
    pub spec: Value,
    validators: HashMap<&'static str, jsonschema::Validator>,
}

impl Contract {
    pub fn publisher() -> Result<&'static Self> {
        static PUBLISHER: OnceLock<Result<Contract>> = OnceLock::new();
        PUBLISHER
            .get_or_init(Self::compile)
            .as_ref()
            .map_err(|error| anyhow::anyhow!("{error:#}"))
    }

    pub fn reader_spec() -> Result<Value> {
        Ok(serde_json::from_str(include_str!("../contracts/reader.json"))?)
    }

    fn compile() -> Result<Self> {
        let document = include_str!("../contracts/publisher.json");
        let spec = serde_json::from_str(document)?;
        let mut validators = HashMap::new();
        let schema: Value =
            serde_json::from_str(&document.replace("#/components/schemas/", "#/$defs/"))?;
        for name in [
            "Article",
            "Alias",
            "Withdrawal",
            "EditionInput",
            "LiveInput",
            "BriefingInput",
        ] {
            let root = json!({"$schema":"https://json-schema.org/draft/2020-12/schema",
                "$ref":format!("#/$defs/{name}"), "$defs":schema["components"]["schemas"]});
            validators.insert(
                name,
                jsonschema::options()
                    .should_validate_formats(true)
                    .build(&root)
                    .map_err(|err| anyhow::anyhow!("Invalid {name} schema: {err}"))?,
            );
        }
        Ok(Self { spec, validators })
    }

    pub fn normalize(&self, name: &str, mut data: Value) -> ApiResult<Value> {
        if !self.validators[name].is_valid(&data) {
            return Err(Problem::invalid());
        }
        let schemas = &self.spec["components"]["schemas"];
        normalize(&mut data, &schemas[name], schemas)?;
        if !self.validators[name].is_valid(&data) {
            return Err(Problem::invalid());
        }
        Ok(data)
    }
}

fn normalize(value: &mut Value, schema: &Value, schemas: &Value) -> ApiResult<()> {
    if value.is_null() {
        return Ok(());
    }
    if let Some(reference) = schema["$ref"].as_str() {
        return normalize(
            value,
            &schemas[reference.rsplit('/').next().unwrap()],
            schemas,
        );
    }
    if let Some(alternatives) = schema["anyOf"].as_array() {
        if let Some(non_null) = alternatives.iter().find(|option| option["type"] != "null") {
            return normalize(value, non_null, schemas);
        }
    }
    if schema["format"] == "date-time" {
        *value = json!(timestamp(utc(value)?));
    } else if schema["format"] == "uri" {
        let parsed = url::Url::parse(value.as_str().ok_or_else(Problem::invalid)?)
            .map_err(|_| Problem::invalid())?;
        if !matches!(parsed.scheme(), "https" | "http") || parsed.host_str().is_none() {
            return Err(Problem::invalid());
        }
        *value = json!(parsed.as_str());
    } else if let Some(object) = value.as_object_mut() {
        if let Some(properties) = schema["properties"].as_object() {
            for (key, child) in properties {
                let required = schema["required"]
                    .as_array()
                    .is_some_and(|keys| keys.iter().any(|item| item == key));
                // These optional fields may be absent from stored article revisions.
                if !required
                    && !object.contains_key(key)
                    && !matches!(key.as_str(), "inlineMedia" | "paragraphCitations")
                {
                    object.insert(
                        key.clone(),
                        if key == "corrections" || key == "relatedArticleIds" {
                            json!([])
                        } else {
                            Value::Null
                        },
                    );
                }
                if let Some(item) = object.get_mut(key) {
                    normalize(item, child, schemas)?;
                }
            }
        } else if schema["additionalProperties"].is_object() {
            for item in object.values_mut() {
                normalize(item, &schema["additionalProperties"], schemas)?;
            }
        }
    } else if let Some(items) = value.as_array_mut() {
        for item in items {
            normalize(item, &schema["items"], schemas)?;
        }
    } else if schema["type"] == "string" {
        if schema["minLength"] == 1 || schema["maxLength"] == 100_000 {
            *value = json!(value.as_str().ok_or_else(Problem::invalid)?.trim());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publisher_uses_the_exported_contract() {
        let contract = Contract::publisher().unwrap();
        assert!(
            contract
                .normalize("Alias", json!({"articleId":"article-1"}))
                .is_ok()
        );
        assert!(
            contract
                .normalize("Alias", json!({"articleId":"bad path"}))
                .is_err()
        );
        assert!(
            contract
                .normalize("Alias", json!({"articleId":"article-1","unknown":true}))
                .is_err()
        );
        let briefing = contract
            .normalize(
                "BriefingInput",
                json!({
                    "id":"sample", "revision":1, "updatedAt":"2026-12-06T17:30:00+05:30",
                    "items":[{"id":"item","headline":"  Example headline  ","summary":"Example"}]
                }),
            )
            .unwrap();
        assert_eq!(briefing["updatedAt"], "2026-12-06T12:00:00Z");
        assert_eq!(briefing["items"][0]["headline"], "Example headline");
        assert!(briefing["items"][0]["target"].is_null());
    }
}
