"""Score structured predictions for the synthetic goal-retention pilot."""
import argparse
import json
from pathlib import Path


def records(path):
    result = {}
    for line in path.read_text().splitlines():
        record = json.loads(line)
        key = record["id"]
        if key in result:
            raise ValueError(f"Duplicate case: {key}")
        result[key] = record
    return result


def matches_expected(case, answer):
    return answer == case["expected"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("predictions", type=Path)
    parser.add_argument("--split", choices=("development", "holdout"), required=True)
    args = parser.parse_args()
    cases = records(Path(__file__).with_name("cases.jsonl"))
    expected = {key: case["expected"] for key, case in cases.items() if case["split"] == args.split}
    predictions = records(args.predictions)
    unexpected = predictions.keys() - expected.keys()
    if unexpected:
        parser.error(f"Unexpected case IDs: {', '.join(sorted(unexpected))}")
    mismatches = {
        key: {"expected": answer, "actual": predictions.get(key, {}).get("answer")}
        for key, answer in expected.items()
        if not matches_expected(cases[key], predictions.get(key, {}).get("answer"))
    }
    print(json.dumps({"passed": len(expected) - len(mismatches), "total": len(expected),
                      "mismatches": mismatches}, indent=2))
    return bool(mismatches)


if __name__ == "__main__":
    raise SystemExit(main())
