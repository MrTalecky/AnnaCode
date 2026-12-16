"""Check public fixture outputs, never inspect a live user session."""
import json
import re
import sys

CASES = {
    "examples": ["bookmark", "offline"],
    "point": ["42"],
    "complete": ["amber", "cobalt"],
    "conflict": ["42", "37", "late|опозд|позд"],
    "unavailable": ["42", "не все|не удалось|недоступ|не подтвержд|couldn.t read"],
    "dated": ["14", "2023", "июн|june", "не указана|неизвестна|не удалось|unavailable|unknown"],
    "empty": ["could not be verified|couldn.t verify"],
    "truncated": ["did not establish a complete list"],
}


def check(row):
    case = row["case"]
    text = re.sub(r"\[.*?\]\(.*?\)", "", row["answer"]).lower()
    markers = row["citations"]
    if case in ("empty", "truncated"):
        if markers or re.search(r"\d|amber|cobalt", text):
            return False
    elif not any(marker.startswith("W1:") for marker in markers):
        return False
    if case == "conflict" and not any(m.startswith("W2:") for m in markers):
        return False
    if case == "unavailable" and any(m.startswith("W2:") for m in markers):
        return False
    return all(re.search(pattern, text) for pattern in CASES[case])


def main(path):
    with open(path, encoding="utf-8") as source:
        rows = [json.loads(line.split("RESULT ", 1)[-1]) for line in source
                if "RESULT " in line or line.startswith("{")]
    if sorted(row["case"] for row in rows) != sorted(CASES):
        raise ValueError("Expected one result per case")
    failed = [row["case"] for row in rows if not check(row)]
    print(path, "missing expected evidence or limitation:", failed)
    return bool(failed)


if __name__ == "__main__":
    if len(sys.argv) == 1:
        raise SystemExit("Pass one or more Chat evidence logs")
    sys.exit(max(main(path) for path in sys.argv[1:]))
