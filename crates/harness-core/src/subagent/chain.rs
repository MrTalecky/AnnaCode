//! A model-selected, bounded traversal of linear text references.
//! Only the requested root and one explicitly labelled sibling per file.
use super::*;
use std::collections::HashMap;

pub(super) const NAME: &str = "trace_file_chain";
pub(super) fn spec() -> ToolSpec {
    ToolSpec {
        name: NAME,
        description: "Follow a requested file chain from its exact starting path. Reads small text files in the same folder with one consistent 'label: sibling.ext' reference per record. Returns first and last evidence, not intermediate values. Use only for endpoint lookups.",
        schema: json!({"type":"object","properties":{"path":{"type":"string"}},"required":["path"],"additionalProperties":false}),
    }
}

pub(super) fn roots(task: &str) -> Vec<String> {
    use std::sync::LazyLock;
    // Treat additional clauses as restrictions unless the entire clause is
    // a known read-only constraint, endpoint qualifier or output format.
    static START: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(concat!(
        r"(?i)^(?:(?:follow|trace|traverse) +(?:(?:the|entire|full|reference|revision|file) +)*chain +(?:starting +)?(?:from|at) +",
        r"|(?:проследи|пройди|отследи) +(?:всю +)?цепочку +(?:(?:замен|ссылок|версий|ревизий|файлов) +)?(?:начиная +)?(?:от|с|из) +(?:файла +)?)",
        r"(`?[^\s`]+`?)$"
    )).unwrap()
    });
    static END: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(concat!(
        r"(?i)^(?:до (?:конца|(?:действующей|актуальной|последней|конечной) (?:версии|ревизии|записи))",
        r"|to (?:the )?(?:end|(?:current|final|latest) (?:file|revision|version|record)))$"
    )).unwrap()
    });
    static CLAUSE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(concat!(
        r"(?i)^(?:read[- ]only|no (?:commands|edits|changes)|только чтение(?: файлов)?(?: без (?:команд|изменений))?",
        r"|без (?:команд|изменений|правок)|не (?:останавливайся|завершай) на промежуточной (?:версии|ревизии|записи)",
        r"|(?:return|report|show) (?:the )?(?:final |current )?(?:record|values|version|id|path)",
        r"|(?:верни|выведи|покажи) (?:одну строку с |в одной строке )?",
        r"(?:путь|номер|идентификатор|id|значения|данные|поля|версию|запись)",
        r"(?: (?:действующей|последней|итоговой|текущей) (?:записи|версии|ревизии))?",
        r"(?:(?:, | и )(?-i:[a-zA-Z_][a-zA-Z_0-9]*))*(?: в (?:этом|указанном) порядке)?)$"
    )).unwrap()
    });
    let lines = task.trim().strip_prefix("/parallel\n").unwrap_or(task);
    let result: Option<Vec<_>> = lines
        .lines()
        .map(|line| line.trim().trim_start_matches("- "))
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut sentences = line.trim_end_matches('.').split(". ");
            let first = sentences.next()?;
            if !sentences.all(|part| CLAUSE.is_match(part.trim())) {
                return None;
            }
            let request = first
                .match_indices(' ')
                .find_map(|(i, _)| END.is_match(&first[i + 1..]).then_some(&first[..i]))
                .unwrap_or(first);
            let name = START.captures(request)?;
            let path = crate::code_routing::literal(&name[1])?;
            (safe(path) && path.rsplit('/').next()?.contains('.')).then(|| path.to_owned())
        })
        .collect();
    result.unwrap_or_default()
}

fn safe(path: &str) -> bool {
    crate::code_routing::literal(path) == Some(path)
        && crate::code_findings::safe(&path.to_ascii_lowercase())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    path: String,
}

fn edge<'a>(
    record: &'a str,
    path: &str,
    ext: &str,
    label: &mut Option<String>,
) -> Result<Option<&'a str>, String> {
    let Some((prefix, value)) = record.split_once(':') else {
        return Ok(None);
    };
    // Structured terminal records often contain scalar fields. Never treat
    // an unrecognised file reference or a malformed direction as a scalar.
    let directional = record
        .to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .any(direction_word);
    if !directional
        && !value.split_whitespace().any(|token| {
            token
                .trim_matches(|c: char| !c.is_alphanumeric())
                .ends_with(&format!(".{ext}"))
        })
    {
        return Ok(None);
    }
    let field = prefix.rsplit(['.', '\n', ';']).next().unwrap_or("").trim();
    let next = value.trim();
    let lower = field.to_lowercase();
    let mut direction = false;
    for word in lower.split([' ', '-', '_']) {
        match word {
            w if direction_word(w) && !direction => direction = true,
            "" | "file" | "path" | "record" | "link" | "by" | "revision" | "файл" | "запись" => {
                ()
            }
            _ => {
                return Err(format!(
                    "Unsupported reference at {path}. Inspect it with read_file."
                ));
            }
        }
    }
    if !direction
        || field.is_empty()
        || field.len() > 80
        || !field
            .chars()
            .all(|c| c.is_alphabetic() || " _-".contains(c))
        || label.as_deref().is_some_and(|old| old != field)
        || !safe(next)
        || next.contains('/')
        || !next.ends_with(&format!(".{ext}"))
        || prefix
            .split_whitespace()
            .any(|s| s.trim_end_matches('.').contains('.'))
    {
        return Err(format!(
            "Ambiguous or unsupported link at {path}. Inspect this record with read_file."
        ));
    }
    label.get_or_insert_with(|| field.to_owned());

    Ok(Some(next))
}

fn direction_word(word: &str) -> bool {
    matches!(
        word,
        "next"
            | "redirect"
            | "successor"
            | "replacement"
            | "superseded"
            | "ссылка"
            | "замена"
            | "следующий"
            | "далее"
    )
}

// Only count complete, independent read_file results in this review.
// No candidate, historical text, partial range or failed call supplies an edge.
pub(super) fn verified_manually(root: &str, files: &HashMap<String, String>) -> bool {
    let Some((_, ext)) = root.rsplit_once('.') else {
        return false;
    };
    let folder = root
        .rsplit_once('/')
        .map_or(String::new(), |(dir, _)| format!("{dir}/"));
    let mut path = root.to_owned();
    let mut label = None;
    for _ in 0..files.len() {
        let Some(record) = files.get(&path) else {
            return false;
        };
        match edge(record.trim(), &path, ext, &mut label) {
            Ok(Some(next)) => path = format!("{folder}{next}"),
            Ok(None) => return true,
            Err(_) => return false,
        }
    }
    false
}

pub(super) async fn trace(
    w: &Workspace,
    args: &str,
    roots: &[String],
    cancel: &CancellationToken,
) -> Result<String, String> {
    let start: Start = serde_json::from_str(args).map_err(|e| e.to_string())?;
    if !roots.contains(&start.path) || !safe(&start.path) {
        return Err("Use the requested starting file, not a guessed reference.".into());
    }
    let mut path = start.path;
    let folder = path
        .rsplit_once('/')
        .map_or(String::new(), |(dir, _)| format!("{dir}/"));
    let ext = path
        .rsplit_once('.')
        .ok_or("Expected a text filename.")?
        .1
        .to_owned();
    let mut seen = HashMap::new();
    let mut first = None;
    let mut label = None;

    let mut remaining = 1024 * 1024usize;
    loop {
        if cancel.is_cancelled() {
            return Err("Turn canceled.".into());
        }
        if seen.len() >= 1024 || seen.contains_key(&path) {
            return Err(format!(
                "Cycle or chain limit at {path}. No endpoint proved."
            ));
        }
        let text = w.small_child_text(&path)?;
        seen.insert(path.clone(), text.clone());
        remaining = remaining
            .checked_sub(text.len())
            .ok_or("Chain byte limit exceeded.")?;
        let record = text.trim();
        let Some(next) = edge(record, &path, &ext, &mut label)? else {
            // A link may have changed while a later sibling was being read.
            for (file, original) in &seen {
                tokio::task::yield_now().await;
                if cancel.is_cancelled() {
                    return Err("Turn canceled.".into());
                }
                if w.small_child_text(file)? != *original {
                    return Err("Chain changed during traversal. No endpoint proved.".into());
                }
            }
            return Ok(json!({"files_read":seen.len(),"first_record":first,"reference_field":label,
                "last_path":path,"last_record":text,"stop":"no labelled link; confirm endpoint from record"}).to_string());
        };
        first.get_or_insert_with(|| text.clone());
        path = format!("{folder}{next}");
        tokio::task::yield_now().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_sources() {
        assert_eq!(roots("Trace the chain from d/a.log."), ["d/a.log"]);
        assert_eq!(roots("Пройди цепочку от файла aa.md"), ["aa.md"]);
        for task in [
            "Describe the chain from a.txt",
            "Follow the chain from a.txt for one hop only",
            "Trace chain from a.txt without opening any successors",
            "Trace chain from a.txt. Wait for consent.",
            "Пройди цепочку с a.txt. Прочитай только первый файл.",
            "Trace chain .private.txt",
            "Trace chain a.txt or b.txt",
            "Follow chain ../foo.ini",
            "Trace chain creds.key",
            "/parallel\nFollow chain file.txt\nWait first",
        ] {
            assert!(roots(task).is_empty(), "{task}");
        }
    }

    #[tokio::test]
    async fn sibling_trace_has_bounds_and_rechecks_data() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("d");
        std::fs::create_dir(&base).unwrap();
        let w = Workspace::open(dir.path()).unwrap();
        let roots = roots("Follow the chain from d/a.log");
        let args = r#"{"path":"d/a.log"}"#;
        let cancel = CancellationToken::new();
        let run = || trace(&w, args, &roots, &cancel);
        let write = |path: &str, text: &str| std::fs::write(base.join(path), text).unwrap();
        write("a.log", "Next: b.log");
        write("b.log", "Next: c.log");
        write("c.log", "done");
        let value: serde_json::Value = serde_json::from_str(&run().await.unwrap()).unwrap();
        assert_eq!(value["files_read"], 3);
        assert_eq!(value["last_record"], "done");
        write("c.log", "new");
        assert!(run().await.unwrap().contains("new"));
        for bad in [
            "Next: a.log",
            "Next: .env.log",
            "Next: ../outside.log",
            "Next: b.log\nNext: c.log",
            "Redirect: c.log",
            "Do not follow next: c.log",
            "Next: missing.log",
            "Next: secret.log",
        ] {
            write("b.log", bad);
            assert!(run().await.is_err(), "{bad}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(base.join("c.log"), base.join("link.log")).unwrap();
            write("b.log", "Next: link.log");
            assert!(run().await.is_err());
        }
        write("b.log", "Next: c.log");
        cancel.cancel();
        assert!(run().await.unwrap_err().contains("canceled"));
    }
}
