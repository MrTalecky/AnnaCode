"""Look up Desktop requirements and verify their local references. No network."""
import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GROUP = r"[A-Z]{2,5}"
RID = rf"{GROUP}-\d{{3}}"
LINK = re.compile(r"\[([^\]]+)\]\(([^)]+)\)")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def validate_ids(doc, text, records):
    for key in re.findall(rf"\b{RID}\b", text):
        require(key in records, f"{doc}: unknown {key}")


def validate_links(root, doc, text):
    for label, href in LINK.findall(text):
        filename, _, anchor = href.partition("#")
        target = (doc.parent / filename).resolve() if filename else doc
        require(target.is_relative_to(root) and target.is_file(), f"{doc}: {href}")
        if anchor:
            headings = re.findall(r"^#+ (.+)$", target.read_text(), re.M)
            slugs = {re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-") for h in headings}
            require(anchor in slugs, f"{doc}: {href}")
        if target.suffix == ".rs":
            # Match the two test declaration styles used in harness-core.
            pattern = (r"^[ \t]*#\[(?:tokio::)?test(?:\([^\n]*\))?\]\s*"
                       r"(?:#\[[^\n]+\]\s*)*"
                       rf"(?:async\s+)?fn\s+{re.escape(label)}\s*\(")
            require(re.search(pattern, target.read_text(), re.M), f"{target}: {label}")


def catalog(root=ROOT):
    directory = root / "docs/requirements"
    index = directory / "index.md"
    constitution = root / "CONSTITUTION.md"
    principles = re.findall(r"^- \*\*(C\d\d) ·", constitution.read_text(), re.M)
    require(principles and len(principles) == len(set(principles)), "Invalid principles")
    routes = {}
    for group, filename in re.findall(
        rf"^\| ({GROUP}) \| \[.+?\]\(([\w-]+\.md)\)", index.read_text(), re.M
    ):
        require(group not in routes, f"Duplicate route {group}")
        routes[group] = filename

    records = {}
    used = set()
    pages = set(directory.glob("*.md")) - {index}
    require(routes and set(routes.values()) == {p.name for p in pages}, "Check index routes")
    for page in sorted(pages):
        group = source = None
        for line in page.read_text().splitlines():
            if line.startswith("## "):
                group = line.split()[1]
                require(routes.get(group) == page.name, f"{page}: {group}")
                source = None
            elif group and line.startswith("["):
                source = line
            elif line.startswith("|") and not line.startswith(("| ID |", "| ---")):
                fields = [cell.strip() for cell in line.strip("|").split("|")]
                key = fields[0]
                require(len(fields) == 6 and all(fields), f"Incomplete row {key}")
                require(re.fullmatch(RID, key) and key.split("-")[0] == group, key)
                require(key not in records, f"Duplicate {key}")
                require(source and LINK.search(source) and LINK.search(fields[-1]), key)
                refs = set(fields[1].split())
                require(refs <= set(principles), f"{key}: {refs - set(principles)}")
                used.update(refs)
                records[key] = (page.relative_to(root), source, fields)
    require(set(principles) == used, f"Unused principles {set(principles) - used}")
    require(set(routes) == {k.split("-")[0] for k in records}, "Empty group")
    for doc in [index, constitution, root / "docs/product/vision.md",
                root / "docs/quality/acceptance.md", root / "docs/quality/product-review.md",
                root / "docs/skills/annacode-dev/SKILL.md", *pages]:
        text = doc.read_text()
        validate_links(root, doc, text)
        validate_ids(doc, text, records)
    return records


def select(records, queries):
    keys = set()
    for query in queries:
        matches = {k for k in records if query in (k, k.split("-")[0])}
        require(matches, f"Unknown requirement or area: {query}")
        keys.update(matches)
    return sorted(keys)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("queries", nargs="*", help="Area or ID, e.g. REC SEC-003")
    args = parser.parse_args()
    records = catalog()
    if not args.queries:
        print(f"{len(records)} requirements. Local references checked. No tests run.")
    for key in select(records, args.queries):
        page, source, fields = records[key]
        print(f"\n{key} · {fields[1]} · {page}\n{fields[2]}")
        print(f"Приёмка — {fields[3]}\nКонтрпример — {fields[4]}")
        print(f"Проверка — {fields[5]}\nОснование — {source}")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError) as exc:
        sys.exit(str(exc))
