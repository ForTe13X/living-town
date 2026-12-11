use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum ThermalPart {
    Hand,
    Forearm,
    UpperArm,
    Other,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ThermalNode {
    pub skin_celsius: f32,
    pub skin_surface: f32,
    pub part: ThermalPart,
}

/// The inspected helper only. It does not advance the complete thermoregulator.
pub fn timed_action_modifier(nodes: &[ThermalNode]) -> f32 {
    let mut result = 1.0f32;
    for node in nodes {
        let mut q = 0.0f32;
        if node.skin_celsius < 33.0 {
            q = (node.skin_celsius - 20.0) / 13.0;
            q = 1.0 - q;
            q *= q;
        }
        let term = (0.25f32 * q) * node.skin_surface;
        match node.part {
            ThermalPart::Hand => result += 0.3f32 * term,
            ThermalPart::Forearm => result += 0.15f32 * term,
            ThermalPart::UpperArm => result += 0.1f32 * term,
            ThermalPart::Other => {}
        }
    }
    result
}

/// Lua ISBaseTimedAction.adjustMaxTime arithmetic. Values returned by Java
/// float accessors widen to Lua's double before ordered Lua operations.
pub fn adjusted_action_duration(
    mut max_time: f64,
    unhappy_level: i32,
    drunk_level: i32,
    hand_pains: &[f32],
    ignore_hands_wounds: bool,
    temperature_modifier: f32,
) -> f64 {
    if max_time > 1.0 {
        max_time *= 1.0 + unhappy_level as f64 / 4.0;
        max_time *= 1.0 + drunk_level as f64 / 4.0;
        let mut pain = 0.0f64;
        if !ignore_hands_wounds {
            for value in hand_pains {
                pain += *value as f64;
            }
        }
        max_time *= 1.0 + pain / 300.0;
        max_time *= temperature_modifier as f64;
    }
    max_time
}

pub fn drink_duration(uses: f64, instant: bool) -> f64 {
    if instant {
        1.0
    } else if uses < 4.0 {
        120.0
    } else {
        uses * 30.0
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DrinkInputs {
    pub uses: f64,
    pub percentage: f64,
    pub thirst: f32,
    pub poison: f32,
    pub sickness: f32,
    pub fluid: f32,
    pub owned: bool,
    pub tainted: bool,
    pub iron_gut: bool,
    pub weak_stomach: bool,
    pub server: bool,
    pub stats_has_sickness: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrinkResult {
    pub thirst: f32,
    pub poison: f32,
    pub fluid: f32,
    pub events: Vec<String>,
    pub exception: Option<String>,
}

/// Scalar and event boundaries of the installed Lua drink method. It does not
/// model the complete fluid mixture or asynchronous inventory mutation.
pub fn drink(input: DrinkInputs) -> Result<DrinkResult, String> {
    let percentage = if input.percentage > 0.95 {
        1.0
    } else {
        input.percentage
    };
    let count = (input.uses * percentage + 0.001).floor();
    if count > 100_000.0 {
        return Err("drink fixture exceeds admitted finite iteration budget".into());
    }
    let mut result = DrinkResult {
        thirst: input.thirst,
        poison: input.poison,
        fluid: input.fluid,
        events: vec![],
        exception: None,
    };
    let mut thirst = StatCell {
        definition: StatDefinition {
            minimum: 0.0,
            maximum: 1.0,
            default_value: 0.0,
        },
        stored: Some(input.thirst),
    };
    let mut poison = StatCell {
        definition: StatDefinition {
            minimum: 0.0,
            maximum: 100.0,
            default_value: 0.0,
        },
        stored: Some(input.poison),
    };
    let mut index = 1.0f64;
    while index <= count {
        if !input.owned {
            break;
        }
        if thirst.is_above_minimum() {
            thirst.remove(0.1f32);
            result.thirst = thirst.get();
            result.events.push("sync_thirst".into());
            if input.tainted && (poison.get() as f64) < 20.0 {
                if !input.stats_has_sickness {
                    result.exception = Some("missing_getSickness".into());
                    return Ok(result);
                }
                if (input.sickness as f64) < 0.3 {
                    let mut base_poison = 10.0f64;
                    if input.iron_gut {
                        base_poison = 5.0;
                    }
                    if input.weak_stomach {
                        base_poison = 15.0;
                    }
                    let new_poison = (poison.get() as f64 + base_poison).min(20.0);
                    poison.set(new_poison as f32);
                    result.poison = poison.get();
                    result.events.push("set_poison".into());
                    if input.server {
                        result.events.push("send_damage".into());
                    }
                }
            }
            let mut amount = result.fluid as f64 - 0.12;
            if amount < 0.0 {
                amount = 0.0;
            }
            result.fluid = amount as f32;
            result.events.push("adjust_fluid".into());
        }
        index += 1.0;
    }
    Ok(result)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BodyMultipliers {
    pub fluids: f64,
    pub energy: f64,
    pub fatigue: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct StatDefinition {
    pub minimum: f32,
    pub maximum: f32,
    pub default_value: f32,
}

impl StatDefinition {
    pub fn clamp(&self, value: f32) -> f32 {
        if value < self.minimum {
            self.minimum
        } else if value > self.maximum {
            self.maximum
        } else {
            value
        }
    }
}

/// A single entry of Stats' Map<CharacterStat,Float>, including its default
/// fallback. The full map/network serialization is not represented here.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct StatCell {
    pub definition: StatDefinition,
    pub stored: Option<f32>,
}

impl StatCell {
    pub fn get(&self) -> f32 {
        self.stored.unwrap_or(self.definition.default_value)
    }

    pub fn set(&mut self, value: f32) -> bool {
        let old = self.get();
        let new = self.definition.clamp(value);
        self.stored = Some(new);
        new != old
    }

    pub fn add(&mut self, value: f32) -> bool {
        self.set(self.get() + value)
    }

    pub fn remove(&mut self, value: f32) -> bool {
        self.add(-value)
    }

    pub fn reset(&mut self) -> bool {
        self.set(self.definition.default_value)
    }

    pub fn is_at_minimum(&self) -> bool {
        self.get() <= self.definition.minimum
    }

    pub fn is_at_maximum(&self) -> bool {
        self.get() >= self.definition.maximum
    }

    pub fn is_above_minimum(&self) -> bool {
        !self.is_at_minimum()
    }
}

pub fn body_multipliers(primary: f32, secondary: f32) -> BodyMultipliers {
    let mut result = BodyMultipliers {
        fluids: 1.0,
        energy: 1.0,
        fatigue: 1.0,
    };
    let mut square = primary.abs();
    square *= square;
    if primary < 0.0 {
        result.energy += (0.05f32 * square) as f64;
        result.fatigue += (0.25f32 * square) as f64;
    } else if primary > 0.0 {
        result.fluids += (0.25f32 * square) as f64;
        result.fatigue += (0.25f32 * square) as f64;
    }
    square = secondary.abs();
    square *= square;
    if secondary < 0.0 {
        result.energy += (0.1f32 * square) as f64;
        result.fatigue += (0.75f32 * square) as f64;
    } else if secondary > 0.0 {
        result.fluids += (3.75f32 * square) as f64;
        result.fatigue += (1.75f32 * square) as f64;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thermal_threshold_and_mixed_precision() {
        let node = ThermalNode {
            skin_celsius: 33.0,
            skin_surface: 1.0,
            part: ThermalPart::Hand,
        };
        assert_eq!(timed_action_modifier(&[node]).to_bits(), 1.0f32.to_bits());
        assert_eq!(
            timed_action_modifier(&[ThermalNode {
                skin_celsius: 20.0,
                ..node
            }])
            .to_bits(),
            1.075f32.to_bits()
        );
        let body = body_multipliers(-0.4, 0.7);
        let expected = 1.0f64 + (0.05f32 * (0.4f32 * 0.4f32)) as f64;
        assert_eq!(body.energy.to_bits(), expected.to_bits());
        assert_eq!(body_multipliers(f32::NAN, 0.0).energy, 1.0);
    }
}
