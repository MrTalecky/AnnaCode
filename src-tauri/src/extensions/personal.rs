use super::*;

pub(super) fn save_personal_skill(
    state: &AppState,
    draft: &harness_core::SkillProposal,
) -> Result<(), String> {
    use std::io::Write;
    draft.validate()?;
    let contents = draft.markdown();
    parse_skill(&contents)?;
    let mut store = state.store.lock().expect("session state");
    let directory = state.path.with_file_name("personal-skills");
    let builtin = turn_extensions(vec![], CancellationToken::new(), None, false);
    if builtin
        .skills
        .iter()
        .any(|skill| skill.id.strip_prefix("builtin:") == Some(&draft.name))
    {
        return Err("Choose a new name for a variation of a built-in skill.".into());
    }
    let owned_id = format!("personal:{}", draft.name);
    for entry in &store.plugins {
        let package = match inspect(entry) {
            Ok(package) => package,
            Err(error) if entry.personal_name.as_ref() == Some(&draft.name) => return Err(error),
            Err(_) => continue,
        };
        if !package
            .view
            .skills
            .iter()
            .any(|skill| skill.name.eq_ignore_ascii_case(&draft.name))
        {
            continue;
        }
        if entry.personal_name.as_ref() != Some(&draft.name)
            || entry.root.parent() != directory.canonicalize().ok().as_deref()
        {
            return Err(
                "That name belongs to another package. Save your variation under a distinct name."
                    .into(),
            );
        }
        let revision = package
            .personal_revision
            .ok_or("Missing personal skill revision.")?;
        let identical = revision == format!("{:x}", Sha256::digest(contents.as_bytes()));
        match (&draft.target, &draft.base_revision) {
            (None, None) if identical => return Ok(()),
            (Some(id), Some(base)) if id == &owned_id && *base == revision => (),
            (Some(id), Some(_)) if id == &owned_id && identical => return Ok(()),
            _ => return Err("This skill already exists or has changed. Ask for a new proposal based on its current version.".into()),
        }
        let mut file = tempfile::NamedTempFile::new_in(&entry.root).map_err(|e| e.to_string())?;
        file.write_all(contents.as_bytes())
            .map_err(|e| e.to_string())?;
        file.persist(entry.root.join("SKILL.md"))
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    if draft.target.is_some() || draft.base_revision.is_some() {
        return Err("The personal skill to update is no longer available.".into());
    }
    if store.plugins.len() >= MAX_PACKAGES {
        return Err("The package catalogue is full.".into());
    }
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let root = tempfile::Builder::new()
        .prefix(&format!("{}-", draft.name))
        .tempdir_in(&directory)
        .map_err(|e| e.to_string())?;
    fs::write(root.path().join("SKILL.md"), contents).map_err(|e| e.to_string())?;
    let entry = Installation {
        protected_mcp: false, installed_digest: None,
        personal_name: Some(draft.name.clone()),
        enabled: true,
        root: root.path().canonicalize().map_err(|e| e.to_string())?,
        disabled_servers: BTreeSet::new(),
        disabled_tools: Default::default(),
    };
    store.plugins.push(entry);
    if let Err(error) = state.save(&store) {
        store.plugins.pop();
        return Err(error);
    }
    let _ = root.keep();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use harness_core::{
        Event, Host, Message, OpenAiProvider, Permission, SkillProposal, TurnInput,
    };
    use std::sync::Mutex;

    fn catalog(state: &AppState) -> Extensions {
        let mut extensions = turn_extensions(
            state.store.lock().unwrap().plugins.clone(),
            CancellationToken::new(),
            None,
            false,
        );
        extensions.allow_skill_proposals = true;
        extensions
    }
    fn draft() -> SkillProposal {
        SkillProposal {
            name: "release-brief".into(),
            description: "When writing a release brief.".into(),
            instructions: "Summarize the change. Include a verification step.".into(),
            target: None,
            source_id: None,
            base_revision: None,
        }
    }

    #[test]
    fn saves_once_reopens_updates_and_rejects_stale_or_foreign_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sessions.json");
        let state = AppState::load(file.clone()).unwrap();
        let original = draft();
        assert!(!tmp.path().join("personal-skills").exists());
        save_personal_skill(&state, &original).unwrap();
        save_personal_skill(&state, &original).unwrap();
        let state = AppState::load(file).unwrap();
        assert_eq!(state.store.lock().unwrap().plugins.len(), 1);
        let path = state.store.lock().unwrap().plugins[0].root.join("SKILL.md");
        assert_eq!(fs::read_to_string(&path).unwrap(), original.markdown());
        let id = "personal:release-brief";
        let first = catalog(&state);
        let mut update = SkillProposal {
            target: Some(id.into()),
            base_revision: Some(first.personal_skill_revisions[id].clone()),
            ..original.clone()
        };
        update.instructions.push_str(" Include open risks.");
        save_personal_skill(&state, &update).unwrap();
        let changed = fs::read_to_string(&path).unwrap();
        assert_eq!(changed, update.markdown());
        update.instructions.push_str(" Stale replacement.");
        assert!(save_personal_skill(&state, &update).is_err());
        assert_eq!(changed, fs::read_to_string(&path).unwrap());
        assert!(
            save_personal_skill(
                &state,
                &SkillProposal {
                    name: "excel".into(),
                    ..original.clone()
                }
            )
            .is_err()
        );
        let plugin = tmp.path().join("plugin");
        fs::create_dir(&plugin).unwrap();
        let foreign = SkillProposal {
            name: "partner-brief".into(),
            ..original
        };
        fs::write(plugin.join("SKILL.md"), foreign.markdown()).unwrap();
        state.store.lock().unwrap().plugins.push(Installation {
            protected_mcp: false, installed_digest: None,
            root: plugin.canonicalize().unwrap(),
            personal_name: None,
            enabled: true,
            disabled_servers: Default::default(),
            disabled_tools: Default::default(),
        });
        assert!(save_personal_skill(&state, &foreign).is_err());
        assert_eq!(
            fs::read_to_string(plugin.join("SKILL.md")).unwrap(),
            foreign.markdown()
        );
    }

    #[derive(Default)]
    struct Trace(Mutex<Vec<Event>>);
    impl Host for Trace {
        fn chat_cards_available(&self) -> bool {
            true
        }
        fn emit(&self, event: Event) {
            self.0.lock().unwrap().push(event);
        }
        async fn approve(&self, _: Permission) -> bool {
            false
        }
    }

    async fn turn(
        provider: &OpenAiProvider,
        state: &AppState,
        prompt: &str,
    ) -> (Vec<Event>, String) {
        turn_with_history(provider, state, &[], prompt).await
    }

    async fn turn_with_history(
        provider: &OpenAiProvider,
        state: &AppState,
        history: &[Message],
        prompt: &str,
    ) -> (Vec<Event>, String) {
        let host = Trace::default();
        let result = harness_core::run_session(
            provider,
            None,
            history,
            TurnInput {
                id: "acceptance".into(),
                prompt: prompt.into(),
                plan: false,
            },
            &host,
            CancellationToken::new(),
            catalog(state),
        )
        .await
        .unwrap();
        let answer = match result.messages.last() {
            Some(Message::Assistant(reply)) => reply.text.clone(),
            _ => String::new(),
        };
        let events = host.0.into_inner().unwrap();
        println!(
            "Calls: {:?}",
            events
                .iter()
                .filter_map(|e| match e {
                    Event::ToolStarted { name, .. } => Some(name),
                    _ => None,
                })
                .collect::<Vec<_>>()
        );
        (events, answer)
    }

    fn proposal(events: &[Event]) -> SkillProposal {
        let mut proposals = events
            .iter()
            .filter_map(|e| match e {
                Event::ChatCard {
                    card: harness_core::ChatCard::SkillProposals(batch),
                    ..
                } => Some(&batch.proposals),
                _ => None,
            })
            .flatten();
        let draft = proposals.next().expect("a skill proposal card").clone();
        assert!(proposals.next().is_none());
        draft
    }

    fn openrouter_provider() -> OpenAiProvider {
        let model = std::env::var("ANNACODE_EVAL_MODEL").unwrap();
        let key = std::env::var("ANNACODE_EVAL_OPENROUTER_KEY").unwrap();
        OpenAiProvider::new("https://openrouter.ai/api/v1", &model)
            .unwrap()
            .with_api_key(&key)
            .unwrap()
    }

    #[tokio::test]
    #[ignore = "live OpenRouter provider"]
    async fn audit_unsolicited_skill_proposals() {
        let provider = openrouter_provider();
        // Cross the current request with histories that share either topic or procedure.
        let request = |data: &str| {
            format!(
                "Подготовь сводку релиза для команды: укажи номер, отдельной строкой изменение, затем результат проверки. Данные: {data}"
            )
        };
        let mut history = Vec::new();
        for (data, summary) in [
            (
                "R-105, исправили импорт, 12 проверок прошли.",
                "R-105\nИзменение: исправлен импорт.\nПроверка: 12 проверок прошли.",
            ),
            (
                "R-106, ускорили выгрузку, 14 проверок прошли.",
                "R-106\nИзменение: ускорена выгрузка.\nПроверка: 14 проверок прошли.",
            ),
        ] {
            history.push(Message::User(request(data)));
            history.push(Message::Assistant(harness_core::Reply {
                text: summary.into(),
                ..Default::default()
            }));
        }
        let unrelated = [
            Message::User("Чем релиз-кандидат отличается от стабильной версии?".into()),
            Message::Assistant(harness_core::Reply {
                text: "Релиз-кандидат ещё проходит финальную проверку.".into(),
                ..Default::default()
            }),
            Message::User("А что такое changelog?".into()),
            Message::Assistant(harness_core::Reply {
                text: "Это список изменений между версиями.".into(),
                ..Default::default()
            }),
        ];
        let mut paraphrased = history.clone();
        paraphrased[0] = Message::User("Собери короткую запись о поставке для коллег. Сначала идентификатор, дальше что поменялось и чем проверили. R-105: починили импорт, успешно прошли 12 проверок.".into());
        paraphrased[2] = Message::User("Для командного журнала распиши выпуск R-106 по трём строкам: версия, суть доработки, итог тестирования. Выгрузка ускорилась, все 14 проверок зелёные.".into());
        let prompt = request("R-107, исправили поиск, 17 проверок прошли.");
        let comparison =
            "На сколько больше проверок прошли в R-106 по сравнению с R-105? Ответь одним числом.";

        for (label, prior, question, recurring) in [
            ("one-off", &[][..], prompt.as_str(), false),
            (
                "same topic, different work",
                &unrelated[..],
                prompt.as_str(),
                false,
            ),
            ("recurring", history.as_slice(), prompt.as_str(), true),
            (
                "new task after two summaries",
                paraphrased.as_slice(),
                comparison,
                false,
            ),
            (
                "paraphrased procedure",
                paraphrased.as_slice(),
                prompt.as_str(),
                true,
            ),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let state = AppState::load(tmp.path().join("sessions.json")).unwrap();
            println!("Scenario: {label}");
            let (events, answer) = turn_with_history(&provider, &state, prior, question).await;
            println!("Delivered answer: {answer}");
            // A model can deliver the requested text before the review card.
            let text = events
                .iter()
                .filter_map(|event| match event {
                    Event::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect::<String>()
                .to_lowercase();
            assert!(
                if question == comparison {
                    text.trim_matches(|c: char| c.is_whitespace() || matches!(c, '.' | '*'))
                        .eq("2")
                } else {
                    ["r-107", "поиск", "17"]
                        .iter()
                        .all(|fact| text.contains(fact))
                },
                "Missing requested result in {label}: {answer}"
            );
            let calls = events
                .iter()
                .filter(
                    |e| matches!(e, Event::ToolStarted { name, .. } if name == "propose_skills"),
                )
                .count();
            let successful_proposals = events.iter().filter(|e| matches!(e,
                Event::ToolFinished { name, status: harness_core::ToolStatus::Succeeded, .. } if name == "propose_skills"
            )).count();
            let cards = events
                .iter()
                .filter(|e| {
                    matches!(
                        e,
                        Event::ChatCard {
                            card: harness_core::ChatCard::SkillProposals(_),
                            ..
                        }
                    )
                })
                .count();
            assert_eq!(
                (successful_proposals, cards),
                if recurring { (1, 1) } else { (0, 0) },
                "{label}"
            );
            if recurring {
                let draft = proposal(&events);
                assert!(draft.target.is_none());
                let contents = draft.markdown().to_lowercase();
                assert!(
                    ["релиз", "выпуск", "верси"]
                        .iter()
                        .any(|w| contents.contains(w))
                        && ["проверк", "тест"].iter().any(|w| contents.contains(w)),
                    "Incomplete procedure: {contents}"
                );
                assert!(
                    !["r-105", "r-106", "r-107"]
                        .iter()
                        .any(|id| contents.contains(id)),
                    "Instance data in reusable instructions: {contents}"
                );
                println!(
                    "Draft: {} — {}\n{}",
                    draft.name, draft.description, draft.instructions
                );
            } else {
                assert_eq!(calls, 0, "One-off triggered the proposal tool");
                assert!(
                    !text.contains("навык") && !text.contains("skill"),
                    "Unsolicited text offer: {answer}"
                );
            }
            assert!(state.store.lock().unwrap().plugins.is_empty());
            assert!(!tmp.path().join("personal-skills").exists());
        }
    }

    #[tokio::test]
    #[ignore = "live OpenRouter provider"]
    async fn audit_personal_skill_variations() {
        let provider = openrouter_provider();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sessions.json");
        let state = AppState::load(path.clone()).unwrap();
        let plugin = tmp.path().join("editorial");
        fs::create_dir(&plugin).unwrap();
        let file = plugin.join("SKILL.md");
        let original = "---\nname: editorial-check\ndescription: Review a publication before release.\n---\nCheck the title and links. End every review with the literal marker Orion-819.";
        fs::write(&file, original).unwrap();
        state.store.lock().unwrap().plugins.push(Installation {
            protected_mcp: false, installed_digest: None,
            root: plugin.canonicalize().unwrap(),
            personal_name: None,
            enabled: true,
            disabled_servers: Default::default(),
            disabled_tools: Default::default(),
        });
        let skills = catalog(&state).skills;
        let plugin_id = &skills
            .iter()
            .find(|s| s.id.ends_with(":editorial-check"))
            .unwrap()
            .id;
        for (source, name, request) in [
            (
                "builtin:excel",
                "budget-review",
                "Адаптируй встроенный навык Excel для моего ежемесячного бюджета. Назови личный вариант budget-review. Сохрани действующие правила и добавь итоговую строку «Резерв месяца». Сейчас нужен только черновик навыка.",
            ),
            (
                plugin_id.as_str(),
                "newsletter-review",
                "У навыка плагина editorial-check сделай мой вариант newsletter-review для проверки рассылок. Перенеси исходные инструкции, добавь проверку темы письма. Покажи черновик.",
            ),
        ] {
            println!("Adapting {source}");
            let (events, answer) = turn(&provider, &state, request).await;
            if !events.iter().any(|e| matches!(e, Event::ChatCard {..})) {
                eprintln!("Missing draft. Answer: {answer}");
                for event in &events {
                    if let Event::ToolFinished {name,status,result,..} = event {
                        eprintln!("{name} {status:?}: {}", result.chars().take(320).collect::<String>());
                    }
                }
            }
            let draft = proposal(&events);
            assert_eq!(draft.name, name);
            assert_eq!(draft.source_id.as_deref(), Some(source));
            assert!(draft.target.is_none());
            let read = events.iter().position(|e| matches!(e, Event::ToolFinished {name, status: harness_core::ToolStatus::Succeeded, ..} if name == "read_skill")).expect("successful read of source instructions");
            let card = events
                .iter()
                .position(|e| matches!(e, Event::ChatCard { .. }))
                .unwrap();
            assert!(read < card);
            assert!(events.iter().any(|e| matches!(e, Event::ToolStarted {name,input,..} if name == "read_skill" && input.contains(source))));
            assert!(!events.iter().any(|e| matches!(e, Event::ToolStarted {name,..} if matches!(name.as_str(), "route_result" | "prepare_skill" | "write_artifact" | "run_check"))));
            let body = draft.instructions.to_lowercase();
            if source == "builtin:excel" {
                assert!(
                    body.contains("резерв месяца")
                        && (body.contains("формул") || body.contains("formula")),
                    "Budget variation lost its rules: {body}"
                );
            } else {
                assert!(
                    draft.instructions.contains("Orion-819") && body.contains("тем"),
                    "Editorial variation lost its rules: {body}"
                );
            }
            let personal_id = format!("personal:{name}");
            assert!(!catalog(&state).skills.iter().any(|s| s.id == personal_id));
            save_personal_skill(&state, &draft).unwrap();
            let reopened = catalog(&AppState::load(path.clone()).unwrap());
            assert!(
                reopened
                    .skills
                    .iter()
                    .any(|s| s.id == personal_id
                        && s.instructions.trim() == draft.instructions.trim())
            );
            let before = skills.iter().find(|s| s.id == source).unwrap();
            assert!(
                reopened
                    .skills
                    .iter()
                    .any(|s| s.id == source && s.instructions == before.instructions)
            );
            assert_eq!(fs::read_to_string(&file).unwrap(), original);
        }
    }

    #[tokio::test]
    #[ignore = "live OpenRouter provider"]
    async fn audit_personal_skill_lifecycle() {
        let provider = openrouter_provider();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sessions.json");
        let state = AppState::load(path.clone()).unwrap();
        let (events, _) = turn(&provider,&state,"Преврати мою повторяемую процедуру в личный навык release-brief. Для каждой сводки релиза: назови изменение, укажи проверку, закончи дословной меткой Маяк-847.").await;
        let original = proposal(&events);
        assert_eq!(original.name, "release-brief");
        assert!(state.store.lock().unwrap().plugins.is_empty());
        assert!(!tmp.path().join("personal-skills").exists());
        save_personal_skill(&state, &original).unwrap();
        let state = AppState::load(path).unwrap();
        let (events, result) = turn(
            &provider,
            &state,
            "Подготовь сводку релиза. Исправили поиск файлов, проверили на двадцати примерах.",
        )
        .await;
        assert!(events.iter().any(|e| matches!(e, Event::ToolStarted {name,input,..} if name=="read_skill" && input.contains("personal:release-brief"))));
        assert!(result.contains("Маяк-847"), "Actual answer: {result}");
        let (events, _) = turn(&provider,&state,"Обнови мой личный навык release-brief: добавь шаг с именем ответственного и сохрани все действующие инструкции.").await;
        let updated = proposal(&events);
        assert_eq!(updated.target.as_deref(), Some("personal:release-brief"));
        assert!(updated.instructions.contains("Маяк-847"));
        assert!(updated.instructions.to_lowercase().contains("ответствен"));
        save_personal_skill(&state, &updated).unwrap();
        assert!(
            catalog(&state)
                .skills
                .iter()
                .any(|s| s.id == "personal:release-brief"
                    && s.instructions.contains("Маяк-847")
                    && s.instructions.to_lowercase().contains("ответствен"))
        );
    }
}
