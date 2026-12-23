pub mod analysis;
pub mod anki;
pub mod dictionary;
pub mod file;
pub mod ignore;
pub mod knowledge;
pub mod lifecycle;
pub mod local_media;
pub mod mining;
pub mod player;
pub mod pool;
pub mod profiles;
pub mod recommended;
pub mod setup;
pub mod update;

use std::collections::HashMap;

use yomine::{
    core::settings::FrequencyDictionarySetting,
    dictionary::frequency_manager::FrequencyManager,
};

pub fn apply_frequency_weights(
    manager: &FrequencyManager,
    weights: &HashMap<String, FrequencyDictionarySetting>,
) {
    if let Some(states) = manager.dictionary_states() {
        for (name, state) in states {
            let setting = weights.get(&name).cloned().unwrap_or(FrequencyDictionarySetting {
                weight: state.weight,
                enabled: state.enabled,
                hidden: false,
            });
            let weight = setting.weight.max(0.1);
            let enabled = setting.enabled && !setting.hidden;
            if let Err(err) = manager.set_dictionary_state(&name, weight, enabled) {
                eprintln!("Failed to update dictionary state '{}': {}", name, err);
            }
        }
    }
}
