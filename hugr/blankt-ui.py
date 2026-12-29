#!/usr/bin/env python3
"""Det blanke UI-et: kunden ser samtalen med agenten og ingenting annet.

Kjøres én gang, når imaget bygges. Hver endring må treffe: treffer den
ikke, feiler bygget med navnet på endringen. Da er Zoo Code eller
code-server oppgradert, og endringen må ses over på nytt.

Hentet fra Blogeditor (hugr/blankt-ui.py) og lagt over på Cadify-profilen
(norm «web-profil»). Fargene kommer fra `workbench.colorCustomizations`
(tjener/src/okt.rs), så her brukes bare variablene til VS Code.

Bruk: blankt-ui.py <mappen til Zoo Code-utvidelsen> <workbench.html> <ut.json> <agenter.json>

I <ut.json> skrives id-en til kunngjøringen i denne utgaven av Zoo Code,
som ellers dekker flaten ved første start.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

MERKE = "CADIFAI-BLANKT-UI"

WORKBENCH_CSS = f"""<style>/* {MERKE} */
.monaco-workbench .part.titlebar {{ opacity: 0 !important; pointer-events: none !important; }}
.monaco-workbench .notifications-toasts {{ display: none !important; }}
.monaco-workbench .part.panel {{ display: none !important; }}
.monaco-workbench .part.editor .title .tab .tab-actions {{ display: none !important; }}
.monaco-workbench .part.editor .title-actions .codicon-split-horizontal,
.monaco-workbench .part.editor .title-actions .codicon-close,
.monaco-workbench .part.editor .title-actions .codicon-toolbar-more {{ display: none !important; }}
</style>"""

ZOO_CSS = f"""
/* {MERKE} */
/* Introblokken beholder plassen sin, så skrivefeltet står nederst. */
div.flex.flex-col.h-full.p-6.min-h-0.overflow-y-auto.gap-4.relative {{ visibility: hidden !important; }}
/* Linjen med modus, modellprofil og automatisk godkjenning. Agenten
   velges med knappene over skrivefeltet. */
div:has(> [data-testid="mode-selector-root"]),
div:has(> div > [data-testid="mode-selector-root"]),
div:has(> div > [data-testid="mode-selector-trigger"]) {{ display: none !important; }}
/* Bildeknappen åpner fildialogen til VS Code, som ikke kan lukkes her. */
button[aria-label="Add images to message"],
div.z-30.flex.flex-col.items-center.gap-0 {{ display: none !important; }}
/* Sjekkpunkter er slått av. */
[data-testid="checkpoint-menu-container"] {{ display: none !important; }}
div:has(> [data-testid="highlight-layer"]) {{
  border: 1px solid var(--vscode-input-border) !important;
  border-radius: 4px;
}}
div:has(> [data-testid="highlight-layer"]):focus-within {{ border-color: var(--vscode-focusBorder) !important; }}
/* Knappene for agentene (AGENT_JS under). */
#cadifai-agenter {{ padding: 8px 0 4px; }}
#cadifai-agenter .knapper {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(82px, 1fr)); gap: 4px; }}
#cadifai-agenter .om {{ padding: 5px 2px 0; font-size: 11px; line-height: 1.35; color: var(--vscode-descriptionForeground); }}
#cadifai-agenter button {{
  min-width: 0; padding: 6px 4px; border-radius: 4px; cursor: pointer;
  font: 600 11px/1.2 'Montserrat', 'Segoe UI', system-ui, sans-serif;
  color: var(--vscode-button-secondaryForeground); background: var(--vscode-button-secondaryBackground);
  border: 1px solid var(--vscode-input-border); white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
}}
#cadifai-agenter button:hover {{ background: var(--vscode-button-secondaryHoverBackground); }}
#cadifai-agenter button:focus-visible {{ outline: 2px solid var(--vscode-focusBorder); outline-offset: 1px; }}
#cadifai-agenter button.valgt {{ border-color: var(--vscode-focusBorder); box-shadow: inset 0 -2px 0 var(--vscode-focusBorder); }}
"""

# acquireVsCodeApi kan bare kalles én gang. Det første som kjøres i
# bygget, gjør at kallet gir det samme svaret hver gang, så knappene kan
# sende med det samme API-et som Zoo Code.
AGENT_JS_FORAN = "(()=>{const a=globalThis.acquireVsCodeApi;if(typeof a===\"function\"){let v;globalThis.acquireVsCodeApi=()=>v||(v=a())}})();\n"

# Én knapp per agent. Den valgte har rammen, og Enter sender til den.
# Uten et valg er det Dirigent.
#
# Spør en agent kunden om noe, kan spørsmålet komme fra en deloppgave
# (Plate spør om K-faktoren) mens kunden startet hos Dirigent. Enter skal
# da svare i samtalen, ikke starte en ny. Utvidelsen melder derfor både
# agenten som arbeider nå, og agenten samtalen startet hos
# (meldingen «cadifaiSamtale»), og begge regnes som den samme samtalen.
AGENT_JS = r"""
;(() => {
  const AGENTER = __AGENTER__;
  const DIRIGENT = __DIRIGENT__;
  const INTRO = "div.flex.flex-col.h-full.p-6.min-h-0.overflow-y-auto.gap-4.relative";
  let samtale = { id: null, naa: null, rot: null };
  let valgt = DIRIGENT;
  const agent = (modus) => AGENTER.find((a) => a.modus === modus) || null;
  const api = () => (typeof acquireVsCodeApi === "function" ? acquireVsCodeApi() : null);
  const felt = () => document.querySelector(".chat-text-area textarea");
  const tom = () => !!document.querySelector(INTRO);
  function settVerdi(ta, verdi) {
    const sett = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set;
    sett.call(ta, verdi);
    ta.dispatchEvent(new Event("input", { bubbles: true }));
  }
  function start(a, tekst) {
    const v = api();
    if (!v) return;
    settVerdi(felt(), "");
    samtale = { id: null, naa: a.modus, rot: a.modus };
    const ny = () => v.postMessage({ type: "newTask", text: tekst, images: [], taskConfiguration: { mode: a.modus, currentApiConfigName: a.modus } });
    if (tom()) return ny();
    // Zoo Code bytter profilen før den lukker samtalen i ruten, og den
    // samtalen får da den nye profilen. Lukk den først.
    v.postMessage({ type: "clearTask" });
    const slutt = Date.now() + 5000;
    const vent = () => (tom() || Date.now() > slutt ? ny() : setTimeout(vent, 50));
    vent();
  }
  const iSamtalen = () => !tom() && (valgt === samtale.rot || valgt === samtale.naa);
  // Et trykk velger agenten. Teksten i feltet sendes med Enter.
  function trykk(a) {
    valgt = a.modus;
    oppdater();
    const ta = felt();
    if (ta) ta.focus();
  }
  // Svarer true når Zoo Code skal sende selv, i samtalen som står i ruten.
  function sendValgt() {
    if (iSamtalen()) return true;
    const a = agent(valgt) || agent(DIRIGENT);
    const ta = felt();
    const tekst = ta ? ta.value.trim() : "";
    if (tekst) start(a, tekst);
    return false;
  }
  function oppdater() {
    const r = document.getElementById("cadifai-agenter");
    if (!r) return;
    for (const k of r.querySelectorAll("button")) {
      const her = k.dataset.modus === valgt;
      k.classList.toggle("valgt", her);
      k.setAttribute("aria-pressed", String(her));
    }
    const a = agent(valgt) || agent(DIRIGENT);
    const naa = agent(samtale.naa);
    let om = a.navn + ": " + a.gjor;
    if (iSamtalen()) om = naa && naa.modus !== a.modus ? naa.navn + " arbeider for " + a.navn + ". Enter svarer i samtalen." : "Enter svarer i samtalen med " + a.navn + ".";
    else if (!tom()) om = "Enter starter en ny samtale med " + a.navn + ".";
    const linje = r.querySelector(".om");
    if (linje.textContent !== om) linje.textContent = om;
  }
  function sikre() {
    for (const b of document.querySelectorAll("button")) {
      if (b.textContent.trim() === "Start New Task" && b.style.display !== "none") b.style.display = "none";
    }
    const ta = felt();
    const boks = ta && ta.closest(".chat-text-area");
    const linje = boks && boks.parentElement && boks.parentElement.parentElement;
    if (!linje) return;
    if (linje.querySelector("#cadifai-agenter")) return oppdater();
    const r = document.createElement("div");
    r.id = "cadifai-agenter";
    r.setAttribute("data-test", "agentknapper");
    const knapper = document.createElement("div");
    knapper.className = "knapper";
    knapper.setAttribute("role", "group");
    knapper.setAttribute("aria-label", "Velg agent");
    const om = document.createElement("div");
    om.className = "om";
    om.setAttribute("aria-live", "polite");
    r.append(knapper, om);
    for (const a of AGENTER) {
      const k = document.createElement("button");
      k.type = "button";
      k.textContent = a.navn;
      k.title = a.gjor;
      k.dataset.modus = a.modus;
      k.setAttribute("data-test", "agent-" + a.modus);
      k.addEventListener("mousedown", (e) => e.preventDefault());
      k.addEventListener("click", () => trykk(a));
      knapper.appendChild(k);
    }
    linje.insertBefore(r, linje.firstChild);
    oppdater();
  }
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.shiftKey || e.isComposing) return;
    if (!(e.target instanceof HTMLTextAreaElement) || !e.target.closest(".chat-text-area")) return;
    if (sendValgt()) return;
    e.preventDefault();
    e.stopImmediatePropagation();
  }, true);
  document.addEventListener("click", (e) => {
    const b = e.target instanceof Element ? e.target.closest("button[aria-label]") : null;
    if (!b || !/^Press .* to send$/.test(b.getAttribute("aria-label"))) return;
    if (sendValgt()) return;
    e.preventDefault();
    e.stopImmediatePropagation();
  }, true);
  window.addEventListener("message", (e) => {
    if (!e.data || e.data.type !== "cadifaiSamtale") return;
    const ny = e.data.samtale || { id: null, naa: null, rot: null };
    // En annen samtale i ruten velger agenten den startet hos. Den samme
    // meldes hvert tredje sekund, og overstyrer ikke et trykk.
    if (ny.id !== samtale.id && ny.id && agent(ny.rot)) valgt = ny.rot;
    samtale = ny;
    oppdater();
  });
  new MutationObserver(sikre).observe(document.documentElement, { childList: true, subtree: true });
  sikre();
})();
"""

ZOO_KREVER = [
    "flex flex-col h-full p-6 min-h-0 overflow-y-auto gap-4 relative",
    "mode-selector-root",
    "mode-selector-trigger",
    "Add images to message",
    "z-30 flex flex-col items-center gap-0",
    "checkpoint-menu-container",
    "highlight-layer",
    "chat-text-area",
    "Start New Task",
    "to send",
]

feil: list[str] = []


def bytt(tekst: str, navn: str, monster: str, nytt: str, regex: bool = False) -> str:
    """Bytter nøyaktig ett sted, og noterer en bom."""
    ut, antall = re.subn(monster, nytt, tekst) if regex else (tekst.replace(monster, nytt), tekst.count(monster))
    if antall != 1:
        feil.append(f"{navn}: ventet ett treff, fant {antall}")
        return tekst
    return ut


def workbench(sti: Path) -> None:
    t = sti.read_text(encoding="utf-8")
    if MERKE not in t:
        sti.write_text(bytt(t, "workbench.html", "</head>", WORKBENCH_CSS + "</head>"), encoding="utf-8")


def zoo_css(sti: Path) -> None:
    t = sti.read_text(encoding="utf-8")
    if MERKE not in t:
        sti.write_text(t + ZOO_CSS, encoding="utf-8")


def agentknapper(agenter: Path) -> str:
    f = json.loads(agenter.read_text(encoding="utf-8"))
    liste = [{"modus": a["modus"], "navn": a["navn"], "gjor": a["gjor"]} for a in f["agenter"]]
    if f["dirigent"] not in [a["modus"] for a in liste]:
        feil.append("agenter.json: dirigenten er ikke en av agentene")
    return AGENT_JS.replace("__AGENTER__", json.dumps(liste, ensure_ascii=False)).replace("__DIRIGENT__", json.dumps(f["dirigent"]))


def zoo_js(sti: Path, knapper: str) -> None:
    t = sti.read_text(encoding="utf-8")
    if MERKE in t:
        return
    for krav in ZOO_KREVER:
        if krav not in t:
            feil.append(f"index.js: fant ikke «{krav}»")
    # Norsk i skrivefeltet (norm «språk»), uten hintet om @ og /.
    t = bytt(t, "hint", r"=`\\n\(\$\{\w+\(`chat:addContext`\)\}[^;]*?\}\)`", "=``", regex=True)
    t = bytt(t, "placeholder oppgave", "`Type your task here...`", "`Beskriv det du vil ha laget eller endret \u2026`")
    t = bytt(t, "placeholder melding", "`Type a message...`", "`Skriv en melding \u2026`")
    t = bytt(t, "rader", "minRows:3,maxRows:15", "minRows:3,maxRows:14")
    sti.write_text(AGENT_JS_FORAN + t + knapper + f"\n/* {MERKE} */\n", encoding="utf-8")


def zoo_pakke(sti: Path) -> None:
    """Knappene over samtalen (innstillinger, markedsplass, eget vindu) er tatt ut."""
    p = json.loads(sti.read_text(encoding="utf-8"))
    if "editor/title" not in p["contributes"]["menus"]:
        feil.append("package.json: fant ikke editor/title")
    p["contributes"]["menus"]["editor/title"] = []
    sti.write_text(json.dumps(p, ensure_ascii=False, indent=2), encoding="utf-8")


def kunngjoring(zoo: Path) -> str:
    t = (zoo / "dist/extension.js").read_text(encoding="utf-8", errors="replace")
    if 'case"newTask"' not in t or "taskConfiguration)" not in t:
        feil.append("extension.js: «newTask» tar ikke imot taskConfiguration")
    treff = re.search(r'latestAnnouncementId\s*=\s*"([^"]+)"', t)
    if not treff:
        feil.append("extension.js: fant ikke latestAnnouncementId")
        return ""
    return treff.group(1)


def hoved(argv: list[str]) -> int:
    if len(argv) != 5:
        print(__doc__, file=sys.stderr)
        return 2
    zoo, wb = Path(argv[1]), Path(argv[2])
    Path(argv[3]).write_text(json.dumps({"kunngjoring": kunngjoring(zoo)}) + "\n", encoding="utf-8")
    workbench(wb)
    zoo_css(zoo / "webview-ui/build/assets/index.css")
    zoo_js(zoo / "webview-ui/build/assets/index.js", agentknapper(Path(argv[4])))
    zoo_pakke(zoo / "package.json")
    for f in feil:
        print(f"blankt-ui: {f}", file=sys.stderr)
    return 1 if feil else 0


if __name__ == "__main__":
    sys.exit(hoved(sys.argv))
