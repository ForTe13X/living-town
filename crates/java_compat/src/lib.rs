//! Explicit Java numeric and random semantics used by the compatibility core.

pub mod numeric;
pub mod rng;

use serde_json::Value;

/// Evaluate an admitted differential-harness vector family.
pub fn evaluate_vector(family: &str, input: &Value) -> Result<Value, String> {
    match family {
        "numeric" => numeric::evaluate(input),
        "random" => rng::evaluate(input),
        _ => Err(format!("java_compat does not implement family {family}")),
    }
}
