mod fs;
mod generator;
mod schema;
mod token_stream;

use crate::generator::{generate_client, generate_modules, generate_records, generate_schemas};
use atrium_lex::LexiconDoc;
use itertools::Itertools;
use serde_json::{from_str, Value};
use std::collections::HashMap;
use std::error::Error;
use std::fmt::Display;
use std::path::{Path, PathBuf};

pub fn genapi(
    lexdirs: &[impl AsRef<Path>],
    outdir: impl AsRef<Path>,
    namespaces: &[(&str, Option<&str>)],
) -> Result<Vec<impl AsRef<Path>>, Box<dyn Error>> {
    let outdir = canonicalize(outdir.as_ref())?;
    let mut schemas = Vec::new();
    let mut sources = HashMap::new();
    for lexdir in lexdirs {
        for path in fs::find_schemas(&canonicalize(lexdir.as_ref())?)? {
            let path = path.as_ref();
            let text = std::fs::read_to_string(path).map_err(|e| context(path, e))?;
            let value = from_str::<Value>(&text).map_err(|e| context(path, e))?;
            let Some(id) = value.get("id").and_then(Value::as_str) else {
                return Err(context(path, "missing lexicon `id`").into());
            };
            // Schemas outside the generated namespaces (e.g. `network.bsky`) are not parsed as
            // lexicon documents, so definitions atrium-lex does not know cannot stop the generation.
            // They still have to be valid JSON with an `id`.
            if !namespaces.iter().any(|(prefix, _)| id.starts_with(prefix)) {
                continue;
            }
            // The same NSID read twice would silently overwrite one generated module with the
            // other and duplicate its `KnownRecord` variant, so refuse to pick one.
            if let Some(other) = sources.insert(id.to_string(), path.to_path_buf()) {
                return Err(if other == path {
                    context(path, "read twice, the lexicon directories overlap")
                } else {
                    format!(
                        "lexicon `{id}` is defined in both {} and {}",
                        other.display(),
                        path.display()
                    )
                }
                .into());
            }
            // Parse the text rather than `value`, so that errors keep their line and column.
            schemas.push(from_str::<LexiconDoc>(&text).map_err(|e| context(path, e))?);
        }
    }
    // A namespace generated from nothing would vanish from `client.rs` and `record.rs` while its
    // modules stay in place, so it is an error before anything is written.
    if let Some((prefix, _)) = namespaces
        .iter()
        .find(|(prefix, _)| !schemas.iter().any(|schema| schema.id.starts_with(prefix)))
    {
        return Err(format!("no `{prefix}` lexicons found in the lexicon directories").into());
    }
    // Register record NSIDs so refs to a record's `#main` resolve to `Record`, not `Main`.
    let record_nsids = schemas
        .iter()
        .filter(|schema| {
            matches!(schema.defs.get("main"), Some(atrium_lex::lexicon::LexUserType::Record(_)))
        })
        .map(|schema| schema.id.clone())
        .collect::<std::collections::HashSet<_>>();
    token_stream::set_record_nsids(record_nsids);
    let mut results = Vec::new();
    for &(prefix, _) in namespaces {
        let targets = schemas.iter().filter(|schema| schema.id.starts_with(prefix)).collect_vec();
        results.extend(gen(&outdir, &targets)?);
    }
    results.push(generate_records(&outdir, &schemas, namespaces)?);
    results.push(generate_client(&outdir, &schemas, namespaces)?);
    results.extend(generate_modules(&outdir, &schemas, namespaces)?);
    Ok(results)
}

fn canonicalize(path: &Path) -> Result<PathBuf, String> {
    path.canonicalize().map_err(|e| context(path, e))
}

fn context(path: &Path, message: impl Display) -> String {
    format!("{}: {message}", path.display())
}

fn gen(outdir: &Path, schemas: &[&LexiconDoc]) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut results = Vec::new();
    for &schema in schemas {
        results.extend(generate_schemas(schema, outdir)?);
    }
    Ok(results)
}
