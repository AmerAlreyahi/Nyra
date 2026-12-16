import json, subprocess, sys
sys.path.insert(0, '.')
from data import MILESTONES
R = "repos/AmerAlreyahi/lucidra"
def get(p):
    return json.loads(subprocess.run(["gh","api",p],capture_output=True,text=True,check=True).stdout)
issues=[]; page=1
while True:
    c=get(f"{R}/issues?state=all&per_page=100&page={page}"); issues+=c
    if len(c)<100: break
    page+=1
issues=[i for i in issues if "pull_request" not in i]
ms={m["title"]:m for m in get(f"{R}/milestones?state=all&per_page=100")}
URL="https://github.com/AmerAlreyahi/lucidra"
out=[]
w=out.append
w("# Lucidra roadmap (mirror of the board)\n")
w("> **Source of truth:** once the GitHub Project \"Lucidra Roadmap\" exists, the board is the source of truth for status "
  "(PLAN.md §15.1). This file is a snapshot mirror for sessions that cannot read the board; refresh it when issues are added "
  "or closed. Status here is only `Backlog` (open) or `Done` (closed).\n")
w("Snapshot: 2026-12-06. Issues: " + f"{URL}/issues" + " · Milestones: " + f"{URL}/milestones\n")
w("## Board setup (manual, owner)\n")
w("The agent's session can only use GitHub's REST API, and Projects v2 (and pinning issues) need GraphQL, so these steps are manual. About 10 minutes.\n")
steps = [
 "**Create the project.** github.com → your avatar → *Your projects* → *New project* → template **Board** → name **Lucidra Roadmap** → *Create project*. Then project ⋯ → *Settings* → *Danger zone*/*Visibility* → **Private** (the default for new user projects; confirm it).",
 "**Board view only.** If a *Table* (or *Roadmap*) view tab exists next to *Board*, open its tab menu (▾) → *Delete view*. Keep only the Board view.",
 "**Status columns.** In the Board view, the columns come from the built-in *Status* field. Project ⋯ → *Settings* → *Fields* → **Status** → set the options, in this order: `Backlog`, `Ready`, `In progress`, `In review`, `Done` (rename `Todo` → `Backlog`, add `Ready` and `In review`, keep `In progress` and `Done`; drag to reorder). Optionally set the board's column limit for `In progress`.",
 "**Custom fields** (Settings → Fields → *New field* → *Single select*):\n"
 "   - `Version`: `v0.0 Design`, `v0.1`, `v0.2`, `v0.3`, `v0.4`, `v0.5`, `v0.6`, `v0.7`, `v0.8` (as in PLAN.md §15.1). The milestones also include `v0.0.x — Spikes` and `v1.0 — Stable`, so add the options `v0.0.x Spikes` and `v1.0` too, giving every milestone a Version value\n"
 "   - `Area`: `design`, `viewer`, `player`, `library`, `organise`, `sources`, `extensions`, `platform`, `release`, `infra`\n"
 "   - `Priority`: `P0`, `P1`, `P2`\n"
 "   - `Size`: `S`, `M`, `L`\n"
 "   The same values already exist as repo labels (`area:*`, `P0`–`P2`, `size:*`) and milestones, so the board can also be grouped/filtered by *Labels* and *Milestone* without filling the custom fields by hand.",
 "**Link the repo.** Open github.com/AmerAlreyahi/lucidra → *Projects* tab → *Link a project* → **Lucidra Roadmap**.",
 "**Bulk-add all issues.** Either (a) in the Board view, bottom of the `Backlog` column → *+ Add item* → type `#` → *Add item from repository* (or paste `repo:AmerAlreyahi/lucidra` in the search) → select all → *Add selected items*; or (b) Project ⋯ → *Workflows* → **Auto-add to project** → *Edit* → repository `AmerAlreyahi/lucidra`, filter `is:issue,pr` (full form `repo:AmerAlreyahi/lucidra is:issue,pr`) → *Save and turn on workflow*. Note: the built-in auto-add only catches items created or updated after it is turned on, so use (a) once for the existing issues. Closed issues (#33, #34) go to `Done`.",
 "**Fill fields / status.** Set `Status = Backlog` for open items (the default workflow *Item added to project* can do this), `Done` for closed ones. Set Version/Area/Priority/Size from each issue's milestone and labels (multi-select cards → bulk edit).",
 "**Optional: enable `.github/workflows/add-to-project.yml`.** It is a no-op until configured. Create a **classic** PAT with the `project` scope (github.com → Settings → Developer settings → Personal access tokens → Tokens (classic)). In the repo: Settings → *Secrets and variables* → *Actions* → *Secrets* → **New repository secret** `ADD_TO_PROJECT_PAT` = the token; *Variables* → **New repository variable** `LUCIDRA_PROJECT_URL` = `https://github.com/users/AmerAlreyahi/projects/<NUMBER>` (the number is in the project's URL). From then on every new or reopened issue and every new PR is added automatically.",
 "**Pin the design review issue.** Open [#32 Design review v0.0](" + URL + "/issues/32) → right sidebar *Pin issue* (needs GraphQL, so the agent cannot do it).",
]
for k,s in enumerate(steps,1):
    w(f"{k}. {s}")
w("\nOnce the board exists it is the **only** progress tracker (PLAN.md §15.1): move cards there; update this mirror when convenient.\n")
w("## Labels\n")
w("`area:design` `area:viewer` `area:player` `area:library` `area:organise` `area:sources` `area:extensions` `area:platform` `area:release` `area:infra` · `P0` `P1` `P2` · `size:S` `size:M` `size:L` · `epic` `spike` `design-review`\n")
for title,_ in MILESTONES:
    m=ms[title]
    w(f"## {title}\n")
    w(f"Milestone: {m['html_url']}\n")
    w(m['description'].split("\n---\n_Generated by")[0].strip()+"\n")
    w("| # | Title | Area | Priority | Size | Status |")
    w("|---|---|---|---|---|---|")
    rows=sorted([i for i in issues if i["milestone"] and i["milestone"]["title"]==title], key=lambda i:i["number"])
    for i in rows:
        L=[l["name"] for l in i["labels"]]
        area=next((l[5:] for l in L if l.startswith("area:")),"—")
        pr=next((l for l in L if l in("P0","P1","P2")),"—")
        sz=next((l[5:] for l in L if l.startswith("size:")),"—")
        tags=[l for l in L if l in ("epic","spike","design-review")]
        t=i["title"].replace("|","\\|") + (" " + " ".join(f"`{x}`" for x in tags) if tags else "")
        st="Done" if i["state"]=="closed" else "Backlog"
        w(f"| [{i['number']}]({URL}/issues/{i['number']}) | {t} | {area} | {pr} | {sz} | {st} |")
    w("")
open(sys.argv[1],"w").write("\n".join(out))
