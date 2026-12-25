// Run with Playwright installed and CHROMIUM_PATH pointing to a Chromium binary.
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const path = require("node:path");
const { chromium } = require("playwright");

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
  try {
    const page = await browser.newPage({ viewport: { width: 1000, height: 650 } });
    page.setDefaultTimeout(8000);
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    const dist = path.resolve(__dirname, "../dist");
    // The page is served under the content policy of the app, so the report frame is tested as the app loads it.
    const csp = require("../desktop/tauri.conf.json").app.security.csp;
    await page.route("http://pharen-security.test/**", async route => {
      const name = new URL(route.request().url()).pathname.slice(1) || "index.html";
      const mime = { ".html":"text/html", ".js":"text/javascript", ".css":"text/css", ".svg":"image/svg+xml" };
      if (!mime[path.extname(name)]) return route.abort();
      await route.fulfill({ body:await fs.readFile(path.join(dist, name)), contentType:mime[path.extname(name)], headers:{"content-security-policy":csp} });
    });
    await page.addInitScript(catalog => {
      const projects=[],views={},installed=[];let polls=0,starts=0,before=0,codexOk=false,models=[];
      window.__TAURI__={core:{invoke:async (_,{project,command:c})=>{
        const active=projects.find(x=>x.id===project)||projects[0];
        const v=views[project];
        // The pentest runs in the background: it is finished at the second look.
        // First it prepares, at the second look it reports a step, at the third it is finished.
        // A second run stays running, so it can be left, found again and stopped.
        // The third run fails at the first look and leaves its session.
        if(c.action==="state"&&starts===3&&v?.scans[0]?.running&&!v.scans[0].progress?.session)v.scans=[{...v.scans[0],running:null,hits:null,progress:{session:"s1",client:"Codex",teile:2,secs:65,plan:[{t:"Anmeldung",d:"",s:"fertig",n:0},{t:"Zugriff",d:"",s:"offen",n:0}],found:[]}}];
        if(c.action==="state"){const s=v?.scans.find(s=>s.running);if(s&&polls===2)v.reports=[{id:1,title:"Pentest · Portal",count:2,at:"2026-01-01T10:30:00Z",modell:"gpt-test",tokens:1200,lauf:{schritte:1,tokens:1200,sekunden:65,tief:true,plan:[{t:"Anmeldung",d:"Login und Sitzungen",s:"fertig",n:1}]},umfang:["`app.py` gelesen"],endpunkte:[{methode:"GET",pfad:"/me",ort:"app.py:9",zugang:"Angemeldet",sicherheit:"In Ordnung",skalierung:"Gut",hinweis:""},{methode:"GET",pfad:"/orders",ort:"app.py:3",zugang:"Angemeldet",sicherheit:"Befund",skalierung:"Kritisch",hinweis:"Keine Seitenbegrenzung."}],owasp:[{kennung:"WSTG-ATHN",bereich:"Authentifizierung",status:"Geprüft",hinweis:"`app.py` gelesen."},{kennung:"WSTG-CONF",bereich:"Konfiguration",status:"Nur live prüfbar",hinweis:""}],abdeckung:[{gruppe:"Zugriff",klassen:["Sitzungen"]}]}];if(s)v.scans=[++polls>2&&!s.last_run?{...s,running:null,progress:null,last_run:"2026-01-01T10:30:00Z",hits:2}:{...s,progress:polls>1?{before,phase:"Prüfung",steps:1,endpoints:2,tokens:1200,model:"gpt-test",plan:[{t:"Anmeldung",d:"Login und Sitzungen",s:"läuft",n:1}],found:[{at:"2026-01-01T10:20:00Z",sev:"hoch",title:"Sitzung läuft nie ab",place:"app.py:3",step:"Anmeldung"}],lines:[{t:3,x:"rg -n auth app"}]}:null}]}
        // Claude Code has no token here; Codex is signed in once its login was asked for.
        if(c.action==="access")return {claude:{ok:false,text:"Kein Setup-Token gespeichert, in Claude Code nicht angemeldet"},codex:{ok:codexOk,text:codexOk?"Codex-Konto angemeldet":"Codex benötigt Anmeldung"}};
        if(c.action==="codex"){codexOk=c.login;return "Codex-Konto angemeldet"}
        if(c.action==="save_model"){models.push({client:c.client,name:c.name});return "Modell gespeichert"}
        if(c.action==="delete_model"){models=models.filter(m=>m.name!==c.name);return "Modell entfernt"}
        if(c.action==="part_report"){v.reports=[{id:9,title:"Pentest · Portal · Zwischenbericht",count:0,at:"2026-01-01T11:00:00Z",modell:"gpt-test",tokens:600},...(v.reports||[])];return "Pentest · Zwischenbericht · 0 Befunde"}
        if(c.action==="stop_scan"){v.scans=[{...v.scans[0],running:null,progress:null}];return "Pentest abgebrochen"}
        if(c.action==="profile"){active.provider=c.provider;active.model=c.model;return "Zugang gespeichert"}
        if(c.action==="save_text"){window.saved=c;return "Datei gespeichert"}
        if(c.action==="fix"){window.fixed=c;return c.client+" im Terminal gestartet"}
        if(c.action==="state")return {runs:(v?.scans||[]).filter(s=>s.running).map(s=>({p:active.id,project:active.name,id:s.id,name:s.name,running:s.running,progress:s.progress})),catalog,installed,models,languages:["JavaScript","Python"],projects,project:active,skills:[],issues:[],agents:[],scans:[],reports:[],events:[],tools:[{name:"Ruff",version:"0.15.16",description:"Python prüfen.",available:true}],toolRuns:[],trafficCount:0,sightings:[],...views[active?.id],library:[{id:"js.eval",title:"Dynamische Auswertung",severity:"Mittel",engine:"Integriert",detail:"Direkter eval-Aufruf."},{id:"ruff.security",name:"Python-Sicherheitsregeln",engine:"Ruff",detail:"Python statisch prüfen."},{id:"gitleaks.secrets",name:"Secrets im Quellbaum",engine:"Gitleaks",detail:"Zugangsdaten prüfen."},...(views[active?.id]?.rules??[]),...installed.map(id=>({id:"oss."+id,package:id,engine:"ShellCheck",name:"ShellCheck",detail:"Shell-Skripte prüfen",available:true}))]};
        if(c.action==="install_tool"){if(c.id!=="shellcheck")throw Error("Paket unbekannt");installed.push(c.id);return "ShellCheck installiert"}
        if(c.action==="recommend")return ["Ruff"];
        if(c.action==="create"){const id=projects.length+1;projects.push({id,name:c.name,provider:"Offline",model:"",skip:true});views[id]={skills:[],issues:[],agents:[],scans:[],reports:[]};return id}
        // The folder dialog is closed without a choice while the project is created; later it picks the fixture.
        if(c.action==="root"){if(active.skip){active.skip=false;return null}active.root="/fixture";return "Ordner gewählt"}
        if(c.action==="setup"){
          if(!active.root||!c.zone)throw Error("Einrichten "+JSON.stringify(c));
          active.provider=c.provider;v.agents=[{id:1,name:"Backend (Django)",skills:["ruff.security"]}];
          v.scans=[{id:1,name:"Pentest",kind:"pentest",client:c.provider,agents:[1],days:"",at:"07:00",zone:c.zone},{id:2,name:"Wöchentliches Code-Review",agents:[1],days:"1",at:"07:00",zone:c.zone}];
          return "Eingerichtet · 1 Agents · 2 neue Prüfungen · "+c.provider;
        }
        if(c.action==="rename"){if(projects.some(x=>x!==active&&x.name===c.name))throw "Ein Projekt mit diesem Namen gibt es schon";active.name=c.name;return "Projekt umbenannt"}
        if(c.action==="delete"){projects.splice(projects.indexOf(active),1);delete views[active.id];return "Projekt gelöscht"}
        if(c.action==="run_tool"){assertTool(c.name);v.events=[{at:"2026-01-01T10:00:00Z",label:"Ruff · Prüfung abgeschlossen"}];v.toolRuns=[{name:c.name,at:v.events[0].at,hits:0,detail:"1 Datei geprüft"}];return v.events[0].label}
        function assertTool(name){if(!["Ruff","skill:ruff.security","profile:Python-Review"].includes(name))throw Error("Tool unbekannt")}
        if(c.action==="save_rule"){
          const key="ast.custom.1";
          if(!v.skills.includes(key))v.skills.push(key);
          v.rules=[{id:key,ruleId:1,name:c.name,input:c.language,detail:c.pattern,engine:"ast-grep",available:true}];
          return key;
        }
        if(c.action==="add_skill"){v.skills.push(c.key);return null}
        if(c.action==="save_agent"){v.skills=[...new Set([...v.skills,...c.skills])];v.agents.push({id:v.agents.length+1,name:c.name,skills:c.skills});return v.agents.length}
        if(c.action==="save_scan"){
          if(c.kind==="pentest"){
            // An own check is a pentest with a brief; only it brings agents along here.
            if(c.days||(!c.focus&&c.agents.length)||!["Claude Code","Codex"].includes(c.client)||typeof c.model!=="string"||typeof c.team!=="number")throw Error("Pentest-Eingabe "+JSON.stringify(c));
            window.team=c.team;v.scans=[{id:2,team:c.team,name:c.name,agents:c.agents,days:"",at:c.at,zone:c.zone,kind:"pentest",client:c.client,model:c.model,focus:c.focus,deep:c.deep,running:null}];return 2;
          }
          if(c.days!=="1"||c.at!=="07:00"||String(c.agents)!=="1"||!c.zone||c.client||c.focus)throw Error("Scan-Eingabe "+JSON.stringify(c));
          v.scans=[{id:1,name:c.name,agents:c.agents,days:c.days,at:c.at,zone:c.zone,next:"2026-01-05T06:00:00Z"}];return 1;
        }
        if(c.action==="run_scan"&&v.scans[0].kind){
          if(v.scans[0].client!=="Codex")throw Error("Claude Code ist nicht angemeldet");
          if(typeof c.fresh!=="boolean")throw Error("fresh fehlt");
          const on=!c.fresh&&v.scans[0].progress?.session;before=on?v.scans[0].progress.secs:0;
          polls=0;starts++;v.scans[0].running=new Date().toISOString();return on?"Pentest wird fortgesetzt":"Pentest gestartet";
        }
        if(c.action==="run_scan"){Object.assign(v.scans[0],{last_run:"2026-01-01T10:00:00Z",hits:3});return "Woche · 1 Dateien geprüft · 3 Treffer"}
        if(c.action==="delete_scan"){v.scans=[];return "Scan gelöscht"}
        if(c.action==="traffic_load")return [{method:"GET",origin:"https://portal.invalid",path:"/api/status/",n:6,ms:40,p95:40,errors:0,sum:240,share:100,every:3000}];
        if(c.action==="traffic_page")return {rows:[{id:1,origin:"https://portal.invalid",path:"/login",method:"GET",status:200,ms:4,at:"2026-01-01T12:00:00Z"}],total:1,offset:0};
        if(c.action==="add_issue"){v.scans=[{id:7,name:"Nachtlauf",agents:[],days:"1",at:"07:00",zone:"UTC",last_run:"2026-01-01T12:00:00Z",hits:1},{id:8,name:"Leerlauf",agents:[],days:"1",at:"07:00",zone:"UTC",last_run:"2026-01-01T13:00:00Z",hits:0}];v.sightings=[{key:"abc",scan:7,at:"2026-01-01T12:00:00Z"}];v.issues.push({key:"abc",id:"I-1",titel:c.title,schweregrad:c.severity,quelle:c.source,evidenz:c.evidence,zustand:"Zur Sichtung",bericht:"Manuelle Prüfung",gefunden:"2026-01-01T12:00:00Z",massnahme:"",nachtest:"",stage:"",note:""});return "abc"}
        if(c.action==="finding")return null;
        if(c.action==="stage"){Object.assign(v.issues[0],{stage:c.stage,note:c.note});return "Triage gespeichert"}
        if(c.action==="report")return "<main><a href='#ziel'>Zum Ziel</a><h2 id='ziel'>Befunde im Detail</h2></main>";
        throw Error(c.action);
      }}};
    },JSON.parse(await fs.readFile(path.join(__dirname,"../data/security-catalog.json"),"utf8")));
    await page.goto("http://pharen-security.test/");
    const click=async name=>page.getByRole("button",{name,exact:true}).click();
    const nav=name=>page.locator('aside').getByRole("button",{name,exact:true}).click();
    // Agents, skills, tools and traffic are reached through Einstellungen.
    const part=async key=>{await nav("Einstellungen");await page.locator('#content [data-page="'+key+'"]').click()};
    const content=page.locator("#content");
    // The rarer actions of a page wait behind "Mehr".
    const more=async name=>{await content.locator(".more>summary").click();await content.locator(".more-menu").getByRole("button",{name,exact:true}).click()};
    const sheet=page.locator("#sheet");
    assert.equal(await page.title(),"Pharen Security");
    await page.waitForFunction(()=>document.querySelector("img.mark")?.naturalWidth>0);
    assert.deepEqual(await page.locator("aside [data-page]").allTextContents(),["Übersicht","Prüfungen","Befunde","Berichte","Einstellungen"]);
    await click("Projekt anlegen");
    await sheet.getByLabel("Name",{exact:true}).fill("Portal");
    // A project is a name; who checks is decided with each check.
    assert.equal(await sheet.locator("input,select").count(),1);
    await sheet.locator("input").press("Enter");
    // Without a folder the project lands on its checks, which offer to set them up.
    await content.getByRole("button",{name:"Prüfungen einrichten",exact:true}).waitFor();
    // Nothing starts from the overview: one way on, to the checks.
    await nav("Übersicht");await page.getByText("Noch keine Prüfungen",{exact:true}).waitFor();
    // An empty page shows its picture, loaded from the app itself.
    await page.waitForFunction(()=>document.querySelector(".blank img.art")?.naturalWidth>0);
    assert.equal(await content.getByRole("button").count(),1);
    await part("tools");assert.equal(await page.locator("#crumb").textContent(),"Einstellungen · Tools");await page.locator("[data-tool]").click();await page.getByText(/0 Treffer/).waitFor();
    await page.getByText("Passend zum Projekt").waitFor();await page.locator('[data-catalog-tab="more"]').click();
    await page.locator("#catalog-search").fill("ShellCheck");assert.equal(await page.locator("#catalog-items .record").count(),1);
    await click("Installieren");await page.locator('[data-tool="ShellCheck"]').waitFor();
    await page.locator('[data-catalog-tab="local"]').click();await page.locator('[data-agent-tool="shellcheck"]').click();
    assert(await sheet.locator('input[value="oss.shellcheck"]').isChecked());await page.keyboard.press("Escape");
    await part("agents");await click("Agent anlegen");assert.equal(await sheet.locator('input[value="oss.shellcheck"]').count(),1);await page.keyboard.press("Escape");
    await part("skills");await click("Skill hinzufügen");await click("Hinzufügen");
    await page.locator("[data-skill]").first().waitFor();
    await part("agents");await page.locator('[data-tool="profile:Python-Review"]').click();
    await page.locator('[data-template="Python-Review"]').click();assert.equal(await sheet.locator("input:checked").count(),2);await page.keyboard.press("Escape");
    await click("Agent anlegen");
    await sheet.getByRole("button",{name:/^Profil:/}).click();
    await page.getByRole("option",{name:"Python-Review",exact:true}).click();
    assert.equal(await sheet.getByLabel("Name",{exact:true}).inputValue(),"Python-Review");
    assert.equal(await sheet.locator("input:checked").count(),2);
    await sheet.getByLabel("Name",{exact:true}).fill("Codeprüfung");await click("Anlegen");
    await page.getByRole("button",{name:"Codeprüfung",exact:true}).waitFor();
    await nav("Prüfungen");await page.getByText("Noch keine Prüfungen",{exact:true}).waitFor();
    await click("Prüfung anlegen");await sheet.getByLabel("Name",{exact:true}).fill("Woche");
    // A new check is a pentest that runs by hand, until something else is chosen.
    await sheet.getByRole("button",{name:/^Art: Pentest/}).click();await page.getByRole("option",{name:"Code-Review",exact:true}).click();
    await sheet.getByRole("button",{name:/^Rhythmus: Manuell/}).waitFor();assert(!await sheet.getByLabel("Uhrzeit").isVisible());
    await sheet.getByRole("button",{name:/^Rhythmus:/}).click();await page.getByRole("option",{name:"Wöchentlich",exact:true}).click();
    assert(await sheet.getByLabel("Uhrzeit").isVisible());
    await sheet.locator('input[name="agents"]').uncheck();assert(await sheet.getByRole("button",{name:"Anlegen",exact:true}).isDisabled());
    await sheet.locator('input[name="agents"]').check();await click("Anlegen");
    await page.getByText(/^Montags · 07:00 Uhr · nächster Lauf/).waitFor();
    await click("Starten");await page.getByText(/· 3 Treffer$/).first().waitFor();
    await click("Woche");await content.locator(".scan-page").getByText(/^Zuletzt .* · 3 Treffer$/).waitFor();
    // A check is copied into the form of a new one, under a name that is still free.
    await more("Klonen");assert.equal(await sheet.getByLabel("Name",{exact:true}).inputValue(),"Woche Kopie");await page.keyboard.press("Escape");
    await more("Bearbeiten");assert.equal(await sheet.getByLabel("Name",{exact:true}).inputValue(),"Woche");
    await click("Löschen");assert.equal(await page.locator("#content .scan-page").count(),1);
    await click("Wirklich löschen?");await page.getByText("Noch keine Prüfungen",{exact:true}).waitFor();
    // Pentest: needs Claude Code or Codex, no agents, and runs in the background.
    await click("Prüfung anlegen");await sheet.getByLabel("Name",{exact:true}).fill("Pentest");
    // Who carries it out is chosen with the check: Claude Code first, Codex on request.
    await sheet.getByText(/^Läuft über dein Claude-Abo/).waitFor();
    await sheet.getByRole("button",{name:/^Durchführung: Claude Code/}).click();await page.getByRole("option",{name:"Codex",exact:true}).click();
    await sheet.getByText(/^Läuft über deine ChatGPT-Anmeldung/).waitFor();
    await sheet.getByRole("button",{name:/^Durchführung: Codex/}).click();await page.getByRole("option",{name:"Claude Code",exact:true}).click();
    // The link leaves the form for the settings page: the token for Claude Code, the login for Codex, no provider to pick.
    await sheet.getByText(/Claude Code ist nicht verbunden\./).waitFor();
    await click("KI-Zugang einrichten");await page.locator("#modal").waitFor({state:"hidden"});
    assert(await content.getByLabel("Claude Code · Setup-Token").isVisible());assert.equal(await content.getByText(/Offline|API-Key|Anbieter/).count(),0);
    // A model is added once and removed with its chip; every check offers the saved ones of its program.
    await content.locator("#models>summary").click();await content.getByLabel("Modellname").fill("haiku");await click("Hinzufügen");await content.getByRole("button",{name:"haiku entfernen"}).click();
    await content.getByText("Nur Standard").first().waitFor();assert.equal(await content.locator(".model-line button").count(),0);
    await content.getByLabel("Modellname").fill("opus");await click("Hinzufügen");await content.getByRole("button",{name:"opus entfernen"}).waitFor();
    // Each client says whether it is connected; signing in to Codex turns its row over.
    const access=content.locator("#access .record");
    await access.first().getByText("Nicht verbunden",{exact:true}).waitFor();
    assert.deepEqual(await access.allTextContents(),["Claude CodeKein Setup-Token gespeichert, in Claude Code nicht angemeldetNicht verbunden","CodexCodex benötigt AnmeldungNicht verbundenAnmelden"]);
    await click("Anmelden");await access.nth(1).getByText("Verbunden",{exact:true}).waitFor();
    assert.equal(await access.nth(1).textContent(),"CodexCodex-Konto angemeldetVerbunden");
    await click("Speichern");await page.locator("#message.bad").getByText("Erst das Setup-Token einfügen",{exact:true}).waitFor();
    await page.locator("#message").getByRole("button",{name:"Schließen"}).click();
    // The stand-in only knows the Codex login: a pentest set to Claude Code is refused, set to Codex it runs.
    await nav("Prüfungen");await click("Prüfung anlegen");await sheet.getByLabel("Name",{exact:true}).fill("Pentest");
    await sheet.locator("#scan-more>summary").click();await sheet.getByRole("button",{name:/^Modell: Standard/}).click();await page.getByRole("option",{name:"opus",exact:true}).click();
    await sheet.locator('input[name="agents"]').uncheck();await click("Anlegen");
    await content.getByText("Pentest · Claude Code · opus",{exact:true}).waitFor();
    await click("Starten");await page.locator("#message.bad").getByText("Claude Code ist nicht angemeldet",{exact:true}).waitFor();
    await page.locator("#message").getByRole("button",{name:"Schließen"}).click();
    await click("Pentest");await more("Bearbeiten");await sheet.getByRole("button",{name:/^Durchführung: Claude Code/}).click();await page.getByRole("option",{name:"Codex",exact:true}).click();
    // A topic is a choice of the kind; the form says what it looks for.
    await sheet.getByRole("button",{name:/^Art: Pentest/}).click();await page.getByRole("option",{name:"Skalierung",exact:true}).click();
    await sheet.getByText(/Sucht Engpässe bei vielen Nutzern/).waitFor();
    await sheet.getByRole("button",{name:/^Art: Skalierung/}).click();await page.getByRole("option",{name:"Pentest",exact:true}).click();
    // A deep scan is a choice of the check; it says what that costs.
    await sheet.getByRole("button",{name:/^Tiefe: Standard/}).click();await page.getByRole("option",{name:"Deep Scan",exact:true}).click();
    await sheet.getByText(/Deep Scan teilt das Projekt in Bereiche.*Codex-Verlauf/).waitFor();
    // How many areas run side by side is a choice of the deep scan.
    await sheet.getByRole("button",{name:/^Gleichzeitig: 3 Bereiche/}).click();await page.getByRole("option",{name:"6 Bereiche",exact:true}).click();
    await click("Speichern");
    await content.getByText("Pentest · Deep Scan · Codex",{exact:true}).waitFor();assert.equal(await page.evaluate(()=>window.team),6);
    // A started pentest opens its page: stand, model and tokens, and in tabs the areas, the findings so far and what happens right now.
    await click("Starten");
    const live=page.locator(".scan-page");const shown=name=>live.locator('[data-part="'+name+'"]');const tab=name=>live.locator(".tabs [data-look]").filter({hasText:name}).click();
    await shown("stand").getByText("Start",{exact:true}).waitFor();
    await page.locator("#runs").getByText("Start · Portal",{exact:true}).waitFor();
    assert.equal(await shown("model").textContent(),"Codex-Standard");
    await shown("stage").locator("li.doing").getByText("Prüfung",{exact:true}).waitFor();
    assert.equal(await shown("log").locator("li").textContent(),"00:03rg -n auth app");
    assert.equal(await shown("model").textContent(),"gpt-test");assert.equal(await shown("tokens").textContent(),"1.200");
    await tab("Bereiche");assert.equal(await shown("plan").locator("tr.doing strong").textContent(),"Anmeldung");
    await tab("Befunde");assert.match(await shown("found").locator("tbody tr").textContent(),/^HochSitzung läuft nie abapp\.py:3Anmeldung/);
    await tab("Überblick");assert.match(await live.locator("[data-since]").first().textContent(),/^00:0\d$/);
    // When it ends the page stays open and says what the run used.
    await page.getByText(/· 2 offene Befunde · gpt-test · 1\.200 Tokens$/).first().waitFor({timeout:15000});
    await page.locator("#runs").waitFor({state:"hidden"});await shown("stand").getByText("Abgeschlossen",{exact:true}).waitFor();
    // The tabs say what was checked: the areas, every endpoint in a table, the map, code read, classes covered, the reports.
    assert.match(await live.locator(".facts").textContent(),/Laufzeit01:05.*Tokens1\.200.*Endpunkte2 \/ 2/);
    await tab("Bereiche");assert.equal(await shown("plan").locator("tr.done strong").textContent(),"Anmeldung");
    await tab("Endpunkte");assert.equal(await shown("points").locator("tbody tr").count(),2);
    await live.locator("#point-search").fill("orders");
    assert.match(await shown("points").locator("tbody tr").textContent(),/^GET \/orders.*BefundKritisch$/);
    await shown("map").locator(".matrix").waitFor();assert.equal(await shown("map").locator(".t-map [data-look]").count(),2);
    // The fixed OWASP list says per point what the code showed and what only a running system can.
    await tab("Abdeckung");assert.equal(await live.locator(".scope code").textContent(),"app.py");assert.equal(await live.locator(".cover li").textContent(),"Sitzungen");
    await live.getByText("1 von 2 am Code geprüft · 1 nur live prüfbar",{exact:true}).waitFor();
    assert.equal(await live.locator(".t-owasp tbody tr").filter({hasText:"WSTG-ATHN"}).textContent(),"WSTG-ATHNAuthentifizierungapp.py gelesen.Geprüft");
    await tab("Berichte");assert.equal(await live.locator(".t-reports [data-report]").count(),1);
    await content.locator(".back").click();await live.waitFor({state:"hidden"});
    // From the list a running check shows as a row that leads back to its page; there it is stopped, and the page stays.
    await click("Starten");await live.waitFor();await content.locator(".back").click();
    const running=page.getByRole("button",{name:"Läuft …",exact:true});await running.waitFor();assert(await running.isDisabled());
    await click("Live ansehen");await live.waitFor();
    await click("Abbrechen");await page.getByText("Pentest abgebrochen",{exact:true}).waitFor();
    await live.getByRole("button",{name:"Starten",exact:true}).waitFor();
    // A run that failed keeps its finished areas: it goes on, starts over, or reports what it has so far.
    await click("Starten");await live.getByRole("button",{name:"Fortsetzen",exact:true}).waitFor();assert.equal(await live.locator(".more-menu [data-fresh]").count(),1);
    await live.getByText(/^Unterbrochen nach 1 von 2 Bereichen\./).waitFor();
    await more("Zwischenbericht");await page.getByText("Pentest · Zwischenbericht · 0 Befunde",{exact:true}).waitFor();
    await tab("Berichte");assert.equal(await live.locator(".t-reports tbody tr").first().locator("td").nth(1).textContent(),"Zwischenbericht");
    await click("Fortsetzen");await page.getByText("Pentest wird fortgesetzt",{exact:true}).waitFor();
    // A run that goes on counts on from the time it had.
    await live.locator("[data-since]").filter({hasText:/^01:\d\d$/}).first().waitFor();
    await click("Abbrechen");await page.getByText("Pentest abgebrochen",{exact:true}).waitFor();
    await live.getByRole("button",{name:"Starten",exact:true}).waitFor();
    await more("Klonen");assert.equal(await sheet.getByLabel("Name",{exact:true}).inputValue(),"Pentest Kopie");await page.keyboard.press("Escape");
    await more("Bearbeiten");await click("Löschen");await click("Wirklich löschen?");await page.getByText("Noch keine Prüfungen",{exact:true}).waitFor();
    // An own check carries its brief. An agent created from the form comes back ticked, with what was typed.
    await click("Prüfung anlegen");
    await sheet.getByRole("button",{name:/^Art: Pentest/}).click();await page.getByRole("option",{name:"Eigene Prüfung",exact:true}).click();
    assert(await sheet.getByLabel("Auftrag").evaluate(e=>e.required));
    await sheet.getByLabel("Auftrag").fill("Nur die Rechnungs-API");
    await sheet.locator("#scan-more>summary").click();await click("Neuer Agent");await sheet.getByLabel("Name",{exact:true}).fill("Rechnungen");
    await sheet.locator('input[value="ruff.security"]').check();await click("Anlegen");
    assert.equal(await sheet.getByLabel("Auftrag").inputValue(),"Nur die Rechnungs-API");
    assert.equal(await sheet.locator('input[name="agents"]:checked').count(),2);
    await click("Anlegen");await content.getByText("Eigene Prüfung · Claude Code",{exact:true}).waitFor();
    await click("Eigene Prüfung");await content.locator(".scan-page .brief").getByText("Nur die Rechnungs-API").waitFor();
    await more("Bearbeiten");await sheet.getByRole("button",{name:/^Art: Eigene Prüfung/}).waitFor();
    assert.equal(await sheet.getByLabel("Auftrag").inputValue(),"Nur die Rechnungs-API");
    await click("Löschen");await click("Wirklich löschen?");await page.getByText("Noch keine Prüfungen",{exact:true}).waitFor();
    await nav("Übersicht");assert.equal(await content.getByRole("button",{name:/starten/i}).count(),0);
    await part("skills");assert.equal(await page.locator("[data-skill]").count(),4);
    await page.locator('[data-skill="ruff.security"]').click();await sheet.getByText("Ruff",{exact:true}).waitFor();await click("Jetzt prüfen");await page.locator("#modal").waitFor({state:"hidden"});
    await click("Eigene Regel");await sheet.getByLabel("Name",{exact:true}).fill("Debugausgabe");
    await sheet.getByRole("button",{name:/^Sprache:/}).click();await page.getByRole("option",{name:"Python",exact:true}).click();
    await sheet.getByLabel("Codemuster").fill("print($X)");await click("Speichern");await click("Debugausgabe");
    await click("Bearbeiten");assert.equal(await sheet.getByLabel("Codemuster").inputValue(),"print($X)");
    assert.equal(await sheet.locator("select").inputValue(),"Python");await page.keyboard.press("Escape");
    await page.locator('[data-catalog-tab="guides"]').click();assert.equal(await page.locator("#catalog-items [data-source-url]").count(),8);
    await part("traffic");await content.getByText("alle 3 s",{exact:true}).waitFor();await page.locator(".route").click();
    await sheet.getByRole("button",{name:"Befund anlegen"}).click();
    assert.equal(await sheet.getByLabel("Quelle").inputValue(),"https://portal.invalid/login");
    await sheet.getByLabel("Titel").fill("Prüfnotiz");await click("Anlegen");
    // A finding says when it was found, in the list and on its page.
    await content.locator("[data-issue]").getByText(/ · gefunden 01\.01\.2026, /).waitFor();
    // The list narrows to what one check reported, and says how that check last ran.
    const pick=async name=>{await content.getByRole("button",{name:/^Prüfung:/}).click();await page.getByRole("option",{name}).click()};
    await pick(/^Leerlauf · 01\.01\.2026/);await content.getByText("Keine passenden Befunde",{exact:true}).waitFor();
    await content.locator("#items .folder-line").getByText(/^Zuletzt 01\.01\.2026/).waitFor();
    await pick(/^Nachtlauf · /);await page.locator("[data-issue]").waitFor();
    assert.equal(await content.locator("#items [data-result]").getAttribute("data-result"),"7");
    await pick("Alle Prüfungen");
    // A finding opens as a page: where it occurs, and the own assessment beside it.
    await page.locator("[data-issue]").click();
    await content.getByText(/^Gemeldet von „Nachtlauf“ · 01\.01\.2026/).waitFor();
    await content.getByText(/ · Gefunden 01\.01\.2026, /).waitFor();
    assert.equal(await content.locator(".finding-title").textContent(),"Prüfnotiz");
    assert.equal(await content.locator(".where code").textContent(),"https://portal.invalid/login");
    assert.equal(await content.locator(".finding-head .status").textContent(),"Neu");
    await content.getByRole("button",{name:/^Status:/}).click();await page.getByRole("option",{name:"Bestätigt",exact:true}).click();
    await content.getByText("Echtes Problem, muss behoben werden.",{exact:true}).waitFor();
    // A status needs its reason.
    await click("Speichern");await content.locator(".card .alert").waitFor();
    await content.getByLabel("Begründung").fill("Nachgestellt");await click("Speichern");
    await content.locator(".finding-head").getByText("Bestätigt",{exact:true}).waitFor();
    // From its page a finding goes to a coding agent as a task.
    await click("Fix-Auftrag kopieren");await page.locator("#message").getByText("Fix-Auftrag kopiert · 1 Befund",{exact:true}).waitFor();
    await content.locator(".back").click();await page.locator("[data-issue]").waitFor();
    // The list exports what it shows: the task as a file, or one row per place.
    const saved=async kind=>{await more("Exportieren");await sheet.getByText("1 Befund · 1 Fundstelle, wie die Liste sie gerade zeigt.",{exact:true}).waitFor();await sheet.locator('[data-share="'+kind+'"]').click();await page.locator("#modal").waitFor({state:"hidden"});return page.evaluate(()=>window.saved)};
    const md=await saved("md");assert.equal(md.format,"md");
    assert.match(md.text,/^# Sicherheitsbefunde beheben · Portal\n\n1 Befund · 1 Fundstelle · Stand /);
    assert(md.text.includes("## 1. Prüfnotiz\n")&&md.text.includes("  - `https://portal.invalid/login`"),md.text);
    const csv=(await saved("csv")).text.split("\r\n");
    assert.equal(csv[0],'\ufeff"Befund";"Schweregrad";"Status";"Gemeldet von";"Fundstelle";"Zeile";"Begründung";"ID"');
    assert(csv[1].startsWith('"Prüfnotiz";')&&csv[1].includes(';"Bestätigt";"Manuelle Prüfung";"https://portal.invalid/login";"";"Nachgestellt";'),csv[1]);
    // The same task starts Claude Code or Codex in the project folder.
    await click("Beheben");await sheet.getByText(/^1 offener Befund\. Öffnet ein Terminal im Projektordner/).waitFor();
    await sheet.getByRole("button",{name:/^Durchführung: Claude Code/}).click();await page.getByRole("option",{name:"Codex",exact:true}).click();
    await click("Starten");await page.locator("#message").getByText("Codex im Terminal gestartet",{exact:true}).waitFor();
    const fixed=await page.evaluate(()=>window.fixed);assert.equal(fixed.client,"Codex");assert(fixed.text.includes("## 1. Prüfnotiz\n"),fixed.text);
    // A report is the result of a pentest; it cannot be created by hand.
    // It opens in the app; the links of its contents stay inside the document.
    await nav("Berichte");assert.equal(await page.getByText("Report erstellen").count(),0);
    await page.getByText("Pentest · Portal",{exact:true}).click();
    const paper=page.frameLocator("iframe.paper");await paper.getByText("Zum Ziel").click();await paper.getByText("Befunde im Detail").waitFor();
    assert.equal(await page.locator("iframe.paper").evaluate(f=>f.contentDocument.location.href),"about:srcdoc");
    assert.equal(await page.locator("[data-export]").count(),3);
    await content.locator(".back").click();await page.locator("[data-report]").first().waitFor();
    await click("Neues Projekt");
    await sheet.getByLabel("Name",{exact:true}).fill("Ein sehr langer Projektname ".repeat(2));await click("Weiter");
    // One click sets the project up: folder, agents, a weekly review and a pentest.
    await click("Prüfungen einrichten");await page.locator("#message").getByText(/^Eingerichtet · 1 Agents · 2 neue Prüfungen · Claude Code$/).waitFor();
    assert.deepEqual(await content.locator("[data-scan]").allTextContents(),["Pentest","Wöchentliches Code-Review"]);
    assert.equal(await content.getByRole("button",{name:"Starten",exact:true}).count(),2);
    await nav("Befunde");await page.getByText("Noch keine Befunde",{exact:true}).waitFor();
    // A project is renamed in its settings; a taken name is refused with a notice.
    await nav("Einstellungen");await content.getByLabel("Name",{exact:true}).fill("Portal");await click("Umbenennen");
    await page.locator("#message.bad").getByText("Ein Projekt mit diesem Namen gibt es schon",{exact:true}).waitFor();
    await page.locator("#message").getByRole("button",{name:"Schließen"}).click();assert.equal(await page.locator("#message").textContent(),"");
    // The pencil beside the project picker edits the open project; a folder picked there keeps the typed name.
    const keep=()=>sheet.getByRole("button",{name:"Speichern",exact:true}).click();
    await click("Projekt bearbeiten");await sheet.getByLabel("Name",{exact:true}).fill("Portal");await keep();
    await sheet.locator(".alert").getByText("Ein Projekt mit diesem Namen gibt es schon",{exact:true}).waitFor();
    assert(await sheet.getByRole("button",{name:"Projekt löschen …",exact:true}).isVisible());
    await sheet.getByLabel("Name",{exact:true}).fill("Zweites");await sheet.getByRole("button",{name:"Ordner wählen",exact:true}).click();
    await sheet.getByText("/fixture",{exact:true}).waitFor();assert.equal(await sheet.getByLabel("Name",{exact:true}).inputValue(),"Zweites");
    await keep();await page.locator("#modal").waitFor({state:"hidden"});
    await page.getByRole("button",{name:"Projekt wechseln: Zweites",exact:true}).waitFor();
    await page.getByRole("button",{name:/^Projekt wechseln:/}).click();
    await page.getByRole("option",{name:"Portal",exact:true}).click();
    await nav("Befunde");await page.locator("[data-issue]").waitFor();
    await click("Seitenleiste einklappen");await page.locator("aside").waitFor({state:"hidden"});
    await click("Seitenleiste ausklappen");
    const views=["Übersicht","Prüfungen","Befunde","Berichte","Einstellungen","agents","tools","skills","traffic"];
    // On a phone the sidebar is opened first and closes after the choice.
    const show=async(name,phone)=>{
      const key=/^[a-z]/.test(name);
      if(phone)await click("Seitenleiste ausklappen");
      await nav(key?"Einstellungen":name);
      if(phone)await page.locator("aside").waitFor({state:"hidden"});
      if(key)await page.locator('#content [data-page="'+name+'"]').click();
    };
    for(const width of [920,1220]){
      await page.setViewportSize({width,height:650});
      for(const name of views){
        await show(name);
        assert(await page.evaluate(()=>document.querySelector("main").scrollWidth<=document.querySelector("main").clientWidth+1),"Überlauf "+name+" "+width);
      }
    }
    // Phone width: the sidebar is a drawer that closes after a choice.
    for(const width of [780,390]){
      await page.setViewportSize({width,height:700});await page.locator("aside").waitFor({state:"hidden"});
      for(const name of views){
        await show(name,true);
        assert(await page.evaluate(()=>document.querySelector("main").scrollWidth<=document.querySelector("main").clientWidth+1),"Überlauf "+name+" "+width);
      }
    }
    await page.setViewportSize({width:1220,height:650});await page.locator("aside").waitFor();
    await page.emulateMedia({colorScheme:"dark",reducedMotion:"reduce"});
    await nav("Befunde");
    assert.equal(await page.getByText(/Beispieldaten|Beispielberichte/).count(),0);
    // Deleting a project asks first, names what goes, and leaves the other project open.
    await nav("Einstellungen");await click("Löschen …");
    await sheet.getByText(/^2 Prüfungen, 2 Agents, 1 Fundstellen und 2 Berichte werden aus der App entfernt\./).waitFor();
    await click("Abbrechen");await page.locator("#modal").waitFor({state:"hidden"});
    await click("Löschen …");await click("Projekt löschen");
    await page.locator("#message").getByText("Projekt gelöscht",{exact:true}).waitFor();
    await page.getByRole("button",{name:"Projekt wechseln: Zweites",exact:true}).waitFor();
    assert.equal(await page.locator("#crumb").textContent(),"Übersicht");
    assert.deepEqual(errors,[]);
    console.log("UI passed: empty workspace, keyboard creation, one-click setup, project editing, guarded delete, notices, the client per check, findings export, fix start, project switching, skills, agents, HAR evidence, scans, the page of a check with its tabs, tables, interim report and clone, background pentest with its report and nine responsive views including tool runs.");
  } finally { await browser.close(); }
})().catch(error=>{console.error(error);process.exitCode=1});
