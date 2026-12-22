use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::{Host, ToolCall, ToolSpec, public_web, routing, tool_result::ToolFailure};

pub(crate) const TOOL: &str = "verify_deployment";

pub(crate) const GUIDANCE: &str = "\nFor this public deployment, distinguish a build or release receipt from a working deployment. Find the exact published HTTPS address, then use verify_deployment on the main read-only route with a distinctive expected result from this app or release. A generic status page or HTTP success alone does not establish that the requested app works. If the check fails, correct what you can within the approved workspace and verify the resulting version again. Report what the actual check covers and identify any remaining browser, sign-in or write scenario separately.";

pub(crate) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL,
        description: "Check the actual published HTTPS address of the requested deployment. Read the primary page or API route and assert one distinctive text marker in its response.",
        schema: json!({"type":"object","properties":{
            "url":{"type":"string","description":"Exact public HTTPS URL with no query, fragment, credentials or custom port."},
            "expected_text":{"type":"string","description":"Distinctive literal from the expected app or release response.","minLength":4,"maxLength":160}
        },"required":["url","expected_text"],"additionalProperties":false}),
    }
}

pub(crate) fn requested(prompt: &str) -> bool {
    let lower = prompt.trim_start().to_lowercase();
    let command = lower.strip_prefix("please ").unwrap_or(&lower);
    [
        "deploy ", "redeploy ", "разверни ", "разверните ", "задеплой ", "задеплойте ",
        "опубликуй приложение", "опубликуй сайт",
    ].iter().any(|prefix| command.starts_with(prefix))
        && (requested_target(prompt).is_some()
            || ![" локально", " locally", "to localhost", "on localhost", "на localhost",
                "to 127.0.0.1", "на 127.0.0.1", "local development"]
                .iter().any(|local| command.contains(local)))
}

fn requested_target(prompt: &str) -> Option<Url> {
    let words: Vec<_> = prompt.split_whitespace().collect();
    words.windows(2).find_map(|pair| {
        let [preposition, target] = pair else { return None };
        if !matches!(preposition.to_lowercase().as_str(), "to" | "at" | "на" | "по") {
            return None;
        }
        public_web::url(target.trim_matches(['`', '<', '>', '.', ',', ';', ')'])).ok()
    })
}

#[derive(Default)]
pub(crate) struct Deployment {
    task: String,
    verified_url: Option<Url>,
    retried: bool,
}

impl Deployment {
    pub(crate) fn select_task(&mut self, task: &str) {
        if self.task != task {
            *self = Self { task: task.into(), ..Self::default() };
        }
    }

    pub(crate) fn verified(&self) -> bool {
        self.verified_url.is_some()
    }

    pub(crate) fn invalidate(&mut self) {
        self.verified_url = None;
    }

    pub(crate) fn retry(&mut self) -> bool {
        !std::mem::replace(&mut self.retried, true)
    }

    pub(crate) fn confirmation(&self, russian: bool) -> Option<String> {
        let url = self.verified_url.as_ref()?;
        Some(if russian {
            format!("Проверил опубликованный маршрут [по HTTPS]({url}). В ответе найден ожидаемый признак приложения.")
        } else {
            format!("Checked the [published HTTPS route]({url}) and found the expected application marker.")
        })
    }

    pub(crate) async fn check(
        &mut self,
        task: &str,
        routes: &mut routing::RouteRuntime,
        call: &ToolCall,
        host: &impl Host,
        cancel: &CancellationToken,
    ) -> Result<String, ToolFailure> {
        self.verified_url = None;
        let probe: Probe = serde_json::from_str(&call.arguments)
            .map_err(|_| "Supply the published HTTPS URL and an expected text marker.")?;
        let url = public_web::url(&probe.url)?;
        let marker = probe.expected_text.trim();
        if url.query().is_some() || probe.url.contains('#') {
            return Err("Supply the deployment URL without a query string or fragment.".into());
        }
        if requested_target(task).is_some_and(|target| target != url) {
            return Err("Verify the exact deployment address requested by the user.".into());
        }
        if !(4..=160).contains(&marker.chars().count()) || marker.chars().any(char::is_control) {
            return Err("Supply a distinctive expected response marker of 4 to 160 characters.".into());
        }
        let (route, target, _, _) = routes.web_url(&ToolCall {
            id: call.id.clone(),
            name: routing::WEB_READ.into(),
            arguments: json!({"url":url.as_str()}).to_string(),
        }, host)?;
        let outcome = if routes.verification_read(&route) {
            public_web::read_exact(target, cancel).await
        } else {
            public_web::read(target, cancel).await
        };
        routes.after_deployment_probe(&route, &outcome, host);
        let page: Value = serde_json::from_str(&outcome?)
            .map_err(|_| "The deployment check did not return a readable response.")?;
        if page["url"].as_str() != Some(url.as_str()) {
            return Err("The address redirected elsewhere. Verify the actual published route explicitly.".into());
        }
        if !page["content"].as_str().is_some_and(|content| content.contains(marker)) {
            return Err("The published route answered, but the expected application marker was absent.".into());
        }
        self.verified_url = Some(url.clone());
        Ok(json!({"url":url.as_str(),"expectation":marker,"read_only_check":"passed"}).to_string())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Probe {
    url: String,
    expected_text: String,
}
