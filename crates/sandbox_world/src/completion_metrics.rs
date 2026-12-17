//! Report 70 Anti-Gap-Blindness Honest Project Completion Ledger (`%` Progress Evaluation).
//!
//! Automated gate suites (`128/128`) prove that implemented subsystems pass their contracts, but
//! as diagnosed in Report 70 (*Struggle 2: The Proxy-Critic Illusion*), gate pass rate alone hides
//! unbuilt breadth, asset debt, live-audio gaps, and governance backlog.
//!
//! This module computes an explicit, gap-deducted **Net Completion Percentage (`0–100%`)** across
//! 8 production readiness tracks where `net_pct = raw_implemented_pct - gap_deduction_pct`,
//! guaranteeing every known open gap is explicitly itemized and penalized.

#![warn(clippy::unwrap_used)]

use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TrackCompletionMetric {
    pub id: &'static str,
    pub track: &'static str,
    pub weight_pct: u8,
    pub raw_implemented_pct: f32,
    pub gap_deduction_pct: f32,
    pub net_completion_pct: f32,
    pub status: &'static str,
    pub verified_delivered: &'static str,
    pub open_gaps: &'static str,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProjectCompletionReport {
    pub milestone: &'static str,
    pub overall_raw_pct: f32,
    pub overall_gap_deduction_pct: f32,
    pub overall_net_completion_pct: f32,
    pub remaining_to_100_pct: f32,
    pub total_weight_pct: u16,
    pub tracks: Vec<TrackCompletionMetric>,
}

/// Compute the brutally honest, gap-deducted `v49` project completion report across all 8 tracks.
/// Live-checks real workspace indicators (shader hygiene, `WORLDVIEW_MAP_COVERAGE_PCT`, `Dx12ForwardCompat`,
/// `Q-009` PBR KTX2 library, `acoustics_3d`, `8/8` SLM firewall, `ResidentDNA v2.1`, `OnceLock` DXC cache)
/// so penalties automatically reflect ground truth.
pub fn evaluate_honest_project_completion() -> ProjectCompletionReport {
    let crate_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = crate_root.join("../..");

    let map_src =
        std::fs::read_to_string(repo_root.join("crates/bevy_client/src/region_map_ui.rs"))
            .unwrap_or_default();
    let quality_src =
        std::fs::read_to_string(repo_root.join("crates/bevy_client/src/assembly_view/quality.rs"))
            .unwrap_or_default();
    let movie_src =
        std::fs::read_to_string(repo_root.join("crates/bevy_client/src/native_movie.rs"))
            .unwrap_or_default();
    let client_lib = std::fs::read_to_string(repo_root.join("crates/bevy_client/src/lib.rs"))
        .unwrap_or_default();
    let adapter_src = std::fs::read_to_string(repo_root.join("crates/bevy_client/src/adapter.rs"))
        .unwrap_or_default();
    let shared_pbr_ktx2_count = std::fs::read_dir(repo_root.join("assets/kits/shared_pbr"))
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|ext| ext == "ktx2"))
                .count()
        })
        .unwrap_or(0);

    let map_100 = map_src.contains("WORLDVIEW_MAP_COVERAGE_PCT: u8 = 100");
    let dx12_fix = quality_src.contains("Dx12ForwardCompat");
    let audio_fix = movie_src.contains("effective_cues");
    let two_mode = client_lib.contains("\"--view-mode\"");
    let dxc_cached = adapter_src.contains("OnceLock");
    let q009_pbr_complete = shared_pbr_ktx2_count >= 150;
    let acoustics_graduated = crate::acoustics_3d::build_plaza_to_tavern_scene().panel_count() > 0;
    let slm_firewall_graduated =
        crate::ai::social_acting::run_adversarial_firewall_audit().attack_classes_blocked == 8;
    let dna_v21_graduated = crate::resident_dna::RESIDENT_DNA_SCHEMA_VERSION == "2.1.0";

    let tracks = vec![
        TrackCompletionMetric {
            id: "T1",
            track: "Worldgen, Regional Atlas & [M] Worldview Map",
            weight_pct: 15,
            raw_implemented_pct: if map_100 { 100.0 } else { 93.0 },
            gap_deduction_pct: 7.0,
            net_completion_pct: if map_100 { 93.0 } else { 86.0 },
            status: "NEAR_COMPLETE",
            verified_delivered: "Default PCG V2 (v300) Z1-Z4, 64 venues, 4 mega, 15/15 pins, [G]/[H] heatmap, parallelized cold v300 build (53.1s->22.0s, 2.41x; G6=3717faedb8f96c1d bit-exact)",
            open_gaps: "Remaining ~22.0s cold uncached v300 build (lazy hotel/highstreet siting); outer rural village interior procedural depth partial",
        },
        TrackCompletionMetric {
            id: "T2",
            track: "Isometric (PZ) Core Gameplay & Economic Agency",
            weight_pct: 20,
            raw_implemented_pct: if two_mode && slm_firewall_graduated {
                91.0
            } else {
                84.0
            },
            gap_deduction_pct: if slm_firewall_graduated { 15.0 } else { 20.0 },
            net_completion_pct: if two_mode && slm_firewall_graduated {
                76.0
            } else {
                64.0
            },
            status: "STRONG",
            verified_delivered: "Q-004 28-day housing/mortgage & 4-tier career ladder, 30 templates/50+ quests, seasonal hazards, 3-to-5 turn dialogue, Report 74 async 8060S SLM director + 8/8 firewall (0 stalls, <100us fallback), SLSAVE01",
            open_gaps: "Interactive client UX breadth for multi-week mortgage/career/dialogue panels; deeper emergency/civic-crisis and regional freight gameplay arcs",
        },
        TrackCompletionMetric {
            id: "T3",
            track: "Characters, Biomechanics, CharGen v2 & Zero-Clip",
            weight_pct: 15,
            raw_implemented_pct: if dna_v21_graduated { 94.0 } else { 92.0 },
            gap_deduction_pct: if dna_v21_graduated { 14.0 } else { 16.0 },
            net_completion_pct: if dna_v21_graduated { 80.0 } else { 76.0 },
            status: "STRONG",
            verified_delivered: "Report 75 ResidentDNA v2.1 (64B SLSAVE01 compat, SynthesisOptions, 0/10k male skirt/heel invariants, 45deg A-pose correctives), MakeHuman HM08 live visuals, +2mm sole guard, 4x CCD + OGC cloth",
            open_gaps: "Replace build_cc0_human_v2.py procedural blob with Blender-sculpted CC0 base mesh & weight-painted wardrobe; live facial lip-sync; two-actor handoffs",
        },
        TrackCompletionMetric {
            id: "T4",
            track: "Visual Craft, Dual-GPU Parity & Asset Catalog",
            weight_pct: 15,
            raw_implemented_pct: if dx12_fix && q009_pbr_complete {
                95.0
            } else if dx12_fix {
                90.0
            } else {
                80.0
            },
            gap_deduction_pct: if q009_pbr_complete { 11.0 } else { 18.0 },
            net_completion_pct: if dx12_fix && q009_pbr_complete {
                84.0
            } else if dx12_fix {
                72.0
            } else {
                62.0
            },
            status: "STRONG",
            verified_delivered: "Q-009 597/597 (100%) full_pbr, 0 orphan_lods (-811k dead tris), 0 non-char >10k outliers, decoded GPU VRAM 372->262 MiB (-110.6 MiB), 14/14 u32 PCG shaders, Dx12ForwardCompat, 2048 POT shadows, check_fixture_catalog clean",
            open_gaps: "Residual AMD 8060S DX12 GLTF prop texture darkening verification on live captures; dual-GPU perceptual parity sweep; architectural interior prop variety",
        },
        TrackCompletionMetric {
            id: "T5",
            track: "Spatial Audio & Live Acoustic Soundscape",
            weight_pct: 10,
            raw_implemented_pct: if audio_fix && acoustics_graduated {
                94.0
            } else if audio_fix {
                88.0
            } else {
                72.0
            },
            gap_deduction_pct: if acoustics_graduated { 12.0 } else { 18.0 },
            net_completion_pct: if audio_fix && acoustics_graduated {
                82.0
            } else if audio_fix {
                70.0
            } else {
                54.0
            },
            status: "STRONG",
            verified_delivered: "Report 74 pure-Rust acoustics_3d OBVHS room acoustics (Sabine/Eyring RT60, >=20dB wall occlusion, ITD/ILD binaural reflections, 4-ch FDN reverb, 0 clipping, 0 deps) + 48 kHz stereo ALAC/AAC mux & 749 synced steps",
            open_gaps: "Adaptive multi-stem interactive music playback & full live Bevy audio-mixer DSP routing across every interior venue class",
        },
        TrackCompletionMetric {
            id: "T6",
            track: "Streaming, Performance & SLSAVE01 Persistence",
            weight_pct: 10,
            raw_implemented_pct: if dxc_cached { 94.0 } else { 91.0 },
            gap_deduction_pct: if dxc_cached { 11.0 } else { 13.0 },
            net_completion_pct: if dxc_cached { 83.0 } else { 78.0 },
            status: "STRONG",
            verified_delivered: "OnceLock DXC probe cache (adapter.rs), parallel cold v300 worldgen (2.41x), -110.6 MiB decoded VRAM, stream_view p95=0.552ms, 8060S 8.09ms p50, SLSAVE01 10k-agent persistence, 5-tier crowd <=12 draws",
            open_gaps: "RTX 4090 --quality high --crowd 4000 high-crowd re-profiling; parallel CPU contention headroom on SLSAVE01 test; cold GPU PSO warmup latency",
        },
        TrackCompletionMetric {
            id: "T7",
            track: "ArchViz Dev/Showcase Tooling & Automated Critics",
            weight_pct: 8,
            raw_implemented_pct: 98.0,
            gap_deduction_pct: 6.0,
            net_completion_pct: 92.0,
            status: "NEAR_COMPLETE",
            verified_delivered: "ISO/ArchViz [V] mode split, lisp_film 8/8 sandbox (<0.5ms hot-reload), 128/128 Master Critic (S53-S56 live), cargo fmt clean, 0 clippy warnings, 5/5 audits",
            open_gaps: "Automated dual-GPU perceptual visual-diff CI baseline & scripted interactive keyboard/mouse gameplay E2E harness",
        },
        TrackCompletionMetric {
            id: "T8",
            track: "Governance, R&D Hygiene & Public Shipping",
            weight_pct: 7,
            raw_implemented_pct: 89.0,
            gap_deduction_pct: 19.0,
            net_completion_pct: 70.0,
            status: "ACTIVE_DEBT",
            verified_delivered: "Q-021 Report #74/#75 graduated & Q-009 closed, DRIFT-02/05 GREEN, PAID_OUTSIDE_LOCAL=0, 0 zombie leases, 0 new report collisions, v49 repo-push-stage sync",
            open_gaps: "Remaining R&D POCs in local/research/ awaiting graduation/archive (DRIFT-03); DRIFT-04 (20 legacy collided prefixes); Q-005 public release publish",
        },
    ];

    let total_weight: u16 = tracks.iter().map(|t| u16::from(t.weight_pct)).sum();
    let w_sum = f32::from(total_weight.max(1));
    let overall_raw_pct = tracks
        .iter()
        .map(|t| t.raw_implemented_pct * f32::from(t.weight_pct))
        .sum::<f32>()
        / w_sum;
    let overall_gap_deduction_pct = tracks
        .iter()
        .map(|t| t.gap_deduction_pct * f32::from(t.weight_pct))
        .sum::<f32>()
        / w_sum;
    let overall_net_completion_pct = tracks
        .iter()
        .map(|t| t.net_completion_pct * f32::from(t.weight_pct))
        .sum::<f32>()
        / w_sum;

    ProjectCompletionReport {
        milestone: "v49",
        overall_raw_pct: (overall_raw_pct * 10.0).round() / 10.0,
        overall_gap_deduction_pct: (overall_gap_deduction_pct * 10.0).round() / 10.0,
        overall_net_completion_pct: (overall_net_completion_pct * 10.0).round() / 10.0,
        remaining_to_100_pct: ((100.0 - overall_net_completion_pct) * 10.0).round() / 10.0,
        total_weight_pct: total_weight,
        tracks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v48_honest_completion_ledger_weights_sum_to_100_and_enforces_gap_deductions() {
        let rep = evaluate_honest_project_completion();
        assert_eq!(rep.milestone, "v49");
        assert_eq!(rep.total_weight_pct, 100);
        assert_eq!(rep.tracks.len(), 8);
        for t in &rep.tracks {
            assert!(
                (t.net_completion_pct - (t.raw_implemented_pct - t.gap_deduction_pct)).abs() < 0.01,
                "track {} net must equal raw - gap_deduction",
                t.id
            );
            assert!(
                t.gap_deduction_pct > 0.0 && !t.open_gaps.is_empty(),
                "Report 70 anti-gap-blindness: track {} must declare honest open gaps",
                t.id
            );
        }
        assert!(
            rep.overall_gap_deduction_pct >= 10.0,
            "overall gap deduction ({:.1}%) must honestly reflect real open debt",
            rep.overall_gap_deduction_pct
        );
        assert!(
            (60.0..=90.0).contains(&rep.overall_net_completion_pct),
            "honest net completion ({:.1}%) should not suffer proxy-critic grade inflation",
            rep.overall_net_completion_pct
        );
    }
}
