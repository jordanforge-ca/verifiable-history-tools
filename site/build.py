#!/usr/bin/env python3
"""Builds the web page from the test cases, using the checker's real answers.

    cargo build -p vh --locked
    python3 site/build.py          # writes target/site

The words are in index.html. Each {{...}} is filled in here. The build stops if
the checker's answer for a case is no longer the one the words describe.
"""

import html
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "site"
OUT = ROOT / "target" / "site"
VH = ROOT / "target" / "debug" / "vh"
CASES = ROOT / "test-cases"
ADDRESS_CASES = ROOT / "address-cases"
REPO = "https://github.com/jordanforge-ca/verifiable-history-tools"

QUESTIONS = [
    ("what", "Is it a true copy of a recorded version?"),
    ("version", "Is it the latest version?"),
    ("publisher", "Is it shown which DID published it?"),
    ("changes", "Is every change shown with the DID that signed it?"),
    ("savedFiles", "Could every check be done from saved files?"),
]
WORDS = {"yes": "Yes", "no": "No", "cant_tell": "Can't tell"}

# What index.html says about each case: the checker's five answers, in order.
DESCRIBED = {
    "01": "yes cant_tell yes yes yes",
    "02": "yes no yes yes yes",
    "06": "no cant_tell cant_tell yes yes",
    "08": "yes yes yes yes yes",
    "16": "yes cant_tell no no yes",
    "24": "yes cant_tell cant_tell cant_tell no",
    "31": "yes cant_tell yes yes yes",
    "33": "yes cant_tell yes yes yes",
    "34": "yes cant_tell yes yes yes",
    "35": "yes cant_tell no no yes",
}

# The same for the address check: is the copy confirmed as the DID's?
DESCRIBED_ADDRESS = {
    "01": "yes",
    "03": "cant_tell",
    "09": "cant_tell",
    "17": "yes",
    "18": "yes",
    "20": "yes",
    "21": "cant_tell",
    "22": "cant_tell",
    "25": "yes",
    "27": "yes",
    "31": "yes",
}


def folder(number, cases=CASES):
    return next(cases.glob(f"{number}-*"))


def check(number):
    """Run the checker on one case, with the inputs its expected.json names."""
    case = folder(number)
    inputs = json.loads((case / "expected.json").read_text())["inputs"]
    known = {"document", "history", "didHistories", "now", "want"}
    if set(inputs) - known:
        sys.exit(f"case {number}: build.py does not know {set(inputs) - known}")
    command = [VH, "check", case / inputs["document"], "--json"]
    command += ["--history", case / inputs["history"], "--now", inputs["now"]]
    if "want" in inputs:
        command += ["--want", inputs["want"]]
    for name in inputs["didHistories"]:
        command += ["--did-history", case / name]
    run = subprocess.run(command, capture_output=True, text=True, check=True)
    questions = json.loads(run.stdout)["questions"]
    answers = {key: questions[key]["answer"] for key, _ in QUESTIONS}
    if list(answers.values()) != DESCRIBED[number].split():
        sys.exit(f"case {number}: the page describes other answers than {answers}")
    return answers


def check_address(number):
    """Stop if the address check's answer is not the one the words describe."""
    case = folder(number, ADDRESS_CASES)
    inputs = json.loads((case / "expected.json").read_text())["inputs"]
    known = {"document", "atAddress", "held", "now"}
    if set(inputs) - known:
        sys.exit(f"address case {number}: build.py does not know {set(inputs) - known}")
    command = [VH, "address", case / inputs["document"], "--json", "--now", inputs["now"]]
    if "atAddress" in inputs:
        command += ["--at-address", case / inputs["atAddress"]]
    if "held" in inputs:
        command += ["--held", case / inputs["held"]]
    run = subprocess.run(command, capture_output=True, text=True, check=True)
    answer = json.loads(run.stdout)["publisher"]["answer"]
    if answer != DESCRIBED_ADDRESS[number]:
        sys.exit(f"address case {number}: the page describes another answer than {answer}")


def chip(answer):
    return f'<span class="answer answer-{answer}">{WORDS[answer]}</span>'


def document(number):
    """The text of the copy, without the line that holds its long identifier."""
    text = (folder(number) / "document.md").read_text()
    lines = [x for x in text.splitlines() if x and not x.startswith("Document history:")]
    title, *rest = [html.escape(x.lstrip("# ")) for x in lines]
    return f'<p class="label">{title}</p>' + "".join(f"<p>{x}</p>" for x in rest)


def answers(number):
    found = check(number)
    wanted = json.loads((folder(number) / "expected.json").read_text())["inputs"].get("want")
    labels = {"version": f"Is it version {wanted}, the one we want?"} if wanted else {}
    rows = "".join(
        f"<div><dt>{labels.get(key, question)}</dt><dd>{chip(found[key])}</dd></div>"
        for key, question in QUESTIONS
    )
    return f'<dl class="answers">{rows}</dl>'


def shorten(value):
    return re.sub(r"(Qm\w{4})\w{40}", r"\1…", value)


def record(number):
    """The version record of the newest entry, with its identifiers shortened."""
    last = (folder(number) / "doc.jsonl").read_text().splitlines()[-1]
    text = html.escape(shorten(json.dumps(json.loads(last)["state"], indent=2)), quote=False)
    return re.sub(r'(  "publisher": .*?)(,?)\n', r"<mark>\1</mark>\2\n", text)


def approvers(number):
    """The service that names approvers, with its identifiers shortened."""
    log = (folder(number, ADDRESS_CASES) / "carried" / "did.jsonl").read_text()
    services = json.loads(log.splitlines()[-1])["state"]["service"]
    service = next(x for x in services if x["type"] == "DocumentApprovers")
    text = shorten(json.dumps(service, indent=2))
    text = re.sub(r'\{\s+("id": "Qm.*?")\s+\}', r"{ \1 }", text)
    return html.escape(text, quote=False)


def totals():
    run = subprocess.run([VH, "test", CASES], capture_output=True, text=True, check=True)
    found = re.search(r"(\d+) passed, (\d+) open \(not solved\), (\d+) failed", run.stdout)
    passed, still_open, _ = map(int, found.groups())
    return {"cases": passed + still_open, "passed": passed, "open": still_open}


def fill(match):
    name, _, argument = match.group(1).partition(" ")
    if name == "total":
        return str(TOTALS[argument])
    if name == "files":
        return f"{REPO}/tree/main/test-cases/{folder(argument).name}"
    if name == "address":
        return f"{REPO}/tree/main/address-cases/{folder(argument.removeprefix('files '), ADDRESS_CASES).name}"
    if name == "publisher":
        return chip(check(argument)["publisher"])
    return {"document": document, "answers": answers, "record": record, "approvers": approvers}[name](argument)


TOTALS = totals()
for number in DESCRIBED_ADDRESS:
    check_address(number)
for number in ("31", "33", "34", "35"):  # The known limits and question 3.
    check(number)
page = re.sub(r"\{\{(.+?)\}\}", fill, (SITE / "index.html").read_text())
shutil.rmtree(OUT, ignore_errors=True)
OUT.mkdir(parents=True)
shutil.copytree(SITE / "assets", OUT / "assets")
for name in ("style.css", "page.js"):
    shutil.copy(SITE / name, OUT)
(OUT / "index.html").write_text(page)
print(f"Wrote {OUT.relative_to(ROOT)}: {TOTALS['cases']} cases, {TOTALS['open']} open")
