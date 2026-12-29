// Cadifai 3D-CAD: holder samtalen som hele flaten, og utfører det
// tjeneren ber om i Zoo Code. Hentet fra Blogeditor
// (hugr/oppstart-extension) og prøvd mot Zoo Code 3.98.3.
//
//   1. Samtalen med Zoo Code er hele flaten. Alt annet som åpner seg, lukkes.
//   2. Tjeneren legger kommandoer som filer i $CADIFAI_HJEM/kommando/. De
//      utføres her, fordi bare en utvidelse kan snakke med Zoo Code.
//   3. Samtalen som står i ruten, meldes i $CADIFAI_HJEM/samtale.json, og
//      til knappene over skrivefeltet (hugr/blankt-ui.py).
//
// Hver kontakt har sin egen code-server (tjener/src/okt.rs), så mappene
// her gjelder bare den kontakten.
const vscode = require("vscode");
const fs = require("fs");
const path = require("path");

const HJEM = process.env.CADIFAI_HJEM || path.join(process.env.HOME || "/tmp", ".cadifai");
const KOMMANDO = path.join(HJEM, "kommando");
const VINDU = path.join(HJEM, "vindu");
const SAMTALE = path.join(HJEM, "samtale.json");
const MEG = `${Date.now()}-${process.pid}`;

const vent = (ms) => new Promise((r) => setTimeout(r, ms));

// --- Samtalen er hele flaten ---------------------------------------------
const ZOO_DIFF = "cline-diff";
const DIFF_FRIST_MS = 30_000;
const BORTE_FRIST_MS = 4_000;

const alleFaner = () => vscode.window.tabGroups.all.flatMap((g) => g.tabs);
const erSamtale = (t) => t.input instanceof vscode.TabInputWebview;
const erZooDiff = (t) => t.input instanceof vscode.TabInputTextDiff && t.input.original.scheme === ZOO_DIFF;

let diffSett = 0;
let samtaleBorte = 0;
let rydder = false;

async function holdSamtalenFremme(straks = false) {
  if (rydder || !erNyesteVindu()) return false;
  const andre = alleFaner().filter((t) => !erSamtale(t));
  if (!straks && andre.some(erZooDiff)) {
    diffSett = diffSett || Date.now();
    if (Date.now() - diffSett < DIFF_FRIST_MS) return false;
  }
  diffSett = 0;
  // Zoo Code lukker selv fanen og åpner en ny når et oppdrag starter.
  // Samtalen åpnes derfor først når den har vært borte en stund.
  const borte = !alleFaner().some(erSamtale);
  samtaleBorte = borte ? samtaleBorte || Date.now() : 0;
  const mangler = borte && (straks || Date.now() - samtaleBorte >= BORTE_FRIST_MS);
  if (andre.length === 0 && !mangler) return false;
  rydder = true;
  try {
    // Økten har ingen filer, så en ulagret fane er aldri noe å ta vare på.
    for (const t of andre.filter((t) => t.isDirty)) {
      const fil = t.input && (t.input.uri || t.input.modified);
      if (!fil) continue;
      try {
        await vscode.window.showTextDocument(fil, { preview: false, preserveFocus: false });
        await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor");
      } catch (_) {}
    }
    const igjen = alleFaner().filter((t) => !erSamtale(t) && !t.isDirty);
    if (igjen.length > 0) await vscode.window.tabGroups.close(igjen, true).then(undefined, () => {});
    if (mangler) await vscode.commands.executeCommand("zoo-code.openInNewTab");
  } finally {
    rydder = false;
  }
  return true;
}

async function ryddLayout() {
  for (const k of ["workbench.action.editorLayoutSingle", "workbench.action.closeSidebar", "workbench.action.closePanel", "workbench.action.closeAuxiliaryBar"]) {
    try {
      await vscode.commands.executeCommand(k);
    } catch (_) {}
  }
}

function startFanevakt() {
  let venter = null;
  const snart = () => {
    clearTimeout(venter);
    venter = setTimeout(async () => {
      try {
        if (await holdSamtalenFremme()) await ryddLayout();
      } catch (_) {}
    }, 1000);
  };
  vscode.window.tabGroups.onDidChangeTabs(snart);
  setInterval(snart, 5_000);
}

// --- Zoo Code -------------------------------------------------------------
// Zoo Code svarer ikke alltid: et kall mot en flate som ikke er lastet,
// blir hengende. Uten en frist ville én kommando stoppet alle de neste.
function medFrist(lofte, ms, hva) {
  let timer;
  const frist = new Promise((_, avvis) => {
    timer = setTimeout(() => avvis(new Error(`${hva} svarte ikke på ${Math.round(ms / 1000)} sekunder`)), ms);
  });
  return Promise.race([lofte, frist]).finally(() => clearTimeout(timer));
}

// code-server lar utvidelsene til et vindu som er lastet på nytt, leve
// videre en stund. Bare det nyeste vinduet utfører noe.
function erNyesteVindu() {
  try {
    return fs.readFileSync(VINDU, "utf8") === MEG;
  } catch (_) {
    return false;
  }
}

// Sant når et nyere vindu har tatt over. Kan fila ikke leses, vet vi det ikke.
function erAvlost() {
  try {
    const nyeste = fs.readFileSync(VINDU, "utf8");
    return nyeste !== "" && nyeste !== MEG;
  } catch (_) {
    return false;
  }
}

async function zooApi() {
  const ext = vscode.extensions.all.find((e) => /\.zoo-code$/i.test(e.id));
  if (!ext) return null;
  if (!ext.isActive) {
    try {
      await ext.activate();
    } catch (_) {
      return null;
    }
  }
  return ext.exports || null;
}

// Samtalen går i en fane med egen tilstand. Det Zoo Code eksporterer, er
// sidestolpen, og fanen nås gjennom klassen til sidestolpen.
async function ruten() {
  const api = await zooApi();
  const side = api && api.sidebarProvider;
  if (!side) return null;
  const Klasse = side.constructor;
  try {
    const synlig = typeof Klasse.getVisibleInstance === "function" && Klasse.getVisibleInstance();
    if (synlig) return synlig;
  } catch (_) {}
  try {
    const alle = typeof Klasse.getAllInstances === "function" ? Klasse.getAllInstances() : [];
    return alle.find((p) => p !== side) || side;
  } catch (_) {
    return side;
  }
}

const lager = () => vscode.workspace.getConfiguration("zoo-code").get("customStoragePath", "");

// --- Samtalen som står i ruten ----------------------------------------------
function historikk(id) {
  try {
    return JSON.parse(fs.readFileSync(path.join(lager(), "tasks", id, "history_item.json"), "utf8"));
  } catch (_) {
    return null;
  }
}

// En deloppgave vet ikke alltid selv hvilken samtale den hører til.
function rotTil(oppgave) {
  let id = oppgave.rootTaskId || (oppgave.rootTask && oppgave.rootTask.taskId) || oppgave.parentTaskId || oppgave.taskId;
  for (let i = 0; i < 50; i++) {
    const h = historikk(id);
    const opp = h && (h.rootTaskId || h.parentTaskId);
    if (!opp || opp === id || !historikk(opp)) break;
    id = opp;
  }
  return id;
}

let samtaleMeldt = "";
let samtaleSendt = { tekst: "", tid: 0 };

async function meldSamtalen() {
  if (!erNyesteVindu()) return;
  const p = await ruten();
  if (!p || typeof p.getCurrentTask !== "function") return;
  let samtale = { id: null, naa: null, rot: null };
  const oppgave = p.getCurrentTask();
  if (oppgave && oppgave.taskId) {
    const naa = oppgave._taskMode || oppgave.taskMode || null;
    const rotId = rotTil(oppgave);
    const rot = rotId === oppgave.taskId ? naa : (historikk(rotId) || {}).mode || naa;
    samtale = { id: rotId, naa, rot };
  }
  const tekst = JSON.stringify(samtale);
  if (tekst !== samtaleMeldt) {
    fs.writeFileSync(SAMTALE + ".tmp", tekst);
    fs.renameSync(SAMTALE + ".tmp", SAMTALE);
    samtaleMeldt = tekst;
  }
  // Knappene får den på nytt hvert tredje sekund, så en flate som er
  // lastet på nytt, også får den.
  if (tekst === samtaleSendt.tekst && Date.now() - samtaleSendt.tid < 3000) return;
  if (typeof p.postMessageToWebview === "function") await p.postMessageToWebview({ type: "cadifaiSamtale", samtale });
  samtaleSendt = { tekst, tid: Date.now() };
}

// Verktøyene går til fanen kunden bruker, og den kan vise et annet
// prosjekt. En agent i et vindu som er avløst, får derfor ikke fortsette.
// Samtalen ligger i historikken og kan åpnes i den nye fanen.
let sagtFra = false;
async function slippSamtalen() {
  const p = await ruten();
  if (!p || typeof p.getCurrentTask !== "function" || typeof p.clearTask !== "function") return;
  if (p.getCurrentTask()) {
    await p.clearTask();
    if (typeof p.postStateToWebview === "function") await p.postStateToWebview();
  }
  if (sagtFra) return;
  sagtFra = true;
  vscode.window.showWarningMessage("Samtalen er åpnet i en nyere fane. Last denne siden på nytt for å bruke agentene her.");
}

// --- Kommandoene fra tjeneren -------------------------------------------------
//   { "kommando": "ny" }                          avbryt, og vis en tom samtale
//   { "kommando": "aapne", "id": "…" }            vis en samtale fra historikken
//   { "kommando": "slett_samtale", "id": "…" }    slett en samtale og deloppgavene
//   { "kommando": "oppdrag", "tekst": "…", "modus": "…" }   start en ny samtale
//   { "kommando": "tilstand" }                    det som gjelder i Zoo Code nå
async function ny() {
  const p = await ruten();
  const oppgave = p && typeof p.getCurrentTask === "function" ? p.getCurrentTask() : null;
  if (oppgave && p && typeof p.cancelTask === "function") {
    try {
      await medFrist(p.cancelTask(), 5000, "Avbruddet");
    } catch (_) {}
  }
  await vscode.commands.executeCommand("zoo-code.plusButtonClicked");
  await vent(500);
  await meldSamtalen();
  return { ok: true };
}

async function aapne(id) {
  const p = await ruten();
  if (!p || typeof p.showTaskWithId !== "function") return { ok: false, feil: "Zoo Code har ikke showTaskWithId" };
  await p.showTaskWithId(id);
  await meldSamtalen();
  return { ok: true };
}

async function slettSamtale(id) {
  const p = await ruten();
  if (!p || typeof p.deleteTaskWithId !== "function") return { ok: false, feil: "Zoo Code har ikke deleteTaskWithId" };
  await p.deleteTaskWithId(id, true);
  if (typeof p.postStateToWebview === "function") await p.postStateToWebview();
  await meldSamtalen();
  return { ok: true };
}

async function oppdrag(tekst, modus) {
  const api = await zooApi();
  if (!api || !api.startNewTask) return { ok: false, feil: "Zoo Code har ikke startNewTask" };
  const id = await api.startNewTask({ configuration: { mode: modus, currentApiConfigName: modus }, text: tekst, newTab: true });
  await vent(1000);
  await ryddLayout();
  return { ok: true, id };
}

async function tilstand() {
  const api = await zooApi();
  if (!api) return { ok: false, feil: "Zoo Code svarer ikke" };
  const c = api.getConfiguration();
  return {
    ok: true,
    modus: c.mode,
    profil: c.currentApiConfigName,
    modell: c.openAiModelId,
    tak_kall: c.allowedMaxRequests,
    moduser: (c.customModes || []).map((m) => m.slug),
    godkjenner: { mcp: c.alwaysAllowMcp, lese: c.alwaysAllowReadOnly, skrive: c.alwaysAllowWrite, kjore: c.alwaysAllowExecute },
  };
}

async function utfor(k) {
  if (k.kommando === "ny") return ny();
  if (k.kommando === "tilstand") return tilstand();
  if (k.kommando === "aapne" && typeof k.id === "string") return aapne(k.id);
  if (k.kommando === "slett_samtale" && typeof k.id === "string") return slettSamtale(k.id);
  if (k.kommando === "oppdrag" && typeof k.tekst === "string" && k.tekst.trim()) return oppdrag(k.tekst, k.modus);
  return { ok: false, feil: "ukjent kommando" };
}

// Tjeneren venter litt lenger enn dette (okt.rs, kommando).
const KOMMANDO_FRIST_MS = 20_000;

function startKommandovakt() {
  let opptatt = false;
  setInterval(async () => {
    if (opptatt) return;
    opptatt = true;
    try {
      if (erAvlost()) return await medFrist(slippSamtalen(), 5000, "Zoo Code");
      if (!erNyesteVindu()) return;
      let navn = [];
      try {
        navn = fs.readdirSync(KOMMANDO).filter((n) => n.endsWith(".json")).sort();
      } catch (_) {}
      for (const n of navn) {
        const sti = path.join(KOMMANDO, n);
        let k = null;
        try {
          k = JSON.parse(fs.readFileSync(sti, "utf8"));
        } catch (_) {}
        try {
          fs.unlinkSync(sti);
        } catch (_) {}
        let svar;
        try {
          svar = k ? await medFrist(utfor(k), KOMMANDO_FRIST_MS, "Zoo Code") : { ok: false, feil: "kommandoen lot seg ikke lese" };
        } catch (e) {
          svar = { ok: false, feil: String(e && e.message ? e.message : e) };
        }
        try {
          const ut = sti.replace(/\.json$/, ".svar");
          fs.writeFileSync(ut + ".tmp", JSON.stringify(svar));
          fs.renameSync(ut + ".tmp", ut);
        } catch (_) {}
      }
      await medFrist(meldSamtalen(), 5000, "Zoo Code");
    } catch (_) {
      /* prøves igjen i neste runde */
    } finally {
      opptatt = false;
    }
  }, 400);
}

function activate() {
  const start = async () => {
    try {
      await holdSamtalenFremme(true);
      await ryddLayout();
    } catch (_) {}
  };
  try {
    fs.mkdirSync(KOMMANDO, { recursive: true });
    fs.writeFileSync(VINDU, MEG);
  } catch (_) {}
  setTimeout(start, 1200);
  setTimeout(start, 5000); // andre runde når alt er lastet
  setTimeout(startFanevakt, 6000);
  startKommandovakt();
}

function deactivate() {}

module.exports = { activate, deactivate };
