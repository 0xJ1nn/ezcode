//! The models to choose from: those of every provider that can be used.

use ez_protocol::{Effort, ModelEntry, ModelId, ModelList, Thinks};

/// A model in the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// Which model it is.
    pub model: ModelId,
    /// Its name.
    pub name: String,
    /// The name of who serves it.
    pub provider: String,
    /// The highest level it knows, when it knows any.
    pub most: Option<Effort>,
    /// Whether it is the one in use.
    pub chosen: bool,
}

/// The levels a model lets you choose from.
pub fn levels(thinks: &Thinks) -> Vec<Effort> {
    let own: &[Effort] = if !thinks.levels.is_empty() {
        &thinks.levels
    } else if thinks.budget {
        &[Effort::Low, Effort::Medium, Effort::High, Effort::Xhigh]
    } else if thinks.can_stop {
        &[Effort::Medium]
    } else {
        &[]
    };
    let off = (thinks.can_stop && !own.contains(&Effort::Off)).then_some(Effort::Off);
    off.into_iter().chain(own.iter().copied()).collect()
}

/// The name of a provider.
pub fn provider_name(list: &ModelList, id: &str) -> String {
    list.provider(id)
        .map_or_else(|| id.to_owned(), |entry| entry.name.clone())
}

/// Two letters that stand for a provider.
pub fn initials(name: &str) -> String {
    match name {
        "OpenAI" => "AI".to_owned(),
        "OpenRouter" => "OR".to_owned(),
        _ => name.chars().take(2).collect(),
    }
}

/// The name of a model.
pub fn model_name(list: &ModelList, model: &ModelId) -> String {
    let label = list.get(model).map(|entry| entry.label.trim());
    let label = label.filter(|label| !label.is_empty());
    label.unwrap_or(&model.id).to_owned()
}

/// Every model of the providers in `usable`: those of the provider in use first, and the newest first in each.
pub fn offers(list: &ModelList, usable: &[String], in_use: &ModelId) -> Vec<Offer> {
    let mut providers: Vec<(String, &String)> = usable.iter().map(|id| (provider_name(list, id), id)).collect();
    providers.sort_by_key(|(name, id)| (**id != in_use.provider, name.to_lowercase()));
    let mut all = Vec::new();
    for (provider, id) in providers {
        let mut models: Vec<&ModelEntry> = list.models_of(id).collect();
        models.sort_by(|a, b| b.released.cmp(&a.released).then_with(|| a.label.cmp(&b.label)));
        all.extend(models.into_iter().map(|entry| {
            let model = entry.model_id();
            Offer {
                name: model_name(list, &model),
                provider: provider.clone(),
                most: levels(&entry.thinks).last().copied(),
                chosen: model == *in_use,
                model,
            }
        }));
    }
    if !in_use.id.is_empty() && !all.iter().any(|offer| offer.chosen) {
        let own = Offer {
            model: in_use.clone(),
            name: model_name(list, in_use),
            provider: provider_name(list, &in_use.provider),
            most: None,
            chosen: true,
        };
        all.insert(0, own);
    }
    all
}

#[cfg(test)]
mod tests {
    use ez_protocol::{Effort, ModelEntry, ModelId, ModelList, Thinks};

    use super::{levels, offers};

    fn entry(provider: &str, id: &str, released: &str) -> Result<ModelEntry, serde_json::Error> {
        serde_json::from_value(serde_json::json!({
            "provider": provider, "id": id, "label": id.to_uppercase(), "context_window": 1000,
            "local": false, "supports_tools": true, "released": released,
        }))
    }

    #[test]
    fn only_models_that_can_be_used_are_offered_and_the_one_in_use_stands_out() -> Result<(), serde_json::Error> {
        let mut list = ModelList::default();
        list.merge(vec![
            entry("acme", "old", "2025-01-01")?,
            entry("acme", "new", "2026-01-01")?,
            entry("best", "b1", "2026-02-01")?,
            entry("other", "x", "2026-03-01")?,
        ]);
        let model = |provider: &str, id: &str| ModelId {
            provider: provider.to_owned(),
            id: id.to_owned(),
        };
        let usable = ["acme".to_owned(), "best".to_owned()];
        let all = offers(&list, &usable, &model("best", "b1"));
        let names: Vec<&str> = all.iter().map(|offer| offer.name.as_str()).collect();
        assert_eq!(names, ["B1", "NEW", "OLD"]);
        assert_eq!(all.iter().filter(|offer| offer.chosen).count(), 1);

        let unknown = offers(&list, &usable, &model("own", "mine"));
        assert_eq!((unknown[0].name.as_str(), unknown[0].chosen), ("mine", true));
        Ok(())
    }

    #[test]
    fn a_model_offers_the_levels_it_takes() {
        let thinks = |levels: &[Effort], can_stop, budget| Thinks {
            levels: levels.to_vec(),
            can_stop,
            budget,
        };
        assert!(levels(&thinks(&[], false, false)).is_empty());
        assert_eq!(
            levels(&thinks(&[Effort::Low, Effort::Max], true, false)),
            [Effort::Off, Effort::Low, Effort::Max]
        );
        assert_eq!(levels(&thinks(&[], false, true)).last(), Some(&Effort::Xhigh));
    }
}
