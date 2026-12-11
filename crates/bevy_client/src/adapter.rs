//! Render adapter enumeration and `WGPU_ADAPTER_NAME` diagnostics.
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;
use bevy::render::renderer::{RenderAdapterInfo, RenderInstance};
use bevy::render::settings::Backends;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterSummary {
    pub name: String,
    pub backend: String,
    pub device_type: String,
}

impl fmt::Display for AdapterSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}, {})", self.name, self.backend, self.device_type)
    }
}

#[derive(Resource, Default, Clone, Debug)]
pub struct AdapterCatalog {
    pub available: Vec<AdapterSummary>,
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct AdapterCheckConfig {
    pub allow_fallback: bool,
}

#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct AdapterDiagnostic {
    pub error: Option<String>,
    pub selected: Option<String>,
}

pub fn format_available_adapters(available: &[AdapterSummary]) -> String {
    if available.is_empty() {
        return "none".to_owned();
    }
    available
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Validates `requested` (`WGPU_ADAPTER_NAME`) against the enumerated adapter list.
/// Matches case-insensitive substrings just like `wgpu`'s adapter selector.
pub fn validate_requested_adapter(
    requested: Option<&str>,
    available: &[AdapterSummary],
    allow_fallback: bool,
) -> Result<Option<String>, String> {
    let Some(requested) = requested.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let needle = requested.to_lowercase();
    if let Some(matched) = available
        .iter()
        .find(|adapter| adapter.name.to_lowercase().contains(&needle))
    {
        return Ok(Some(matched.name.clone()));
    }
    let listed = format_available_adapters(available);
    if allow_fallback {
        Ok(Some(format!(
            "Requested WGPU_ADAPTER_NAME={requested:?} was not found among available adapters [{listed}]; falling back because --allow-adapter-fallback was passed."
        )))
    } else {
        Err(format!(
            "Requested WGPU_ADAPTER_NAME={requested:?} is unavailable. Available adapters: [{listed}]. Remove/update WGPU_ADAPTER_NAME or pass --allow-adapter-fallback."
        ))
    }
}

pub fn enumerate_from_instance(instance: &RenderInstance) -> Vec<AdapterSummary> {
    bevy::tasks::block_on(instance.enumerate_adapters(Backends::all()))
        .into_iter()
        .map(|adapter| {
            let info = adapter.get_info();
            AdapterSummary {
                name: info.name,
                backend: format!("{:?}", info.backend),
                device_type: format!("{:?}", info.device_type),
            }
        })
        .collect()
}

pub fn preflight_check(
    app: &App,
    requested: Option<&str>,
    allow_fallback: bool,
) -> Result<Option<String>, String> {
    if requested.map(str::trim).is_none_or(str::is_empty) {
        return Ok(None);
    }
    let available = if let Some(instance) = app.world().get_resource::<RenderInstance>() {
        enumerate_from_instance(instance)
    } else if let Some(catalog) = app.world().get_resource::<AdapterCatalog>() {
        catalog.available.clone()
    } else if let Some(active) = app.world().get_resource::<RenderAdapterInfo>() {
        vec![AdapterSummary {
            name: active.name.clone(),
            backend: format!("{:?}", active.backend),
            device_type: format!("{:?}", active.device_type),
        }]
    } else {
        Vec::new()
    };
    validate_requested_adapter(requested, &available, allow_fallback)
}

pub struct AdapterCheckPlugin {
    pub allow_fallback: bool,
    pub requested_adapter: Option<String>,
}

impl Default for AdapterCheckPlugin {
    fn default() -> Self {
        Self {
            allow_fallback: false,
            requested_adapter: std::env::var("WGPU_ADAPTER_NAME").ok(),
        }
    }
}

#[derive(Resource, Clone, Debug)]
struct RequestedAdapterName(Option<String>);

impl Plugin for AdapterCheckPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(AdapterCheckConfig {
            allow_fallback: self.allow_fallback,
        })
        .insert_resource(RequestedAdapterName(self.requested_adapter.clone()))
        .add_systems(Startup, verify_startup_adapter);
    }
}

fn verify_startup_adapter(
    mut commands: Commands,
    config: Res<AdapterCheckConfig>,
    requested: Res<RequestedAdapterName>,
    instance: Option<Res<RenderInstance>>,
    catalog: Option<Res<AdapterCatalog>>,
    active: Option<Res<RenderAdapterInfo>>,
    mut exit: MessageWriter<AppExit>,
) {
    let available = if let Some(instance) = instance {
        enumerate_from_instance(&instance)
    } else if let Some(catalog) = catalog {
        catalog.available.clone()
    } else if let Some(active) = active {
        vec![AdapterSummary {
            name: active.name.clone(),
            backend: format!("{:?}", active.backend),
            device_type: format!("{:?}", active.device_type),
        }]
    } else {
        Vec::new()
    };
    match validate_requested_adapter(requested.0.as_deref(), &available, config.allow_fallback) {
        Ok(Some(note)) => {
            if requested.0.as_deref().is_some_and(|req| {
                let needle = req.trim().to_lowercase();
                !available
                    .iter()
                    .any(|a| a.name.to_lowercase().contains(&needle))
            }) {
                eprintln!("Warning: {note}");
            }
            commands.insert_resource(AdapterDiagnostic {
                error: None,
                selected: Some(note),
            });
        }
        Ok(None) => {
            commands.insert_resource(AdapterDiagnostic {
                error: None,
                selected: available.first().map(|a| a.name.clone()),
            });
        }
        Err(err) => {
            eprintln!("{err}");
            commands.insert_resource(AdapterDiagnostic {
                error: Some(err),
                selected: None,
            });
            exit.write(AppExit::error());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_adapters() -> Vec<AdapterSummary> {
        vec![
            AdapterSummary {
                name: "NVIDIA GeForce RTX 4070".to_owned(),
                backend: "Vulkan".to_owned(),
                device_type: "DiscreteGpu".to_owned(),
            },
            AdapterSummary {
                name: "Microsoft Basic Render Driver".to_owned(),
                backend: "Dx12".to_owned(),
                device_type: "Cpu".to_owned(),
            },
        ]
    }

    #[test]
    fn missing_adapter_errors_listing_available_adapters() {
        let err = validate_requested_adapter(Some("MissingAdapter9000"), &sample_adapters(), false)
            .expect_err("missing adapter should fail without fallback");
        assert!(err.contains("MissingAdapter9000"));
        assert!(err.contains("NVIDIA GeForce RTX 4070"));
        assert!(err.contains("Microsoft Basic Render Driver"));
        assert!(err.contains("--allow-adapter-fallback"));
    }

    #[test]
    fn missing_adapter_allows_fallback_when_opted_in() {
        let msg = validate_requested_adapter(Some("MissingAdapter9000"), &sample_adapters(), true)
            .expect("fallback should succeed")
            .expect("fallback warning should be returned");
        assert!(msg.contains("--allow-adapter-fallback"));
        assert!(msg.contains("NVIDIA GeForce RTX 4070"));
    }

    #[test]
    fn matching_adapter_succeeds_case_insensitively() {
        let matched = validate_requested_adapter(Some("rtx 4070"), &sample_adapters(), false)
            .expect("matching adapter should succeed");
        assert_eq!(matched.as_deref(), Some("NVIDIA GeForce RTX 4070"));
    }
}
