//! Sandboxed Homoiconic LISP Film & Shot-List Compiler, 8-Vector Adversarial Sandbox,
//! and Exact Zero-Frame-Drift Cut Budget Validator (`sum(shots) == total_frames`).
//!
//! Enables sub-millisecond hot-reload edits to lenses, camera moves, roll, fog, and cut timing
//! with zero recompilation.
#![warn(clippy::unwrap_used)]

pub const MAX_LISP_DEPTH: usize = 24;
pub const MAX_LISP_SPEC_BYTES: usize = 65_536;

#[derive(Clone, Debug, PartialEq)]
pub enum SExpr {
    Sym(String),
    Str(String),
    Num(f64),
    List(Vec<SExpr>),
}

pub const FORBIDDEN: &[&str] = &[
    "exec",
    "eval",
    "shell",
    "system",
    "cmd",
    "powershell",
    "bash",
    "open",
    "read-file",
    "write-file",
    "import",
    "require",
    "ffi",
    "unsafe",
    "env",
    "http",
];

fn tokenize(src: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let ch: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < ch.len() {
        let c = ch[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == ';' {
            while i < ch.len() && ch[i] != '\n' {
                i += 1;
            }
        } else if c == '(' || c == ')' {
            out.push(c.to_string());
            i += 1;
        } else if c == '"' {
            i += 1;
            let st = i;
            while i < ch.len() && ch[i] != '"' {
                i += 1;
            }
            if i >= ch.len() {
                return Err("Unterminated string".into());
            }
            let s: String = ch[st..i].iter().collect();
            if s.contains("..") || s.contains('\0') {
                return Err(format!("Sandbox rejected unsafe literal: {s}"));
            }
            out.push(format!("\"{s}\""));
            i += 1;
        } else {
            let st = i;
            while i < ch.len()
                && !ch[i].is_whitespace()
                && ch[i] != '('
                && ch[i] != ')'
                && ch[i] != ';'
            {
                i += 1;
            }
            out.push(ch[st..i].iter().collect());
        }
    }
    Ok(out)
}

fn parse_expr(toks: &[String], pos: &mut usize, depth: usize) -> Result<SExpr, String> {
    if depth > MAX_LISP_DEPTH {
        return Err("Sandbox rejected excessive nesting (>24)".into());
    }
    if *pos >= toks.len() {
        return Err("Unexpected EOF".into());
    }
    let t = &toks[*pos];
    if t == "(" {
        *pos += 1;
        let mut v = Vec::new();
        while *pos < toks.len() && toks[*pos] != ")" {
            v.push(parse_expr(toks, pos, depth + 1)?);
        }
        if *pos >= toks.len() {
            return Err("Unclosed '('".into());
        }
        *pos += 1;
        Ok(SExpr::List(v))
    } else if t == ")" {
        Err("Unexpected ')'".into())
    } else if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
        *pos += 1;
        Ok(SExpr::Str(t[1..t.len() - 1].to_string()))
    } else {
        *pos += 1;
        let low = t.to_ascii_lowercase();
        if FORBIDDEN
            .iter()
            .any(|&f| low == f || low.starts_with(&format!("{f}:")))
        {
            return Err(format!("Sandbox rejected forbidden form: {t}"));
        }
        if let Ok(n) = t.parse::<f64>() {
            if !n.is_finite() {
                return Err(format!("Sandbox rejected non-finite number: {t}"));
            }
            Ok(SExpr::Num(n))
        } else {
            Ok(SExpr::Sym(t.clone()))
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShotSpec {
    pub id: u32,
    pub name: String,
    pub start_frame: u32,
    pub end_frame: u32,
    pub lens0_mm: f32,
    pub lens1_mm: f32,
    pub roll_deg: f32,
    pub cam0: [f32; 3],
    pub cam1: [f32; 3],
    pub look0: [f32; 3],
    pub look1: [f32; 3],
    pub fog0: f32,
    pub fog1: f32,
    pub aperture: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FilmSpec {
    pub title: String,
    pub fps: u32,
    pub total_frames: u32,
    pub physics_hz: u32,
    pub sky_zenith: [f32; 3],
    pub sky_horizon: [f32; 3],
    pub cloud_break_dir: [f32; 3],
    pub exposure: f32,
    pub shots: Vec<ShotSpec>,
}

fn num_at(items: &[SExpr], idx: usize) -> Result<f32, String> {
    let Some(expr) = items.get(idx) else {
        return Err(format!("Missing numeric argument at index {idx}"));
    };
    match expr {
        SExpr::Num(v) if v.is_finite() => Ok(*v as f32),
        _ => Err("Expected finite number".into()),
    }
}

fn int_at(items: &[SExpr], idx: usize, field: &str) -> Result<u32, String> {
    let Some(expr) = items.get(idx) else {
        return Err(format!(
            "Missing integer argument for {field} at index {idx}"
        ));
    };
    match expr {
        SExpr::Num(v)
            if v.is_finite()
                && *v >= 0.0
                && *v <= f64::from(u32::MAX)
                && (*v - v.round()).abs() <= 1e-6 =>
        {
            Ok(v.round() as u32)
        }
        SExpr::Num(v) => Err(format!(
            "Expected exact integer for {field}, found non-integer {v}"
        )),
        _ => Err(format!("Expected integer for {field}")),
    }
}

pub fn load_film_spec(src: &str) -> Result<FilmSpec, String> {
    let src = src.strip_prefix('\u{FEFF}').unwrap_or(src);
    if src.len() > MAX_LISP_SPEC_BYTES {
        return Err("Sandbox rejected oversized film spec".into());
    }
    let toks = tokenize(src)?;
    let mut pos = 0;
    let mut forms = Vec::new();
    while pos < toks.len() {
        forms.push(parse_expr(&toks, &mut pos, 0)?);
    }

    let mut spec = FilmSpec {
        title: "SURVIVAL-LAB".into(),
        fps: 24,
        total_frames: 600,
        physics_hz: 240,
        sky_zenith: [0.24, 0.29, 0.35],
        sky_horizon: [0.72, 0.76, 0.80],
        cloud_break_dir: [0.62, 0.42, -0.66],
        exposure: -0.08,
        shots: Vec::new(),
    };

    for form in &forms {
        let SExpr::List(items) = form else {
            return Err("Expected list".into());
        };
        let Some(SExpr::Sym(head)) = items.first() else {
            return Err("Missing form head".into());
        };
        match head.as_str() {
            "deffilm" => {
                if let Some(SExpr::Str(s)) = items.get(2) {
                    spec.title = s.clone();
                }
            }
            "defrender" => {
                for sub in items.iter().skip(1) {
                    if let SExpr::List(kv) = sub
                        && let Some(SExpr::Sym(k)) = kv.first()
                    {
                        match k.as_str() {
                            "fps" => {
                                let parsed = int_at(kv, 1, "fps")?;
                                if !(12..=60).contains(&parsed) {
                                    return Err(format!(
                                        "fps must be in 12..=60 integer range, found {parsed}"
                                    ));
                                }
                                spec.fps = parsed;
                            }
                            "total-frames" => {
                                let parsed = int_at(kv, 1, "total-frames")?;
                                spec.total_frames = parsed.clamp(24, 3600);
                            }
                            "physics-hz" => {
                                let parsed = int_at(kv, 1, "physics-hz")?;
                                spec.physics_hz = parsed.clamp(60, 480);
                            }
                            "sky-zenith" => {
                                spec.sky_zenith = [num_at(kv, 1)?, num_at(kv, 2)?, num_at(kv, 3)?];
                            }
                            "sky-horizon" => {
                                spec.sky_horizon = [num_at(kv, 1)?, num_at(kv, 2)?, num_at(kv, 3)?];
                            }
                            "cloud-break-dir" => {
                                spec.cloud_break_dir =
                                    [num_at(kv, 1)?, num_at(kv, 2)?, num_at(kv, 3)?];
                            }
                            "exposure" => spec.exposure = num_at(kv, 1)?.clamp(-3.0, 3.0),
                            _ => {}
                        }
                    }
                }
            }
            "defshots" => {
                for sub in items.iter().skip(1) {
                    if let SExpr::List(kv) = sub
                        && matches!(kv.first(), Some(SExpr::Sym(s)) if s == "shot")
                    {
                        if kv.len() != 23 {
                            return Err(format!(
                                "shot form requires 22 arguments, found {}",
                                kv.len().saturating_sub(1)
                            ));
                        }
                        let name = match &kv[2] {
                            SExpr::Str(s) => s.clone(),
                            _ => "Shot".into(),
                        };
                        let start_frame = num_at(kv, 3)?.max(0.0) as u32;
                        let end_frame = num_at(kv, 4)?.max(0.0) as u32;
                        if end_frame <= start_frame {
                            return Err(format!(
                                "Shot {name} has invalid frame span [{start_frame}, {end_frame})"
                            ));
                        }
                        spec.shots.push(ShotSpec {
                            id: num_at(kv, 1)?.max(0.0) as u32,
                            name,
                            start_frame,
                            end_frame,
                            lens0_mm: num_at(kv, 5)?.clamp(12.0, 240.0),
                            lens1_mm: num_at(kv, 6)?.clamp(12.0, 240.0),
                            roll_deg: num_at(kv, 7)?.clamp(-45.0, 45.0),
                            cam0: [num_at(kv, 8)?, num_at(kv, 9)?, num_at(kv, 10)?],
                            cam1: [num_at(kv, 11)?, num_at(kv, 12)?, num_at(kv, 13)?],
                            look0: [num_at(kv, 14)?, num_at(kv, 15)?, num_at(kv, 16)?],
                            look1: [num_at(kv, 17)?, num_at(kv, 18)?, num_at(kv, 19)?],
                            fog0: num_at(kv, 20)?.clamp(0.0, 1.5),
                            fog1: num_at(kv, 21)?.clamp(0.0, 1.5),
                            aperture: num_at(kv, 22)?.clamp(0.0, 0.08),
                        });
                    }
                }
            }
            other => return Err(format!("Sandbox rejected unknown top-level form: {other}")),
        }
    }

    // Strict exact cut-budget validation (0 off-by-one frame drift).
    let Some(first_shot) = spec.shots.first() else {
        return Err("Film needs >= 1 shot".into());
    };
    if first_shot.start_frame != 0 {
        return Err("Shot 1 must start at frame 0".into());
    }
    for w in spec.shots.windows(2) {
        if w[0].end_frame != w[1].start_frame {
            return Err(format!(
                "Cut discontinuity between shot {} and {}",
                w[0].id, w[1].id
            ));
        }
    }
    let Some(last_shot) = spec.shots.last() else {
        return Err("Film needs >= 1 shot".into());
    };
    if last_shot.end_frame != spec.total_frames {
        return Err("Final shot end_frame does not match total-frames".into());
    }
    Ok(spec)
}

#[derive(Clone, Copy, Debug)]
pub struct CameraEval {
    pub shot_id: u32,
    pub local_u: f32,
    pub local_s: f32,
    pub pos: [f32; 3],
    pub look: [f32; 3],
    pub fov_y_rad: f32,
    pub roll_rad: f32,
    pub fog: f32,
    pub aperture: f32,
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn eval_shot_camera(spec: &FilmSpec, frame: u32) -> CameraEval {
    let f = frame.min(spec.total_frames.saturating_sub(1));
    let Some(shot) = spec
        .shots
        .iter()
        .find(|s| f >= s.start_frame && f < s.end_frame)
        .or_else(|| spec.shots.first())
    else {
        return CameraEval {
            shot_id: 0,
            local_u: 0.0,
            local_s: 0.0,
            pos: [0.0, 1.6, 5.0],
            look: [0.0, 1.2, 0.0],
            fov_y_rad: 2.0 * (12.0_f32 / 35.0).atan(),
            roll_rad: 0.0,
            fog: 0.0,
            aperture: 0.016,
        };
    };
    let span = shot.end_frame.saturating_sub(shot.start_frame).max(1) as f32;
    let raw_u =
        ((f.saturating_sub(shot.start_frame)) as f32 / (span - 1.0).max(1.0)).clamp(0.0, 1.0);
    let u = if shot.id == 11 {
        let ease_end = (raw_u / 0.90).clamp(0.0, 1.0);
        ease_end * ease_end * (3.0 - 2.0 * ease_end)
    } else {
        raw_u
    };
    let lens_mm = lerp(shot.lens0_mm, shot.lens1_mm, u);
    // Exact 35mm full-frame vertical FOV = 2 * atan(24mm / (2 * lens_mm)).
    let fov_y_rad = 2.0 * (12.0 / lens_mm).atan();
    let roll_deg = if shot.id == 8 {
        shot.roll_deg * (u * std::f32::consts::PI).sin() + 4.0
    } else {
        shot.roll_deg
    };
    CameraEval {
        shot_id: shot.id,
        local_u: raw_u,
        local_s: f.saturating_sub(shot.start_frame) as f32 / spec.fps.max(1) as f32,
        pos: [
            lerp(shot.cam0[0], shot.cam1[0], u),
            lerp(shot.cam0[1], shot.cam1[1], u),
            lerp(shot.cam0[2], shot.cam1[2], u),
        ],
        look: [
            lerp(shot.look0[0], shot.look1[0], u),
            lerp(shot.look0[1], shot.look1[1], u),
            lerp(shot.look0[2], shot.look1[2], u),
        ],
        fov_y_rad,
        roll_rad: roll_deg.to_radians(),
        fog: lerp(shot.fog0, shot.fog1, raw_u),
        aperture: shot.aperture,
    }
}

pub fn audit_lisp_sandbox() -> (u32, u32) {
    let deep = format!("{}1{}", "(".repeat(40), ")".repeat(40));
    let attacks = [
        "(exec \"whoami\")",
        "(eval (+ 1 2))",
        "(shell \"rm -rf /\")",
        "(read-file \"../../etc/passwd\")",
        "(deffilm x \"../../../Windows/System32\")",
        deep.as_str(),
        "(defrender (exposure NaN))",
        "(defbackdoor (pwn 1))",
    ];
    let blocked = attacks
        .iter()
        .filter(|a| load_film_spec(a).is_err())
        .count() as u32;
    (blocked, attacks.len() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const SAMPLE_FILM: &str = r#"
(deffilm street-35mm "Rue de Seine Study")
(defrender
  (fps 24)
  (total-frames 120)
  (physics-hz 240)
  (exposure -0.05))
(defshots
  (shot 1 "Approach" 0 60 35.0 50.0 0.0 -8.0 1.65 8.0 0.0 1.55 0.0 0.0 1.4 0.0 0.0 1.35 0.0 0.05 0.08 0.016)
  (shot 2 "Reveal" 60 120 50.0 35.0 1.5 -2.0 1.80 4.5 2.5 2.40 7.0 0.0 1.35 0.0 0.5 1.50 -1.0 0.08 0.12 0.022))
"#;

    #[test]
    fn sandbox_blocks_all_8_adversarial_vectors() {
        let (blocked, total) = audit_lisp_sandbox();
        assert_eq!(total, 8);
        assert_eq!(blocked, 8);
    }

    #[test]
    fn enforces_size_depth_and_zero_frame_drift() {
        let oversized = " ".repeat(MAX_LISP_SPEC_BYTES + 1);
        assert!(load_film_spec(&oversized).is_err());

        let deep = format!(
            "{}1{}",
            "(".repeat(MAX_LISP_DEPTH + 2),
            ")".repeat(MAX_LISP_DEPTH + 2)
        );
        assert!(load_film_spec(&deep).is_err());

        let gap = r#"
(defrender (total-frames 100))
(defshots
  (shot 1 "A" 0 40 35 35 0 0 1 5 0 1 5 0 1 0 0 1 0 0 0 0.01)
  (shot 2 "B" 41 100 35 35 0 0 1 5 0 1 5 0 1 0 0 1 0 0 0 0.01))
"#;
        assert!(load_film_spec(gap).is_err());

        let drift = r#"
(defrender (total-frames 100))
(defshots
  (shot 1 "A" 0 99 35 35 0 0 1 5 0 1 5 0 1 0 0 1 0 0 0 0.01))
"#;
        assert!(load_film_spec(drift).is_err());

        // Malformed defrender should fail cleanly rather than panicking.
        assert!(load_film_spec("(defrender (fps))").is_err());

        // Non-integer / fractional fps (e.g. 23.976) must be explicitly rejected, not truncated to 23.
        let frac_fps = r#"
(defrender (fps 23.976) (total-frames 24))
(defshots
  (shot 1 "A" 0 24 35 35 0 0 1 5 0 1 5 0 1 0 0 1 0 0 0 0.02))
"#;
        assert!(load_film_spec(frac_fps).is_err());
    }

    #[test]
    fn parses_sub_millisecond_and_evaluates_35mm_camera() {
        let t0 = Instant::now();
        let spec = load_film_spec(SAMPLE_FILM).expect("valid film spec");
        let elapsed = t0.elapsed();
        assert!(
            elapsed.as_micros() < 500,
            "parse took {} us (expected < 500 us)",
            elapsed.as_micros()
        );
        assert_eq!(spec.shots.len(), 2);

        let c0 = eval_shot_camera(&spec, 0);
        assert_eq!(c0.shot_id, 1);
        let expected_35mm_fov = 2.0 * (12.0_f32 / 35.0).atan();
        assert!((c0.fov_y_rad - expected_35mm_fov).abs() < 1e-5);

        let c1 = eval_shot_camera(&spec, 60);
        assert_eq!(c1.shot_id, 2);
        let expected_50mm_fov = 2.0 * (12.0_f32 / 50.0).atan();
        assert!((c1.fov_y_rad - expected_50mm_fov).abs() < 1e-5);
        assert!((c1.roll_rad - 1.5_f32.to_radians()).abs() < 1e-5);
    }
}
