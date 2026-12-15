use std::{collections::BTreeMap, fs::File, io::Read, path::Path};

use harness_core::{OpenAiGeneration, OpenAiProvider, OpenAiSampling, QwenChatTemplate};
use serde::{Deserialize, Serialize};

const CONFIG_FILE: &str = "model-profiles.yaml";
const MAX_CONFIG: u64 = 64 * 1024;

#[derive(Default)]
pub(crate) struct ModelProfiles {
    entries: Vec<ModelProfile>,
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProviderConfig {
    base_url: String,
    api: Protocol,
    #[serde(alias = "apiKey")]
    api_key_env: Option<String>,
    models: Vec<ModelConfig>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Protocol {
    OpenaiCompletions,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ModelConfig {
    id: String,
    name: String,
    #[serde(default)]
    reasoning: bool,
    thinking: Option<Thinking>,
    input: Vec<Modality>,
    context_window: u32,
    max_tokens: u32,
    #[serde(default)]
    compat: Compat,
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Modality {
    Text,
    Image,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Thinking {
    mode: ThinkingMode,
    efforts: Vec<String>,
    default_level: String,
    #[serde(default)]
    requires_effort: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum ThinkingMode {
    Effort,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Compat {
    thinking_format: Option<ThinkingFormat>,
    #[serde(default)]
    qwen_template_reasoning_effort: bool,
    #[serde(default)]
    extra_body: OpenAiSampling,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum ThinkingFormat {
    QwenChatTemplate,
}

pub(crate) struct ModelProfile {
    key: String,
    pub(crate) base_url: String,
    pub(crate) api_key_env: Option<String>,
    model: ModelConfig,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProfileView<'a> {
    id: &'a str,
    base_url: &'a str,
    model: &'a str,
    name: &'a str,
    api_key_env: Option<&'a str>,
    context_window: u32,
    input: &'a [Modality],
    efforts: Vec<&'a str>,
    default_effort: Option<&'a str>,
}

impl ModelProfiles {
    pub(crate) fn load(directory: &Path) -> Self {
        let path = directory.join(CONFIG_FILE);
        let opened = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Err(error) => {
                return Self {
                    error: Some(format!("Could not open {CONFIG_FILE}: {error}")),
                    ..Self::default()
                };
            }
        };
        let mut text = String::new();
        let value = opened
            .take(MAX_CONFIG + 1)
            .read_to_string(&mut text)
            .map_err(|error| error.to_string())
            .and_then(|_| Self::parse(&text));
        value.unwrap_or_else(|error| Self {
            error: Some(format!("{CONFIG_FILE}: {error}")),
            ..Self::default()
        })
    }

    fn parse(text: &str) -> Result<Self, String> {
        if text.len() as u64 > MAX_CONFIG {
            return Err("File exceeds 64 KiB.".into());
        }
        let providers: BTreeMap<String, ProviderConfig> =
            yaml_serde::from_str(text).map_err(|_| "Invalid provider configuration.")?;
        let mut entries = Vec::new();
        for (provider_id, provider) in providers {
            let Protocol::OpenaiCompletions = provider.api;
            OpenAiProvider::credential_scope(&provider.base_url)?;
            if provider_id.is_empty()
                || provider_id.len() > 80
                || !provider_id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
                || provider
                    .api_key_env
                    .as_deref()
                    .is_some_and(|env| !env_name(env))
            {
                return Err("Invalid provider ID or API-key environment variable.".into());
            }
            for model in provider.models {
                model.validate()?;
                let key = format!("{provider_id}/{}", model.id);
                if entries.iter().any(|entry: &ModelProfile| entry.key == key) {
                    return Err("Duplicate model profile.".into());
                }
                entries.push(ModelProfile {
                    key,
                    base_url: provider.base_url.clone(),
                    api_key_env: provider.api_key_env.clone(),
                    model,
                });
            }
        }
        Ok(Self {
            entries,
            error: None,
        })
    }

    pub(crate) fn select(
        &self,
        id: &str,
        base_url: &str,
        model: &str,
    ) -> Result<&ModelProfile, String> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        let profile = self.entries.iter().find(|entry| entry.key == id).ok_or(
            "This model profile is no longer available. Open Model settings to choose a model.",
        )?;
        if profile.model.id != model || profile.base_url != base_url {
            return Err("The connection does not match the saved model profile.".into());
        }
        Ok(profile)
    }

    pub(crate) fn views(&self) -> Result<Vec<ProfileView<'_>>, String> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        Ok(self.entries.iter().map(ModelProfile::view).collect())
    }
}

fn env_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name.as_bytes()[0].is_ascii_uppercase()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

impl ModelConfig {
    fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.id.len() > 240
            || self.name.trim().is_empty()
            || !self.input.contains(&Modality::Text)
            || self.max_tokens == 0
            || self.max_tokens >= self.context_window
        {
            return Err("A model needs an ID, a name, text input and valid token limits.".into());
        }
        match (&self.thinking, &self.compat.thinking_format) {
            (Some(thinking), Some(ThinkingFormat::QwenChatTemplate)) if self.reasoning => {
                let ThinkingMode::Effort = thinking.mode;
                if !thinking.efforts.contains(&thinking.default_level)
                    || thinking
                        .efforts
                        .iter()
                        .any(|level| !matches!(level.as_str(), "low" | "medium" | "high"))
                {
                    return Err(
                        "The default reasoning level must be one of the model's supported levels."
                            .into(),
                    );
                }
            }
            (None, None) if !self.reasoning => {}
            _ => return Err("Use Qwen chat-template thinking with a reasoning profile.".into()),
        }
        Ok(())
    }
}

impl ModelProfile {
    pub(crate) fn context_window(&self) -> u32 {
        self.model.context_window
    }

    pub(crate) fn generation(
        &self,
        requested_level: Option<&str>,
    ) -> Result<OpenAiGeneration, String> {
        let chat_template_kwargs = self
            .model
            .thinking
            .as_ref()
            .map(|thinking| {
                let selected = requested_level.unwrap_or(&thinking.default_level);
                let off = selected == "off" && !thinking.requires_effort;
                if !off && !thinking.efforts.iter().any(|effort| effort == selected) {
                    return Err(
                        "This model profile does not support the selected reasoning level.",
                    );
                }
                Ok(QwenChatTemplate {
                    enable_thinking: !off,
                    reasoning_effort: (!off && self.model.compat.qwen_template_reasoning_effort)
                        .then(|| selected.to_owned()),
                })
            })
            .transpose()?;
        Ok(OpenAiGeneration {
            max_tokens: Some(self.model.max_tokens),
            sampling: self.model.compat.extra_body.clone(),
            chat_template_kwargs,
        })
    }

    fn view(&self) -> ProfileView<'_> {
        let mut efforts = Vec::new();
        if let Some(thinking) = &self.model.thinking {
            if !thinking.requires_effort {
                efforts.push("off");
            }
            efforts.extend(thinking.efforts.iter().map(String::as_str));
        }
        ProfileView {
            id: &self.key,
            base_url: &self.base_url,
            model: &self.model.id,
            name: &self.model.name,
            api_key_env: self.api_key_env.as_deref(),
            context_window: self.model.context_window,
            input: &self.model.input,
            efforts,
            default_effort: self
                .model
                .thinking
                .as_ref()
                .map(|thinking| thinking.default_level.as_str()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const YAML: &str = "
local-example:
  baseUrl: https://gateway.example.test/api
  api: openai-completions
  apiKeyEnv: EXAMPLE_AI_KEY
  models:
    - id: fixture_model
      name: Fixture model
      reasoning: true
      thinking:
        mode: effort
        efforts: [low, medium]
        defaultLevel: medium
        requiresEffort: false
      input: [text, image]
      contextWindow: 230144
      maxTokens: 32000
      compat:
        thinkingFormat: qwen-chat-template
        qwenTemplateReasoningEffort: true
        extraBody:
          temperature: 1.0
          top_p: 0.95
          top_k: 20
          presence_penalty: 1.5
          repetition_penalty: 1.0
";

    #[test]
    fn routing_rejects_a_changed_endpoint_before_resolving_credentials() {
        let profiles = ModelProfiles::parse(YAML).unwrap();
        let connection: crate::providers::Connection = serde_json::from_value(json!({
            "baseUrl": "https://main.example.test", "model": "primary",
            "agentRoutes": {"explorer": {
                "profileId": "local-example/fixture_model",
                "baseUrl": "https://old.example.test/api", "model": "fixture_model"
            }}
        })).unwrap();
        let error = connection.connect_agents(&profiles).err().unwrap();
        assert!(error.contains("Explorer"));
        let mut value = serde_json::to_value(connection).unwrap();
        value["agentRoutes"]["invented"] = value["agentRoutes"]["explorer"].clone();
        assert!(serde_json::from_value::<crate::providers::Connection>(value).is_err());
    }

    #[test]
    fn accepts_the_omp_key_field_as_an_environment_reference() {
        let config = YAML.replace("apiKeyEnv:", "apiKey:");
        let profiles = ModelProfiles::parse(&config).unwrap();
        assert_eq!(profiles.entries[0].api_key_env.as_deref(), Some("EXAMPLE_AI_KEY"));
        assert!(ModelProfiles::parse(&config.replace("EXAMPLE_AI_KEY", "!echo key")).is_err());
    }

    #[test]
    fn model_profile_binds_generation_and_environment_to_its_saved_address() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join(CONFIG_FILE), YAML).unwrap();
        let profiles = ModelProfiles::load(directory.path());
        let id = "local-example/fixture_model";
        let base = "https://gateway.example.test/api";
        let profile = profiles.select(id, base, "fixture_model").unwrap();
        assert!(
            profiles
                .select(id, "https://other.example.test/api", "fixture_model")
                .is_err()
        );
        assert!(profiles.select(id, base, "another_model").is_err());
        let exposed = serde_json::to_value(profiles.views().unwrap()).unwrap();
        assert_eq!(exposed[0]["id"], id);
        assert_eq!(exposed[0]["contextWindow"], 230_144);
        assert_eq!(exposed[0]["input"], json!(["text", "image"]));
        assert_eq!(exposed[0]["efforts"], json!(["off", "low", "medium"]));
        assert_eq!(profile.api_key_env.as_deref(), Some("EXAMPLE_AI_KEY"));
        for (requested, expected) in [(None, "medium"), (Some("low"), "low")] {
            let generation = serde_json::to_value(profile.generation(requested).unwrap()).unwrap();
            assert_eq!(
                generation["chat_template_kwargs"]["reasoning_effort"],
                expected
            );
        }
        let off = serde_json::to_value(profile.generation(Some("off")).unwrap()).unwrap();
        assert_eq!(
            off["chat_template_kwargs"],
            json!({"enable_thinking":false})
        );
        assert!(profile.generation(Some("high")).is_err());
    }
}
