use super::*;
use serde_json::json;
use std::sync::Mutex;
const PDF: &str = "https://opac.nekrasovka.ru/books/Vech_Moskva/1945/VM_1945_191.pdf";
#[derive(Default)]
struct Trace(Mutex<Vec<Event>>);
impl Host for Trace {
    fn emit(&self, event: Event) {
        match &event {
            Event::ToolFinished {
                name,
                status,
                result,
                ..
            } => println!(
                "{name} {status:?} {}",
                serde_json::from_str::<serde_json::Value>(result).ok().map(|v|json!({"url":v["url"],"query":v["query"],"content":v["content"].as_str().unwrap_or("").chars().take(140).collect::<String>(),"candidates":v["results"].as_array().map(|hits|hits.iter().map(|h|&h["url"]).collect::<Vec<_>>())}).to_string()).unwrap_or_else(||result.chars().take(220).collect())
            ),
            Event::WebSearchAttempt{attempt}=>println!("attempt {} {:?} {}",attempt.provider,attempt.status,attempt.detail),
            Event::WebCitations { issue, .. } => println!("citations {issue:?}"),
            _ => (),
        }
        self.0.lock().unwrap().push(event);
    }
    async fn approve(&self, _: Permission) -> bool {
        false
    }
}
#[test]
fn validate_pdf_request() {
    for bad in [
        json!({"page":0}),
        json!({"region":[0,0,1.1,1]}),
        json!({"find":""}),
    ] {
        assert!(
            serde_json::from_value::<web_pdf::Options>(bad)
                .unwrap()
                .validate()
                .is_err()
        );
    }
}
#[tokio::test]
async fn catalog_exposes_primary_links() {
    let page = "https://example.org/catalog";
    public_web::with_fixture_pages([(page.to_string(),r#"<main><a href="/abc.PDF">Original</a><a href="javascript:void()">Bad</a><a href="https://example.org/path?key=private">Secret</a></main><script>window.data={"file":"http://example.org/file.pdf"}</script>"#.into())].into(),async{
 let raw=public_web::read(public_web::url(page).unwrap(),&CancellationToken::new()).await.unwrap();
 let data:serde_json::Value=serde_json::from_str(&raw).unwrap();
 assert_eq!(data["links"],json!([{"url":"https://example.org/abc.PDF","title":"Original"},{"url":"https://example.org/file.pdf","title":"PDF link in page metadata"}]));
 }).await;
}
#[tokio::test]
#[ignore = "live scanned newspaper PDF"]
async fn live_scan() {
    let opt = web_pdf::Options {
        page: None,
        find: Some("погода".into()),
        ..Default::default()
    };
    let mut reader = public_web::TurnPdf::default();
    let raw = reader
        .read(
            public_web::url(PDF).unwrap(),
            &CancellationToken::new(),
            Some(&public_web::View::Pdf(opt)),
        )
        .await
        .unwrap();
    println!("{raw}");
    let reread = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        reader.read(
            public_web::url(PDF).unwrap(),
            &CancellationToken::new(),
            Some(&public_web::View::Pdf(web_pdf::Options {
                page: Some(1),
                ..Default::default()
            })),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&reread).unwrap()["pdf_page"],
        1
    );
    let mut evidence = web_evidence::WebEvidence::default();
    let page = evidence.annotate_read(raw);
    assert!(
        page.contains("16 градусов") && page.contains("27 градусов") && page.contains("Москве 24")
    );
    assert!(
        evidence.render("Сводка [[W1:1]]").unwrap().citations[0]
            .url
            .ends_with("#page=2")
    );
}

#[tokio::test]
#[ignore = "live public research with local Ollama or Luna"]
async fn live_primary_research() {
    let model = if let Ok(key) = std::env::var("ANNACODE_EVAL_OPENROUTER_KEY") {
        OpenAiProvider::new("https://openrouter.ai/api/v1", "openai/gpt-6-luna")
            .unwrap()
            .with_api_key(&key)
            .unwrap()
    } else {
        OpenAiProvider::new("http://127.0.0.1:11478/v1", "qwen3:4b-instruct").unwrap()
    };
    let prompt = std::env::var("ANNA_RESEARCH_QUERY").unwrap_or_else(|_| {
        "Поищи мне информаци о том какой была погода в 1945 в Москве 15 августа".into()
    });
    let trace = Trace::default();
    let dir = tempfile::tempdir().unwrap();
    let replay = std::env::var_os("ANNA_REPLAY_ARCHIVE").is_some();
    let catalog = "https://example.org/library";
    let search = if replay {
        web_search::fixture::server(200,json!({"grounding":{"generic":[{"url":catalog,"title":"Архив газет, август 1945 года"}]}})).await.0
    } else {
        WebSearch::automatic()
    };
    let run = tokio::time::timeout(
        std::time::Duration::from_secs(360),
        run_session(
            &model,
            None,
            &[],
            TurnInput {
                id: "public-research".into(),
                prompt,
                plan: false,
            },
            &trace,
            CancellationToken::new(),
            Extensions {
                artifact_workspace: Some(Workspace::open(dir.path()).unwrap()),
                source_routing: true,
                web_search: Some(search),
                context_window: Some(32768),
                ..Extensions::default()
            },
        ),
    );
    let turn = if replay {
        let html = format!(r#"<main>Вечерняя Москва <a href="/14.pdf">14 августа 1945</a> <a href="{PDF}">15 августа 1945</a> <a href="/16.pdf">16 августа 1945</a></main>"#);
        public_web::with_fixture_pages([(catalog.into(), html),(PDF.into(),"fixture:scan".into())].into(), run).await
    } else {run.await}.unwrap().unwrap();
    let Some(Message::Assistant(reply)) = turn.messages.last() else {
        panic!("missing reply")
    };
    println!("{}", reply.text);
    let events = trace.0.lock().unwrap();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e,Event::ToolFinished{name,..} if name=="create_document"))
    );
    assert!(events.iter().any(|e|matches!(e,Event::ToolFinished{name,status:ToolStatus::Succeeded,..} if name==routing::WEB_READ)));
    let citations = events
        .iter()
        .rev()
        .find_map(|e| match e {
            Event::WebCitations { citations, .. } => Some(citations),
            _ => None,
        })
        .expect("missing evidence review");
    assert!(!citations.is_empty());
    let original = std::env::var_os("ANNA_RESEARCH_QUERY").is_none();
    if original || replay || std::env::var_os("ANNA_REQUIRE_SCAN").is_some() {
        let mut scans = Vec::new();
        for event in events.iter() {
            if let Event::ToolFinished {
                name,
                status: ToolStatus::Succeeded,
                result,
                ..
            } = event
            {
                if name != routing::WEB_READ {
                    continue;
                }
                let v: serde_json::Value = serde_json::from_str(result).unwrap();
                if v["content_type"] == "application/pdf" && v["ocr"] == true {
                    scans.push(format!(
                        "{}#page={}",
                        v["url"].as_str().unwrap(),
                        v["pdf_page"]
                    ));
                }
            }
        }
        assert!(
            citations.iter().any(|c| scans.contains(&c.url)),
            "missing cited scan {scans:?}"
        );
        if original {
            assert!(
                !regex::Regex::new(r"24\s*[-–—]\s*25")
                    .unwrap()
                    .is_match(&reply.text),
                "next-day outlook leaked into observations"
            );
            assert!(
                reply.text.contains("15.08.1945"),
                "missing publication label"
            );
            for (number, context) in [
                ("16", r"(?i)ноч"),
                ("24", r"\b10\b"),
                ("27", r"(?i)\b12\b|полден|полдень|полуд"),
            ] {
                let when = regex::Regex::new(context).unwrap();
                let pattern = regex::Regex::new(&format!(r"\b{number}\b")).unwrap();
                assert!(
                    citations.iter().any(|c| scans.contains(&c.url)
                        && when.is_match(&c.claim)
                        && pattern.is_match(&c.claim)
                        && pattern.is_match(&c.excerpt)),
                    "missing linked measurement {number}"
                );
            }
            let date = regex::Regex::new(r"(?i)15(?:\s+августа,?\s+|[./-]08[./-])1945|1945-08-15")
                .unwrap();
            assert!(
                citations.iter().any(|c| date.is_match(&c.excerpt)),
                "missing primary date"
            );
        }
    }
    if !original {
        let expected =
            std::env::var("ANNA_EXPECT").expect("supply expected facts for every custom case");
        let primary = std::env::var("ANNA_PRIMARY_HOST").ok();
        let answer = citations
            .iter()
            .filter(|c| {
                primary
                    .as_ref()
                    .is_none_or(|host| &c.host == host || c.host.ends_with(&format!(".{host}")))
            })
            .map(|c| c.claim.to_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        match primary.as_deref() {
            Some("nasa.gov") => {
                let mut by_claim = std::collections::HashMap::<&str, Vec<&str>>::new();
                for c in citations
                    .iter()
                    .filter(|c| c.host == "nasa.gov" || c.host.ends_with(".nasa.gov"))
                {
                    by_claim.entry(&c.claim).or_default().push(&c.excerpt);
                }
                assert!(
                    by_claim.iter().any(|(claim, evidence)| {
                        participant_evidence(claim, &evidence.join("\n"))
                    }),
                    "inspect the names, surface actions and total in a single cited claim"
                );
            }
            Some("nobelprize.org") => assert!(
                answer.contains("фотоэлектр") || answer.contains("фотоэффект"),
                "missing phenomenon"
            ),
            _ => (),
        }
        for word in expected.split('|') {
            assert!(
                !word.is_empty()
                    && citations.iter().any(|c| (c
                        .claim
                        .to_lowercase()
                        .contains(&word.to_lowercase())
                        || (word == "Армстронг" && c.claim.to_lowercase().contains("armstrong"))
                        || (word == "Олдрин"
                            && ["альдрин", "aldrin"]
                                .iter()
                                .any(|n| c.claim.to_lowercase().contains(n))))
                        && primary.as_ref().is_none_or(
                            |host| &c.host == host || c.host.ends_with(&format!(".{host}"))
                        )),
                "missing cited fact {word}"
            );
        }
    }
}

#[tokio::test]
async fn late_catalog_links() {
    let url = "https://example.org/month";
    let html = format!(
        "<main>{}{}</main>",
        (0..300)
            .map(|i| format!(r#"<a href="/nav{i}">nav</a>"#))
            .collect::<String>(),
        (1..=31)
            .map(|i| format!(r#"<a href="/{i}.pdf">{i}</a>"#))
            .collect::<String>()
    );
    public_web::with_fixture_pages([(url.into(), html)].into(), async {
        let raw = public_web::read_view(
            public_web::url(url).unwrap(),
            &CancellationToken::new(),
            &public_web::View::Links(2),
        )
        .await
        .unwrap();
        let data: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(data["links"][10]["title"], "31");
        assert_eq!(data["next_link_page"], 3);
    })
    .await;
}

#[cfg(target_os = "macos")]
#[test]
fn crop_keeps_original_match_when_zoom_misses() {
    let source = include_str!("web_pdf.js")
        .split("function run(args)")
        .next()
        .unwrap();
    let test = r#"
    function run() {
        const original = [{text:"Heading"}]
        const selected = chooseDetail(original,[{text:"missing"}],"heading",original[0],[0,0,1,1])
        if (selected.lines !== original || selected.region !== null) throw Error("lost match")
        return "ok"
    }"#;
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", &format!("{source}{test}")])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[tokio::test]
async fn locate_beyond_initial_preview_without_exposing_hidden_content() {
    let url = "https://example.org/index";
    let html = format!(
        "<main><script>hiddenUnique</script><p>{}</p><p>Альфа 345</p></main>",
        "x".repeat(40000)
    );
    public_web::with_fixture_pages([(url.into(), html)].into(), async {
        let read = |s: &str| public_web::View::Find(s.into());
        let cancel = CancellationToken::new();
        let raw = public_web::read_view(public_web::url(url).unwrap(), &cancel, &read("альфа"))
            .await
            .unwrap();
        let doc: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert!(doc["content"].as_str().unwrap().contains("Альфа 345"));
        assert_eq!(doc["truncated"], true);
        assert!(
            public_web::read_view(
                public_web::url(url).unwrap(),
                &cancel,
                &read("hiddenUnique")
            )
            .await
            .is_err()
        );
    })
    .await;
}

#[test]
fn scan_citation_binds_publication_date_before_review() {
    let mut evidence = web_evidence::WebEvidence::default();
    let catalog = "https://library.example/issue";
    let scan = "https://library.example/download.pdf";
    evidence.annotate_read(json!({"url":catalog,"content":"Gazette April 21, 1963"}).to_string());
    evidence.annotate_read(
        json!({"url":scan,"pdf_page":3,"content":"String quartet at noon. Tomorrow there will be ballet. A violinist played this morning."}).to_string(),
    );
    evidence.connect_scan(
        &public_web::url(catalog).unwrap(),
        &public_web::url(scan).unwrap(),
        chrono::NaiveDate::from_ymd_opt(1963, 4, 21).unwrap(),
    );
    let draft=evidence.submit(r#"{"claims":[{"text":"String quartet at noon.","passages":[{"source":2,"first":1}]}]}"#).unwrap();
    let packet = evidence
        .repair_packet("What played that day?", 4000)
        .unwrap();
    assert!(packet.contains("String quartet") && packet.contains("violinist"));
    let data: serde_json::Value = serde_json::from_str(&packet).unwrap();
    let entries = data["evidence"].as_array().unwrap();
    assert!(entries.iter().any(
        |e| e["mentions_tomorrow"] == true && e["content"].as_str().unwrap().contains("ballet")
    ));
    assert!(!entries.last().unwrap()["mentions_tomorrow"].is_boolean());
    assert!(
        evidence
            .repair_packet("What was announced for tomorrow?", 4000)
            .unwrap()
            .contains("ballet")
    );
    assert_eq!(draft.citations.len(), 2);
    assert!(draft.citations[0].url.ends_with("#page=3"));
    assert!(draft.citations[1].excerpt.contains("April 21, 1963"));
    let mut checked = draft;
    web_review::WebReview::default().finish(&mut checked, &evidence, &[], true);
    assert!(checked.text.starts_with("**Выпуск от 21.04.1963**"));
    checked.citations.pop();
    assert!(evidence.cited_publication(&checked).is_none());
}

#[test]
fn attribution_handles_invalid_answers_and_short_blocks() {
    let mut evidence = web_evidence::WebEvidence::default();
    for invalid in [
        r#"{"claims":["text"]}"#,
        r#""bad""#,
        r#"{"claims":[{"passages":[1]}]}"#,
    ] {
        assert!(
            evidence
                .submit_attribution(invalid, "Visitors", 4000)
                .is_err()
        );
    }
    evidence.annotate_read(
        json!({"url":"https://museum.example/info","content":"Visitors\nQuinn and Lee visited."})
            .to_string(),
    );
    let result = evidence
        .submit_attribution(
            r#"{"text":"Quinn and Lee visited.","blocks":[1]}"#,
            "Visitors",
            4000,
        )
        .unwrap();
    assert!(
        result.citations[0]
            .excerpt
            .contains("Quinn and Lee visited")
    );
    let split = evidence
        .submit_attribution(
            r#"{"text":"Quinn visited. Lee also visited.","blocks":[1]}"#,
            "Visitors",
            4000,
        )
        .unwrap();
    assert_eq!(split.claims.len(), 2);
    assert_eq!(split.citation_claim_ids, vec![1, 2]);
}

#[test]
fn attribution_keeps_action_with_its_antecedents_and_caps_ranges() {
    let mut evidence = web_evidence::WebEvidence::default();
    let mut lines = (1..=12)
        .map(|i| format!("Event line {i}"))
        .collect::<Vec<_>>();
    lines[1] = "Two volunteers, Iris and Robin, arrived.".into();
    lines[10] = "They both spoke.".into();
    evidence.annotate_read(
        json!({"url":"https://museum.example/event","content":lines.join("\n")}).to_string(),
    );
    let raw = r#"{"claims":[{"text":"Both volunteers spoke.","passages":[{"source":1,"first":1,"last":12}]}]}"#;
    let answer = r#"{"text":"Both volunteers spoke.","blocks":[1]}"#;
    let cited = evidence
        .submit_attribution(answer, "Who spoke?", 4000)
        .unwrap();
    assert!(
        evidence
            .submit_attribution(answer, "Who spoke?", 10)
            .is_err()
    );
    assert!(
        evidence
            .submit_attribution(&answer.replace("[1]", "[0]"), "Who spoke?", 4000)
            .is_err()
    );
    assert!(
        cited.citations[0].excerpt.contains("Iris")
            && cited.citations[0].excerpt.contains("both spoke")
    );
    assert!(evidence.submit(raw).is_err());
    assert!(
        evidence
            .submit_attribution(&answer.replace("[1]", "[2]"), "Who spoke?", 4000)
            .is_err()
    );
}

#[test]
fn ambiguous_interval_keeps_context_without_automatic_rejection() {
    let mut evidence = web_evidence::WebEvidence::default();
    let catalog = "https://library.example/issue";
    let scan = "https://library.example/file.pdf";
    evidence.annotate_read(json!({"url":catalog,"content":"Gazette April 21, 1963"}).to_string());
    evidence.annotate_read(json!({"url":scan,"pdf_page":3,"content":"Завтра ожидается потепление. За прошедшие сутки выпало 10–12 мм осадков."}).to_string());
    evidence.connect_scan(
        &public_web::url(catalog).unwrap(),
        &public_web::url(scan).unwrap(),
        chrono::NaiveDate::from_ymd_opt(1963, 4, 21).unwrap(),
    );
    let answer = r#"{"claims":[{"text":"Выпало 10–12 мм осадков.","id":2}]}"#;
    let anchored = evidence
        .submit_scan(answer, "Сколько выпало?", 4000, "Лион")
        .unwrap();
    assert_eq!(anchored.citations.len(), 2);
    assert!(anchored.citations[1].excerpt.contains("1963"));
    assert!(
        evidence
            .submit_scan(answer, "Сколько выпало?", 10, "Лион")
            .is_err()
    );
    assert!(evidence.forecast_only("W2:1"));
    assert!(!evidence.forecast_only("W2:2"));
    let draft=evidence.submit(r#"{"claims":[{"text":"Выпало 10–12 мм осадков.","passages":[{"source":2,"first":2}]}]}"#).unwrap();
    assert!(draft.citations[0].excerpt.contains("Завтра"));
    assert!(!evidence.forecast_only(&draft.citations[0].marker));
}

#[test]
fn link_label_alone_cannot_enable_automatic_scan_date() {
    let mut evidence = web_evidence::WebEvidence::default();
    let catalog = "https://library.example/issue";
    let scan = "https://library.example/file.pdf";
    let text = format!("{}April 21, 1963", "Older record.\n".repeat(170));
    evidence.annotate_read(
        json!({"url":catalog,"content":text,"links":[{"title":"April 21, 1963","url":scan}]})
            .to_string(),
    );
    evidence
        .annotate_read(json!({"url":scan,"pdf_page":3,"content":"One observation."}).to_string());
    evidence.connect_scan(
        &public_web::url(catalog).unwrap(),
        &public_web::url(scan).unwrap(),
        chrono::NaiveDate::from_ymd_opt(1963, 4, 21).unwrap(),
    );
    assert!(!evidence.has_dated_scan());
    assert!(
        evidence
            .submit_scan(
                r#"{"claims":[{"text":"One observation.","id":1}]}"#,
                "When?",
                4000,
                "Lyon"
            )
            .is_err()
    );
}

// Only an acceptance check on recorded evidence. The live provider never sees
// the expected names, actions or domain. Human review still checks semantics.
fn participant_evidence(claim: &str, excerpts: &str) -> bool {
    let claim = claim.to_lowercase();
    let text = excerpts.to_lowercase().replace("jr.", "jr");
    let matches = |s: &str, pattern: &str| regex::Regex::new(pattern).unwrap().is_match(s);
    matches(&claim, r"\b(двое|два|двух|двум|2)\b")
        && matches(&claim, "армстронг|armstrong")
        && matches(&claim, "альдрин|олдрин|aldrin")
        && !claim.contains("бьюз")
        && matches(
            &text,
            r"armstrong[^.!?\n]{0,180}(?:walk|step|set foot|emerged)",
        )
        && matches(
            &text,
            r"aldrin[^.!?\n]{0,160}(?:walk|step|followed|joined|on the surface|climbed down|ranged|spent)",
        )
        && matches(
            &text,
            r"(?:collins[^.!?\n]{0,160}(?:orbit|remained|stayed)|(?:orbit|remained|stayed)[^.!?\n]{0,120}collins|(?:approach|rendezvous|rejoin)[^.!?\n]{0,120}command module (?:manned|piloted) by [^.!?\n]{0,35}collins|(?:both|the two|two (?:men|astronauts))[^.!?\n]{0,160}(?:on the surface|walk|lunar module|ranged|stepped)|armstrong and aldrin[^.!?\n]{0,100}(?:surface|on the moon))",
        )
}

#[test]
fn quarantine_and_roster_do_not_establish_participation() {
    let claim = "Два человека — Neil Armstrong и Buzz Aldrin.";
    assert!(!participant_evidence(
        claim,
        "Armstrong, Aldrin, Collins. Both crews entered quarantine."
    ));
    assert!(!participant_evidence(
        claim,
        "Armstrong took a step. Aldrin followed. Both crews entered quarantine."
    ));
    for text in [
        "Armstrong, Aldrin, Collins. Aldrin stepped onto the lunar surface. Collins stayed in orbit.",
        "Armstrong, Aldrin, Collins. Armstrong stepped onto the lunar surface. Collins stayed in orbit.",
    ] {
        assert!(!participant_evidence(claim, text));
    }
    assert!(participant_evidence(
        claim,
        "Armstrong stepped out. Aldrin followed. They approached the command module piloted by Michael Collins."
    ));
    assert!(participant_evidence(
        claim,
        "Armstrong took a step. Aldrin followed. Collins stayed in orbit."
    ));
}

#[test]
fn middle_initial_does_not_detach_the_surname_from_its_citation() {
    let mut evidence = web_evidence::WebEvidence::default();
    evidence.annotate_read(json!({"url":"https://museum.example/info","content":"Visitors: Mary J. Lane and Dana Lee."}).to_string());
    let draft = evidence
        .submit_attribution(
            r#"{"text":"Two visited: Mary J. Lane and Dana K. “Red” Lee. Both signed.","blocks":[1]}"#,
            "How many visited and who?",
            32768,
        )
        .unwrap();
    assert_eq!(draft.citations.len(), 2);
    assert_eq!(
        draft.citations[0].claim,
        "Two visited: Mary J Lane and Dana K “Red” Lee."
    );
    assert_eq!(draft.citations[1].claim, "Both signed.");
}

#[test]
fn participants_require_distinct_names_in_selected_originals() {
    let mut evidence = web_evidence::WebEvidence::default();
    evidence.annotate_read(
        json!({"url":"https://museum.example/info","content":"Mary Lane and Dana Lee sang."})
            .to_string(),
    );
    let submit = |names: Vec<&str>| {
        evidence.submit_participants(
            &json!({"action":"Пели","names":names,"blocks":[1]}).to_string(),
            "Сколько выступало и кто?",
            32768,
        )
    };
    assert!(submit(vec!["Mary Lane", "Mary Lane"]).is_err());
    assert!(submit(vec!["Mary A. Lane", "Mary Lane"]).is_err());
    assert!(submit(vec!["Mary A. Lane", "Dana Lee"]).is_ok());
    assert!(submit(vec!["Mary Lane", "Dina Lee"]).is_err());
    assert!(submit(vec!["Mary Lane", "Дана Ли"]).is_err());
    let draft = submit(vec!["Mary Lane", "Dana Lee"]).unwrap();
    assert_eq!(draft.citations[0].claim, "Пели — 2 (Mary Lane, Dana Lee).");
}

#[test]
fn zero_participants_requires_a_cited_negative_for_review() {
    for (content, accepted) in [
        ("No crew member went outside.", true),
        ("Никто не покинул зал.", true),
        ("The crew met at noon.", false),
    ] {
        let mut evidence = web_evidence::WebEvidence::default();
        evidence.annotate_read(
            json!({"url":"https://museum.example/info","content":content}).to_string(),
        );
        let submit = |blocks: Vec<usize>| {
            evidence.submit_participants(
                &json!({"action":"Вышли","names":[],"blocks":blocks}).to_string(),
                "Сколько вышли и кто?",
                32768,
            )
        };
        assert!(submit(vec![]).is_err());
        let result = submit(vec![1]);
        assert_eq!(result.is_ok(), accepted);
        if accepted {
            let draft = result.unwrap();
            assert_eq!(draft.citations[0].claim, "Вышли — 0.");
            assert_eq!(draft.citations[0].excerpt, content);
        }
    }
}

#[test]
fn over_selected_and_missing_blocks_remain_bounded_and_reviewable() {
    let mut evidence = web_evidence::WebEvidence::default();
    let mut lines = (1..=72)
        .map(|id| format!("Background text {id}."))
        .collect::<Vec<_>>();
    lines[12] = "Dana Lee spoke first.".into();
    lines[24] = "Mary Lane spoke next.".into();
    lines[36] = "Both Lee and Lane signed.".into();
    lines[48] = "Lee was elected.".into();
    lines[60] = "Lane joined Lee.".into();
    evidence.annotate_read(
        json!({"url":"https://museum.example/info","content":lines.join("\n")}).to_string(),
    );
    let submit = |blocks: Vec<usize>| {
        evidence.submit_participants(
            &json!({"action":"Speakers","names":["Dana Lee","Mary Lane"],"blocks":blocks})
                .to_string(),
            "How many spoke and who?",
            32768,
        )
    };
    for ids in [vec![], vec![1, 2, 3, 4, 5, 6], vec![1, 3, 4, 5, 6]] {
        let draft = submit(ids).unwrap();
        assert_eq!(draft.citations.len(), 4);
        for name in ["Dana Lee", "Mary Lane"] {
            assert!(draft.citations.iter().any(|c| c.excerpt.contains(name)));
        }
    }
    assert!(submit(vec![1, 2, 3, 4, 99]).is_err());
    for block in [json!("2"), json!({"block":2})] {
        assert!(
            evidence
                .submit_participants(
                    &json!({"action":"Speakers","names":["Dana Lee"],"blocks":[block]}).to_string(),
                    "How many spoke and who?",
                    32768
                )
                .is_ok()
        );
    }
    assert!(
        evidence
            .submit_participants(
                &json!({"action":"Speakers","names":["Dana Lee"],"blocks":["unknown"]}).to_string(),
                "How many spoke and who?",
                32768
            )
            .is_err()
    );
}

#[test]
fn participant_count_in_adjacent_unnamed_block_survives_selection() {
    let mut evidence = web_evidence::WebEvidence::default();
    let mut lines = (1..=60)
        .map(|id| format!("Background text {id}."))
        .collect::<Vec<_>>();
    lines[23] = "Dana Lee and Mary Lane spoke.".into();
    lines[24] = "Only two people spoke.".into();
    evidence.annotate_read(
        json!({"url":"https://museum.example/info","content":lines.join("\n")}).to_string(),
    );
    for ids in [vec![], vec![1, 2, 3, 4, 5]] {
        let draft = evidence
            .submit_participants(
                &json!({"action":"Speakers","names":["Dana Lee","Mary Lane"],"blocks":ids})
                    .to_string(),
                "How many spoke and who?",
                32768,
            )
            .unwrap();
        assert!(
            draft
                .citations
                .iter()
                .any(|c| c.excerpt.contains("Only two people spoke"))
        );
        assert!(draft.citations.len() <= 4);
    }
}

#[test]
fn distinguishing_initials_require_each_full_name_in_a_citation() {
    let mut evidence = web_evidence::WebEvidence::default();
    evidence.annotate_read(json!({"url":"https://museum.example/info","content":"Mary A. Lane and Mary B. Lane spoke in room C."}).to_string());
    let submit = |other: &str| {
        evidence.submit_participants(
            &json!({"action":"Speakers","names":["Mary A. Lane",other],"blocks":[1]}).to_string(),
            "How many spoke and who?",
            32768,
        )
    };
    assert!(submit("Mary Lane").is_err());
    assert!(submit("Mary A. Lane").is_err());
    assert!(submit("Mary C. Lane").is_err());
    let draft = submit("Mary B. Lane").unwrap();
    assert_eq!(
        draft.citations[0].claim,
        "Speakers — 2 (Mary A Lane, Mary B Lane)."
    );
}
