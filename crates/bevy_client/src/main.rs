use bevy::{
    ecs::query::QueryData,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

const INK: Color = Color::srgb(0.86, 0.91, 0.92);
const DIM: Color = Color::srgb(0.48, 0.59, 0.63);
const GREEN: Color = Color::srgb(0.49, 0.86, 0.65);

#[derive(Resource)]
struct Lab {
    vectors: Vec<Value>,
    index: usize,
    paused: bool,
    changed: f64,
    next_capture: f64,
    capture_dir: PathBuf,
    reference_image: String,
    family_filter: Option<String>,
    showcase: Vec<usize>,
    showcase_index: usize,
}

#[derive(Component)]
struct CaseText;
#[derive(Component)]
struct BodyText;
#[derive(Component)]
struct SummaryText;
#[derive(Component)]
struct ProgressFill;

#[derive(QueryData)]
#[query_data(mutable)]
struct LabLabels {
    text: &'static mut Text,
    title: Option<&'static CaseText>,
    body: Option<&'static BodyText>,
    summary: Option<&'static SummaryText>,
}

fn evaluate(vector: &Value) -> Result<Value, String> {
    let family = vector["family"].as_str().ok_or("missing family")?;
    match family {
        "numeric" | "random" => java_compat::evaluate_vector(family, &vector["input"]),
        "string_stream" | "string_buffer" => pz_formats::evaluate_vector(family, &vector["input"]),
        _ => compat_core::evaluate_vector(family, &vector["input"]),
    }
}

fn main() {
    let corpus = std::env::var("SURVIVAL_LAB_CORPUS")
        .unwrap_or("local/reference/combined-vectors.jsonl".into());
    let vectors: Vec<Value> = fs::read_to_string(&corpus)
        .expect("Run the Java oracle first; corpus is required")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("valid oracle JSONL"))
        .collect();
    assert!(!vectors.is_empty(), "An empty corpus is not evidence");
    let showcase: Vec<usize> = [
        "base_action",
        "lua_action",
        "net_action",
        "inventory_trace",
        "item_use",
        "drink",
        "pain_duration",
        "thermal_action",
        "body_multiplier",
        "stats_trace",
        "time_multiplier",
        "string_stream",
        "string_buffer",
        "random",
        "numeric",
        "capacity",
        "effective_capacity",
        "cent",
        "drink_duration",
        "net_duration",
    ]
    .iter()
    .filter_map(|family| {
        vectors
            .iter()
            .position(|vector| vector["family"] == *family)
    })
    .collect();
    let first = showcase.first().copied().unwrap_or(0);
    let reference = PathBuf::from(
        std::env::var("SURVIVAL_LAB_REFERENCE_IMAGE")
            .unwrap_or("../Project.Zomboid.v42.22.2/media/white.png".into()),
    );
    let asset_dir = reference
        .parent()
        .unwrap()
        .canonicalize()
        .expect("reference image directory");
    let capture_dir = PathBuf::from(
        std::env::var("SURVIVAL_LAB_CAPTURE_DIR").unwrap_or("local/evidence/bevy".into()),
    );
    fs::create_dir_all(&capture_dir).expect("capture directory");
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: asset_dir.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Survival Lab | Java reference fidelity".into(),
                        resolution: bevy::window::WindowResolution::new(1600, 1000)
                            .with_scale_factor_override(1.0),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .insert_resource(ClearColor(Color::srgb(0.035, 0.045, 0.055)))
        .insert_resource(Lab {
            vectors,
            index: first,
            paused: false,
            changed: 0.0,
            next_capture: 5.0,
            capture_dir,
            reference_image: reference
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            family_filter: None,
            showcase,
            showcase_index: 0,
        })
        .add_systems(Startup, setup)
        .add_systems(Update, (advance, refresh, capture).chain())
        .run();
}

fn label(value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

fn setup(mut commands: Commands, assets: Res<AssetServer>, lab: Res<Lab>) {
    commands.spawn(Camera2d);
    commands.spawn((Node { width:percent(100),height:percent(100),padding:UiRect::all(px(28)),
        flex_direction:FlexDirection::Column,row_gap:px(18),..default() }, BackgroundColor(Color::srgb(0.035,0.045,0.055))))
    .with_children(|root| {
        root.spawn(Node { width:percent(100), flex_direction:FlexDirection::Row, justify_content:JustifyContent::SpaceBetween, align_items:AlignItems::Center, ..default() })
        .with_children(|header| {
            header.spawn(label("SURVIVAL / LAB",30.0,INK));
            header.spawn(label("PRIVATE REFERENCE STUDY    /    R0 - R3",16.0,GREEN));
        });
        root.spawn(label("Observe the original. Preserve the bits. Explain every difference.",18.0,DIM));
        root.spawn(Node { width:percent(100),min_width:px(0),flex_grow:1.0,column_gap:px(22),..default() })
        .with_children(|row| {
            row.spawn(Node { width:percent(63),min_width:px(0),flex_shrink:1.0,flex_direction:FlexDirection::Column,row_gap:px(14),..default() })
            .with_children(|left| {
                left.spawn(label("01 / ORIGINAL GAME CAPTURE",17.0,GREEN));
                left.spawn((ImageNode::new(assets.load(lab.reference_image.clone())),
                    Node { width:percent(100),min_width:px(0),height:px(440),flex_shrink:0.0,..default() }));
                left.spawn(label("Captured through Project Zomboid's own screenshot API.\nThis panel is reference evidence, not a claim of Bevy pixel parity.",16.0,DIM));
                left.spawn((Node { padding:UiRect::all(px(22)),flex_direction:FlexDirection::Column,row_gap:px(12),..default() },BackgroundColor(Color::srgb(0.065,0.085,0.10))))
                .with_children(|panel| {
                    panel.spawn(label("REFERENCE BUILD",14.0,GREEN));
                    panel.spawn(label("42.22.2 / revision 3d39148846",22.0,INK));
                    panel.spawn(label("Original class bytecode -> isolated Java oracle -> Rust candidate\nRaw f32/f64 bits, ordered events, Unicode units and RNG state",17.0,DIM));
                });
            });
            row.spawn((Node { width:percent(35),min_width:px(0),flex_shrink:1.0,padding:UiRect::all(px(22)),flex_direction:FlexDirection::Column,row_gap:px(18),..default() },BackgroundColor(Color::srgb(0.065,0.085,0.10))))
            .with_children(|right| {
                right.spawn(label("02 / LIVE RUST COMPARISON",17.0,GREEN));
                right.spawn((label("Loading fixture",24.0,INK),CaseText));
                right.spawn((label("",16.0,GREEN),SummaryText));
                right.spawn((Node { width:percent(100),height:px(5),..default() },BackgroundColor(Color::srgb(0.12,0.17,0.19))))
                .with_children(|bar| { bar.spawn((Node { width:percent(0),height:percent(100),..default() },BackgroundColor(GREEN),ProgressFill)); });
                right.spawn((label("",15.0,INK),Node { max_height:px(530),overflow:Overflow::clip(),..default() },BodyText));
            });
        });
        root.spawn(label("SPACE pause   |   LEFT / RIGHT fixture   |   A actions   I inventory   T thermal   R random   S strings   |   ESC all",15.0,DIM));
        root.spawn(label("Exactness is scoped to the admitted method corpus. Full simulation, binary saves, pixels and PCM remain separate gates.",14.0,Color::srgb(0.79,0.66,0.43)));
    });
}

fn advance(time: Res<Time>, keys: Res<ButtonInput<KeyCode>>, mut lab: ResMut<Lab>) {
    let now = time.elapsed_secs_f64();
    if keys.just_pressed(KeyCode::Space) {
        lab.paused = !lab.paused;
    }
    for (key, family) in [
        (KeyCode::KeyA, "base_action"),
        (KeyCode::KeyI, "inventory_trace"),
        (KeyCode::KeyT, "thermal_action"),
        (KeyCode::KeyR, "random"),
        (KeyCode::KeyS, "string_buffer"),
    ] {
        if keys.just_pressed(key) {
            lab.family_filter = Some(family.into());
            lab.changed = -100.0;
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        lab.family_filter = None;
    }
    let next = keys.just_pressed(KeyCode::ArrowRight) || (!lab.paused && now - lab.changed > 8.0);
    if next || keys.just_pressed(KeyCode::ArrowLeft) {
        let backwards = keys.just_pressed(KeyCode::ArrowLeft);
        if lab.family_filter.is_none()
            && !keys.just_pressed(KeyCode::ArrowLeft)
            && !keys.just_pressed(KeyCode::ArrowRight)
            && !lab.showcase.is_empty()
        {
            lab.showcase_index = (lab.showcase_index + 1) % lab.showcase.len();
            lab.index = lab.showcase[lab.showcase_index];
        } else {
            for _ in 0..lab.vectors.len() {
                lab.index = if backwards {
                    (lab.index + lab.vectors.len() - 1) % lab.vectors.len()
                } else {
                    (lab.index + 1) % lab.vectors.len()
                };
                if lab
                    .family_filter
                    .as_ref()
                    .is_none_or(|family| lab.vectors[lab.index]["family"] == *family)
                {
                    break;
                }
            }
        }
        lab.changed = now;
    }
}

fn refresh(
    time: Res<Time>,
    lab: Res<Lab>,
    mut labels: Query<LabLabels>,
    mut bars: Query<&mut Node, With<ProgressFill>>,
) {
    let vector = &lab.vectors[lab.index];
    let actual = evaluate(vector);
    let matched = actual
        .as_ref()
        .is_ok_and(|value| *value == vector["expected"]);
    let expected = &vector["expected"];
    let mut excerpt = serde_json::to_string_pretty(expected).unwrap();
    if excerpt.lines().count() > 20 || excerpt.len() > 1100 {
        excerpt = excerpt.lines().take(20).collect::<Vec<_>>().join("\n");
        if excerpt.len() > 1100 {
            excerpt.truncate(excerpt.floor_char_boundary(1100));
        }
        excerpt.push_str("\n... additional state retained in corpus");
    }
    for mut row in &mut labels {
        if row.title.is_some() {
            **row.text = format!(
                "{}\n{}",
                vector["family"].as_str().unwrap(),
                vector["case"].as_str().unwrap()
            );
        }
        if row.summary.is_some() {
            **row.text = format!(
                "{}  /  fixture {} of {}\n{}",
                if matched { "EXACT MATCH" } else { "DIVERGENCE" },
                lab.index + 1,
                lab.vectors.len(),
                if lab.paused {
                    "PAUSED - inspect the state"
                } else {
                    "LIVE - evaluating Rust output"
                }
            );
        }
        if row.body.is_some() {
            **row.text = format!(
                "JAVA REFERENCE / RAW OUTPUT\n{excerpt}\n\nRUST CANDIDATE\n{}",
                if matched {
                    "All compared fields and ordered values agree.".into()
                } else {
                    format!("{actual:?}")
                }
            );
        }
    }
    for mut bar in &mut bars {
        bar.width = percent(
            (((time.elapsed_secs_f64() - lab.changed) / 8.0).clamp(0.0, 1.0) * 100.0) as f32,
        );
    }
}

fn capture(time: Res<Time>, mut lab: ResMut<Lab>, mut commands: Commands) {
    if time.elapsed_secs_f64() < lab.next_capture {
        return;
    }
    let path = lab
        .capture_dir
        .join(format!("lab-{:04}.png", lab.next_capture as u32));
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
    lab.next_capture += 15.0;
    let status = json!({"fixture":lab.vectors[lab.index]["case"],"family":lab.vectors[lab.index]["family"],"time":time.elapsed_secs_f64(),"referencePanel":"original game screenshot","fullGameParity":false});
    let _ = fs::write(
        lab.capture_dir.join("latest.json"),
        serde_json::to_vec_pretty(&status).unwrap(),
    );
}
