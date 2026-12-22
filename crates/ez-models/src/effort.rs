//! How hard a model thinks: what the user asks for, what a model can do, and how the two meet.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How hard the model should think before it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Effort {
    /// Not at all, for a model that can answer without thinking; as little as possible for the others.
    Off,
    /// A little.
    Low,
    /// The balance most work needs.
    #[default]
    Medium,
    /// More, for hard problems.
    High,
    /// Very hard.
    Xhigh,
    /// As hard as the model can.
    Max,
}

impl Effort {
    /// Every level, from the least to the most.
    pub const ALL: [Self; 6] = [Self::Off, Self::Low, Self::Medium, Self::High, Self::Xhigh, Self::Max];

    /// The name providers, the config and the command line use.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
        }
    }

    /// Reads a level by its name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|effort| effort.name() == name)
    }

    /// The level after this one; the first follows the last.
    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|effort| *effort == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }

    /// Tokens to think with, for a model that takes a number instead of a level. All fit every such model.
    const fn budget(self) -> u64 {
        match self {
            Self::Off | Self::Low => 4_000,
            Self::Medium => 8_000,
            Self::High => 16_000,
            Self::Xhigh | Self::Max => 24_000,
        }
    }
}

/// What a model lets the user choose about its thinking, as the catalog lists it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Thinks {
    /// The levels it knows, from the least to the most.
    pub levels: Vec<Effort>,
    /// Whether it can answer without thinking.
    pub can_stop: bool,
    /// Whether it takes a number of tokens to think with.
    pub budget: bool,
}

/// What to tell a model about thinking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thinking {
    /// Nothing: it does not think, or nobody knows how to ask.
    Unsaid,
    /// Answer without it.
    Off,
    /// Think this hard: a level, a number of tokens, or both, whichever the model takes.
    On {
        /// The level, for a model that knows levels.
        level: Option<Effort>,
        /// The number of tokens, for a model that takes one.
        budget: Option<u64>,
    },
}

impl Thinks {
    /// Reads the catalog's list of what can be chosen. `none` among the levels means it can stop.
    pub(crate) fn from_options(options: Option<&Value>) -> Self {
        let mut thinks = Self::default();
        for option in options.and_then(Value::as_array).into_iter().flatten() {
            match option.get("type").and_then(Value::as_str) {
                Some("toggle") => thinks.can_stop = true,
                Some("budget_tokens") => thinks.budget = true,
                Some("effort") => {
                    let names = option.get("values").and_then(Value::as_array).into_iter().flatten();
                    let names: Vec<&str> = names.filter_map(Value::as_str).collect();
                    thinks.can_stop |= names.contains(&"none");
                    thinks.levels = names.into_iter().filter_map(Effort::from_name).collect();
                    thinks.levels.sort_unstable();
                }
                _ => {}
            }
        }
        thinks
    }

    /// What to tell the model when the user wants `wanted`: the same level when it knows it, else the next
    /// one up, else its highest.
    pub fn ask(&self, wanted: Effort) -> Thinking {
        if self.levels.is_empty() && !self.budget {
            // Without a level to name, thinking is the model's own default and only stopping needs a word.
            return if wanted == Effort::Off && self.can_stop {
                Thinking::Off
            } else {
                Thinking::Unsaid
            };
        }
        if wanted == Effort::Off && self.can_stop {
            return Thinking::Off;
        }
        let near = self.levels.iter().find(|level| **level >= wanted);
        Thinking::On {
            level: near.or(self.levels.last()).copied(),
            budget: self.budget.then(|| wanted.budget()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Effort, Thinking, Thinks};
    use serde_json::json;

    fn level(thinks: &Thinks, wanted: Effort) -> Option<Effort> {
        match thinks.ask(wanted) {
            Thinking::On { level, .. } => level,
            Thinking::Off | Thinking::Unsaid => None,
        }
    }

    #[test]
    fn a_level_the_model_does_not_know_goes_up_to_the_next_one() {
        let options = json!([{ "type": "toggle" }, { "type": "effort", "values": ["low", "high", "max"] }]);
        let deepseek = Thinks::from_options(Some(&options));
        assert_eq!(level(&deepseek, Effort::Medium), Some(Effort::High));
        assert_eq!(level(&deepseek, Effort::Low), Some(Effort::Low));
        assert_eq!(deepseek.ask(Effort::Off), Thinking::Off);
        let always = Thinks::from_options(Some(
            &json!([{ "type": "effort", "values": ["low", "medium", "high"] }]),
        ));
        assert_eq!(level(&always, Effort::Max), Some(Effort::High));
        assert_eq!(level(&always, Effort::Off), Some(Effort::Low));
    }

    #[test]
    fn a_model_that_does_not_think_is_told_nothing() {
        for options in [None, Some(json!([]))] {
            let thinks = Thinks::from_options(options.as_ref());
            assert_eq!(thinks.ask(Effort::Medium), Thinking::Unsaid);
            assert_eq!(thinks.ask(Effort::Off), Thinking::Unsaid);
        }
    }

    #[test]
    fn a_model_with_a_budget_gets_a_number() {
        let thinks = Thinks::from_options(Some(&json!([{ "type": "budget_tokens" }])));
        let on = Thinking::On {
            level: None,
            budget: Some(8_000),
        };
        assert_eq!(thinks.ask(Effort::Medium), on);
    }

    #[test]
    fn levels_go_round() {
        assert_eq!(Effort::default(), Effort::Medium);
        assert_eq!(Effort::Max.next(), Effort::Off);
        assert!(
            Effort::ALL
                .iter()
                .all(|effort| Effort::from_name(effort.name()) == Some(*effort))
        );
    }
}
