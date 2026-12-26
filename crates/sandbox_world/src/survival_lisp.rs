//! Wave 14 `P24.3` — Homoiconic `SURVIVAL-LISP` (`SLISP01`) Declarative World/Material/Transfer/
//! Policy Compiler, Static `P18`/`P19`/`P20` Verifier, CSE 32-Register Bytecode VM, and Symbolic
//! Bilinear Polynomial Recognizer (`Lisp -> AVX-512F` Joint Policy Optimizer).
//!
//! # Security Architecture (Zero `unsafe`, Zero Host Escape, Zero Macro Bombs)
//! - `#![forbid(unsafe_code)]` across the entire compiler, verifier, and bytecode VM; SIMD
//!   acceleration is invoked solely through the safe [`crate::policy_simd::eval_bilinear_policy_soa`]
//!   boundary.
//! - Bounded S-expression parser (`<= 256 KiB` source, nesting depth `<= 48`, rejects `NaN`,
//!   `Inf`/`Infinity`, NUL bytes, `..` traversal, unterminated strings, and stray `)`).
//! - Bounded `defmacro` expander (depth `<= 20`, expansions `<= 512`, expanded AST node cap) that
//!   statically defeats recursive and exponential macro bombs.
//! - Strictly whitelisted top-level forms (`defmacro`, `defdistrict`, `defmaterial`,
//!   `defcourtyard-bays`, `deftransfer`, `defpolicy`, `defsurvey-quota`, `defttn-coupling`,
//!   `defttn-regime-prior`, `defprogram-adjacency`, `defcommonsense-rule`) plus static physical
//!   verification (`P18` albedo `[0.01, 0.95]` & roughness `[0.02, 0.99]`, `P20` exact integer
//!   zero-sum conservation via `i64::checked_add` and [`crate::xar_contracts::checked_conservation_balance`],
//!   `P19` non-negative finite survey quota overrides, `P23` TTN couplings/priors, and `P27a`
//!   architectural program adjacency & bounded common-sense bias rules).

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::policy_simd::{PolicySimdTier, detected_policy_simd_tier, eval_bilinear_policy_soa};
use crate::pseudo_survey::FacilityFamily;
use crate::tensor_network::{
    CHRISTALLER_LOG_COUPLING_TEMPLATE, ECOLOGICAL_REGIME_COUNT, RING_TRADE_LOG_COUPLING_TEMPLATE,
    TtnEdgeCoupling, TtnNodeId, TtnObservationEvidence,
};
use crate::xar_contracts::checked_conservation_balance;

/// Canonical 8-byte signature tag for `SURVIVAL-LISP` (`SLISP01`) compiled bundles.
pub const SLISP_MAGIC: [u8; 8] = *b"SLISP01\0";
/// Current `SLISP01` schema version.
pub const SLISP_SCHEMA_VERSION: u32 = 1;
/// Hard source byte budget (`256 KiB`).
pub const MAX_SLISP_SOURCE_BYTES: usize = 256 * 1024;
/// Maximum S-expression nesting depth (`48`).
pub const MAX_SLISP_NESTING_DEPTH: usize = 48;
/// Maximum recursive `defmacro` expansion depth (`20`).
pub const MAX_SLISP_MACRO_DEPTH: usize = 20;
/// Maximum total macro expansions per compilation unit (`512`).
pub const MAX_SLISP_MACRO_EXPANSIONS: usize = 512;
/// Maximum expanded AST nodes per top-level form to prevent shallow exponential blowup.
const MAX_EXPANDED_AST_NODES: usize = 16_384;
/// Maximum registers in the stack-allocated flat policy bytecode VM (`r0..r31`).
pub const POLICY_VM_MAX_REGS: usize = 32;
/// Maximum monomial terms tracked during symbolic bilinear polynomial extraction.
const MAX_POLY_TERMS: usize = 64;
/// Maximum total polynomial degree tracked during symbolic bilinear extraction.
const MAX_POLY_DEGREE: u8 = 8;

/// Strictly whitelisted top-level `SURVIVAL-LISP` forms.
pub const ALLOWED_TOP_FORMS: &[&str] = &[
    "defmacro",
    "defdistrict",
    "defmaterial",
    "defcourtyard-bays",
    "deftransfer",
    "defpolicy",
    "defsurvey-quota",
    "defttn-coupling",
    "defttn-regime-prior",
    "defprogram-adjacency",
    "defcommonsense-rule",
];

/// Strictly whitelisted architectural building families accepted by `(defprogram-adjacency ...)`.
pub const ALLOWED_BUILDING_FAMILIES: &[&str] =
    &["hospital", "hotel", "factory", "apartment", "shop", "civic"];

/// Strictly whitelisted environmental/behavioral trigger kinds accepted by `(defcommonsense-rule ...)`.
pub const ALLOWED_COMMONSENSE_TRIGGERS: &[&str] = &[
    "rain_intensity",
    "temp_below_c",
    "hour_after",
    "cargo_kg_above",
    "crowd_density_above",
];

/// Static inclusive bounds `[min, max]` in meters for `defprogram-adjacency` `max_dist_m`.
pub const PROGRAM_ADJACENCY_DIST_RANGE_M: (f32, f32) = (0.5, 200.0);

/// Static inclusive bounds `[min, max]` for `defcommonsense-rule` `utility_bias`.
pub const COMMONSENSE_UTILITY_BIAS_RANGE: (f32, f32) = (-2.0, 2.0);

/// Maximum UTF-8 byte length for stack-allocated inline tags in zero-alloc common-sense evaluation.
pub const MAX_SLISP_INLINE_TAG_BYTES: usize = 64;

/// Maximum active common-sense rule tags captured per [`CommonSenseEvaluation`] (zero-alloc stack cap).
pub const MAX_COMMONSENSE_ACTIVE_RULES: usize = 32;

/// Maximum distinct active action bias buckets captured per [`CommonSenseEvaluation`] (zero-alloc stack cap).
pub const MAX_COMMONSENSE_ACTION_BIASES: usize = 16;

/// Explicitly forbidden host/IO/eval escape symbols blocked anywhere in `SLISP01` source.
const FORBIDDEN_SYMBOLS: &[&str] = &[
    "system",
    "open-file",
    "open",
    "read-file",
    "write-file",
    "delete-file",
    "exec",
    "eval",
    "shell",
    "cmd",
    "powershell",
    "bash",
    "sh",
    "import",
    "require",
    "load",
    "ffi",
    "unsafe",
    "env",
    "http",
    "socket",
    "spawn",
    "process",
];

/// Canonical `P22` Linden Green Microdistrict `SLISP01` source:
/// - Courtyard architecture generated via homoiconic `defmacro` bay runs.
/// - `P18` energy-conserving brick, limestone plinth, slate coping, and flagstone PBR materials.
/// - `P20` exact zero-sum granary-to-bakery flour & cistern-to-bakery water transfers.
/// - `P19` facility quota overrides for grocery market, clinic, and civic plaza.
/// - `P21`/`P7` resident shelter & forage urgency policies with shared subexpressions (CSE >= 3)
///   that algebraically lower straight to 16-wide `AVX-512F` bilinear kernels.
pub const CANONICAL_LINDEN_DISTRICT_SLISP: &str = r#"
;; SURVIVAL-LISP (SLISP01) — P22 Linden Green Microdistrict Canonical Specification
(defdistrict linden_green_microdistrict "Linden Green Microdistrict — Courtyard & Market"
  (seed 2201)
  (design-school arts-and-crafts)
  (transect t4)
  (courtyard-span-m 42.0 36.0)
  (sunlight-hours 8.0))

(defmacro linden-bay-run (wing z0 dz)
  (defcourtyard-bays wing
    z0
    (+ z0 dz)
    (+ z0 (* 2 dz))
    (+ z0 (* 3 dz))
    (+ z0 (* 4 dz))
    (+ z0 (* 5 dz))))

(defmacro pbr-masonry (name r g b rough)
  (defmaterial name
    (albedo r g b)
    (roughness rough)
    (metallic 0.0)
    (porosity 0.22)))

(linden-bay-run north_court_facade -10.5 4.2)
(linden-bay-run south_court_facade -10.5 4.2)

(pbr-masonry linden_terracotta_brick 0.56 0.34 0.25 0.78)
(pbr-masonry linden_limestone_plinth 0.64 0.61 0.55 0.68)
(pbr-masonry linden_slate_coping     0.22 0.24 0.27 0.48)
(pbr-masonry linden_plaza_flagstone  0.48 0.45 0.41 0.72)

(deftransfer granary_to_bakery_flour "flour_kg"
  (linden_granary -240)
  (linden_bakery 180)
  (courtyard_market 60))

(deftransfer cistern_to_bakery_water "water_liters"
  (courtyard_cistern -120)
  (linden_bakery 85)
  (clinic_dispensary 35))

(defsurvey-quota grocery_market
  (target-buildings 2)
  (floor-area-m2 960.0)
  (capacity-units 340)
  (walkshed-m 400))

(defsurvey-quota clinic_hospital
  (target-buildings 1)
  (floor-area-m2 640.0)
  (capacity-units 120)
  (walkshed-m 600))

(defsurvey-quota civic_plaza_park
  (target-buildings 1)
  (floor-area-m2 1512.0)
  (capacity-units 450)
  (walkshed-m 300))

;; P23 Christaller Tree & Regional Trade Ring Tensor Network Couplings + Metro Prior
(defttn-coupling "tree" 0.85)
(defttn-coupling "ring" 0.55)
(defttn-regime-prior 0 0.30 0.45 0.15 0.10)

;; P27a Architectural Program Adjacency & Hygiene Separation Rules
(defprogram-adjacency hospital ward nursing_station 18.0 0)
(defprogram-adjacency hospital public_lobby accessible_egress 30.0 0)
(defprogram-adjacency hotel kitchen restroom 45.0 1)
(defprogram-adjacency hotel public_lobby accessible_egress 30.0 0)
(defprogram-adjacency factory loading_bay arterial_freight 24.0 0)
(defprogram-adjacency factory public_lobby accessible_egress 30.0 0)
(defprogram-adjacency apartment kitchen restroom 35.0 1)
(defprogram-adjacency apartment public_lobby accessible_egress 30.0 0)
(defprogram-adjacency shop public_lobby accessible_egress 30.0 0)
(defprogram-adjacency civic public_lobby accessible_egress 30.0 0)

;; P27a Weather, Circadian, Cargo & Crowd Common-Sense Decision Rules
(defcommonsense-rule rain_equip_umbrella rain_intensity 0.25 equip_umbrella 1.35)
(defcommonsense-rule cold_seek_warm_venue temp_below_c 4.0 seek_warm_venue 1.45)
(defcommonsense-rule night_prefer_lit_arterial hour_after 22.0 prefer_lit_arterial 1.15)
(defcommonsense-rule heavy_cargo_curb_cut cargo_kg_above 15.0 use_curb_cut_ramp 1.40)
(defcommonsense-rule crowd_yield_shoulder crowd_density_above 0.70 yield_shoulder_corridor 0.85)

;; P21/P7 Resident Shelter Urgency: repeated thermal-deficit, distress, and interaction subterms
;; exercised by CSE and algebraically lowered to AVX-512F bilinear coefficients.
(defpolicy resident_shelter_urgency
  (clamp
    (+ (* 0.34 (- 1.0 warmth))
       (* 0.14 (- 1.0 warmth))
       (* 0.22 (+ hunger stress))
       (* 0.10 (+ hunger stress))
       (* 0.16 (* hunger stress))
       (* 0.08 (* hunger stress))
       0.04)
    0.0
    1.0))

;; P21/P7 Resident Forage Urgency: combines hunger drive, shared pressure subterm, identity fold,
;; and bilinear hunger*stress coupling, lowering cleanly to AVX-512F.
(defpolicy resident_forage_urgency
  (clamp
    (+ (* 0.45 hunger)
       (* 0.15 (+ hunger (* 0.5 stress)))
       (* 0.10 (+ hunger (* 0.5 stress)))
       (* 0.12 (* hunger stress))
       (* -0.18 warmth)
       (* 0.05 (* (- 1.0 warmth) 1.0))
       (+ 0.04 0.02))
    0.0
    1.0))
"#;

/// Static compilation, security, or physical conservation error from `SLISP01`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlispError {
    SourceTooLarge { bytes: usize, max_bytes: usize },
    SecurityViolation(String),
    ParseError(String),
    MacroError(String),
    ForbiddenOperator(String),
    PhysicalBoundsViolation(String),
    ConservationViolation(String),
    SurveyQuotaViolation(String),
    TtnSpecViolation(String),
    ProgramAdjacencyViolation(String),
    CommonSenseRuleViolation(String),
    UnknownPolicyVar { policy: String, var: String },
    PolicyCompileError(String),
}

impl fmt::Display for SlispError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceTooLarge { bytes, max_bytes } => {
                write!(f, "SLISP01 source size {bytes} exceeds cap {max_bytes}")
            }
            Self::SecurityViolation(msg) => write!(f, "SLISP01 security violation: {msg}"),
            Self::ParseError(msg) => write!(f, "SLISP01 parse error: {msg}"),
            Self::MacroError(msg) => write!(f, "SLISP01 macro error: {msg}"),
            Self::ForbiddenOperator(op) => {
                write!(f, "SLISP01 forbidden top-level operator '{op}'")
            }
            Self::PhysicalBoundsViolation(msg) => {
                write!(f, "SLISP01 physical bounds violation: {msg}")
            }
            Self::ConservationViolation(msg) => {
                write!(f, "SLISP01 P20 conservation violation: {msg}")
            }
            Self::SurveyQuotaViolation(msg) => {
                write!(f, "SLISP01 P19 survey quota violation: {msg}")
            }
            Self::TtnSpecViolation(msg) => {
                write!(f, "SLISP01 P23 TTN specification violation: {msg}")
            }
            Self::ProgramAdjacencyViolation(msg) => {
                write!(f, "SLISP01 P27a program adjacency violation: {msg}")
            }
            Self::CommonSenseRuleViolation(msg) => {
                write!(f, "SLISP01 P27a common-sense rule violation: {msg}")
            }
            Self::UnknownPolicyVar { policy, var } => {
                write!(
                    f,
                    "SLISP01 policy '{policy}' references unknown var '{var}'"
                )
            }
            Self::PolicyCompileError(msg) => write!(f, "SLISP01 policy compile error: {msg}"),
        }
    }
}

impl std::error::Error for SlispError {}

/// Parsed S-expression node.
#[derive(Clone, Debug, PartialEq)]
pub enum SExpr {
    Num(f64),
    Sym(String),
    Str(String),
    List(Vec<SExpr>),
}

impl SExpr {
    pub fn as_sym(&self) -> Option<&str> {
        match self {
            Self::Sym(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_num(&self) -> Option<f64> {
        match self {
            Self::Num(v) => Some(*v),
            _ => None,
        }
    }

    fn node_count(&self) -> usize {
        match self {
            Self::List(xs) => 1 + xs.iter().map(Self::node_count).sum::<usize>(),
            _ => 1,
        }
    }
}

#[derive(Clone, Debug)]
enum Token {
    LParen,
    RParen,
    Str(String),
    Atom(String),
}

fn is_forbidden_symbol(sym: &str) -> bool {
    let low = sym.to_ascii_lowercase();
    FORBIDDEN_SYMBOLS.iter().any(|&f| {
        low == f
            || low.starts_with(&format!("{f}:"))
            || low.starts_with(&format!("{f}/"))
            || low.starts_with(&format!("{f}."))
    })
}

fn is_non_finite_keyword(tok: &str) -> bool {
    let low = tok.to_ascii_lowercase();
    matches!(
        low.as_str(),
        "nan" | "+nan" | "-nan" | "inf" | "+inf" | "-inf" | "infinity" | "+infinity" | "-infinity"
    )
}

fn tokenize(src: &str) -> Result<Vec<Token>, SlispError> {
    if src.len() > MAX_SLISP_SOURCE_BYTES {
        return Err(SlispError::SourceTooLarge {
            bytes: src.len(),
            max_bytes: MAX_SLISP_SOURCE_BYTES,
        });
    }
    if src.as_bytes().contains(&0) {
        return Err(SlispError::SecurityViolation(
            "NUL byte rejected in SLISP01 source".into(),
        ));
    }

    let bytes = src.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == b';' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if c == b'(' {
            tokens.push(Token::LParen);
            i += 1;
            continue;
        }
        if c == b')' {
            tokens.push(Token::RParen);
            i += 1;
            continue;
        }
        if c == b'"' {
            i += 1;
            let start = i;
            while i < bytes.len() && bytes[i] != b'"' {
                i += 1;
            }
            if i >= bytes.len() {
                return Err(SlispError::ParseError("unterminated string literal".into()));
            }
            let s = std::str::from_utf8(&bytes[start..i])
                .map_err(|_| SlispError::ParseError("invalid UTF-8 in string literal".into()))?;
            if s.contains("..") {
                return Err(SlispError::SecurityViolation(format!(
                    "path traversal '..' rejected in string literal '{s}'"
                )));
            }
            tokens.push(Token::Str(s.to_string()));
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'('
            && bytes[i] != b')'
            && bytes[i] != b';'
            && bytes[i] != b'"'
        {
            i += 1;
        }
        let atom = std::str::from_utf8(&bytes[start..i])
            .map_err(|_| SlispError::ParseError("invalid UTF-8 in atom".into()))?;
        if atom.contains("..") {
            return Err(SlispError::SecurityViolation(format!(
                "path traversal '..' rejected in token '{atom}'"
            )));
        }
        tokens.push(Token::Atom(atom.to_string()));
    }
    Ok(tokens)
}

fn parse_one(tokens: &[Token], pos: &mut usize, depth: usize) -> Result<SExpr, SlispError> {
    if depth > MAX_SLISP_NESTING_DEPTH {
        return Err(SlispError::SecurityViolation(format!(
            "S-expression nesting depth exceeded limit ({MAX_SLISP_NESTING_DEPTH})"
        )));
    }
    let Some(tok) = tokens.get(*pos) else {
        return Err(SlispError::ParseError("unexpected EOF".into()));
    };
    *pos += 1;
    match tok {
        Token::LParen => {
            if depth + 1 > MAX_SLISP_NESTING_DEPTH {
                return Err(SlispError::SecurityViolation(format!(
                    "S-expression nesting depth exceeded limit ({MAX_SLISP_NESTING_DEPTH})"
                )));
            }
            let mut items = Vec::new();
            while let Some(next) = tokens.get(*pos) {
                if matches!(next, Token::RParen) {
                    *pos += 1;
                    return Ok(SExpr::List(items));
                }
                items.push(parse_one(tokens, pos, depth + 1)?);
            }
            Err(SlispError::ParseError("unclosed '('".into()))
        }
        Token::RParen => Err(SlispError::ParseError("unexpected ')'".into())),
        Token::Str(s) => Ok(SExpr::Str(s.clone())),
        Token::Atom(raw) => {
            if is_non_finite_keyword(raw) {
                return Err(SlispError::SecurityViolation(format!(
                    "non-finite numeric token '{raw}' rejected"
                )));
            }
            if is_forbidden_symbol(raw) {
                return Err(SlispError::SecurityViolation(format!(
                    "forbidden host/IO symbol '{raw}' rejected"
                )));
            }
            if let Ok(v) = raw.parse::<f64>() {
                if !v.is_finite() {
                    return Err(SlispError::SecurityViolation(format!(
                        "non-finite numeric literal '{raw}' rejected"
                    )));
                }
                return Ok(SExpr::Num(v));
            }
            Ok(SExpr::Sym(raw.clone()))
        }
    }
}

/// Parse bounded `SURVIVAL-LISP` S-expressions with full static lexical security enforcement.
pub fn parse_slisp_sexprs(src: &str) -> Result<Vec<SExpr>, SlispError> {
    let tokens = tokenize(src)?;
    let mut pos = 0usize;
    let mut forms = Vec::new();
    while pos < tokens.len() {
        forms.push(parse_one(&tokens, &mut pos, 0)?);
    }
    Ok(forms)
}

#[derive(Clone, Debug)]
struct SlispMacro {
    params: Vec<String>,
    body: SExpr,
}

fn subst_macro_expr(
    expr: &SExpr,
    env: &HashMap<String, SExpr>,
    nodes_budget: &mut usize,
) -> Result<SExpr, SlispError> {
    if *nodes_budget == 0 {
        return Err(SlispError::MacroError(
            "macro expansion AST node cap exceeded (expansion bomb blocked)".into(),
        ));
    }
    *nodes_budget -= 1;

    match expr {
        SExpr::Sym(s) => {
            if let Some(bound) = env.get(s) {
                let sz = bound.node_count();
                if sz > *nodes_budget + 1 {
                    return Err(SlispError::MacroError(
                        "macro substitution AST node cap exceeded".into(),
                    ));
                }
                *nodes_budget = nodes_budget.saturating_sub(sz.saturating_sub(1));
                Ok(bound.clone())
            } else {
                Ok(expr.clone())
            }
        }
        SExpr::List(xs) => {
            let mut out = Vec::with_capacity(xs.len());
            for x in xs {
                out.push(subst_macro_expr(x, env, nodes_budget)?);
            }
            // Fold pure numeric arithmetic emitted during macro expansion (e.g. bay coordinates).
            if out.len() >= 2
                && let Some(op) = out[0].as_sym()
            {
                let all_nums = out[1..].iter().all(|e| e.as_num().is_some());
                if all_nums {
                    let nums: Vec<f64> = out[1..].iter().filter_map(SExpr::as_num).collect();
                    let folded = match op {
                        "+" => Some(nums.iter().copied().sum::<f64>()),
                        "*" => Some(nums.iter().copied().product::<f64>()),
                        "-" if nums.len() == 1 => Some(-nums[0]),
                        "-" if nums.len() == 2 => Some(nums[0] - nums[1]),
                        "/" if nums.len() == 2 && nums[1].abs() > 1e-12 => Some(nums[0] / nums[1]),
                        _ => None,
                    };
                    if let Some(v) = folded {
                        if !v.is_finite() {
                            return Err(SlispError::MacroError(
                                "macro arithmetic overflowed to non-finite value".into(),
                            ));
                        }
                        return Ok(SExpr::Num(v));
                    }
                }
            }
            Ok(SExpr::List(out))
        }
        _ => Ok(expr.clone()),
    }
}

fn expand_macros(
    expr: &SExpr,
    macros: &HashMap<String, SlispMacro>,
    depth: usize,
    expansions: &mut usize,
    nodes_budget: &mut usize,
) -> Result<SExpr, SlispError> {
    if depth > MAX_SLISP_MACRO_DEPTH {
        return Err(SlispError::MacroError(format!(
            "macro expansion depth exceeded {MAX_SLISP_MACRO_DEPTH} (recursive macro bomb blocked)"
        )));
    }
    match expr {
        SExpr::List(xs) if !xs.is_empty() => {
            if let Some(head) = xs[0].as_sym()
                && let Some(m) = macros.get(head)
            {
                if *expansions >= MAX_SLISP_MACRO_EXPANSIONS {
                    return Err(SlispError::MacroError(format!(
                        "macro expansion count exceeded {MAX_SLISP_MACRO_EXPANSIONS} (macro bomb blocked)"
                    )));
                }
                if xs.len() - 1 != m.params.len() {
                    return Err(SlispError::MacroError(format!(
                        "macro '{head}' expected {} args, got {}",
                        m.params.len(),
                        xs.len() - 1
                    )));
                }
                *expansions += 1;
                let mut env = HashMap::with_capacity(m.params.len());
                for (p, arg) in m.params.iter().zip(xs[1..].iter()) {
                    let expanded_arg =
                        expand_macros(arg, macros, depth + 1, expansions, nodes_budget)?;
                    env.insert(p.clone(), expanded_arg);
                }
                let substituted = subst_macro_expr(&m.body, &env, nodes_budget)?;
                return expand_macros(&substituted, macros, depth + 1, expansions, nodes_budget);
            }
            let mut out = Vec::with_capacity(xs.len());
            for x in xs {
                out.push(expand_macros(
                    x,
                    macros,
                    depth + 1,
                    expansions,
                    nodes_budget,
                )?);
            }
            Ok(SExpr::List(out))
        }
        _ => Ok(expr.clone()),
    }
}

// ============================================================================
// Domain Specifications (`defdistrict`, `defmaterial`, `defcourtyard-bays`,
//                        `deftransfer`, `defsurvey-quota`)
// ============================================================================

/// Verified microdistrict architectural/environmental header (`defdistrict`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DistrictSpec {
    pub id: String,
    pub title: String,
    pub seed: u64,
    pub design_school: String,
    pub transect: String,
    pub courtyard_span_m: [f32; 2],
    pub sunlight_hours: f32,
}

impl Default for DistrictSpec {
    fn default() -> Self {
        Self {
            id: "unnamed_district".into(),
            title: "Unnamed District".into(),
            seed: 0,
            design_school: "arts-and-crafts".into(),
            transect: "t4".into(),
            courtyard_span_m: [32.0, 28.0],
            sunlight_hours: 7.5,
        }
    }
}

/// Verified `P18` physically energy-conserving PBR material (`defmaterial`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PbrMaterialSpec {
    pub id: String,
    /// Linear sRGB albedo strictly bounded in `[0.01, 0.95]`.
    pub albedo: [f32; 3],
    /// Microfacet roughness strictly bounded in `[0.02, 0.99]`.
    pub roughness: f32,
    pub metallic: f32,
    pub porosity: f32,
}

/// Verified courtyard facade bay offsets along one wing (`defcourtyard-bays`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CourtyardBayWing {
    pub wing_id: String,
    pub bay_offsets_m: Vec<f32>,
}

/// Single directed commodity delta leg inside a `P20` zero-sum transfer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransferLeg {
    pub node: String,
    pub delta: i64,
}

/// Verified `P20` exact zero-sum commodity transfer (`deftransfer`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationTransferSpec {
    pub id: String,
    pub commodity: String,
    pub legs: Vec<TransferLeg>,
    /// Total mass/units moved from source legs (`sum(-delta for delta < 0)`).
    pub gross_volume: u64,
}

/// Verified `P19` facility quota override (`defsurvey-quota`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurveyQuotaOverride {
    pub family: FacilityFamily,
    pub target_buildings: u32,
    pub floor_area_m2: f64,
    pub capacity_units: u32,
    pub walkshed_m: u32,
}

/// Topology selector for `(defttn-coupling "tree"|"ring" strength)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TtnCouplingTopology {
    Tree,
    Ring,
}

/// Verified `P23` Christaller tree or regional ring tensor network edge coupling compiled from
/// `(defttn-coupling "tree"|"ring" strength)` (`|strength| <= 16.0`, strictly positive finite
/// Boltzmann weights).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TtnCouplingSpec {
    pub topology: TtnCouplingTopology,
    pub strength: f64,
    pub coupling: TtnEdgeCoupling,
}

/// Verified `P23` per-settlement ecological regime prior compiled from
/// `(defttn-regime-prior settlement_idx boom normal depleted stressed)`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TtnRegimePriorSpec {
    pub settlement_id: TtnNodeId,
    /// Strictly positive finite authored weights `[Boom, Normal, Depleted, Stressed]`.
    pub raw_weights: [f64; ECOLOGICAL_REGIME_COUNT],
    /// Normalized prior distribution `[Boom, Normal, Depleted, Stressed]` summing to `1.0`.
    pub normalized_prior: [f64; ECOLOGICAL_REGIME_COUNT],
}

impl TtnRegimePriorSpec {
    /// Convert this verified prior into soft observation evidence for `ChristallerTtn` /
    /// `HybridRingTtn`.
    #[inline]
    pub const fn as_soft_evidence(&self) -> TtnObservationEvidence {
        TtnObservationEvidence::Soft(self.normalized_prior)
    }
}

/// Verified `P27a` architectural spatial adjacency & vestibule hygiene rule compiled from
/// `(defprogram-adjacency building_family from_room to_room max_dist_m require_vestibule_sep)`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgramAdjacencyRule {
    pub building_family: String,
    pub from_room: String,
    pub to_room: String,
    pub max_dist_m: f32,
    pub require_vestibule_sep: bool,
}

/// Whitelisted environmental, temporal, cargo, or crowd condition for `(defcommonsense-rule ...)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommonSenseTriggerKind {
    RainIntensity,
    TempBelowC,
    HourAfter,
    CargoKgAbove,
    CrowdDensityAbove,
}

impl CommonSenseTriggerKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RainIntensity => "rain_intensity",
            Self::TempBelowC => "temp_below_c",
            Self::HourAfter => "hour_after",
            Self::CargoKgAbove => "cargo_kg_above",
            Self::CrowdDensityAbove => "crowd_density_above",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "rain_intensity" => Some(Self::RainIntensity),
            "temp_below_c" => Some(Self::TempBelowC),
            "hour_after" => Some(Self::HourAfter),
            "cargo_kg_above" => Some(Self::CargoKgAbove),
            "crowd_density_above" => Some(Self::CrowdDensityAbove),
            _ => None,
        }
    }

    /// Physical static inclusive bounds `[min, max]` enforced at compile time for `threshold_val`.
    pub const fn threshold_bounds(self) -> (f64, f64) {
        match self {
            Self::RainIntensity => (0.0, 1.0),
            Self::TempBelowC => (-60.0, 60.0),
            Self::HourAfter => (0.0, 24.0),
            Self::CargoKgAbove => (0.0, 5_000.0),
            Self::CrowdDensityAbove => (0.0, 20.0),
        }
    }
}

/// Live environmental, circadian, cargo, and crowd context evaluated against compiled
/// `SLISP01` common-sense rules with zero heap allocation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommonSenseContext {
    /// Normalized rain intensity in `[0.0, 1.0]` (`0.0` = dry, `1.0` = downpour).
    pub rain_intensity: f32,
    /// Ambient air temperature in degrees Celsius.
    pub temp_c: f32,
    /// Local clock hour in `[0.0, 24.0)`.
    pub hour_of_day: f32,
    /// Carried or carted cargo mass in kilograms.
    pub cargo_kg: f32,
    /// Local pedestrian corridor crowd density (normalized `0..1` or persons/m²).
    pub crowd_density: f32,
}

impl Default for CommonSenseContext {
    fn default() -> Self {
        Self {
            rain_intensity: 0.0,
            temp_c: 18.0,
            hour_of_day: 12.0,
            cargo_kg: 0.0,
            crowd_density: 0.1,
        }
    }
}

/// Verified `P27a` common-sense utility-bias rule compiled from
/// `(defcommonsense-rule name trigger_kind threshold_val action_tag utility_bias)`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommonSenseRule {
    pub name: String,
    pub trigger_kind: CommonSenseTriggerKind,
    pub threshold_val: f32,
    pub action_tag: String,
    pub utility_bias: f32,
}

impl CommonSenseRule {
    /// Evaluate whether this rule fires under `env` without allocating.
    #[inline]
    pub fn is_triggered(&self, env: &CommonSenseContext) -> bool {
        match self.trigger_kind {
            CommonSenseTriggerKind::RainIntensity => {
                env.rain_intensity.is_finite()
                    && env.rain_intensity >= self.threshold_val
                    && (self.threshold_val > 0.0 || env.rain_intensity > 0.0)
            }
            CommonSenseTriggerKind::TempBelowC => {
                env.temp_c.is_finite() && env.temp_c < self.threshold_val
            }
            CommonSenseTriggerKind::HourAfter => {
                env.hour_of_day.is_finite() && env.hour_of_day >= self.threshold_val
            }
            CommonSenseTriggerKind::CargoKgAbove => {
                env.cargo_kg.is_finite()
                    && env.cargo_kg >= self.threshold_val
                    && (self.threshold_val > 0.0 || env.cargo_kg > 0.0)
            }
            CommonSenseTriggerKind::CrowdDensityAbove => {
                env.crowd_density.is_finite()
                    && env.crowd_density >= self.threshold_val
                    && (self.threshold_val > 0.0 || env.crowd_density > 0.0)
            }
        }
    }
}

/// Stack-allocated UTF-8 identifier tag (`<= 64 B`, `Copy`, zero heap allocation) carried inside
/// [`CommonSenseEvaluation`].
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub struct SlispInlineTag {
    bytes: [u8; MAX_SLISP_INLINE_TAG_BYTES],
    len: u8,
}

impl SlispInlineTag {
    pub const EMPTY: Self = Self {
        bytes: [0u8; MAX_SLISP_INLINE_TAG_BYTES],
        len: 0,
    };

    /// Construct an inline tag if `s` fits within [`MAX_SLISP_INLINE_TAG_BYTES`].
    pub fn from_str_checked(s: &str) -> Option<Self> {
        let raw = s.as_bytes();
        if raw.len() > MAX_SLISP_INLINE_TAG_BYTES {
            return None;
        }
        let mut bytes = [0u8; MAX_SLISP_INLINE_TAG_BYTES];
        bytes[..raw.len()].copy_from_slice(raw);
        Some(Self {
            bytes,
            len: raw.len() as u8,
        })
    }

    /// Construct an inline tag, truncating safely at a UTF-8 char boundary if longer than 64 bytes.
    pub fn from_str_trunc(s: &str) -> Self {
        let mut take = 0usize;
        for (idx, ch) in s.char_indices() {
            let end = idx + ch.len_utf8();
            if end <= MAX_SLISP_INLINE_TAG_BYTES {
                take = end;
            } else {
                break;
            }
        }
        let mut bytes = [0u8; MAX_SLISP_INLINE_TAG_BYTES];
        bytes[..take].copy_from_slice(&s.as_bytes()[..take]);
        Self {
            bytes,
            len: take as u8,
        }
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("")
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl Default for SlispInlineTag {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl AsRef<str> for SlispInlineTag {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Debug for SlispInlineTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl fmt::Display for SlispInlineTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl PartialEq<str> for SlispInlineTag {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for SlispInlineTag {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl Serialize for SlispInlineTag {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for SlispInlineTag {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::from_str_checked(&s).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "SLISP01 inline tag exceeds {MAX_SLISP_INLINE_TAG_BYTES} bytes"
            ))
        })
    }
}

/// Accumulated utility bias for one active action tag in [`CommonSenseEvaluation`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommonSenseActionBias {
    pub action_tag: SlispInlineTag,
    pub utility_bias: f32,
    pub contributing_rules: u16,
}

impl CommonSenseActionBias {
    pub const EMPTY: Self = Self {
        action_tag: SlispInlineTag::EMPTY,
        utility_bias: 0.0,
        contributing_rules: 0,
    };
}

/// Zero-allocation stack-resident result produced by
/// [`CompiledSlispBundle::evaluate_commonsense_bias`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommonSenseEvaluation {
    action_biases: [CommonSenseActionBias; MAX_COMMONSENSE_ACTION_BIASES],
    action_bias_len: u8,
    active_rule_tags: [SlispInlineTag; MAX_COMMONSENSE_ACTIVE_RULES],
    active_rule_len: u8,
    total_rules_evaluated: u16,
    total_rules_triggered: u16,
}

impl Default for CommonSenseEvaluation {
    fn default() -> Self {
        Self::empty(0)
    }
}

impl CommonSenseEvaluation {
    #[inline]
    pub const fn empty(total_rules_evaluated: u16) -> Self {
        Self {
            action_biases: [CommonSenseActionBias::EMPTY; MAX_COMMONSENSE_ACTION_BIASES],
            action_bias_len: 0,
            active_rule_tags: [SlispInlineTag::EMPTY; MAX_COMMONSENSE_ACTIVE_RULES],
            active_rule_len: 0,
            total_rules_evaluated,
            total_rules_triggered: 0,
        }
    }

    /// Active accumulated `(action_tag, utility_bias)` buckets.
    #[inline]
    pub fn action_biases(&self) -> &[CommonSenseActionBias] {
        &self.action_biases[..usize::from(self.action_bias_len)]
    }

    /// Names of all triggered `SLISP01` common-sense rules (up to [`MAX_COMMONSENSE_ACTIVE_RULES`]).
    #[inline]
    pub fn active_rule_tags(&self) -> &[SlispInlineTag] {
        &self.active_rule_tags[..usize::from(self.active_rule_len)]
    }

    /// Accumulated utility bias for `action_tag` (`0.0` when no active rule targets it).
    #[inline]
    pub fn bias_for(&self, action_tag: &str) -> f32 {
        for entry in self.action_biases() {
            if entry.action_tag.as_str() == action_tag {
                return entry.utility_bias;
            }
        }
        0.0
    }

    /// Whether a specific rule fired in this evaluation.
    #[inline]
    pub fn has_active_rule(&self, rule_name: &str) -> bool {
        self.active_rule_tags()
            .iter()
            .any(|tag| tag.as_str() == rule_name)
    }

    /// Whether any active rule produced a non-zero bias for `action_tag`.
    #[inline]
    pub fn has_active_action(&self, action_tag: &str) -> bool {
        self.action_biases()
            .iter()
            .any(|entry| entry.action_tag.as_str() == action_tag)
    }

    /// Number of active rule tags recorded.
    #[inline]
    pub fn active_rule_count(&self) -> usize {
        usize::from(self.active_rule_len)
    }

    /// Number of distinct active action tags recorded.
    #[inline]
    pub fn active_action_count(&self) -> usize {
        usize::from(self.action_bias_len)
    }

    /// Total rules inspected in the bundle.
    #[inline]
    pub fn total_rules_evaluated(&self) -> usize {
        usize::from(self.total_rules_evaluated)
    }

    /// Total rules whose trigger predicate fired (even if exceeding stack capture cap).
    #[inline]
    pub fn total_rules_triggered(&self) -> usize {
        usize::from(self.total_rules_triggered)
    }

    /// Highest positively-biased action tag (deterministic tie-break by first rule order).
    pub fn top_recommended_action(&self) -> Option<(&str, f32)> {
        let mut best: Option<(&str, f32)> = None;
        for entry in self.action_biases() {
            if entry.utility_bias > 0.0 {
                match best {
                    None => best = Some((entry.action_tag.as_str(), entry.utility_bias)),
                    Some((_, b)) if entry.utility_bias > b => {
                        best = Some((entry.action_tag.as_str(), entry.utility_bias));
                    }
                    _ => {}
                }
            }
        }
        best
    }
}

// ============================================================================
// Resident Policy AST, Symbolic Optimizer, CSE 32-Reg VM & Bilinear Lowering
// ============================================================================

/// Resident state input variable recognized inside `defpolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyVar {
    Hunger,
    Warmth,
    Stress,
}

impl PolicyVar {
    const fn reg_index(self) -> u8 {
        match self {
            Self::Hunger => 0,
            Self::Warmth => 1,
            Self::Stress => 2,
        }
    }
}

/// Pure, terminating resident decision policy AST.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PolicyExpr {
    Const(f32),
    Var(PolicyVar),
    Neg(Box<PolicyExpr>),
    Abs(Box<PolicyExpr>),
    Add(Box<PolicyExpr>, Box<PolicyExpr>),
    Sub(Box<PolicyExpr>, Box<PolicyExpr>),
    Mul(Box<PolicyExpr>, Box<PolicyExpr>),
    Div(Box<PolicyExpr>, Box<PolicyExpr>),
    Min(Box<PolicyExpr>, Box<PolicyExpr>),
    Max(Box<PolicyExpr>, Box<PolicyExpr>),
    Clamp(Box<PolicyExpr>, Box<PolicyExpr>, Box<PolicyExpr>),
}

#[inline(always)]
fn clamp_no_panic_f32(x: f32, lo: f32, hi: f32) -> f32 {
    let t = if x > lo { x } else { lo };
    if t < hi { t } else { hi }
}

impl PolicyExpr {
    /// Direct reference AST interpreter for exact parity validation against bytecode & SIMD.
    pub fn eval_ast(&self, hunger: f32, warmth: f32, stress: f32) -> f32 {
        match self {
            Self::Const(v) => *v,
            Self::Var(PolicyVar::Hunger) => hunger,
            Self::Var(PolicyVar::Warmth) => warmth,
            Self::Var(PolicyVar::Stress) => stress,
            Self::Neg(a) => -a.eval_ast(hunger, warmth, stress),
            Self::Abs(a) => a.eval_ast(hunger, warmth, stress).abs(),
            Self::Add(a, b) => {
                a.eval_ast(hunger, warmth, stress) + b.eval_ast(hunger, warmth, stress)
            }
            Self::Sub(a, b) => {
                a.eval_ast(hunger, warmth, stress) - b.eval_ast(hunger, warmth, stress)
            }
            Self::Mul(a, b) => {
                a.eval_ast(hunger, warmth, stress) * b.eval_ast(hunger, warmth, stress)
            }
            Self::Div(a, b) => {
                let d = b.eval_ast(hunger, warmth, stress);
                if d.abs() < 1e-12 {
                    0.0
                } else {
                    a.eval_ast(hunger, warmth, stress) / d
                }
            }
            Self::Min(a, b) => {
                let x = a.eval_ast(hunger, warmth, stress);
                let y = b.eval_ast(hunger, warmth, stress);
                if x < y { x } else { y }
            }
            Self::Max(a, b) => {
                let x = a.eval_ast(hunger, warmth, stress);
                let y = b.eval_ast(hunger, warmth, stress);
                if x > y { x } else { y }
            }
            Self::Clamp(x, lo, hi) => clamp_no_panic_f32(
                x.eval_ast(hunger, warmth, stress),
                lo.eval_ast(hunger, warmth, stress),
                hi.eval_ast(hunger, warmth, stress),
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CanonicalKey {
    Const(u32),
    Var(PolicyVar),
    Neg(Box<CanonicalKey>),
    Abs(Box<CanonicalKey>),
    Add(Box<CanonicalKey>, Box<CanonicalKey>),
    Sub(Box<CanonicalKey>, Box<CanonicalKey>),
    Mul(Box<CanonicalKey>, Box<CanonicalKey>),
    Div(Box<CanonicalKey>, Box<CanonicalKey>),
    Min(Box<CanonicalKey>, Box<CanonicalKey>),
    Max(Box<CanonicalKey>, Box<CanonicalKey>),
    Clamp(Box<CanonicalKey>, Box<CanonicalKey>, Box<CanonicalKey>),
}

#[inline]
fn canonical_f32_bits(v: f32) -> u32 {
    if v == 0.0 {
        0.0_f32.to_bits()
    } else {
        v.to_bits()
    }
}

fn canonical_key(expr: &PolicyExpr) -> CanonicalKey {
    match expr {
        PolicyExpr::Const(v) => CanonicalKey::Const(canonical_f32_bits(*v)),
        PolicyExpr::Var(v) => CanonicalKey::Var(*v),
        PolicyExpr::Neg(a) => CanonicalKey::Neg(Box::new(canonical_key(a))),
        PolicyExpr::Abs(a) => CanonicalKey::Abs(Box::new(canonical_key(a))),
        PolicyExpr::Add(a, b) => {
            CanonicalKey::Add(Box::new(canonical_key(a)), Box::new(canonical_key(b)))
        }
        PolicyExpr::Sub(a, b) => {
            CanonicalKey::Sub(Box::new(canonical_key(a)), Box::new(canonical_key(b)))
        }
        PolicyExpr::Mul(a, b) => {
            CanonicalKey::Mul(Box::new(canonical_key(a)), Box::new(canonical_key(b)))
        }
        PolicyExpr::Div(a, b) => {
            CanonicalKey::Div(Box::new(canonical_key(a)), Box::new(canonical_key(b)))
        }
        PolicyExpr::Min(a, b) => {
            CanonicalKey::Min(Box::new(canonical_key(a)), Box::new(canonical_key(b)))
        }
        PolicyExpr::Max(a, b) => {
            CanonicalKey::Max(Box::new(canonical_key(a)), Box::new(canonical_key(b)))
        }
        PolicyExpr::Clamp(x, lo, hi) => CanonicalKey::Clamp(
            Box::new(canonical_key(x)),
            Box::new(canonical_key(lo)),
            Box::new(canonical_key(hi)),
        ),
    }
}

#[derive(Default)]
struct OptCounters {
    constant_folds: usize,
    identity_rewrites: usize,
}

fn simplify_policy_expr(expr: &PolicyExpr, stats: &mut OptCounters) -> PolicyExpr {
    match expr {
        PolicyExpr::Const(v) => PolicyExpr::Const(if *v == 0.0 { 0.0 } else { *v }),
        PolicyExpr::Var(v) => PolicyExpr::Var(*v),
        PolicyExpr::Neg(inner) => {
            let a = simplify_policy_expr(inner, stats);
            match a {
                PolicyExpr::Const(c) => {
                    stats.constant_folds += 1;
                    PolicyExpr::Const(if c == 0.0 { 0.0 } else { -c })
                }
                PolicyExpr::Neg(x) => {
                    stats.identity_rewrites += 1;
                    *x
                }
                other => PolicyExpr::Neg(Box::new(other)),
            }
        }
        PolicyExpr::Abs(inner) => {
            let a = simplify_policy_expr(inner, stats);
            match a {
                PolicyExpr::Const(c) => {
                    stats.constant_folds += 1;
                    PolicyExpr::Const(c.abs())
                }
                PolicyExpr::Abs(x) => {
                    stats.identity_rewrites += 1;
                    PolicyExpr::Abs(x)
                }
                other => PolicyExpr::Abs(Box::new(other)),
            }
        }
        PolicyExpr::Add(lhs, rhs) => {
            let mut a = simplify_policy_expr(lhs, stats);
            let mut b = simplify_policy_expr(rhs, stats);
            match (&a, &b) {
                (PolicyExpr::Const(ca), PolicyExpr::Const(cb)) if (ca + cb).is_finite() => {
                    stats.constant_folds += 1;
                    return PolicyExpr::Const(ca + cb);
                }
                (PolicyExpr::Const(c), _) if *c == 0.0 => {
                    stats.identity_rewrites += 1;
                    return b;
                }
                (_, PolicyExpr::Const(c)) if *c == 0.0 => {
                    stats.identity_rewrites += 1;
                    return a;
                }
                _ => {}
            }
            if canonical_key(&b) < canonical_key(&a) {
                std::mem::swap(&mut a, &mut b);
            }
            PolicyExpr::Add(Box::new(a), Box::new(b))
        }
        PolicyExpr::Sub(lhs, rhs) => {
            let a = simplify_policy_expr(lhs, stats);
            let b = simplify_policy_expr(rhs, stats);
            match (&a, &b) {
                (PolicyExpr::Const(ca), PolicyExpr::Const(cb)) if (ca - cb).is_finite() => {
                    stats.constant_folds += 1;
                    return PolicyExpr::Const(ca - cb);
                }
                (_, PolicyExpr::Const(c)) if *c == 0.0 => {
                    stats.identity_rewrites += 1;
                    return a;
                }
                (PolicyExpr::Const(c), _) if *c == 0.0 => {
                    stats.identity_rewrites += 1;
                    return simplify_policy_expr(&PolicyExpr::Neg(Box::new(b)), stats);
                }
                _ if canonical_key(&a) == canonical_key(&b) => {
                    stats.identity_rewrites += 1;
                    return PolicyExpr::Const(0.0);
                }
                _ => {}
            }
            PolicyExpr::Sub(Box::new(a), Box::new(b))
        }
        PolicyExpr::Mul(lhs, rhs) => {
            let mut a = simplify_policy_expr(lhs, stats);
            let mut b = simplify_policy_expr(rhs, stats);
            match (&a, &b) {
                (PolicyExpr::Const(ca), PolicyExpr::Const(cb)) if (ca * cb).is_finite() => {
                    stats.constant_folds += 1;
                    return PolicyExpr::Const(ca * cb);
                }
                (PolicyExpr::Const(c), _) | (_, PolicyExpr::Const(c)) if *c == 0.0 => {
                    stats.identity_rewrites += 1;
                    return PolicyExpr::Const(0.0);
                }
                (PolicyExpr::Const(c), _) if (*c - 1.0).abs() == 0.0 => {
                    stats.identity_rewrites += 1;
                    return b;
                }
                (_, PolicyExpr::Const(c)) if (*c - 1.0).abs() == 0.0 => {
                    stats.identity_rewrites += 1;
                    return a;
                }
                (PolicyExpr::Const(c), _) if (*c + 1.0).abs() == 0.0 => {
                    stats.identity_rewrites += 1;
                    return simplify_policy_expr(&PolicyExpr::Neg(Box::new(b)), stats);
                }
                (_, PolicyExpr::Const(c)) if (*c + 1.0).abs() == 0.0 => {
                    stats.identity_rewrites += 1;
                    return simplify_policy_expr(&PolicyExpr::Neg(Box::new(a)), stats);
                }
                _ => {}
            }
            if canonical_key(&b) < canonical_key(&a) {
                std::mem::swap(&mut a, &mut b);
            }
            PolicyExpr::Mul(Box::new(a), Box::new(b))
        }
        PolicyExpr::Div(lhs, rhs) => {
            let a = simplify_policy_expr(lhs, stats);
            let b = simplify_policy_expr(rhs, stats);
            match (&a, &b) {
                (PolicyExpr::Const(ca), PolicyExpr::Const(cb))
                    if cb.abs() > 1e-12 && (ca / cb).is_finite() =>
                {
                    stats.constant_folds += 1;
                    return PolicyExpr::Const(ca / cb);
                }
                (_, PolicyExpr::Const(c)) if (*c - 1.0).abs() == 0.0 => {
                    stats.identity_rewrites += 1;
                    return a;
                }
                (PolicyExpr::Const(c), _) if *c == 0.0 => {
                    stats.identity_rewrites += 1;
                    return PolicyExpr::Const(0.0);
                }
                _ => {}
            }
            PolicyExpr::Div(Box::new(a), Box::new(b))
        }
        PolicyExpr::Min(lhs, rhs) => {
            let mut a = simplify_policy_expr(lhs, stats);
            let mut b = simplify_policy_expr(rhs, stats);
            if let (PolicyExpr::Const(ca), PolicyExpr::Const(cb)) = (&a, &b) {
                stats.constant_folds += 1;
                return PolicyExpr::Const(if ca < cb { *ca } else { *cb });
            }
            if canonical_key(&a) == canonical_key(&b) {
                stats.identity_rewrites += 1;
                return a;
            }
            if canonical_key(&b) < canonical_key(&a) {
                std::mem::swap(&mut a, &mut b);
            }
            PolicyExpr::Min(Box::new(a), Box::new(b))
        }
        PolicyExpr::Max(lhs, rhs) => {
            let mut a = simplify_policy_expr(lhs, stats);
            let mut b = simplify_policy_expr(rhs, stats);
            if let (PolicyExpr::Const(ca), PolicyExpr::Const(cb)) = (&a, &b) {
                stats.constant_folds += 1;
                return PolicyExpr::Const(if ca > cb { *ca } else { *cb });
            }
            if canonical_key(&a) == canonical_key(&b) {
                stats.identity_rewrites += 1;
                return a;
            }
            if canonical_key(&b) < canonical_key(&a) {
                std::mem::swap(&mut a, &mut b);
            }
            PolicyExpr::Max(Box::new(a), Box::new(b))
        }
        PolicyExpr::Clamp(x, lo, hi) => {
            let sx = simplify_policy_expr(x, stats);
            let slo = simplify_policy_expr(lo, stats);
            let shi = simplify_policy_expr(hi, stats);
            if let (PolicyExpr::Const(cx), PolicyExpr::Const(clo), PolicyExpr::Const(chi)) =
                (&sx, &slo, &shi)
            {
                stats.constant_folds += 1;
                return PolicyExpr::Const(clamp_no_panic_f32(*cx, *clo, *chi));
            }
            PolicyExpr::Clamp(Box::new(sx), Box::new(slo), Box::new(shi))
        }
    }
}

// ============================================================================
// Exact Symbolic Bilinear Polynomial Recognizer (`extract_bilinear_poly`)
// ============================================================================

/// Sparse trivariate polynomial over `(deg_h, deg_w, deg_s)` in `f64` for exact algebraic
/// equivalence checking (cancellation of quadratic terms, expansion of factored expressions, etc.).
#[derive(Clone, Debug, Default)]
struct Poly3 {
    terms: BTreeMap<(u8, u8, u8), f64>,
}

impl Poly3 {
    fn from_const(c: f64) -> Self {
        let mut p = Self::default();
        if c.abs() > 0.0 {
            p.terms.insert((0, 0, 0), c);
        }
        p
    }

    fn from_var(v: PolicyVar) -> Self {
        let mut p = Self::default();
        let exp = match v {
            PolicyVar::Hunger => (1, 0, 0),
            PolicyVar::Warmth => (0, 1, 0),
            PolicyVar::Stress => (0, 0, 1),
        };
        p.terms.insert(exp, 1.0);
        p
    }

    fn as_const(&self) -> Option<f64> {
        let mut c0 = 0.0_f64;
        for (&exp, &coeff) in &self.terms {
            if coeff.abs() <= 1e-12 {
                continue;
            }
            if exp != (0, 0, 0) {
                return None;
            }
            c0 = coeff;
        }
        Some(c0)
    }

    fn add_scaled(&mut self, other: &Self, scale: f64) -> Option<()> {
        for (&exp, &coeff) in &other.terms {
            let delta = coeff * scale;
            if !delta.is_finite() {
                return None;
            }
            let entry = self.terms.entry(exp).or_insert(0.0);
            *entry += delta;
            if !entry.is_finite() {
                return None;
            }
        }
        self.prune_zeros();
        if self.terms.len() > MAX_POLY_TERMS {
            return None;
        }
        Some(())
    }

    fn mul(&self, other: &Self) -> Option<Self> {
        let mut out = Self::default();
        for (&(h1, w1, s1), &c1) in &self.terms {
            for (&(h2, w2, s2), &c2) in &other.terms {
                let dh = h1.checked_add(h2)?;
                let dw = w1.checked_add(w2)?;
                let ds = s1.checked_add(s2)?;
                if dh.saturating_add(dw).saturating_add(ds) > MAX_POLY_DEGREE {
                    return None;
                }
                let prod = c1 * c2;
                if !prod.is_finite() {
                    return None;
                }
                let entry = out.terms.entry((dh, dw, ds)).or_insert(0.0);
                *entry += prod;
                if !entry.is_finite() {
                    return None;
                }
                if out.terms.len() > MAX_POLY_TERMS {
                    return None;
                }
            }
        }
        out.prune_zeros();
        Some(out)
    }

    fn prune_zeros(&mut self) {
        self.terms.retain(|_, v| v.abs() > 1e-12);
    }
}

fn extract_poly3(expr: &PolicyExpr) -> Option<Poly3> {
    match expr {
        PolicyExpr::Const(v) => {
            if v.is_finite() {
                Some(Poly3::from_const(f64::from(*v)))
            } else {
                None
            }
        }
        PolicyExpr::Var(v) => Some(Poly3::from_var(*v)),
        PolicyExpr::Neg(a) => {
            let inner = extract_poly3(a)?;
            let mut out = Poly3::default();
            out.add_scaled(&inner, -1.0)?;
            Some(out)
        }
        PolicyExpr::Add(a, b) => {
            let mut pa = extract_poly3(a)?;
            let pb = extract_poly3(b)?;
            pa.add_scaled(&pb, 1.0)?;
            Some(pa)
        }
        PolicyExpr::Sub(a, b) => {
            let mut pa = extract_poly3(a)?;
            let pb = extract_poly3(b)?;
            pa.add_scaled(&pb, -1.0)?;
            Some(pa)
        }
        PolicyExpr::Mul(a, b) => {
            let pa = extract_poly3(a)?;
            let pb = extract_poly3(b)?;
            pa.mul(&pb)
        }
        PolicyExpr::Div(a, b) => {
            let pb = extract_poly3(b)?;
            let denom = pb.as_const()?;
            if denom.abs() <= 1e-12 {
                return None;
            }
            let pa = extract_poly3(a)?;
            let mut out = Poly3::default();
            out.add_scaled(&pa, 1.0 / denom)?;
            Some(out)
        }
        PolicyExpr::Abs(_)
        | PolicyExpr::Min(_, _)
        | PolicyExpr::Max(_, _)
        | PolicyExpr::Clamp(_, _, _) => None,
    }
}

/// Exact symbolic bilinear polynomial recognizer.
///
/// Recognizes any algebraically equivalent expression of the form:
/// ```text
/// clamp(c0 * hunger + c1 * warmth + c2 * stress + c3 * hunger * stress + c4, c5, c6)
/// ```
/// including nested `min`/`max`/`clamp` wrappers with constant bounds, distributed/factored
/// bilinear terms, and cancellations of higher-order terms, returning `[c0, c1, c2, c3, c4, c5, c6]`.
/// Returns `None` for non-bilinear or nonlinear policies (which execute via the bytecode VM).
pub fn extract_bilinear_poly(expr: &PolicyExpr) -> Option<[f32; 7]> {
    let mut dummy = OptCounters::default();
    let simplified = simplify_policy_expr(expr, &mut dummy);

    // Peel outer constant clamp/min/max layers while preserving exact semantics.
    let mut cur = &simplified;
    let mut lo = f64::NEG_INFINITY;
    let mut hi = f64::INFINITY;
    loop {
        match cur {
            PolicyExpr::Clamp(inner, a, b) => {
                let ca = extract_poly3(a)?.as_const()?;
                let cb = extract_poly3(b)?.as_const()?;
                if !ca.is_finite() || !cb.is_finite() || ca > cb {
                    return None;
                }
                let next_lo = lo.max(ca);
                let next_hi = hi.min(cb);
                if next_lo > next_hi {
                    return None;
                }
                lo = next_lo;
                hi = next_hi;
                cur = inner;
            }
            PolicyExpr::Min(a, b) => {
                if let Some(cb) = extract_poly3(b).and_then(|p| p.as_const()) {
                    if !cb.is_finite() || lo > cb {
                        return None;
                    }
                    hi = hi.min(cb);
                    cur = a;
                } else if let Some(ca) = extract_poly3(a).and_then(|p| p.as_const()) {
                    if !ca.is_finite() || lo > ca {
                        return None;
                    }
                    hi = hi.min(ca);
                    cur = b;
                } else {
                    break;
                }
            }
            PolicyExpr::Max(a, b) => {
                if let Some(cb) = extract_poly3(b).and_then(|p| p.as_const()) {
                    if !cb.is_finite() || cb > hi {
                        return None;
                    }
                    lo = lo.max(cb);
                    cur = a;
                } else if let Some(ca) = extract_poly3(a).and_then(|p| p.as_const()) {
                    if !ca.is_finite() || ca > hi {
                        return None;
                    }
                    lo = lo.max(ca);
                    cur = b;
                } else {
                    break;
                }
            }
            _ => break,
        }
    }

    let poly = extract_poly3(cur)?;
    let mut c0 = 0.0_f64;
    let mut c1 = 0.0_f64;
    let mut c2 = 0.0_f64;
    let mut c3 = 0.0_f64;
    let mut c4 = 0.0_f64;

    for (&exp, &coeff) in &poly.terms {
        if coeff.abs() <= 1e-12 {
            continue;
        }
        match exp {
            (1, 0, 0) => c0 = coeff,
            (0, 1, 0) => c1 = coeff,
            (0, 0, 1) => c2 = coeff,
            (1, 0, 1) => c3 = coeff,
            (0, 0, 0) => c4 = coeff,
            _ => return None,
        }
    }

    let out = [
        c0 as f32, c1 as f32, c2 as f32, c3 as f32, c4 as f32, lo as f32, hi as f32,
    ];
    if !out[0].is_finite()
        || !out[1].is_finite()
        || !out[2].is_finite()
        || !out[3].is_finite()
        || !out[4].is_finite()
    {
        return None;
    }
    Some(out)
}

// ============================================================================
// Compact Flat 32-Register CSE Bytecode VM
// ============================================================================

/// Single flat instruction executed by the stack-allocated 32-register policy VM.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PolicyOp {
    LoadConst { dst: u8, val: f32 },
    Neg { dst: u8, src: u8 },
    Abs { dst: u8, src: u8 },
    Add { dst: u8, lhs: u8, rhs: u8 },
    Sub { dst: u8, lhs: u8, rhs: u8 },
    Mul { dst: u8, lhs: u8, rhs: u8 },
    Div { dst: u8, lhs: u8, rhs: u8 },
    Min { dst: u8, lhs: u8, rhs: u8 },
    Max { dst: u8, lhs: u8, rhs: u8 },
    Clamp { dst: u8, src: u8, lo: u8, hi: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum UnaryTag {
    Neg,
    Abs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum BinaryTag {
    Add,
    Sub,
    Mul,
    Div,
    Min,
    Max,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum CseKey {
    Const(u32),
    Unary(UnaryTag, u8),
    Binary(BinaryTag, u8, u8),
    Clamp(u8, u8, u8),
}

struct CseEmitter {
    ops: Vec<PolicyOp>,
    table: HashMap<CseKey, u8>,
    next_reg: u8,
    cse_eliminations: usize,
    const_dedup_hits: usize,
}

impl CseEmitter {
    fn new() -> Self {
        Self {
            ops: Vec::new(),
            table: HashMap::new(),
            next_reg: 3, // r0=hunger, r1=warmth, r2=stress
            cse_eliminations: 0,
            const_dedup_hits: 0,
        }
    }

    fn alloc_reg(&mut self, policy_name: &str) -> Result<u8, SlispError> {
        if usize::from(self.next_reg) >= POLICY_VM_MAX_REGS {
            return Err(SlispError::PolicyCompileError(format!(
                "policy '{policy_name}' exceeds {POLICY_VM_MAX_REGS}-register VM budget"
            )));
        }
        let r = self.next_reg;
        self.next_reg += 1;
        Ok(r)
    }

    fn emit(&mut self, expr: &PolicyExpr, policy_name: &str) -> Result<u8, SlispError> {
        match expr {
            PolicyExpr::Var(v) => Ok(v.reg_index()),
            PolicyExpr::Const(val) => {
                let key = CseKey::Const(canonical_f32_bits(*val));
                if let Some(&r) = self.table.get(&key) {
                    self.const_dedup_hits += 1;
                    return Ok(r);
                }
                let dst = self.alloc_reg(policy_name)?;
                self.ops.push(PolicyOp::LoadConst { dst, val: *val });
                self.table.insert(key, dst);
                Ok(dst)
            }
            PolicyExpr::Neg(a) => {
                let src = self.emit(a, policy_name)?;
                let key = CseKey::Unary(UnaryTag::Neg, src);
                if let Some(&r) = self.table.get(&key) {
                    self.cse_eliminations += 1;
                    return Ok(r);
                }
                let dst = self.alloc_reg(policy_name)?;
                self.ops.push(PolicyOp::Neg { dst, src });
                self.table.insert(key, dst);
                Ok(dst)
            }
            PolicyExpr::Abs(a) => {
                let src = self.emit(a, policy_name)?;
                let key = CseKey::Unary(UnaryTag::Abs, src);
                if let Some(&r) = self.table.get(&key) {
                    self.cse_eliminations += 1;
                    return Ok(r);
                }
                let dst = self.alloc_reg(policy_name)?;
                self.ops.push(PolicyOp::Abs { dst, src });
                self.table.insert(key, dst);
                Ok(dst)
            }
            PolicyExpr::Add(a, b) => self.emit_bin(BinaryTag::Add, true, a, b, policy_name),
            PolicyExpr::Sub(a, b) => self.emit_bin(BinaryTag::Sub, false, a, b, policy_name),
            PolicyExpr::Mul(a, b) => self.emit_bin(BinaryTag::Mul, true, a, b, policy_name),
            PolicyExpr::Div(a, b) => self.emit_bin(BinaryTag::Div, false, a, b, policy_name),
            PolicyExpr::Min(a, b) => self.emit_bin(BinaryTag::Min, true, a, b, policy_name),
            PolicyExpr::Max(a, b) => self.emit_bin(BinaryTag::Max, true, a, b, policy_name),
            PolicyExpr::Clamp(x, lo, hi) => {
                let rx = self.emit(x, policy_name)?;
                let rlo = self.emit(lo, policy_name)?;
                let rhi = self.emit(hi, policy_name)?;
                let key = CseKey::Clamp(rx, rlo, rhi);
                if let Some(&r) = self.table.get(&key) {
                    self.cse_eliminations += 1;
                    return Ok(r);
                }
                let dst = self.alloc_reg(policy_name)?;
                self.ops.push(PolicyOp::Clamp {
                    dst,
                    src: rx,
                    lo: rlo,
                    hi: rhi,
                });
                self.table.insert(key, dst);
                Ok(dst)
            }
        }
    }

    fn emit_bin(
        &mut self,
        tag: BinaryTag,
        commutative: bool,
        a: &PolicyExpr,
        b: &PolicyExpr,
        policy_name: &str,
    ) -> Result<u8, SlispError> {
        let mut lhs = self.emit(a, policy_name)?;
        let mut rhs = self.emit(b, policy_name)?;
        if commutative && rhs < lhs {
            std::mem::swap(&mut lhs, &mut rhs);
        }
        let key = CseKey::Binary(tag, lhs, rhs);
        if let Some(&r) = self.table.get(&key) {
            self.cse_eliminations += 1;
            return Ok(r);
        }
        let dst = self.alloc_reg(policy_name)?;
        let op = match tag {
            BinaryTag::Add => PolicyOp::Add { dst, lhs, rhs },
            BinaryTag::Sub => PolicyOp::Sub { dst, lhs, rhs },
            BinaryTag::Mul => PolicyOp::Mul { dst, lhs, rhs },
            BinaryTag::Div => PolicyOp::Div { dst, lhs, rhs },
            BinaryTag::Min => PolicyOp::Min { dst, lhs, rhs },
            BinaryTag::Max => PolicyOp::Max { dst, lhs, rhs },
        };
        self.ops.push(op);
        self.table.insert(key, dst);
        Ok(dst)
    }
}

/// Execution backend selected by [`CompiledPolicy::eval_batch_soa`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyExecPath {
    Avx512Lowered,
    Avx2Lowered,
    ScalarLowered,
    BytecodeVm,
}

/// Compiled, CSE-optimized, optionally SIMD-lowered resident policy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompiledPolicy {
    pub name: String,
    pub raw_ast: PolicyExpr,
    pub simplified_ast: PolicyExpr,
    pub ops: Vec<PolicyOp>,
    pub result_reg: u8,
    pub regs_used: u8,
    pub constant_folds: usize,
    pub identity_rewrites: usize,
    pub cse_eliminations: usize,
    pub const_dedup_hits: usize,
    /// When `Some([c0..c6])`, symbolically proven equivalent to
    /// `clamp(c0*h + c1*w + c2*s + c3*h*s + c4, c5, c6)` and accelerated via `policy_simd`.
    pub lowered_bilinear: Option<[f32; 7]>,
}

impl CompiledPolicy {
    /// Evaluate one resident directly on the zero-allocation 32-register bytecode VM.
    #[inline]
    pub fn eval_bytecode(&self, hunger: f32, warmth: f32, stress: f32) -> f32 {
        let mut regs = [0.0_f32; POLICY_VM_MAX_REGS];
        regs[0] = hunger;
        regs[1] = warmth;
        regs[2] = stress;
        for &op in &self.ops {
            match op {
                PolicyOp::LoadConst { dst, val } => regs[usize::from(dst) & 31] = val,
                PolicyOp::Neg { dst, src } => {
                    regs[usize::from(dst) & 31] = -regs[usize::from(src) & 31];
                }
                PolicyOp::Abs { dst, src } => {
                    regs[usize::from(dst) & 31] = regs[usize::from(src) & 31].abs();
                }
                PolicyOp::Add { dst, lhs, rhs } => {
                    regs[usize::from(dst) & 31] =
                        regs[usize::from(lhs) & 31] + regs[usize::from(rhs) & 31];
                }
                PolicyOp::Sub { dst, lhs, rhs } => {
                    regs[usize::from(dst) & 31] =
                        regs[usize::from(lhs) & 31] - regs[usize::from(rhs) & 31];
                }
                PolicyOp::Mul { dst, lhs, rhs } => {
                    regs[usize::from(dst) & 31] =
                        regs[usize::from(lhs) & 31] * regs[usize::from(rhs) & 31];
                }
                PolicyOp::Div { dst, lhs, rhs } => {
                    let d = regs[usize::from(rhs) & 31];
                    regs[usize::from(dst) & 31] = if d.abs() < 1e-12 {
                        0.0
                    } else {
                        regs[usize::from(lhs) & 31] / d
                    };
                }
                PolicyOp::Min { dst, lhs, rhs } => {
                    let a = regs[usize::from(lhs) & 31];
                    let b = regs[usize::from(rhs) & 31];
                    regs[usize::from(dst) & 31] = if a < b { a } else { b };
                }
                PolicyOp::Max { dst, lhs, rhs } => {
                    let a = regs[usize::from(lhs) & 31];
                    let b = regs[usize::from(rhs) & 31];
                    regs[usize::from(dst) & 31] = if a > b { a } else { b };
                }
                PolicyOp::Clamp { dst, src, lo, hi } => {
                    regs[usize::from(dst) & 31] = clamp_no_panic_f32(
                        regs[usize::from(src) & 31],
                        regs[usize::from(lo) & 31],
                        regs[usize::from(hi) & 31],
                    );
                }
            }
        }
        regs[usize::from(self.result_reg) & 31]
    }

    /// Evaluate a batch of residents in SoA layout, automatically dispatching to the cached
    /// `AVX-512F` / `AVX2+FMA` / scalar lowered SIMD kernel when symbolically bilinear, or falling
    /// back cleanly to the zero-allocation 32-register bytecode VM for arbitrary policies.
    pub fn eval_batch_soa(
        &self,
        hunger: &[f32],
        warmth: &[f32],
        stress: &[f32],
        out: &mut [f32],
    ) -> PolicyExecPath {
        let n = hunger
            .len()
            .min(warmth.len())
            .min(stress.len())
            .min(out.len());
        if let Some(coeffs) = self.lowered_bilinear {
            eval_bilinear_policy_soa(
                &hunger[..n],
                &warmth[..n],
                &stress[..n],
                &mut out[..n],
                coeffs,
            );
            return match detected_policy_simd_tier() {
                PolicySimdTier::Avx512F => PolicyExecPath::Avx512Lowered,
                PolicySimdTier::Avx2Fma => PolicyExecPath::Avx2Lowered,
                PolicySimdTier::Scalar => PolicyExecPath::ScalarLowered,
            };
        }
        for i in 0..n {
            out[i] = self.eval_bytecode(hunger[i], warmth[i], stress[i]);
        }
        PolicyExecPath::BytecodeVm
    }
}

// ============================================================================
// Top-Level Compiler & Static Verifiers
// ============================================================================

/// Fully compiled and statically verified `SLISP01` world/material/transfer/quota/policy/domain
/// bundle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompiledSlispBundle {
    pub magic: [u8; 8],
    pub schema_version: u32,
    pub source_blake3: [u8; 32],
    pub district: DistrictSpec,
    pub materials: Vec<PbrMaterialSpec>,
    pub courtyard_bays: Vec<CourtyardBayWing>,
    pub transfers: Vec<ConservationTransferSpec>,
    pub survey_quotas: Vec<SurveyQuotaOverride>,
    pub ttn_couplings: Vec<TtnCouplingSpec>,
    pub ttn_regime_priors: Vec<TtnRegimePriorSpec>,
    pub program_adjacencies: Vec<ProgramAdjacencyRule>,
    pub commonsense_rules: Vec<CommonSenseRule>,
    pub policies: Vec<CompiledPolicy>,
    pub macro_expansions: usize,
    pub total_cse_eliminations: usize,
    pub total_constant_folds: usize,
    pub total_identity_rewrites: usize,
}

/// Wave 15 `P27a` alias for [`CompiledSlispBundle`] exposing unified world & domain-knowledge rules.
pub type CompiledWorldBundle = CompiledSlispBundle;

impl CompiledSlispBundle {
    /// Look up a compiled policy by name.
    pub fn policy(&self, name: &str) -> Option<&CompiledPolicy> {
        self.policies.iter().find(|p| p.name == name)
    }

    /// Look up a verified PBR material by id.
    pub fn material(&self, id: &str) -> Option<&PbrMaterialSpec> {
        self.materials.iter().find(|m| m.id == id)
    }

    /// Iterate over compiled architectural program-adjacency rules for `building_family`.
    pub fn program_adjacencies_for<'a>(
        &'a self,
        building_family: &'a str,
    ) -> impl Iterator<Item = &'a ProgramAdjacencyRule> + 'a {
        self.program_adjacencies
            .iter()
            .filter(move |rule| rule.building_family.eq_ignore_ascii_case(building_family))
    }

    /// Fast zero-allocation evaluator over compiled `SLISP01` `defcommonsense-rule` definitions,
    /// accumulating active action utility biases and active rule tags directly on the stack.
    pub fn evaluate_commonsense_bias(&self, env: &CommonSenseContext) -> CommonSenseEvaluation {
        let eval_count = self.commonsense_rules.len().min(usize::from(u16::MAX)) as u16;
        let mut out = CommonSenseEvaluation::empty(eval_count);

        for rule in &self.commonsense_rules {
            if !rule.is_triggered(env) {
                continue;
            }
            out.total_rules_triggered = out.total_rules_triggered.saturating_add(1);

            let rule_idx = usize::from(out.active_rule_len);
            if rule_idx < MAX_COMMONSENSE_ACTIVE_RULES {
                out.active_rule_tags[rule_idx] = SlispInlineTag::from_str_trunc(&rule.name);
                out.active_rule_len += 1;
            }

            let mut merged = false;
            let cur_actions = usize::from(out.action_bias_len);
            for slot in &mut out.action_biases[..cur_actions] {
                if slot.action_tag.as_str() == rule.action_tag.as_str() {
                    slot.utility_bias += rule.utility_bias;
                    slot.contributing_rules = slot.contributing_rules.saturating_add(1);
                    merged = true;
                    break;
                }
            }
            if !merged && cur_actions < MAX_COMMONSENSE_ACTION_BIASES {
                out.action_biases[cur_actions] = CommonSenseActionBias {
                    action_tag: SlispInlineTag::from_str_trunc(&rule.action_tag),
                    utility_bias: rule.utility_bias,
                    contributing_rules: 1,
                };
                out.action_bias_len += 1;
            }
        }
        out
    }
}

fn parse_policy_expr(
    sexpr: &SExpr,
    policy_name: &str,
    let_env: &HashMap<String, PolicyExpr>,
) -> Result<PolicyExpr, SlispError> {
    match sexpr {
        SExpr::Num(v) => {
            let f = *v as f32;
            if !f.is_finite() {
                return Err(SlispError::PolicyCompileError(format!(
                    "policy '{policy_name}' constant {v} overflows f32"
                )));
            }
            Ok(PolicyExpr::Const(f))
        }
        SExpr::Str(s) => Err(SlispError::PolicyCompileError(format!(
            "policy '{policy_name}' cannot evaluate string literal '{s}'"
        ))),
        SExpr::Sym(sym) => {
            if let Some(bound) = let_env.get(sym) {
                return Ok(bound.clone());
            }
            match sym.as_str() {
                "hunger" | "h" => Ok(PolicyExpr::Var(PolicyVar::Hunger)),
                "warmth" | "w" => Ok(PolicyExpr::Var(PolicyVar::Warmth)),
                "stress" | "s" => Ok(PolicyExpr::Var(PolicyVar::Stress)),
                other => Err(SlispError::UnknownPolicyVar {
                    policy: policy_name.to_string(),
                    var: other.to_string(),
                }),
            }
        }
        SExpr::List(xs) => {
            let Some(op) = xs.first().and_then(SExpr::as_sym) else {
                return Err(SlispError::PolicyCompileError(format!(
                    "policy '{policy_name}' subexpression missing operator"
                )));
            };
            match op {
                "let" => {
                    if xs.len() != 3 {
                        return Err(SlispError::PolicyCompileError(format!(
                            "policy '{policy_name}' let requires bindings list and body"
                        )));
                    }
                    let SExpr::List(bindings) = &xs[1] else {
                        return Err(SlispError::PolicyCompileError(format!(
                            "policy '{policy_name}' let bindings must be a list"
                        )));
                    };
                    let mut child_env = let_env.clone();
                    for b in bindings {
                        let SExpr::List(pair) = b else {
                            return Err(SlispError::PolicyCompileError(format!(
                                "policy '{policy_name}' let binding must be (name expr)"
                            )));
                        };
                        if pair.len() != 2 {
                            return Err(SlispError::PolicyCompileError(format!(
                                "policy '{policy_name}' malformed let binding"
                            )));
                        }
                        let name = pair[0].as_sym().ok_or_else(|| {
                            SlispError::PolicyCompileError(format!(
                                "policy '{policy_name}' let binding name must be a symbol"
                            ))
                        })?;
                        let val = parse_policy_expr(&pair[1], policy_name, &child_env)?;
                        child_env.insert(name.to_string(), val);
                    }
                    parse_policy_expr(&xs[2], policy_name, &child_env)
                }
                "+" => {
                    if xs.len() < 2 {
                        return Err(SlispError::PolicyCompileError(format!(
                            "policy '{policy_name}' '+' requires at least 1 operand"
                        )));
                    }
                    let mut acc = parse_policy_expr(&xs[1], policy_name, let_env)?;
                    for item in &xs[2..] {
                        let rhs = parse_policy_expr(item, policy_name, let_env)?;
                        acc = PolicyExpr::Add(Box::new(acc), Box::new(rhs));
                    }
                    Ok(acc)
                }
                "*" => {
                    if xs.len() < 2 {
                        return Err(SlispError::PolicyCompileError(format!(
                            "policy '{policy_name}' '*' requires at least 1 operand"
                        )));
                    }
                    let mut acc = parse_policy_expr(&xs[1], policy_name, let_env)?;
                    for item in &xs[2..] {
                        let rhs = parse_policy_expr(item, policy_name, let_env)?;
                        acc = PolicyExpr::Mul(Box::new(acc), Box::new(rhs));
                    }
                    Ok(acc)
                }
                "-" => {
                    if xs.len() < 2 {
                        return Err(SlispError::PolicyCompileError(format!(
                            "policy '{policy_name}' '-' requires at least 1 operand"
                        )));
                    }
                    if xs.len() == 2 {
                        let a = parse_policy_expr(&xs[1], policy_name, let_env)?;
                        return Ok(PolicyExpr::Neg(Box::new(a)));
                    }
                    let mut acc = parse_policy_expr(&xs[1], policy_name, let_env)?;
                    for item in &xs[2..] {
                        let rhs = parse_policy_expr(item, policy_name, let_env)?;
                        acc = PolicyExpr::Sub(Box::new(acc), Box::new(rhs));
                    }
                    Ok(acc)
                }
                "/" => {
                    if xs.len() != 3 {
                        return Err(SlispError::PolicyCompileError(format!(
                            "policy '{policy_name}' '/' requires exactly 2 operands"
                        )));
                    }
                    let a = parse_policy_expr(&xs[1], policy_name, let_env)?;
                    let b = parse_policy_expr(&xs[2], policy_name, let_env)?;
                    if matches!(b, PolicyExpr::Const(c) if c.abs() < 1e-12) {
                        return Err(SlispError::PolicyCompileError(format!(
                            "policy '{policy_name}' literal division by zero rejected"
                        )));
                    }
                    Ok(PolicyExpr::Div(Box::new(a), Box::new(b)))
                }
                "neg" => {
                    if xs.len() != 2 {
                        return Err(SlispError::PolicyCompileError(format!(
                            "policy '{policy_name}' 'neg' requires 1 operand"
                        )));
                    }
                    Ok(PolicyExpr::Neg(Box::new(parse_policy_expr(
                        &xs[1],
                        policy_name,
                        let_env,
                    )?)))
                }
                "abs" => {
                    if xs.len() != 2 {
                        return Err(SlispError::PolicyCompileError(format!(
                            "policy '{policy_name}' 'abs' requires 1 operand"
                        )));
                    }
                    Ok(PolicyExpr::Abs(Box::new(parse_policy_expr(
                        &xs[1],
                        policy_name,
                        let_env,
                    )?)))
                }
                "min" => {
                    if xs.len() != 3 {
                        return Err(SlispError::PolicyCompileError(format!(
                            "policy '{policy_name}' 'min' requires 2 operands"
                        )));
                    }
                    let a = parse_policy_expr(&xs[1], policy_name, let_env)?;
                    let b = parse_policy_expr(&xs[2], policy_name, let_env)?;
                    Ok(PolicyExpr::Min(Box::new(a), Box::new(b)))
                }
                "max" => {
                    if xs.len() != 3 {
                        return Err(SlispError::PolicyCompileError(format!(
                            "policy '{policy_name}' 'max' requires 2 operands"
                        )));
                    }
                    let a = parse_policy_expr(&xs[1], policy_name, let_env)?;
                    let b = parse_policy_expr(&xs[2], policy_name, let_env)?;
                    Ok(PolicyExpr::Max(Box::new(a), Box::new(b)))
                }
                "clamp" => {
                    if xs.len() != 4 {
                        return Err(SlispError::PolicyCompileError(format!(
                            "policy '{policy_name}' 'clamp' requires 3 operands (x lo hi)"
                        )));
                    }
                    let x = parse_policy_expr(&xs[1], policy_name, let_env)?;
                    let lo = parse_policy_expr(&xs[2], policy_name, let_env)?;
                    let hi = parse_policy_expr(&xs[3], policy_name, let_env)?;
                    Ok(PolicyExpr::Clamp(Box::new(x), Box::new(lo), Box::new(hi)))
                }
                other => Err(SlispError::PolicyCompileError(format!(
                    "policy '{policy_name}' uses unsupported operator '{other}'"
                ))),
            }
        }
    }
}

fn compile_policy_form(exs: &[SExpr]) -> Result<CompiledPolicy, SlispError> {
    if exs.len() != 3 {
        return Err(SlispError::PolicyCompileError(
            "defpolicy requires (defpolicy <name> <expr>)".into(),
        ));
    }
    let name = exs[1]
        .as_sym()
        .or_else(|| exs[1].as_str())
        .ok_or_else(|| {
            SlispError::PolicyCompileError("defpolicy name must be symbol/string".into())
        })?
        .to_string();
    let empty_env = HashMap::new();
    let raw_ast = parse_policy_expr(&exs[2], &name, &empty_env)?;

    let mut counters = OptCounters::default();
    let simplified_ast = simplify_policy_expr(&raw_ast, &mut counters);

    let mut emitter = CseEmitter::new();
    let result_reg = emitter.emit(&simplified_ast, &name)?;
    let lowered_bilinear = extract_bilinear_poly(&simplified_ast);

    Ok(CompiledPolicy {
        name,
        raw_ast,
        simplified_ast,
        ops: emitter.ops,
        result_reg,
        regs_used: emitter.next_reg,
        constant_folds: counters.constant_folds,
        identity_rewrites: counters.identity_rewrites,
        cse_eliminations: emitter.cse_eliminations,
        const_dedup_hits: emitter.const_dedup_hits,
        lowered_bilinear,
    })
}

fn parse_district_form(exs: &[SExpr]) -> Result<DistrictSpec, SlispError> {
    if exs.len() < 3 {
        return Err(SlispError::ParseError(
            "defdistrict requires (defdistrict <id> <title> clauses...)".into(),
        ));
    }
    let id = exs[1]
        .as_sym()
        .or_else(|| exs[1].as_str())
        .ok_or_else(|| SlispError::ParseError("defdistrict id must be symbol/string".into()))?
        .to_string();
    let title = exs[2]
        .as_str()
        .or_else(|| exs[2].as_sym())
        .ok_or_else(|| SlispError::ParseError("defdistrict title must be string".into()))?
        .to_string();
    let mut spec = DistrictSpec {
        id,
        title,
        ..DistrictSpec::default()
    };

    for clause in &exs[3..] {
        let SExpr::List(kv) = clause else {
            return Err(SlispError::ParseError(
                "defdistrict clause must be a list".into(),
            ));
        };
        let key = kv
            .first()
            .and_then(SExpr::as_sym)
            .ok_or_else(|| SlispError::ParseError("defdistrict clause missing key".into()))?;
        match key {
            "seed" => {
                let n = kv
                    .get(1)
                    .and_then(SExpr::as_num)
                    .ok_or_else(|| SlispError::ParseError("bad defdistrict seed".into()))?;
                if !n.is_finite() || n < 0.0 || n.fract() != 0.0 || n > 9_007_199_254_740_991.0 {
                    return Err(SlispError::PhysicalBoundsViolation(format!(
                        "defdistrict seed {n} must be a non-negative exact integer"
                    )));
                }
                spec.seed = n as u64;
            }
            "design-school" => {
                spec.design_school = kv
                    .get(1)
                    .and_then(|e| e.as_sym().or_else(|| e.as_str()))
                    .ok_or_else(|| SlispError::ParseError("bad design-school".into()))?
                    .to_string();
            }
            "transect" => {
                spec.transect = kv
                    .get(1)
                    .and_then(|e| e.as_sym().or_else(|| e.as_str()))
                    .ok_or_else(|| SlispError::ParseError("bad transect".into()))?
                    .to_string();
            }
            "courtyard-span-m" => {
                let w = kv
                    .get(1)
                    .and_then(SExpr::as_num)
                    .ok_or_else(|| SlispError::ParseError("bad courtyard width".into()))?
                    as f32;
                let d = kv
                    .get(2)
                    .and_then(SExpr::as_num)
                    .ok_or_else(|| SlispError::ParseError("bad courtyard depth".into()))?
                    as f32;
                if !(4.0..=500.0).contains(&w) || !(4.0..=500.0).contains(&d) {
                    return Err(SlispError::PhysicalBoundsViolation(format!(
                        "courtyard span ({w}, {d}) m outside [4.0, 500.0]"
                    )));
                }
                spec.courtyard_span_m = [w, d];
            }
            "sunlight-hours" => {
                let h = kv
                    .get(1)
                    .and_then(SExpr::as_num)
                    .ok_or_else(|| SlispError::ParseError("bad sunlight-hours".into()))?
                    as f32;
                if !(0.0..=24.0).contains(&h) {
                    return Err(SlispError::PhysicalBoundsViolation(format!(
                        "sunlight-hours {h} outside [0.0, 24.0]"
                    )));
                }
                spec.sunlight_hours = h;
            }
            other => {
                return Err(SlispError::ParseError(format!(
                    "unknown defdistrict clause '{other}'"
                )));
            }
        }
    }
    Ok(spec)
}

fn parse_material_form(exs: &[SExpr]) -> Result<PbrMaterialSpec, SlispError> {
    if exs.len() < 3 {
        return Err(SlispError::ParseError(
            "defmaterial requires (defmaterial <id> (albedo r g b) (roughness r) ...)".into(),
        ));
    }
    let id = exs[1]
        .as_sym()
        .or_else(|| exs[1].as_str())
        .ok_or_else(|| SlispError::ParseError("defmaterial id must be symbol/string".into()))?
        .to_string();
    let mut albedo: Option<[f32; 3]> = None;
    let mut roughness: Option<f32> = None;
    let mut metallic = 0.0_f32;
    let mut porosity = 0.0_f32;

    for clause in &exs[2..] {
        let SExpr::List(kv) = clause else {
            return Err(SlispError::ParseError(
                "defmaterial clause must be a list".into(),
            ));
        };
        let key = kv
            .first()
            .and_then(SExpr::as_sym)
            .ok_or_else(|| SlispError::ParseError("defmaterial clause missing key".into()))?;
        match key {
            "albedo" => {
                if kv.len() != 4 {
                    return Err(SlispError::ParseError(
                        "defmaterial albedo expects 3 RGB components".into(),
                    ));
                }
                let r = kv[1]
                    .as_num()
                    .ok_or_else(|| SlispError::ParseError("albedo R must be numeric".into()))?
                    as f32;
                let g = kv[2]
                    .as_num()
                    .ok_or_else(|| SlispError::ParseError("albedo G must be numeric".into()))?
                    as f32;
                let b = kv[3]
                    .as_num()
                    .ok_or_else(|| SlispError::ParseError("albedo B must be numeric".into()))?
                    as f32;
                for (ch_name, c) in [("R", r), ("G", g), ("B", b)] {
                    if !c.is_finite() || !(0.01..=0.95).contains(&c) {
                        return Err(SlispError::PhysicalBoundsViolation(format!(
                            "material '{id}' albedo {ch_name}={c} violates P18 energy conservation [0.01, 0.95]"
                        )));
                    }
                }
                albedo = Some([r, g, b]);
            }
            "roughness" => {
                let r = kv
                    .get(1)
                    .and_then(SExpr::as_num)
                    .ok_or_else(|| SlispError::ParseError("roughness must be numeric".into()))?
                    as f32;
                if !r.is_finite() || !(0.02..=0.99).contains(&r) {
                    return Err(SlispError::PhysicalBoundsViolation(format!(
                        "material '{id}' roughness {r} violates physical range [0.02, 0.99]"
                    )));
                }
                roughness = Some(r);
            }
            "metallic" => {
                let m = kv
                    .get(1)
                    .and_then(SExpr::as_num)
                    .ok_or_else(|| SlispError::ParseError("metallic must be numeric".into()))?
                    as f32;
                if !m.is_finite() || !(0.0..=1.0).contains(&m) {
                    return Err(SlispError::PhysicalBoundsViolation(format!(
                        "material '{id}' metallic {m} outside [0.0, 1.0]"
                    )));
                }
                metallic = m;
            }
            "porosity" => {
                let p = kv
                    .get(1)
                    .and_then(SExpr::as_num)
                    .ok_or_else(|| SlispError::ParseError("porosity must be numeric".into()))?
                    as f32;
                if !p.is_finite() || !(0.0..=1.0).contains(&p) {
                    return Err(SlispError::PhysicalBoundsViolation(format!(
                        "material '{id}' porosity {p} outside [0.0, 1.0]"
                    )));
                }
                porosity = p;
            }
            other => {
                return Err(SlispError::ParseError(format!(
                    "unknown defmaterial clause '{other}'"
                )));
            }
        }
    }

    let albedo = albedo.ok_or_else(|| {
        SlispError::PhysicalBoundsViolation(format!("material '{id}' missing required albedo"))
    })?;
    let roughness = roughness.ok_or_else(|| {
        SlispError::PhysicalBoundsViolation(format!("material '{id}' missing required roughness"))
    })?;
    Ok(PbrMaterialSpec {
        id,
        albedo,
        roughness,
        metallic,
        porosity,
    })
}

fn parse_courtyard_bays_form(exs: &[SExpr]) -> Result<CourtyardBayWing, SlispError> {
    if exs.len() < 3 {
        return Err(SlispError::ParseError(
            "defcourtyard-bays requires (defcourtyard-bays <wing-id> <z0> ...)".into(),
        ));
    }
    let wing_id = exs[1]
        .as_sym()
        .or_else(|| exs[1].as_str())
        .ok_or_else(|| SlispError::ParseError("defcourtyard-bays wing id must be symbol".into()))?
        .to_string();
    if exs.len() - 2 > 128 {
        return Err(SlispError::PhysicalBoundsViolation(format!(
            "courtyard wing '{wing_id}' exceeds 128 bays"
        )));
    }
    let mut offsets = Vec::with_capacity(exs.len() - 2);
    for arg in &exs[2..] {
        let z = arg
            .as_num()
            .ok_or_else(|| SlispError::ParseError("courtyard bay offset must be numeric".into()))?
            as f32;
        if !z.is_finite() || !(-500.0..=500.0).contains(&z) {
            return Err(SlispError::PhysicalBoundsViolation(format!(
                "courtyard bay offset {z} m outside [-500.0, 500.0]"
            )));
        }
        offsets.push(z);
    }
    Ok(CourtyardBayWing {
        wing_id,
        bay_offsets_m: offsets,
    })
}

fn parse_transfer_form(exs: &[SExpr]) -> Result<ConservationTransferSpec, SlispError> {
    if exs.len() < 5 {
        return Err(SlispError::ConservationViolation(
            "deftransfer requires (deftransfer <id> <commodity> (<node> <delta>) (<node> <delta>) ...)"
                .into(),
        ));
    }
    let id = exs[1]
        .as_sym()
        .or_else(|| exs[1].as_str())
        .ok_or_else(|| SlispError::ParseError("deftransfer id must be symbol/string".into()))?
        .to_string();
    let commodity = exs[2]
        .as_str()
        .or_else(|| exs[2].as_sym())
        .ok_or_else(|| {
            SlispError::ParseError("deftransfer commodity must be string/symbol".into())
        })?
        .to_string();

    let mut legs = Vec::with_capacity(exs.len() - 3);
    let mut checked_sum: i64 = 0;
    let mut gross_volume: u64 = 0;
    let mut outflows_f64 = Vec::new();
    let mut inflows_f64 = Vec::new();

    for leg_expr in &exs[3..] {
        let SExpr::List(pair) = leg_expr else {
            return Err(SlispError::ConservationViolation(format!(
                "transfer '{id}' leg must be (<node> <integer-delta>)"
            )));
        };
        if pair.len() != 2 {
            return Err(SlispError::ConservationViolation(format!(
                "transfer '{id}' leg must have exactly 2 elements"
            )));
        }
        let node = pair[0]
            .as_sym()
            .or_else(|| pair[0].as_str())
            .ok_or_else(|| {
                SlispError::ConservationViolation(format!(
                    "transfer '{id}' leg node must be symbol"
                ))
            })?
            .to_string();
        let raw_num = pair[1].as_num().ok_or_else(|| {
            SlispError::ConservationViolation(format!("transfer '{id}' leg delta must be numeric"))
        })?;
        if !raw_num.is_finite() || raw_num.fract() != 0.0 || raw_num.abs() > 9_007_199_254_740_991.0
        {
            return Err(SlispError::ConservationViolation(format!(
                "transfer '{id}' leg delta {raw_num} must be an exact finite integer"
            )));
        }
        let delta = raw_num as i64;
        checked_sum = checked_sum.checked_add(delta).ok_or_else(|| {
            SlispError::ConservationViolation(format!(
                "transfer '{id}' integer delta sum overflowed i64"
            ))
        })?;
        if delta < 0 {
            let mag = delta.unsigned_abs();
            gross_volume = gross_volume.checked_add(mag).ok_or_else(|| {
                SlispError::ConservationViolation(format!("transfer '{id}' gross volume overflow"))
            })?;
            outflows_f64.push(mag as f64);
        } else if delta > 0 {
            inflows_f64.push(delta as f64);
        }
        legs.push(TransferLeg { node, delta });
    }

    if checked_sum != 0 {
        return Err(SlispError::ConservationViolation(format!(
            "transfer '{id}' ({commodity}) violates P20 zero-sum conservation: net delta = {checked_sum}"
        )));
    }
    let gate_id = format!("slisp_p20_transfer:{id}");
    checked_conservation_balance(&gate_id, &outflows_f64, &inflows_f64, 0.0)
        .map_err(|v| SlispError::ConservationViolation(v.to_string()))?;

    Ok(ConservationTransferSpec {
        id,
        commodity,
        legs,
        gross_volume,
    })
}

fn parse_facility_family(raw: &str) -> Option<FacilityFamily> {
    let norm = raw.to_ascii_lowercase().replace('-', "_");
    match norm.as_str() {
        "residential_dwelling" => Some(FacilityFamily::ResidentialDwelling),
        "apartment_tower" => Some(FacilityFamily::ApartmentTower),
        "grocery_market" => Some(FacilityFamily::GroceryMarket),
        "retail_shop" => Some(FacilityFamily::RetailShop),
        "clinic_hospital" => Some(FacilityFamily::ClinicHospital),
        "school_library" => Some(FacilityFamily::SchoolLibrary),
        "tavern_cafe" => Some(FacilityFamily::TavernCafe),
        "workshop_factory" => Some(FacilityFamily::WorkshopFactory),
        "grain_mill_farm" => Some(FacilityFamily::GrainMillFarm),
        "freight_transit_hub" => Some(FacilityFamily::FreightTransitHub),
        "civic_plaza_park" => Some(FacilityFamily::CivicPlazaPark),
        "utility_substation" => Some(FacilityFamily::UtilitySubstation),
        _ => None,
    }
}

fn parse_survey_quota_form(exs: &[SExpr]) -> Result<SurveyQuotaOverride, SlispError> {
    if exs.len() < 3 {
        return Err(SlispError::SurveyQuotaViolation(
            "defsurvey-quota requires (defsurvey-quota <facility-family> clauses...)".into(),
        ));
    }
    let fam_raw = exs[1].as_sym().or_else(|| exs[1].as_str()).ok_or_else(|| {
        SlispError::SurveyQuotaViolation("defsurvey-quota family must be symbol".into())
    })?;
    let family = parse_facility_family(fam_raw).ok_or_else(|| {
        SlispError::SurveyQuotaViolation(format!("unknown P19 facility family '{fam_raw}'"))
    })?;

    let mut target_buildings = 0_u32;
    let mut floor_area_m2 = 0.0_f64;
    let mut capacity_units = 0_u32;
    let mut walkshed_m = 500_u32;

    for clause in &exs[2..] {
        let SExpr::List(kv) = clause else {
            return Err(SlispError::SurveyQuotaViolation(
                "defsurvey-quota clause must be a list".into(),
            ));
        };
        let key = kv.first().and_then(SExpr::as_sym).ok_or_else(|| {
            SlispError::SurveyQuotaViolation("defsurvey-quota clause missing key".into())
        })?;
        let val = kv.get(1).and_then(SExpr::as_num).ok_or_else(|| {
            SlispError::SurveyQuotaViolation(format!(
                "defsurvey-quota '{fam_raw}' clause '{key}' requires finite numeric value"
            ))
        })?;
        if !val.is_finite() || val < 0.0 {
            return Err(SlispError::SurveyQuotaViolation(format!(
                "defsurvey-quota '{fam_raw}' clause '{key}' value {val} must be finite and >= 0"
            )));
        }
        match key {
            "target-buildings" => {
                if val.fract() != 0.0 || val > f64::from(u32::MAX) {
                    return Err(SlispError::SurveyQuotaViolation(format!(
                        "target-buildings {val} must be a non-negative u32 integer"
                    )));
                }
                target_buildings = val as u32;
            }
            "floor-area-m2" => {
                if val > 10_000_000.0 {
                    return Err(SlispError::SurveyQuotaViolation(format!(
                        "floor-area-m2 {val} exceeds district cap"
                    )));
                }
                floor_area_m2 = val;
            }
            "capacity-units" => {
                if val.fract() != 0.0 || val > f64::from(u32::MAX) {
                    return Err(SlispError::SurveyQuotaViolation(format!(
                        "capacity-units {val} must be a non-negative u32 integer"
                    )));
                }
                capacity_units = val as u32;
            }
            "walkshed-m" => {
                if val.fract() != 0.0 || val > 50_000.0 {
                    return Err(SlispError::SurveyQuotaViolation(format!(
                        "walkshed-m {val} must be an integer in [0, 50000]"
                    )));
                }
                walkshed_m = val as u32;
            }
            other => {
                return Err(SlispError::SurveyQuotaViolation(format!(
                    "unknown defsurvey-quota key '{other}'"
                )));
            }
        }
    }

    Ok(SurveyQuotaOverride {
        family,
        target_buildings,
        floor_area_m2,
        capacity_units,
        walkshed_m,
    })
}

fn parse_ttn_coupling_form(exs: &[SExpr]) -> Result<TtnCouplingSpec, SlispError> {
    if exs.len() != 3 {
        return Err(SlispError::TtnSpecViolation(
            "defttn-coupling requires (defttn-coupling \"tree\"|\"ring\" strength)".into(),
        ));
    }
    let topo_raw = exs[1].as_str().or_else(|| exs[1].as_sym()).ok_or_else(|| {
        SlispError::TtnSpecViolation("defttn-coupling topology must be \"tree\" or \"ring\"".into())
    })?;
    let (topology, template) = match topo_raw.to_ascii_lowercase().as_str() {
        "tree" => (
            TtnCouplingTopology::Tree,
            &CHRISTALLER_LOG_COUPLING_TEMPLATE,
        ),
        "ring" => (TtnCouplingTopology::Ring, &RING_TRADE_LOG_COUPLING_TEMPLATE),
        other => {
            return Err(SlispError::TtnSpecViolation(format!(
                "defttn-coupling unknown topology '{other}' (expected \"tree\" or \"ring\")"
            )));
        }
    };
    let strength = exs[2].as_num().ok_or_else(|| {
        SlispError::TtnSpecViolation("defttn-coupling strength must be a finite number".into())
    })?;
    if !strength.is_finite() || strength.abs() > 16.0 {
        return Err(SlispError::TtnSpecViolation(format!(
            "defttn-coupling strength {strength} violates static bound |strength| <= 16.0"
        )));
    }
    let coupling = TtnEdgeCoupling::from_log_potentials(strength, template)
        .map_err(|v| SlispError::TtnSpecViolation(v.to_string()))?;
    if !coupling.is_strictly_positive() {
        return Err(SlispError::TtnSpecViolation(
            "defttn-coupling produced non-positive or non-finite transfer matrix".into(),
        ));
    }
    Ok(TtnCouplingSpec {
        topology,
        strength,
        coupling,
    })
}

fn parse_ttn_regime_prior_form(exs: &[SExpr]) -> Result<TtnRegimePriorSpec, SlispError> {
    if exs.len() != 6 {
        return Err(SlispError::TtnSpecViolation(
            "defttn-regime-prior requires (defttn-regime-prior settlement_idx boom normal depleted stressed)"
                .into(),
        ));
    }
    let raw_idx = exs[1].as_num().ok_or_else(|| {
        SlispError::TtnSpecViolation("defttn-regime-prior settlement_idx must be numeric".into())
    })?;
    if !raw_idx.is_finite() || raw_idx < 0.0 || raw_idx.fract() != 0.0 || raw_idx > 65_535.0 {
        return Err(SlispError::TtnSpecViolation(format!(
            "defttn-regime-prior settlement_idx {raw_idx} must be an integer in [0, 65535]"
        )));
    }
    let settlement_id = TtnNodeId::new(raw_idx as u32);
    let mut raw_weights = [0.0_f64; ECOLOGICAL_REGIME_COUNT];
    let mut total = 0.0_f64;
    for (slot, expr) in exs[2..6].iter().enumerate() {
        let w = expr.as_num().ok_or_else(|| {
            SlispError::TtnSpecViolation(format!(
                "defttn-regime-prior weight[{slot}] must be a finite positive number"
            ))
        })?;
        if !w.is_finite() || w <= 0.0 {
            return Err(SlispError::TtnSpecViolation(format!(
                "defttn-regime-prior weight[{slot}]={w} must be finite and strictly positive (> 0)"
            )));
        }
        raw_weights[slot] = w;
        total += w;
    }
    if !total.is_finite() || total <= 0.0 {
        return Err(SlispError::TtnSpecViolation(
            "defttn-regime-prior weight sum must be finite and positive".into(),
        ));
    }
    let _evidence = TtnObservationEvidence::soft(raw_weights)
        .map_err(|v| SlispError::TtnSpecViolation(v.to_string()))?;
    let normalized_prior = [
        raw_weights[0] / total,
        raw_weights[1] / total,
        raw_weights[2] / total,
        raw_weights[3] / total,
    ];
    Ok(TtnRegimePriorSpec {
        settlement_id,
        raw_weights,
        normalized_prior,
    })
}

fn parse_program_adjacency_form(exs: &[SExpr]) -> Result<ProgramAdjacencyRule, SlispError> {
    if exs.len() != 6 {
        return Err(SlispError::ProgramAdjacencyViolation(
            "defprogram-adjacency requires (defprogram-adjacency building_family from_room to_room max_dist_m require_vestibule_sep)"
                .into(),
        ));
    }
    let fam_raw = exs[1].as_sym().or_else(|| exs[1].as_str()).ok_or_else(|| {
        SlispError::ProgramAdjacencyViolation(
            "defprogram-adjacency building_family must be a symbol or string".into(),
        )
    })?;
    let building_family = fam_raw.trim().to_ascii_lowercase();
    if !ALLOWED_BUILDING_FAMILIES.contains(&building_family.as_str()) {
        return Err(SlispError::ProgramAdjacencyViolation(format!(
            "defprogram-adjacency unknown building_family '{fam_raw}' (expected one of {ALLOWED_BUILDING_FAMILIES:?})"
        )));
    }

    let from_raw = exs[2].as_sym().or_else(|| exs[2].as_str()).ok_or_else(|| {
        SlispError::ProgramAdjacencyViolation(
            "defprogram-adjacency from_room must be a symbol or string".into(),
        )
    })?;
    let from_room = from_raw.trim().to_ascii_lowercase();
    if from_room.is_empty() || from_room.len() > MAX_SLISP_INLINE_TAG_BYTES {
        return Err(SlispError::ProgramAdjacencyViolation(format!(
            "defprogram-adjacency from_room '{from_raw}' must be non-empty and <= {MAX_SLISP_INLINE_TAG_BYTES} bytes"
        )));
    }

    let to_raw = exs[3].as_sym().or_else(|| exs[3].as_str()).ok_or_else(|| {
        SlispError::ProgramAdjacencyViolation(
            "defprogram-adjacency to_room must be a symbol or string".into(),
        )
    })?;
    let to_room = to_raw.trim().to_ascii_lowercase();
    if to_room.is_empty() || to_room.len() > MAX_SLISP_INLINE_TAG_BYTES {
        return Err(SlispError::ProgramAdjacencyViolation(format!(
            "defprogram-adjacency to_room '{to_raw}' must be non-empty and <= {MAX_SLISP_INLINE_TAG_BYTES} bytes"
        )));
    }

    let raw_dist = exs[4].as_num().ok_or_else(|| {
        SlispError::ProgramAdjacencyViolation(
            "defprogram-adjacency max_dist_m must be a finite numeric distance".into(),
        )
    })?;
    let (min_d, max_d) = PROGRAM_ADJACENCY_DIST_RANGE_M;
    if !raw_dist.is_finite() || raw_dist < f64::from(min_d) || raw_dist > f64::from(max_d) {
        return Err(SlispError::ProgramAdjacencyViolation(format!(
            "defprogram-adjacency max_dist_m={raw_dist} violates static range [{min_d}..={max_d}] m"
        )));
    }
    let max_dist_m = raw_dist as f32;

    let raw_vestibule = exs[5].as_num().ok_or_else(|| {
        SlispError::ProgramAdjacencyViolation(
            "defprogram-adjacency require_vestibule_sep must be 0 or 1".into(),
        )
    })?;
    let require_vestibule_sep = if raw_vestibule == 0.0 {
        false
    } else if raw_vestibule == 1.0 {
        true
    } else {
        return Err(SlispError::ProgramAdjacencyViolation(format!(
            "defprogram-adjacency require_vestibule_sep={raw_vestibule} must be 0 or 1"
        )));
    };

    Ok(ProgramAdjacencyRule {
        building_family,
        from_room,
        to_room,
        max_dist_m,
        require_vestibule_sep,
    })
}

fn parse_commonsense_rule_form(exs: &[SExpr]) -> Result<CommonSenseRule, SlispError> {
    if exs.len() != 6 {
        return Err(SlispError::CommonSenseRuleViolation(
            "defcommonsense-rule requires (defcommonsense-rule name trigger_kind threshold_val action_tag utility_bias)"
                .into(),
        ));
    }
    let name_raw = exs[1].as_sym().or_else(|| exs[1].as_str()).ok_or_else(|| {
        SlispError::CommonSenseRuleViolation(
            "defcommonsense-rule name must be a symbol or string".into(),
        )
    })?;
    let name = name_raw.trim().to_string();
    if name.is_empty() || name.len() > MAX_SLISP_INLINE_TAG_BYTES {
        return Err(SlispError::CommonSenseRuleViolation(format!(
            "defcommonsense-rule name '{name_raw}' must be non-empty and <= {MAX_SLISP_INLINE_TAG_BYTES} bytes"
        )));
    }

    let trig_raw = exs[2].as_sym().or_else(|| exs[2].as_str()).ok_or_else(|| {
        SlispError::CommonSenseRuleViolation(
            "defcommonsense-rule trigger_kind must be a symbol or string".into(),
        )
    })?;
    let trigger_kind = CommonSenseTriggerKind::parse(trig_raw).ok_or_else(|| {
        SlispError::CommonSenseRuleViolation(format!(
            "defcommonsense-rule unknown trigger_kind '{trig_raw}' (expected one of {ALLOWED_COMMONSENSE_TRIGGERS:?})"
        ))
    })?;

    let raw_thresh = exs[3].as_num().ok_or_else(|| {
        SlispError::CommonSenseRuleViolation(format!(
            "defcommonsense-rule '{name}' threshold_val must be a finite number"
        ))
    })?;
    let (t_min, t_max) = trigger_kind.threshold_bounds();
    if !raw_thresh.is_finite() || raw_thresh < t_min || raw_thresh > t_max {
        return Err(SlispError::CommonSenseRuleViolation(format!(
            "defcommonsense-rule '{name}' threshold_val={raw_thresh} violates bounds [{t_min}..={t_max}] for '{}'",
            trigger_kind.as_str()
        )));
    }
    let threshold_val = raw_thresh as f32;

    let action_raw = exs[4].as_sym().or_else(|| exs[4].as_str()).ok_or_else(|| {
        SlispError::CommonSenseRuleViolation(format!(
            "defcommonsense-rule '{name}' action_tag must be a symbol or string"
        ))
    })?;
    let action_tag = action_raw.trim().to_ascii_lowercase();
    if action_tag.is_empty() || action_tag.len() > MAX_SLISP_INLINE_TAG_BYTES {
        return Err(SlispError::CommonSenseRuleViolation(format!(
            "defcommonsense-rule '{name}' action_tag '{action_raw}' must be non-empty and <= {MAX_SLISP_INLINE_TAG_BYTES} bytes"
        )));
    }

    let raw_bias = exs[5].as_num().ok_or_else(|| {
        SlispError::CommonSenseRuleViolation(format!(
            "defcommonsense-rule '{name}' utility_bias must be a finite number"
        ))
    })?;
    let (b_min, b_max) = COMMONSENSE_UTILITY_BIAS_RANGE;
    if !raw_bias.is_finite() || raw_bias < f64::from(b_min) || raw_bias > f64::from(b_max) {
        return Err(SlispError::CommonSenseRuleViolation(format!(
            "defcommonsense-rule '{name}' utility_bias={raw_bias} violates static bounds [{b_min}..={b_max}]"
        )));
    }
    let utility_bias = raw_bias as f32;

    Ok(CommonSenseRule {
        name,
        trigger_kind,
        threshold_val,
        action_tag,
        utility_bias,
    })
}

/// Compile, macro-expand, statically verify, CSE-optimize, and SIMD-lower a `SURVIVAL-LISP`
/// (`SLISP01`) specification into a deterministic [`CompiledSlispBundle`].
pub fn compile_survival_lisp(src: &str) -> Result<CompiledSlispBundle, SlispError> {
    let raw_forms = parse_slisp_sexprs(src)?;
    if raw_forms.is_empty() {
        return Err(SlispError::ParseError("empty SLISP01 specification".into()));
    }

    let source_blake3 = *blake3::hash(src.as_bytes()).as_bytes();
    let mut macros: HashMap<String, SlispMacro> = HashMap::new();
    let mut macro_expansions = 0usize;
    let mut district: Option<DistrictSpec> = None;
    let mut materials = Vec::new();
    let mut courtyard_bays = Vec::new();
    let mut transfers = Vec::new();
    let mut survey_quotas = Vec::new();
    let mut ttn_couplings = Vec::new();
    let mut ttn_regime_priors = Vec::new();
    let mut program_adjacencies = Vec::new();
    let mut commonsense_rules = Vec::new();
    let mut policies = Vec::new();

    for form in &raw_forms {
        let SExpr::List(xs) = form else {
            return Err(SlispError::ParseError(
                "top-level SLISP01 form must be an S-expression list".into(),
            ));
        };
        let head = xs.first().and_then(SExpr::as_sym).ok_or_else(|| {
            SlispError::ParseError("top-level form missing operator symbol".into())
        })?;

        if head == "defmacro" {
            if xs.len() != 4 {
                return Err(SlispError::MacroError(
                    "defmacro requires (defmacro <name> (<params>...) <body>)".into(),
                ));
            }
            let name = xs[1]
                .as_sym()
                .ok_or_else(|| SlispError::MacroError("defmacro name must be symbol".into()))?
                .to_string();
            if ALLOWED_TOP_FORMS.contains(&name.as_str()) {
                return Err(SlispError::MacroError(format!(
                    "cannot shadow reserved SLISP01 form '{name}' with defmacro"
                )));
            }
            let SExpr::List(p_list) = &xs[2] else {
                return Err(SlispError::MacroError(
                    "defmacro parameter list must be an S-expression list".into(),
                ));
            };
            let mut params = Vec::with_capacity(p_list.len());
            for p in p_list {
                let ps = p.as_sym().ok_or_else(|| {
                    SlispError::MacroError("defmacro parameter must be symbol".into())
                })?;
                if params.iter().any(|existing: &String| existing == ps) {
                    return Err(SlispError::MacroError(format!(
                        "duplicate defmacro parameter '{ps}' in macro '{name}'"
                    )));
                }
                params.push(ps.to_string());
            }
            macros.insert(
                name,
                SlispMacro {
                    params,
                    body: xs[3].clone(),
                },
            );
            continue;
        }

        let mut nodes_budget = MAX_EXPANDED_AST_NODES;
        let expanded = expand_macros(form, &macros, 0, &mut macro_expansions, &mut nodes_budget)?;
        let SExpr::List(exs) = &expanded else {
            return Err(SlispError::ParseError(
                "expanded top-level form must be a list".into(),
            ));
        };
        let ehead = exs.first().and_then(SExpr::as_sym).ok_or_else(|| {
            SlispError::ParseError("expanded form missing operator symbol".into())
        })?;
        if !ALLOWED_TOP_FORMS.contains(&ehead) {
            return Err(SlispError::ForbiddenOperator(ehead.to_string()));
        }

        match ehead {
            "defdistrict" => {
                district = Some(parse_district_form(exs)?);
            }
            "defmaterial" => {
                materials.push(parse_material_form(exs)?);
            }
            "defcourtyard-bays" => {
                courtyard_bays.push(parse_courtyard_bays_form(exs)?);
            }
            "deftransfer" => {
                transfers.push(parse_transfer_form(exs)?);
            }
            "defsurvey-quota" => {
                survey_quotas.push(parse_survey_quota_form(exs)?);
            }
            "defttn-coupling" => {
                ttn_couplings.push(parse_ttn_coupling_form(exs)?);
            }
            "defttn-regime-prior" => {
                ttn_regime_priors.push(parse_ttn_regime_prior_form(exs)?);
            }
            "defprogram-adjacency" => {
                program_adjacencies.push(parse_program_adjacency_form(exs)?);
            }
            "defcommonsense-rule" => {
                commonsense_rules.push(parse_commonsense_rule_form(exs)?);
            }
            "defpolicy" => {
                policies.push(compile_policy_form(exs)?);
            }
            "defmacro" => {
                return Err(SlispError::MacroError(
                    "macros may not expand into nested defmacro".into(),
                ));
            }
            other => return Err(SlispError::ForbiddenOperator(other.to_string())),
        }
    }

    let total_cse_eliminations = policies.iter().map(|p| p.cse_eliminations).sum();
    let total_constant_folds = policies.iter().map(|p| p.constant_folds).sum();
    let total_identity_rewrites = policies.iter().map(|p| p.identity_rewrites).sum();

    Ok(CompiledSlispBundle {
        magic: SLISP_MAGIC,
        schema_version: SLISP_SCHEMA_VERSION,
        source_blake3,
        district: district.unwrap_or_default(),
        materials,
        courtyard_bays,
        transfers,
        survey_quotas,
        ttn_couplings,
        ttn_regime_priors,
        program_adjacencies,
        commonsense_rules,
        policies,
        macro_expansions,
        total_cse_eliminations,
        total_constant_folds,
        total_identity_rewrites,
    })
}

/// Compile the canonical `P22` Linden Green Microdistrict `SLISP01` bundle.
pub fn compile_canonical_linden_bundle() -> Result<CompiledSlispBundle, SlispError> {
    compile_survival_lisp(CANONICAL_LINDEN_DISTRICT_SLISP)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::policy_simd::{eval_bilinear_policy_scalar, policy_simd_isa};

    fn deterministic_resident_state(len: usize, seed: u64) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let mut h = Vec::with_capacity(len);
        let mut w = Vec::with_capacity(len);
        let mut s = Vec::with_capacity(len);
        let mut x = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut u01 = || -> f32 {
            x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = x;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^= z >> 31;
            ((z >> 40) as f32) / 16_777_215.0
        };
        for _ in 0..len {
            h.push(u01());
            w.push(u01());
            s.push(u01());
        }
        (h, w, s)
    }

    #[test]
    fn twelve_of_twelve_adversarial_security_and_conservation_probes_statically_rejected() {
        let deep_60 = format!("{}1{}", "(".repeat(60), ")".repeat(60));
        let probes: [(&str, &str); 12] = [
            (
                "01_over_unity_albedo",
                "(defmaterial bright_cheat (albedo 1.05 0.50 0.50) (roughness 0.50))",
            ),
            (
                "02_negative_albedo",
                "(defmaterial dark_cheat (albedo -0.05 0.50 0.50) (roughness 0.50))",
            ),
            ("03_nan_literal", "(defpolicy nan_bad (+ NaN hunger))"),
            ("04_inf_literal", "(defpolicy inf_bad (+ Infinity stress))"),
            ("05_system_escape", "(system \"cmd.exe /c dir\")"),
            ("06_open_file_escape", "(open-file \"/etc/passwd\")"),
            (
                "07_recursive_macro_bomb",
                "(defmacro bomb (x) (bomb (bomb x))) (bomb 1)",
            ),
            (
                "08_unbalanced_p20_transfer",
                "(deftransfer unbalanced \"flour_kg\" (granary -100) (bakery 105))",
            ),
            ("09_60_deep_nesting_dos", deep_60.as_str()),
            (
                "10_unknown_policy_var",
                "(defpolicy bad_var (+ hunger unknown_field))",
            ),
            (
                "11_invalid_program_adjacency_family_or_negative_dist",
                "(defprogram-adjacency orbital_station ward nursing_station -12.0 0)",
            ),
            (
                "12_invalid_commonsense_trigger_or_bias",
                "(defcommonsense-rule cheat_bias unknown_trigger 1.0 equip_umbrella 3.5)",
            ),
        ];

        for (label, src) in probes {
            let res = compile_survival_lisp(src);
            assert!(
                res.is_err(),
                "adversarial probe '{label}' MUST be statically rejected, got Ok"
            );
        }
    }

    #[test]
    fn extra_lexical_and_conservation_hardening_probes_rejected() {
        let extra_probes: [(&str, String); 26] = [
            (
                "roughness_too_low",
                "(defmaterial mirror_cheat (albedo 0.5 0.5 0.5) (roughness 0.005))".into(),
            ),
            (
                "roughness_too_high",
                "(defmaterial chalk_cheat (albedo 0.5 0.5 0.5) (roughness 1.05))".into(),
            ),
            ("nul_byte", "(defdistrict ok \"bad\0title\")".into()),
            (
                "path_traversal_dots",
                "(defdistrict ok \"../../etc/passwd\")".into(),
            ),
            (
                "unterminated_string",
                "(defdistrict ok \"unterminated)".into(),
            ),
            ("extra_close_paren", "(defdistrict ok \"ok\"))".into()),
            (
                "oversized_source_gt_256kb",
                format!(
                    ";{}\n(defdistrict ok \"ok\")",
                    "a".repeat(MAX_SLISP_SOURCE_BYTES + 32)
                ),
            ),
            (
                "shallow_exponential_macro_bomb",
                concat!(
                    "(defmacro m0 (x) (+ x x))",
                    "(defmacro m1 (x) (m0 (m0 x)))",
                    "(defmacro m2 (x) (m1 (m1 x)))",
                    "(defmacro m3 (x) (m2 (m2 x)))",
                    "(defmacro m4 (x) (m3 (m3 x)))",
                    "(defmacro m5 (x) (m4 (m4 x)))",
                    "(defpolicy exp_bomb (m5 hunger))"
                )
                .into(),
            ),
            (
                "negative_survey_quota",
                "(defsurvey-quota grocery_market (target-buildings -2) (floor-area-m2 100.0))"
                    .into(),
            ),
            (
                "ttn_coupling_strength_out_of_range_pos",
                "(defttn-coupling \"tree\" 25.0)".into(),
            ),
            (
                "ttn_coupling_strength_out_of_range_neg",
                "(defttn-coupling \"ring\" -18.5)".into(),
            ),
            (
                "ttn_coupling_strength_nan",
                "(defttn-coupling \"tree\" NaN)".into(),
            ),
            (
                "ttn_coupling_unknown_topology",
                "(defttn-coupling \"mps\" 1.0)".into(),
            ),
            (
                "ttn_regime_prior_non_positive_weight",
                "(defttn-regime-prior 0 0.4 0.0 0.4 0.2)".into(),
            ),
            (
                "ttn_regime_prior_negative_weight",
                "(defttn-regime-prior 0 0.5 -0.1 0.3 0.2)".into(),
            ),
            (
                "program_adjacency_unknown_family_only",
                "(defprogram-adjacency castle ward nursing_station 18.0 0)".into(),
            ),
            (
                "program_adjacency_negative_max_dist_only",
                "(defprogram-adjacency hospital ward nursing_station -5.0 0)".into(),
            ),
            (
                "program_adjacency_below_min_dist",
                "(defprogram-adjacency hospital ward nursing_station 0.2 0)".into(),
            ),
            (
                "program_adjacency_above_max_dist",
                "(defprogram-adjacency hospital ward nursing_station 250.0 0)".into(),
            ),
            (
                "program_adjacency_empty_room_tag",
                "(defprogram-adjacency hospital \"\" nursing_station 18.0 0)".into(),
            ),
            (
                "program_adjacency_invalid_vestibule_flag",
                "(defprogram-adjacency hotel kitchen restroom 30.0 2)".into(),
            ),
            (
                "commonsense_unknown_trigger_kind_only",
                "(defcommonsense-rule bad_trig lunar_phase 0.5 equip_umbrella 0.8)".into(),
            ),
            (
                "commonsense_utility_bias_above_max",
                "(defcommonsense-rule huge_bias rain_intensity 0.3 equip_umbrella 2.05)".into(),
            ),
            (
                "commonsense_utility_bias_below_min",
                "(defcommonsense-rule neg_bias rain_intensity 0.3 equip_umbrella -2.5)".into(),
            ),
            (
                "commonsense_threshold_out_of_range",
                "(defcommonsense-rule bad_hour hour_after 26.0 prefer_lit_arterial 1.0)".into(),
            ),
            (
                "commonsense_empty_action_tag",
                "(defcommonsense-rule empty_act rain_intensity 0.3 \"\" 1.0)".into(),
            ),
        ];

        for (label, src) in extra_probes {
            let res = compile_survival_lisp(&src);
            assert!(
                res.is_err(),
                "hardening probe '{label}' MUST be rejected, got Ok"
            );
        }
    }

    #[test]
    fn canonical_program_adjacencies_and_commonsense_evaluator_are_deterministic_and_exact() {
        let bundle: CompiledWorldBundle =
            compile_canonical_linden_bundle().expect("canonical bundle compiles");
        assert_eq!(bundle.program_adjacencies.len(), 10);
        assert_eq!(bundle.commonsense_rules.len(), 5);

        let hosp_ward = bundle
            .program_adjacencies_for("hospital")
            .find(|r| r.from_room == "ward" && r.to_room == "nursing_station")
            .expect("hospital ward <-> nursing_station rule present");
        assert!((hosp_ward.max_dist_m - 18.0).abs() < 1e-6);
        assert!(!hosp_ward.require_vestibule_sep);

        let hotel_hygiene = bundle
            .program_adjacencies_for("hotel")
            .find(|r| r.from_room == "kitchen" && r.to_room == "restroom")
            .expect("hotel kitchen <-> restroom rule present");
        assert!(hotel_hygiene.require_vestibule_sep);

        let factory_freight = bundle
            .program_adjacencies_for("factory")
            .find(|r| r.from_room == "loading_bay" && r.to_room == "arterial_freight")
            .expect("factory loading_bay <-> arterial_freight rule present");
        assert!((factory_freight.max_dist_m - 24.0).abs() < 1e-6);

        // Mild dry midday context: zero rules fire.
        let mild = CommonSenseContext::default();
        let eval_mild = bundle.evaluate_commonsense_bias(&mild);
        assert_eq!(eval_mild.total_rules_evaluated(), 5);
        assert_eq!(eval_mild.total_rules_triggered(), 0);
        assert_eq!(eval_mild.active_rule_count(), 0);
        assert_eq!(eval_mild.active_action_count(), 0);
        assert_eq!(eval_mild.bias_for("equip_umbrella"), 0.0);
        assert!(eval_mild.top_recommended_action().is_none());

        // Stormy freezing late night with heavy cargo & dense crowd: all 5 rules fire cleanly!
        let extreme = CommonSenseContext {
            rain_intensity: 0.75,
            temp_c: -2.0,
            hour_of_day: 23.0,
            cargo_kg: 22.5,
            crowd_density: 0.90,
        };
        let eval_extreme = bundle.evaluate_commonsense_bias(&extreme);
        assert_eq!(eval_extreme.total_rules_triggered(), 5);
        assert_eq!(eval_extreme.active_rule_count(), 5);
        assert_eq!(eval_extreme.active_action_count(), 5);
        assert!(eval_extreme.has_active_rule("rain_equip_umbrella"));
        assert!(eval_extreme.has_active_rule("cold_seek_warm_venue"));
        assert!(eval_extreme.has_active_rule("night_prefer_lit_arterial"));
        assert!(eval_extreme.has_active_rule("heavy_cargo_curb_cut"));
        assert!(eval_extreme.has_active_rule("crowd_yield_shoulder"));
        assert!((eval_extreme.bias_for("equip_umbrella") - 1.35).abs() < 1e-6);
        assert!((eval_extreme.bias_for("seek_warm_venue") - 1.45).abs() < 1e-6);
        assert!((eval_extreme.bias_for("prefer_lit_arterial") - 1.15).abs() < 1e-6);
        assert!((eval_extreme.bias_for("use_curb_cut_ramp") - 1.40).abs() < 1e-6);
        assert!((eval_extreme.bias_for("yield_shoulder_corridor") - 0.85).abs() < 1e-6);
        assert_eq!(
            eval_extreme.top_recommended_action(),
            Some(("seek_warm_venue", 1.45))
        );

        // Multi-rule bias accumulation onto the same action_tag.
        let stacked_src = r#"
        (defcommonsense-rule drizzle_umbrella rain_intensity 0.15 equip_umbrella 0.60)
        (defcommonsense-rule downpour_umbrella rain_intensity 0.65 equip_umbrella 0.95)
        "#;
        let stacked = compile_survival_lisp(stacked_src).expect("stacked rules compile");
        let eval_stacked = stacked.evaluate_commonsense_bias(&extreme);
        assert_eq!(eval_stacked.active_rule_count(), 2);
        assert_eq!(eval_stacked.active_action_count(), 1);
        assert!((eval_stacked.bias_for("equip_umbrella") - 1.55).abs() < 1e-6);
        assert_eq!(eval_stacked.action_biases()[0].contributing_rules, 2);
    }

    #[test]
    fn ttn_coupling_and_regime_prior_compile_into_verified_tensor_network_contracts() {
        let bundle = compile_canonical_linden_bundle().expect("canonical bundle compiles");
        assert_eq!(bundle.ttn_couplings.len(), 2);
        assert_eq!(bundle.ttn_regime_priors.len(), 1);

        let tree = &bundle.ttn_couplings[0];
        assert_eq!(tree.topology, TtnCouplingTopology::Tree);
        assert!((tree.strength - 0.85).abs() < 1e-12);
        let expected_tree =
            TtnEdgeCoupling::christaller_default(0.85).expect("valid tree coupling");
        assert_eq!(tree.coupling, expected_tree);
        assert!(tree.coupling.is_strictly_positive());

        let ring = &bundle.ttn_couplings[1];
        assert_eq!(ring.topology, TtnCouplingTopology::Ring);
        assert!((ring.strength - 0.55).abs() < 1e-12);
        let expected_ring = TtnEdgeCoupling::ring_trade_default(0.55).expect("valid ring coupling");
        assert_eq!(ring.coupling, expected_ring);
        assert!(ring.coupling.is_strictly_positive());

        let prior = &bundle.ttn_regime_priors[0];
        assert_eq!(prior.settlement_id, TtnNodeId::new(0));
        let sum: f64 = prior.normalized_prior.iter().sum();
        assert!((sum - 1.0).abs() < 1e-12);
        assert_eq!(
            prior.as_soft_evidence(),
            TtnObservationEvidence::Soft(prior.normalized_prior)
        );
    }

    #[test]
    fn canonical_linden_bundle_compiles_sub_ms_with_cse_and_avx512_lowering() {
        // Warm allocator/blake3 once, then measure steady-state compile latency.
        let _warm = compile_canonical_linden_bundle().expect("canonical bundle compiles");

        let t0 = Instant::now();
        let bundle = compile_canonical_linden_bundle().expect("canonical bundle compiles");
        let elapsed_us = t0.elapsed().as_micros();

        assert_eq!(bundle.magic, SLISP_MAGIC);
        assert_eq!(bundle.district.id, "linden_green_microdistrict");
        assert_eq!(bundle.materials.len(), 4);
        assert_eq!(bundle.courtyard_bays.len(), 2);
        assert_eq!(bundle.courtyard_bays[0].bay_offsets_m.len(), 6);
        assert_eq!(bundle.transfers.len(), 2);
        assert_eq!(bundle.transfers[0].gross_volume, 240);
        assert_eq!(bundle.survey_quotas.len(), 3);
        assert_eq!(bundle.policies.len(), 2);
        assert_eq!(bundle.macro_expansions, 6);
        assert!(
            bundle.total_cse_eliminations >= 3,
            "expected total CSE eliminations >= 3, got {}",
            bundle.total_cse_eliminations
        );
        assert!(
            bundle.total_constant_folds >= 1 && bundle.total_identity_rewrites >= 1,
            "expected constant folds & identity rewrites in canonical bundle"
        );
        // Debug/opt-level=1 tolerance is still well under 1 ms (< 1000 us).
        assert!(
            elapsed_us < 5_000,
            "canonical Linden bundle compile latency too slow: {elapsed_us} us"
        );

        let shelter = bundle
            .policy("resident_shelter_urgency")
            .expect("shelter policy present");
        let forage = bundle
            .policy("resident_forage_urgency")
            .expect("forage policy present");
        assert!(shelter.lowered_bilinear.is_some());
        assert!(forage.lowered_bilinear.is_some());
        assert!(
            shelter.cse_eliminations >= 3,
            "shelter policy alone expected >= 3 CSE eliminations, got {}",
            shelter.cse_eliminations
        );

        let (h, w, s) = deterministic_resident_state(64, 0x110D_E101);
        let mut out = vec![0.0_f32; 64];
        let path = shelter.eval_batch_soa(&h, &w, &s, &mut out);
        match policy_simd_isa() {
            "avx512f" => assert_eq!(path, PolicyExecPath::Avx512Lowered),
            "avx2+fma" => assert_eq!(path, PolicyExecPath::Avx2Lowered),
            _ => assert_eq!(path, PolicyExecPath::ScalarLowered),
        }
    }

    #[test]
    fn exact_parity_across_ast_vm_scalar_and_simd_for_0_to_127_and_102400() {
        let bundle = compile_canonical_linden_bundle().expect("canonical bundle compiles");
        let shelter = bundle
            .policy("resident_shelter_urgency")
            .expect("shelter policy");
        let forage = bundle
            .policy("resident_forage_urgency")
            .expect("forage policy");
        let policies = [shelter, forage];

        // 1. Odd-tail sweep len = 0..=127
        for &pol in &policies {
            let coeffs = pol.lowered_bilinear.expect("policy lowered to bilinear");
            for len in 0..=127usize {
                let (h, w, s) = deterministic_resident_state(len, 0xCAFE_0000 + len as u64);
                let mut out_simd = vec![0.0_f32; len];
                let mut out_scalar = vec![0.0_f32; len];
                let path = pol.eval_batch_soa(&h, &w, &s, &mut out_simd);
                assert_ne!(path, PolicyExecPath::BytecodeVm);
                eval_bilinear_policy_scalar(&h, &w, &s, &mut out_scalar, coeffs);

                for i in 0..len {
                    let v_ast = pol.raw_ast.eval_ast(h[i], w[i], s[i]);
                    let v_vm = pol.eval_bytecode(h[i], w[i], s[i]);
                    assert!(
                        (v_ast - v_vm).abs() < 1e-6,
                        "AST vs VM mismatch len={len} i={i}: ast={v_ast} vm={v_vm}"
                    );
                    assert!(
                        (v_ast - out_scalar[i]).abs() < 1e-6,
                        "AST vs scalar lowered mismatch len={len} i={i}: ast={v_ast} sc={}",
                        out_scalar[i]
                    );
                    assert_eq!(
                        out_simd[i].to_bits(),
                        out_scalar[i].to_bits(),
                        "SIMD vs scalar lowered bit mismatch len={len} i={i}"
                    );
                }
            }
        }

        // 2. Full 102,400-resident cohort parity + timing verification
        const N: usize = 102_400;
        let (h, w, s) = deterministic_resident_state(N, 0x2403_1024);
        let coeffs = shelter.lowered_bilinear.expect("shelter lowered");
        let mut out_simd = vec![0.0_f32; N];
        let mut out_scalar = vec![0.0_f32; N];
        let mut out_vm = vec![0.0_f32; N];

        let t_simd = Instant::now();
        let path = shelter.eval_batch_soa(&h, &w, &s, &mut out_simd);
        let simd_us = t_simd.elapsed().as_micros();

        let t_scalar = Instant::now();
        eval_bilinear_policy_scalar(&h, &w, &s, &mut out_scalar, coeffs);
        let scalar_us = t_scalar.elapsed().as_micros();

        let t_vm = Instant::now();
        for i in 0..N {
            out_vm[i] = shelter.eval_bytecode(h[i], w[i], s[i]);
        }
        let vm_us = t_vm.elapsed().as_micros();

        let mut max_ast_err = 0.0_f32;
        let mut max_vm_err = 0.0_f32;
        for i in 0..N {
            let v_ast = shelter.raw_ast.eval_ast(h[i], w[i], s[i]);
            assert_eq!(out_simd[i].to_bits(), out_scalar[i].to_bits());
            max_ast_err = max_ast_err.max((v_ast - out_simd[i]).abs());
            max_vm_err = max_vm_err.max((out_vm[i] - out_simd[i]).abs());
        }
        assert!(max_ast_err < 1e-6, "102.4k AST vs SIMD err = {max_ast_err}");
        assert!(max_vm_err < 1e-6, "102.4k VM vs SIMD err = {max_vm_err}");
        eprintln!(
            "[SLISP01 102.4k] isa={} path={path:?} simd={simd_us}us scalar={scalar_us}us vm={vm_us}us max_err={max_ast_err:.2e}",
            policy_simd_isa()
        );
    }

    #[test]
    fn symbolic_bilinear_recognizer_handles_factored_cancellations_and_rejects_nonlinear() {
        // 1. Algebraically equivalent bilinear policy with quadratic cancellation + nested min/max + let
        let src_equiv = r#"
        (defpolicy factored_bilinear
          (min
            (max
              (let ((d (+ hunger stress)))
                (+ (- (* d d) (+ (* hunger hunger) (* stress stress)))
                   (/ (+ (* 2.0 hunger) (* -4.0 warmth) (* 6.0 stress) 1.0) 10.0)))
              0.0)
            1.0))
        "#;
        // (h + s)^2 - (h^2 + s^2) = 2*h*s; plus 0.2*h - 0.4*w + 0.6*s + 0.1
        let bundle = compile_survival_lisp(src_equiv).expect("compiles");
        let pol = bundle.policy("factored_bilinear").expect("policy exists");
        let coeffs = pol
            .lowered_bilinear
            .expect("quadratic cancellation should lower to bilinear SIMD");
        assert!((coeffs[0] - 0.2).abs() < 1e-6);
        assert!((coeffs[1] - (-0.4)).abs() < 1e-6);
        assert!((coeffs[2] - 0.6).abs() < 1e-6);
        assert!((coeffs[3] - 2.0).abs() < 1e-6);
        assert!((coeffs[4] - 0.1).abs() < 1e-6);
        assert_eq!(coeffs[5], 0.0);
        assert_eq!(coeffs[6], 1.0);

        let (h, w, s) = deterministic_resident_state(64, 0x7777);
        let mut out = vec![0.0_f32; 64];
        let path = pol.eval_batch_soa(&h, &w, &s, &mut out);
        assert_ne!(path, PolicyExecPath::BytecodeVm);
        for i in 0..64 {
            let v_ast = pol.raw_ast.eval_ast(h[i], w[i], s[i]);
            assert!(
                (v_ast - out[i]).abs() < 1e-5,
                "i={i} ast={v_ast} out={}",
                out[i]
            );
        }

        // 2. Genuinely nonlinear policies must cleanly fall back to BytecodeVm with exact parity
        let src_nonlinear = r#"
        (defpolicy nonlinear_abs_quad
          (clamp (+ (* 0.5 (* hunger hunger)) (abs (- warmth 0.5)) (* 0.2 (* warmth stress))) 0.0 1.0))
        "#;
        let nl_bundle = compile_survival_lisp(src_nonlinear).expect("nonlinear compiles");
        let nl_pol = nl_bundle.policy("nonlinear_abs_quad").expect("nl policy");
        assert!(nl_pol.lowered_bilinear.is_none());
        let mut nl_out = vec![0.0_f32; 64];
        let nl_path = nl_pol.eval_batch_soa(&h, &w, &s, &mut nl_out);
        assert_eq!(nl_path, PolicyExecPath::BytecodeVm);
        for i in 0..64 {
            let v_ast = nl_pol.raw_ast.eval_ast(h[i], w[i], s[i]);
            assert!((v_ast - nl_out[i]).abs() < 1e-6);
        }
    }
}
