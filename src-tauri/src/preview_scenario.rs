use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::{Engine, engine::general_purpose::STANDARD};
use harness_core::{
    Attachment, AttachmentContent, PreviewScenario, ScenarioAction, ScenarioActivity,
    ScenarioReport, ScenarioStepResult, ScenarioViewport, Workspace, preview_url,
};
use reqwest::Url;
use serde_json::{Value, json};
use tokio::time::{Instant, timeout};

use crate::preview_browser::{Browser, BrowserSession};

const STEP_WAIT: Duration = Duration::from_secs(3);
const TOTAL_WAIT: Duration = Duration::from_secs(50);
const PROBE: &str = include_str!("scenario_dom.js");

pub(super) async fn run(
    url: &Url,
    scenario: &PreviewScenario,
    workspace: &Workspace,
    emit: impl Fn(ScenarioActivity),
) -> Result<ScenarioReport, String> {
    timeout(TOTAL_WAIT, execute(url, scenario, workspace, emit))
        .await
        .map_err(|_| "The browser scenario exceeded its time limit.".to_owned())?
}

async fn execute(
    url: &Url,
    scenario: &PreviewScenario,
    workspace: &Workspace,
    emit: impl Fn(ScenarioActivity),
) -> Result<ScenarioReport, String> {
    let mut session = BrowserSession::open(url, true).await?;
    let mobile = matches!(scenario.viewport, ScenarioViewport::Mobile);
    let (width, height) = if mobile { (390, 844) } else { (1365, 900) };
    let browser = &mut session.browser;
    browser.emulate(width, height, mobile).await?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut report = ScenarioReport {
        passed: true,
        scope_blocked: false,
        path: url.as_str()[url.origin().ascii_serialization().len()..].to_owned(),
        failure_image: None,
        steps: Vec::with_capacity(scenario.steps.len() + 1),
        blocked_requests: 0,
        browser_errors: Vec::new(),
    };

    for (index, action) in std::iter::once(None)
        .chain(scenario.steps.iter().map(Some))
        .enumerate()
    {
        emit(ScenarioActivity::StepStarted { index });
        let start = Instant::now();
        let outcome = match action {
            Some(action) => timeout(
                Duration::from_secs(6),
                perform(browser, url, action, mobile),
            )
            .await
            .unwrap_or_else(|_| Err("The browser timed out during this step.".into())),
            None => timeout(Duration::from_secs(7), open_page(browser, url))
                .await
                .unwrap_or_else(|_| Err("The local page did not finish loading.".into())),
        };
        let outcome = match browser.blocked_destination.take() {
            Some(destination) => {
                report.scope_blocked = true;
                Err(format!("Blocked browser request outside the local preview origin to {destination}."))
            }
            None => outcome,
        };
        let duration_ms = start.elapsed().as_millis() as u64;
        let passed = outcome.is_ok();
        let detail = match outcome {
            Ok(detail) | Err(detail) => detail,
        };
        let (screenshot, screenshot_error) =
            if !passed || index == scenario.steps.len() || scenario.capture_each_step {
                let name = format!("preview-scenario-{stamp}-{}.png", index + 1);
                let capture = timeout(Duration::from_secs(3), browser.screenshot())
                    .await
                    .map_err(|_| "The screenshot timed out.".to_owned())
                    .and_then(|result| result)
                    .and_then(|png| {
                        workspace.write_preview_screenshot(&name, &png)?;
                        if !passed && !report.scope_blocked && scenario.repair_on_failure && png.len() <= 4 * 1024 * 1024 {
                            report.failure_image = Some(Attachment {
                                id: name.clone(),
                                name: name.clone(),
                                content: Some(AttachmentContent::Binary {
                                    media_type: "image/png",
                                    base64: STANDARD.encode(png).into(),
                                }),
                            });
                        }
                        Ok(())
                    });
                match capture {
                    Ok(()) => (Some(name), None),
                    Err(error) => (None, Some(error)),
                }
            } else {
                (None, None)
            };

        let step = ScenarioStepResult {
            passed,
            detail,
            duration_ms,
            screenshot,
            screenshot_error,
        };
        emit(ScenarioActivity::StepFinished {
            index,
            step: step.clone(),
        });
        report.steps.push(step);
        if !passed {
            report.passed = false;
            break;
        }
    }

    report.blocked_requests = browser.blocked;
    report.browser_errors = std::mem::take(&mut browser.errors);
    session.close().await;
    Ok(report)
}

async fn open_page(browser: &mut Browser, url: &Url) -> Result<String, String> {
    browser.navigate(url).await?;
    match browser.status {
        Some(status) if status >= 400 => Err(format!("Local page returned HTTP {status}.")),
        Some(status) => Ok(format!("Local page loaded · HTTP {status}")),
        None => Ok("Local page loaded.".into()),
    }
}

async fn perform(
    browser: &mut Browser,
    url: &Url,
    action: &ScenarioAction,
    mobile: bool,
) -> Result<String, String> {
    let input = match action {
        ScenarioAction::Describe => json!({"action":"describe"}),
        ScenarioAction::AssertVisible { selector } => {
            json!({"action":"assert_visible","selector":selector})
        }
        ScenarioAction::AssertText { selector, text } => {
            json!({"action":"assert_text","selector":selector,"text":text})
        }
        ScenarioAction::AssertPath { path } => {
            let target = preview_url(url.port().ok_or("Missing preview port.")?, path)?;
            let suffix = target
                .query()
                .map_or_else(String::new, |query| format!("?{query}"));
            let fragment = target
                .fragment()
                .map_or_else(String::new, |fragment| format!("#{fragment}"));
            json!({"action":"assert_path","path":format!("{}{suffix}{fragment}", target.path())})
        }
        ScenarioAction::Select { selector, value } => {
            json!({"action":"select","selector":selector,"value":value})
        }
        ScenarioAction::Click { selector } => {
            let point = wait_for(browser, json!({"action":"click","selector":selector})).await?;
            press(browser, &point, mobile).await?;
            browser.settle(Duration::from_millis(180)).await?;
            return Ok("Clicked the element.".into());
        }
        ScenarioAction::Fill { selector, value } => {
            let point = wait_for(browser, json!({"action":"fill","selector":selector})).await?;
            press(browser, &point, mobile).await?;
            let focus = probe(browser, json!({"action":"fill_focus","selector":selector})).await?;
            if focus["focused"] != true {
                return Err("The selected input did not receive focus.".into());
            }
            browser
                .call(
                    "Input.dispatchKeyEvent",
                    json!({
                        "type":"rawKeyDown","key":"a","code":"KeyA","commands":["SelectAll"]
                    }),
                )
                .await?;
            if value.is_empty() {
                browser.call("Input.dispatchKeyEvent", json!({
                    "type":"keyDown","key":"Backspace","code":"Backspace","windowsVirtualKeyCode":8
                })).await?;
                browser.call("Input.dispatchKeyEvent", json!({
                    "type":"keyUp","key":"Backspace","code":"Backspace","windowsVirtualKeyCode":8
                })).await?;
            } else {
                browser
                    .call("Input.insertText", json!({"text":value}))
                    .await?;
            }
            let check = probe(
                browser,
                json!({"action":"fill_verify","selector":selector,"value":value}),
            )
            .await?;
            if check["matches"] != true {
                return Err("The field did not retain the requested value.".into());
            }
            return Ok("The field accepted the value.".into());
        }
    };
    let result = wait_for(browser, input).await;
    result
        .map(|value| value["detail"].as_str().unwrap_or("Completed.").to_owned())
        .map_err(|error| match action {
            ScenarioAction::AssertText { text, .. } => format!("Expected text {text:?}. {error}"),
            ScenarioAction::AssertPath { path } => format!("Expected route {path:?}. {error}"),
            _ => error,
        })
}

async fn wait_for(browser: &mut Browser, input: Value) -> Result<Value, String> {
    let until = Instant::now() + STEP_WAIT;
    loop {
        let result = probe(browser, input.clone()).await?;
        if let Some(error) = result["error"].as_str() {
            return Err(error.into());
        }
        let Some(reason) = result["retry"].as_str() else {
            return Ok(result);
        };
        if Instant::now() >= until {
            return Err(reason.into());
        }
        browser.settle(Duration::from_millis(90)).await?;
    }
}

async fn probe(browser: &mut Browser, input: Value) -> Result<Value, String> {
    let origin = json!(browser.origin);
    match browser
        .evaluate(&format!("({PROBE})({input}, {origin})"))
        .await
    {
        Ok(value) if value.is_object() => {
            if let Some(destination) = value["blocked_destination"].as_str() {
                let origin = Url::parse(destination).ok()
                    .filter(|url| matches!(url.scheme(), "http" | "https"))
                    .map_or_else(|| "an unsupported destination".into(), |url| url.origin().ascii_serialization());
                browser.blocked_destination = Some(origin);
            }
            Ok(value)
        }
        Ok(_) => Ok(json!({"retry":"Waiting for the preview document to settle."})),
        Err(error)
            if error.contains("Cannot find context")
                || error.contains("Execution context was destroyed") =>
        {
            Ok(json!({"retry":"Waiting for the preview navigation to finish."}))
        }
        Err(error) => Err(error),
    }
}

async fn press(browser: &mut Browser, result: &Value, mobile: bool) -> Result<(), String> {
    let x = result["point"]["x"]
        .as_f64()
        .filter(|x| x.is_finite())
        .ok_or("Missing click position.")?;
    let y = result["point"]["y"]
        .as_f64()
        .filter(|y| y.is_finite())
        .ok_or("Missing click position.")?;
    if mobile {
        browser
            .call(
                "Input.dispatchTouchEvent",
                json!({"type":"touchStart","touchPoints":[{"x":x,"y":y}]}),
            )
            .await?;
        browser
            .call(
                "Input.dispatchTouchEvent",
                json!({"type":"touchEnd","touchPoints":[]}),
            )
            .await?;
    } else {
        for phase in ["mousePressed", "mouseReleased"] {
            browser
                .call(
                    "Input.dispatchMouseEvent",
                    json!({"type":phase,"x":x,"y":y,"button":"left","clickCount":1}),
                )
                .await?;
        }
    }
    Ok(())
}
