use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead},
    path::Path,
};

fn evaluate(family: &str, input: &Value) -> Result<Value, String> {
    match family {
        "numeric" | "random" => java_compat::evaluate_vector(family, input),
        "string_stream" | "string_buffer" | "door_state" | "door_object_tail"
        | "plain_door_prefix" => pz_formats::evaluate_vector(family, input),
        _ => compat_core::evaluate_vector(family, input),
    }
}

fn first_difference(expected: &Value, actual: &Value, path: &str) -> Option<Value> {
    match (expected, actual) {
        (Value::Object(a), Value::Object(b)) => {
            for key in a.keys().chain(b.keys()) {
                match (a.get(key), b.get(key)) {
                    (Some(x), Some(y)) => {
                        if let Some(diff) = first_difference(x, y, &format!("{path}.{key}")) {
                            return Some(diff);
                        }
                    }
                    (x, y) => {
                        return Some(
                            json!({"path":format!("{path}.{key}"),"expected":x,"actual":y}),
                        );
                    }
                }
            }
            None
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Some(
                    json!({"path":format!("{path}.length"),"expected":a.len(),"actual":b.len()}),
                );
            }
            a.iter()
                .zip(b)
                .enumerate()
                .find_map(|(i, (x, y))| first_difference(x, y, &format!("{path}[{i}]")))
        }
        _ if expected == actual => None,
        _ => Some(json!({"path":path,"expected":expected,"actual":actual})),
    }
}

fn load(path: &str) -> Result<Vec<Value>, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    io::BufReader::new(file)
        .lines()
        .enumerate()
        .filter_map(|(i, line)| {
            let line = match line {
                Ok(x) => x,
                Err(e) => return Some(Err(e.to_string())),
            };
            if line.trim().is_empty() {
                return None;
            }
            Some(serde_json::from_str(&line).map_err(|e| format!("line {}: {e}", i + 1)))
        })
        .collect()
}

fn compare(vectors: &[Value]) -> Value {
    let mut families: BTreeMap<String, [usize; 3]> = BTreeMap::new();
    let mut mismatches = Vec::new();
    let mut errors = Vec::new();
    for (index, vector) in vectors.iter().enumerate() {
        let family = vector["family"].as_str().unwrap_or("<missing>");
        let row = families.entry(family.to_owned()).or_default();
        row[0] += 1;
        if vector.get("expected").is_none() || vector.get("input").is_none() {
            row[2] += 1;
            errors.push(
                json!({"index":index,"case":vector["case"],"error":"missing input/expected"}),
            );
            continue;
        }
        match evaluate(family, &vector["input"]) {
            Ok(actual) => {
                if let Some(diff) = first_difference(&vector["expected"], &actual, "$") {
                    mismatches.push(json!({"index":index,"family":family,"case":vector["case"],"difference":diff,"input":vector["input"]}));
                } else {
                    row[1] += 1;
                }
            }
            Err(error) => {
                row[2] += 1;
                errors.push(
                    json!({"index":index,"family":family,"case":vector["case"],"error":error}),
                );
            }
        }
    }
    let passed: usize = families.values().map(|r| r[1]).sum();
    json!({"schema":1,"vectors":vectors.len(),"passed":passed,"mismatches":mismatches.len(),"setupErrors":errors.len(),
        "families":families,"firstDivergence":mismatches.first(),"differences":mismatches,"errors":errors,
        "scope":"Exact JSON/raw-bit outputs for this corpus only; no full-game, save-file, pixel or PCM parity implied"})
}

fn run() -> Result<bool, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        return Err(
            "usage: diff_runner compare|candidate|self-test <vectors.jsonl> [--report output.json]"
                .into(),
        );
    }
    let vectors = load(&args[1])?;
    if args[0] == "candidate" {
        for vector in vectors {
            let family = vector["family"].as_str().ok_or("missing family")?;
            println!(
                "{}",
                json!({"family":family,"case":vector["case"],"actual":evaluate(family,&vector["input"])?})
            );
        }
        return Ok(true);
    }
    if vectors.is_empty() {
        return Err("Empty corpus cannot establish parity".into());
    }
    let mut report = compare(&vectors);
    if args[0] == "self-test" {
        let mut corrupted = vectors.clone();
        corrupted[0]["expected"] = json!({"deliberate_corruption":true});
        let bad = compare(&corrupted);
        let detected = bad["mismatches"].as_u64().unwrap_or(0) > 0;
        report["deliberateCorruptionDetected"] = json!(detected);
        report["corruptionFirstDivergence"] = bad["firstDivergence"].clone();
        if !detected {
            return Err("Comparator failed to detect deliberate corruption".into());
        }
    } else if args[0] != "compare" {
        return Err("unknown command".into());
    }
    if let Some(i) = args.iter().position(|arg| arg == "--report") {
        let path = Path::new(args.get(i + 1).ok_or("--report requires path")?);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(
            path,
            serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    }
    let console = json!({"vectors":report["vectors"],"passed":report["passed"],"mismatches":report["mismatches"],
        "setupErrors":report["setupErrors"],"families":report["families"],
        "firstDivergence":report["firstDivergence"].as_object().map(|x|json!({"case":x["case"],"family":x["family"],"difference":x["difference"]})),
        "deliberateCorruptionDetected":report.get("deliberateCorruptionDetected")});
    println!(
        "{}",
        serde_json::to_string_pretty(&console).map_err(|e| e.to_string())?
    );
    Ok(report["mismatches"] == 0 && report["setupErrors"] == 0)
}

fn main() {
    match run() {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(error) => {
            eprintln!("harness error: {error}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_order_bits_and_missing_fields() {
        assert!(first_difference(&json!([1, 2]), &json!([2, 1]), "$").is_some());
        assert!(
            first_difference(&json!({"f":"80000000"}), &json!({"f":"00000000"}), "$").is_some()
        );
        assert!(first_difference(&json!({"x":null}), &json!({}), "$").is_some());
    }
}
