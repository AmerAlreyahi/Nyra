import json, subprocess, sys, time
sys.path.insert(0, sys.argv[1])
from data import *  # noqa

R = "repos/AmerAlreyahi/lucidra"
LOG = []


def api(method, path, payload=None):
    cmd = ["gh", "api", "-X", method, path]
    if payload is not None:
        cmd += ["--input", "-"]
    for attempt in range(3):
        p = subprocess.run(cmd, input=json.dumps(payload) if payload is not None else None,
                           capture_output=True, text=True)
        if p.returncode == 0:
            return json.loads(p.stdout) if p.stdout.strip() else None
        if "secondary rate limit" in p.stderr.lower() or "abuse" in p.stderr.lower():
            time.sleep(30)
            continue
        raise RuntimeError(f"{method} {path}: {p.stderr.strip()} {p.stdout.strip()[:300]}")
    raise RuntimeError(f"{method} {path}: retries exhausted")


def paged(path):
    out, page = [], 1
    while True:
        sep = "&" if "?" in path else "?"
        chunk = api("GET", f"{path}{sep}per_page=100&page={page}")
        out += chunk
        if len(chunk) < 100:
            return out
        page += 1


# Labels
existing = {l["name"] for l in paged(f"{R}/labels")}
n_labels = 0
for name, color, desc in LABELS:
    if name in existing:
        continue
    api("POST", f"{R}/labels", {"name": name, "color": color, "description": desc})
    n_labels += 1

# Milestones
ms = {m["title"]: m["number"] for m in paged(f"{R}/milestones?state=all")}
n_ms = 0
for title, desc in MILESTONES:
    if title in ms:
        continue
    m = api("POST", f"{R}/milestones", {"title": title, "description": desc, "state": "open"})
    ms[title] = m["number"]
    n_ms += 1

# Issues
issues = {i["title"]: i for i in paged(f"{R}/issues?state=all") if "pull_request" not in i}
num = {}  # key -> number
n_issues = 0
created_keys = set()


def ensure(spec):
    global n_issues
    if spec["title"] in issues:
        num[spec["key"]] = issues[spec["title"]]["number"]
        return
    i = api("POST", f"{R}/issues", {"title": spec["title"], "body": spec["body"],
                                     "labels": spec["labels"], "milestone": ms[spec["milestone"]]})
    issues[spec["title"]] = i
    num[spec["key"]] = i["number"]
    created_keys.add(spec["key"])
    n_issues += 1
    time.sleep(1)


for s in DESIGN:
    ensure(s)
REVIEW_TRACKER["body"] = REVIEW_TRACKER["body"].replace("{PR1}", f"#{num['PR1']}").replace("{PR2}", f"#{num['PR2']}")
ensure(REVIEW_TRACKER)

kit_titles = [s["title"] for s in DESIGN[:5]]
refs = {t: f"#{num[t]}" for t in kit_titles}
SPIKES[2] = task3(refs)
for s in SPIKES:
    ensure(s)
for s in EPICS:
    ensure(s)

# Close Phase 0 tasks 1 and 2 (done in 3e5dea4)
for key, note in [("T1", "Workspace skeleton (all crates compile), `LICENSE`, `LICENSES/MIT-OpenCircle.txt`, `AGENTS.md`, "
                         "`rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, `.editorconfig`, dependency-direction test, "
                         "`docs/NEXT_SESSION.md` and ADR 0001. Remaining `docs/` stubs (`architecture.md`, `perf.md`, "
                         "`query-language.md`) are created by the issues that own them (e.g. perf harness)."),
                  ("T2", "`.github/workflows/ci.yml` runs the gate on `windows-latest`, `ubuntu-latest`, `ubuntu-22.04`, "
                         "`macos-latest` with `Swatinem/rust-cache`; `sdlc.json` carries the same gate.")]:
    n = num[key]
    cur = api("GET", f"{R}/issues/{n}")
    if cur["state"] != "closed":
        api("POST", f"{R}/issues/{n}/comments",
            {"body": f"Done in commit 3e5dea4 (`chore: workspace skeleton, plan, CI gate, agent rules, ADR 0001`) "
                     f"on branch `claude/sleepy-cannon-e4uhiu`.\n\n{note}"})
        api("PATCH", f"{R}/issues/{n}", {"state": "closed", "state_reason": "completed"})

json.dump({"num": num, "ms": ms, "n_labels": n_labels, "n_ms": n_ms, "n_issues": n_issues,
           "created": sorted(created_keys)},
          open(sys.argv[2], "w"), indent=1)
print("labels", n_labels, "milestones", n_ms, "issues", n_issues)
print("tracker", num["TRACKER"], "PR1", num["PR1"], "PR2", num["PR2"])
