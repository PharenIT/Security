// UI-Vorschau im Browser: `node scripts/preview.cjs`, dann http://localhost:4173
// Liefert dist/ aus und ersetzt das Tauri-Backend durch Testdaten. `?leer` zeigt den leeren Start.
// Der Bericht-Leser zeigt target/bericht.html, wenn der Test sie geschrieben hat:
// PHAREN_REPORT=$PWD/target/bericht.html cargo test -p pharen-security pentest
const http = require("node:http");
const fs = require("node:fs");
const path = require("node:path");

const dist = path.resolve(__dirname, "../dist");
const catalog = JSON.parse(fs.readFileSync(path.join(__dirname, "../data/security-catalog.json"), "utf8"));
const mime = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml" };

function mock(catalog) {
  const ago = min => new Date(Date.now() - min * 60000).toISOString();
  const issue = (n, titel, schweregrad, quelle, zustand = "Zur Sichtung", stage = "") => ({
    key: "k" + n, id: "I-" + String(n).padStart(3, "0"), titel, schweregrad, quelle, zustand, stage, note: "",
    bericht: "Manuelle Prüfung", berichtstag: ago(n * 90), gefunden: ago(n * 90), detailseite: 0,
    evidenz: "GET /api/v1/users/1042 liefert fremde Stammdaten ohne Prüfung der Sitzung.",
    massnahme: "Zugriff serverseitig an die Sitzung binden.", nachtest: "Fremde ID liefert 403.",
  });
  // Tool findings as the scanners write them: one rule, several places, the rule text in "massnahme".
  const ruffDoc = "## What it does\nChecks for strings that resemble SQL statements involved in some form of string building operation.\n\n## Why is this bad?\nSQL injection is a common attack vector for web applications. Directly interpolating user input into SQL statements should always be avoided. Instead, favor parameterized queries, in which the SQL statement is provided separately from its parameters.\n\n## Example\n```python\nquery = \"DELETE FROM foo WHERE id = '%s'\" % identifier\n```\n\nUse instead:\n```python\nquery = \"DELETE FROM foo WHERE id = %s\"\ncursor.execute(query, (identifier,))\n```\n\n## References\n- [B608: Test for SQL injection](https://bandit.readthedocs.io/en/latest/plugins/b608_hardcoded_sql_expressions.html)\n- [psycopg3: Server-side binding](https://www.psycopg.org/psycopg3/docs/basic/from_pg2.html#server-side-binding)\n";
  const hit = (n, bericht, titel, schweregrad, quelle, zeile, massnahme) => ({ key: "t" + n, id: bericht.split(" · ")[1] || "vue.html", titel, schweregrad, quelle, zustand: "Zur Sichtung", stage: "", note: "", bericht, berichtstag: ago(50), gefunden: ago(50), detailseite: 0,
    evidenz: bericht.replace(" · ", " ") + " · " + quelle + " · Zeile " + zeile, massnahme: massnahme || titel, nachtest: "Nach der Korrektur dieselbe Prüfung starten und die Fundstelle für " + quelle + " vergleichen." });
  // What a finished pentest says it covered, as the result page shows it.
  // The sample API: every endpoint with what it does and how the review judged it.
  const api = [["GET", "/api/v1/workspaces/", "backend/api/views.py:52", "Listet die Workspaces der angemeldeten Person", "Angemeldet", "In Ordnung", "Gut", ""],
    ["GET", "/api/v1/workspaces/{id}/", "backend/api/views.py:88", "Liefert die Stammdaten eines Workspace", "Angemeldet", "Befund", "Gut", "Mitgliedschaft im Workspace wird nicht geprüft."],
    ["PATCH", "/api/v1/workspaces/{id}/", "backend/api/views.py:104", "Ändert Name und Rechnungsadresse", "Rolle Admin", "In Ordnung", "Gut", ""],
    ["GET", "/api/v1/orders/", "backend/api/orders.py:31", "Listet Bestellungen des Workspace", "Angemeldet", "In Ordnung", "Kritisch", "Liefert alle Bestellungen ohne Seitenbegrenzung, je Zeile eine weitere Abfrage."],
    ["POST", "/api/v1/orders/", "backend/api/orders.py:58", "Legt eine Bestellung an", "Angemeldet", "In Ordnung", "Gut", ""],
    ["GET", "/api/v1/orders/{id}/", "backend/api/orders.py:77", "Zeigt eine Bestellung mit Positionen", "Angemeldet", "In Ordnung", "Gut", ""],
    ["POST", "/api/v1/export/", "backend/api/export.py:19", "Erzeugt den CSV-Export aller Bestellungen", "Rolle Admin", "In Ordnung", "Mittel", "Export läuft im Aufruf statt als Hintergrundjob."],
    ["GET", "/api/v1/invoices/", "backend/api/invoices.py:22", "Listet Rechnungen", "Angemeldet", "In Ordnung", "Gut", ""],
    ["GET", "/api/v1/invoices/{id}/pdf/", "backend/api/invoices.py:61", "Liefert eine Rechnung als PDF", "Angemeldet", "Auffällig", "Gut", "Zugriff hängt nur an der Rechnungsnummer."],
    ["POST", "/api/v1/login/", "backend/api/auth.py:12", "Meldet an und stellt das Token aus", "Öffentlich", "Auffällig", "Gut", "Keine Begrenzung der Aufrufrate."],
    ["POST", "/api/v1/logout/", "backend/api/auth.py:41", "Beendet die Sitzung", "Angemeldet", "In Ordnung", "Gut", ""],
    ["GET", "/api/v1/me/", "backend/api/auth.py:60", "Liefert das eigene Profil", "Angemeldet", "In Ordnung", "Gut", ""],
    ["GET", "/api/v1/users/", "backend/api/users.py:18", "Listet Mitglieder des Workspace", "Rolle Admin", "In Ordnung", "Gut", ""],
    ["POST", "/api/v1/users/invite/", "backend/api/users.py:44", "Lädt ein Mitglied per E-Mail ein", "Rolle Admin", "In Ordnung", "Gut", ""],
    ["POST", "/api/v1/webhooks/payment/", "backend/api/webhooks.py:9", "Nimmt Zahlungsmeldungen des Anbieters an", "Signatur", "In Ordnung", "Gut", ""],
    ["GET", "/api/v1/health/", "backend/api/health.py:5", "Meldet, ob der Dienst läuft", "Öffentlich", "In Ordnung", "Gut", ""]];
  const covered = (tokens, sekunden, plan, tief) => ({
    lauf: { schritte: 141, tokens, sekunden, tief: !!tief, plan: plan || [["Anmeldung und Sitzungen", "Login, Token, Abmeldung"], ["Zugriff je Workspace", "Objektzugriffe in den API-Views"], ["Eingaben im Frontend", "v-html und URL-Parameter"], ["Container und CI", "Dockerfiles und Workflows"]].map(([t, d], i) => ({ t, d, s: "fertig", n: i === 1 ? 1 : 0 })) },
    umfang: ["Alle Routen aus `backend/config/urls.py` und die zugehörigen Views gelesen", "Berechtigungsklassen in `backend/api/permissions.py` gegen jede View abgeglichen", "`frontend/src/views` auf ungefilterte Ausgaben durchsucht", "Dockerfiles und `.github/workflows` gelesen"],
    endpunkte: api.map(([methode, pfad, ort, zweck, zugang, sicherheit, skalierung, hinweis]) => tief || sicherheit !== "In Ordnung" ? { methode, pfad, ort, zweck, zugang, sicherheit, skalierung, hinweis } : { methode, pfad, ort, zweck, zugang, sicherheit: "Nicht geprüft", skalierung: "Nicht geprüft", hinweis: "" }),
    owasp: [["WSTG-INFO", "Informationsgewinnung", "Geprüft", "Fehlerseiten und Antwort-Header in `backend/config/settings.py` gelesen."], ["WSTG-CONF", "Konfiguration und Bereitstellung", "Nur live prüfbar", "TLS und Header des Servers zeigen sich erst am laufenden System."], ["WSTG-ATHN", "Authentifizierung", "Geprüft", "Login und Passwortregeln in `backend/api/auth.py` gelesen."], ["WSTG-ATHZ", "Autorisierung", "Befund", "Siehe PT-1."], ["WSTG-SESS", "Sitzungsverwaltung", "Geprüft", "Ablauf und Abmeldung der Token gelesen."], ["API4:2023", "Unbegrenzter Ressourcenverbrauch", "Nicht geprüft", ""], ["API7:2023", "Serverseitige Anfragen", "Nicht anwendbar", "Die Anwendung ruft keine fremden Adressen ab."]].map(([kennung, bereich, status, hinweis]) => ({ kennung, bereich, status, hinweis })),
    abdeckung: [{ gruppe: "Zugriffskontrolle", klassen: ["Fehlende Objektprüfung", "Mandantentrennung", "Rollenwechsel"] }, { gruppe: "Eingaben", klassen: ["SQL-Injection", "Cross-Site-Scripting", "Pfadangaben"] }, { gruppe: "Betrieb", klassen: ["Geheimnisse im Code", "Container-Härtung"] }] });
  // A deep scan as an interruption leaves it: some areas done, the rest open, their parts kept.
  const apps = ["accounts", "billing", "channels", "exports", "invoices", "orders", "reports", "search", "teams", "users", "webhooks", "files"];
  const halted = { phase: "Prüfung", steps: 1184, tokens: 61240800, model: "claude-beispiel-1", client: "Claude Code", teile: 18, secs: 3480, endpoints: 40, lines: [],
    plan: apps.flatMap(a => ["api", "models", "tasks", "views"].map(k => "src/apps/" + a + "/" + k)).map((t, i) => ({ t, d: "", s: i < 17 ? "fertig" : "offen", n: i === 4 || i === 12 ? 1 : 0 })),
    found: [["Hoch", "Bestellliste lädt je Zeile eine weitere Abfrage", "src/apps/billing/api/views.py:61", "src/apps/billing/api"], ["Mittel", "Export läuft im Aufruf statt als Hintergrundjob", "src/apps/exports/api/views.py:19", "src/apps/exports/api"]].map(([sev, title, place, step], i) => ({ sev, title, place, step, at: ago(70 - i * 9) })),
    routes: apps.flatMap((a, i) => [["GET", "/", "Listet"], ["POST", "/", "Legt an"], ["GET", "/{id}/", "Zeigt einen Eintrag"], ["PATCH", "/{id}/", "Ändert"], ["DELETE", "/{id}/", "Löscht"], ["GET", "/{id}/history/", "Zeigt den Verlauf"], ["POST", "/bulk/", "Ändert viele auf einmal"], ["GET", "/export/", "Exportiert als CSV"]]
      .map(([m, tail, z], j) => ({ e: m + " /api/v1/" + a + tail, z, a: i * 4, ...(i * 4 < 17 ? { s: i === 1 && j === 2 ? "Befund" : j === 5 ? "Auffällig" : "In Ordnung", k: i === 1 && !j ? "Kritisch" : j === 7 ? "Mittel" : "Gut" } : {}) }))) };
  const hits = [
    ...[["backend/reports/queries.py", 88], ["backend/reports/queries.py", 132], ["backend/analytics/export.py", 41], ["backend/core/search.py", 207]].map(([f, z], n) => hit(n, "Ruff · S608", "Possible SQL injection vector through string-based query construction", "Hoch", f, z, ruffDoc)),
    ...[["backend/api/views/health.py", 12], ["backend/api/views/webhooks.py", 30], ["backend/api/views/public.py", 18]].map(([f, z], n) => hit(10 + n, "Semgrep · pharen.django.allow-any", "AllowAny macht den Endpunkt ohne Anmeldung erreichbar.", "Hinweis", f, z)),
    ...[["docker/backend.Dockerfile", 9], ["docker/worker.Dockerfile", 7]].map(([f, z], n) => hit(20 + n, "Hadolint · DL3008", "Pin versions in apt get install. Instead of `apt-get install <package>` use `apt-get install <package>=<version>`", "Mittel", f, z)),
    hit(30, "Gitleaks · generic-api-key", "Möglicher API-Schlüssel im Quelltext", "Hoch", "frontend/.env.example", 4, "Fundstelle prüfen, bestätigte Zugangsdaten rotieren und aus dem Quellbaum entfernen."),
  ];
  const tools = [["ast-grep", "0.51.3", "Strukturelle Codemuster und eigene Projektregeln prüfen."], ["Gitleaks", "8.30.1", "Zugangsdaten in Quelltext und Konfigurationsdateien finden."], ["Hadolint", "2.15.1", "Dockerfiles auf Build-Fehler und riskante Standardwerte prüfen."], ["Ruff", "0.15.16", "Python-Code mit den flake8-bandit-Sicherheitsregeln prüfen."], ["Semgrep", "1.187.0", "JavaScript, TypeScript, Vue, Django und GitHub Actions mit lokalen Regeln prüfen."], ["zizmor", "1.33.1", "Berechtigungen und Konfiguration von GitHub Actions offline prüfen."]]
    .map(([name, version, description]) => ({ name, version, description, available: true }));
  const library = [
    { id: "secret.literal", title: "Zugangsdaten", severity: "Hoch", engine: "Integriert", detail: "Zugangsdaten im Klartext in Quell- und Konfigurationsdateien.", available: true },
    { id: "js.eval", title: "Dynamische Auswertung", severity: "Mittel", engine: "Integriert", detail: "Direkter eval-Aufruf.", available: true },
    { id: "semgrep.code", engine: "Semgrep", name: "Web-Code-Review", detail: "Verfolgt URL-Daten bis zur HTML-Ausgabe und prüft TLS- und Cookie-Optionen.", available: true },
    { id: "ruff.security", engine: "Ruff", name: "Python-Sicherheitsregeln", detail: "Prüft Python mit den flake8-bandit-Regeln von Ruff.", available: true },
    { id: "gitleaks.secrets", engine: "Gitleaks", name: "Secrets im Quellbaum", detail: "Prüft Textdateien mit den Gitleaks-Standardregeln auf Zugangsdaten.", available: true },
    { id: "hadolint.docker", engine: "Hadolint", name: "Docker · Build-Anweisungen", detail: "Prüft Dockerfile-Anweisungen und Shell-Code in RUN-Zeilen.", available: true },
    { id: "semgrep.settings", engine: "Semgrep", name: "Django · Sicherheitseinstellungen", detail: "Prüft settings.py auf festen SECRET_KEY, Cookie-Schutz, HTTPS und Passwortregeln.", available: true },
    { id: "semgrep.drf", engine: "Semgrep", name: "DRF · Serializer und Berechtigungen", detail: "Prüft Serializer mit allen Feldern, abgeschaltete Prüfungen und AllowAny als Standard.", available: true },
    { id: "semgrep.client", engine: "Semgrep", name: "Frontend · Daten im Browser", detail: "Prüft Zugangsdaten im Browser-Speicher und Code aus Text.", available: true },
    { id: "semgrep.compose", engine: "Semgrep", name: "Docker Compose · Laufzeit", detail: "Prüft Compose-Dateien auf Host-Zugriff, Docker-Socket und Images ohne feste Version.", available: true },
    { id: "zizmor.workflow", engine: "zizmor", name: "Workflow-Berechtigungen", detail: "Prüft lokale GitHub-Actions-Workflows mit den Offline-Regeln von zizmor.", available: true },
    ...catalog.tools.slice(0, 4).map(t => ({ id: "oss." + t.id, package: t.id, name: t.name, engine: t.name, detail: t.description, available: false })),
  ];
  const routes = [["GET", "/api/v1/users/1042", 200], ["POST", "/api/v1/login", 302], ["GET", "/api/v1/orders?page=2", 200], ["PUT", "/api/v1/profile", 403], ["GET", "/static/app.3f9c.js", 304], ["DELETE", "/api/v1/sessions/current", 204], ["POST", "/graphql", 500]];
  const traffic = Array.from({ length: 240 }, (_, i) => { const [method, path, status] = routes[i % routes.length]; return { id: 240 - i, origin: "https://portal.example", path, method, status, ms: 12 + (i * 37) % 480, at: ago(i * 3) }; });
  const empty = () => ({ skills: [], issues: [], agents: [], scans: [], reports: [], events: [], toolRuns: [], traffic: [] });
  const leer = location.search.includes("leer");
  const projects = leer ? [] : [{ id: 1, name: "Kundenportal", root: "/Users/demo/Projekte/kundenportal", at: null, zone: "Europe/Berlin", provider: "Codex", model: "" }, { id: 2, name: "Interne API mit einem recht langen Projektnamen", root: null, at: null, zone: "Europe/Berlin", provider: "Codex", model: "" }];
  const views = { 2: empty(), 1: {
    skills: ["semgrep.code", "gitleaks.secrets", "ruff.security"], traffic, installed: [],
    sightings: [["k8", 3, 60], ["t20", 3, 60], ["t21", 3, 60], ["t10", 2, 3000], ["t11", 2, 3000], ["t12", 2, 3000], ["t20", 2, 3000]].map(([key, scan, min]) => ({ key, scan, at: ago(min) })),
    issues: [...hits, { ...issue(8, "Workspace-Endpunkt prüft die Mitgliedschaft nicht", "Hoch", "Pentest", "Offen laut Quelle"), id: "PT-1", bericht: "Pentest · Pentest" }, issue(1, "Fremde Kundendaten über ID abrufbar", "Kritisch", "https://portal.example/api/v1/users/1042", "Offen laut Quelle", "Bestätigt"), issue(2, "Sitzungs-Cookie ohne Secure und HttpOnly", "Hoch", "src/server/session.ts:41"), issue(3, "API-Schlüssel im Repository", "Hoch", "config/settings.py:12", "Offen laut Quelle", "In Behebung"), issue(4, "Reflektierte Eingabe in der Suche", "Mittel", "https://portal.example/suche?q="), issue(5, "GitHub Action ohne feste Commit-SHA", "Mittel", ".github/workflows/deploy.yml:18"), issue(6, "Ausführliche Fehlermeldung mit Stacktrace", "Niedrig", "https://portal.example/graphql", "Behoben laut Quelle", "Nachtest bestanden"), issue(7, "Fehlender Security-Header Referrer-Policy", "Hinweis", "https://portal.example/")],
    agents: [{ id: 2, name: "Web-Review vor Release", skills: ["semgrep.code", "gitleaks.secrets"], last_run: ago(95), hits: 4 }, { id: 1, name: "Python-Backend", skills: ["ruff.security"], last_run: null, hits: null }],
    scans: [{ id: 4, name: "Skalierung", kind: "pentest", topic: "skalierung", deep: 1, team: 6, client: "Claude Code", agents: [2], days: "", at: "07:00", zone: "Europe/Berlin", last_run: null, hits: null, progress: halted }, { id: 3, name: "Pentest", kind: "pentest", deep: 1, team: 3, agents: [2], days: "", at: "07:00", zone: "Europe/Berlin", last_run: ago(60), hits: 3 }, { id: 2, name: "Wöchentliches Code-Review", agents: [2, 1], days: "1", at: "07:00", zone: "Europe/Berlin", last_run: ago(60 * 50), hits: 6, next: new Date(Date.now() + 5 * 864e5).toISOString() }, { id: 1, name: "Vor jedem Release", agents: [2], days: "", at: "07:00", zone: "Europe/Berlin", last_run: null, hits: null }],
    reports: [{ id: 3, title: "Skalierung · Kundenportal · Zwischenbericht", count: 2, at: ago(20), modell: "claude-beispiel-1", tokens: 61240800, ...covered(61240800, 3480, halted.plan, true) }, { id: 2, title: "Pentest · Kundenportal", count: 7, at: ago(60), modell: "claude-beispiel-1", tokens: 412380, ...covered(412380, 1137, null, true) }, { id: 1, title: "Pentest · Kundenportal", count: 3, at: ago(60 * 26) }],
    events: [{ at: ago(20), label: "Skalierung · Zwischenbericht · Claude Code · 2 Befunde, 2 offen · 58 min" }, { at: ago(22), label: "Skalierung · Abgebrochen" }, { at: ago(60), label: "Pentest · Claude Code · 7 Befunde, 3 offen · 19 min" }, { at: ago(80), label: "Pentest · 412 Dateien geprüft · 9 Regelhinweise · 0 frühere Beobachtungen im Lauf nicht gesehen · 31 Dateien ausgelassen" }, { at: ago(95), label: "Web-Review vor Release · 4 Treffer" }, { at: ago(130), label: "240 Requests importiert" }, { at: ago(300), label: "Befund angelegt" }],
    toolRuns: [{ name: "Semgrep", at: ago(95), hits: 3, detail: "182 Dateien geprüft" }, { name: "Gitleaks", at: ago(95), hits: 1, detail: "config/settings.py" }, { name: "Ruff", at: ago(400), hits: null, detail: "Projektordner enthält keine Python-Dateien" }],
  } };
  const wait = ms => new Promise(r => setTimeout(r, ms));
  let models = ["fable", "opus", "sonnet", "haiku"].map(name => ({ client: "Claude Code", name }));
  const finding = { ort: "backend/api/views.py:88, backend/api/serializers.py:41", cvss: 8.7, vektor: "CVSS:4.0/AV:N/AC:L/AT:N/PR:L/UI:N/VC:H/VI:L/VA:N/SC:N/SI:N/SA:N",
    beschreibung: "`WorkspaceViewSet.get_queryset` liefert alle Workspaces. Die Mitgliedschaft der anfragenden Person wird nicht geprüft.\nDer Serializer gibt dabei auch `billing_email` aus.",
    auswirkung: "Angemeldete Personen können Stammdaten fremder Workspaces lesen.",
    nachweis: ["`backend/api/views.py` öffnen und `get_queryset` in `WorkspaceViewSet` lesen.", "Prüfen, dass `permission_classes` nur `IsAuthenticated` enthält.", "In `serializers.py` die ausgegebenen Felder vergleichen."],
    ausschnitt: "class WorkspaceViewSet(ModelViewSet):\n    permission_classes = [IsAuthenticated]\n\n    def get_queryset(self):\n        return Workspace.objects.all()",
    behebung: ["`get_queryset` auf `Workspace.objects.filter(members=self.request.user)` einschränken.", "Eine Objektberechtigung `IsWorkspaceMember` ergänzen.", "Test anlegen: fremde ID liefert 404."] };
  window.__TAURI__ = { core: { invoke: async (_, { project, command: c }) => {
    const active = projects.find(p => p.id === project) || projects[0], v = views[active?.id] || empty();
    switch (c.action) {
      case "access": return { claude: { ok: true, text: "Setup-Token gespeichert" }, codex: { ok: false, text: "Codex benötigt Anmeldung" } };
      // A copy, as the real backend sends one: the app compares it with what it has.
      case "state": return JSON.parse(JSON.stringify({ codexModel: "gpt-5.6-luna", models, catalog, installed: v.installed || [], hasSbom: false, worker: false, languages: ["JavaScript", "TypeScript", "Tsx", "Python", "Swift"], projects, project: active || null, tools, library, next: null, trafficCount: v.traffic.length, ...v, traffic: undefined,
        runs: projects.flatMap(p => (views[p.id]?.scans || []).filter(s => s.running).map(s => ({ p: p.id, project: p.name, id: s.id, name: s.name, running: s.running, progress: s.progress }))) }));
      case "report": return fetch("/bericht").then(r => r.ok ? r.text() : "<body><main><h1>Prüfbericht</h1><p>Vorschau ohne Beispielbericht.</p></main></body>");
      case "finding": { const i = v.issues.find(i => i.key === c.key), z = Number((i.evidenz.match(/Zeile (\d+)/) || [])[1]);
        if (i.quelle === "Pentest") return finding;
        const text = ["", "def monthly_totals(workspace_id, month):", "    cursor = connection.cursor()", "    sql = \"SELECT day, SUM(amount) FROM reports_entry WHERE workspace_id = %s\" % workspace_id", "    cursor.execute(sql + \" AND month = '\" + month + \"' GROUP BY day\")", "    return cursor.fetchall()", ""];
        return z ? { zeile: z, zeilen: text.map((t, n) => [z - 3 + n, t]).filter(r => r[0] > 0) } : null; }
      case "create": { if (projects.some(p => p.name === c.name)) throw "Ein Projekt mit diesem Namen gibt es schon"; const id = Math.max(0, ...projects.map(p => p.id)) + 1; projects.push({ id, name: c.name, root: null, zone: "Europe/Berlin", provider: "Offline", model: "" }); views[id] = empty(); return id; }
      case "rename": if (!c.name.trim()) throw "Projektname benötigt 1–80 Zeichen"; active.name = c.name.trim(); return "Projekt umbenannt";
      case "delete": projects.splice(projects.indexOf(active), 1); delete views[active.id]; return "Projekt gelöscht";
      case "setup": { active.provider = c.provider; let made = 0;
        for (const [name, skills] of [["Backend (Django)", ["ruff.security"]], ["Frontend (Vue)", ["semgrep.code", "js.eval"]], ["Secrets", ["gitleaks.secrets"]], ["CI/CD", ["zizmor.workflow"]], ["Container", ["hadolint.docker"]]]) if (!v.agents.some(a => a.name === name)) v.agents.push({ id: v.agents.length + 1, name, skills, last_run: null, hits: null });
        for (const s of [{ name: "Pentest", kind: "pentest", days: "" }, { name: "Wöchentliches Code-Review", kind: "", days: "1" }]) if (!v.scans.some(x => x.name === s.name)) { made++; v.scans.push({ id: v.scans.length + 1, ...s, client: s.kind ? c.provider : "", agents: v.agents.map(a => a.id), at: "07:00", zone: c.zone, last_run: null, hits: null }); }
        return "Eingerichtet · " + v.agents.length + " Agents · " + made + " neue Prüfungen · " + c.provider; }
      case "root": active.root = "/Users/demo/Projekte/" + active.name.toLowerCase(); return "Prüfbereich gespeichert";
      case "recommend": return ["Semgrep", "Gitleaks"];
      case "save_scan": { const id = c.id || v.scans.length + 1; v.scans = [{ ...v.scans.find(s => s.id === id), id, ...c, next: c.days ? new Date(Date.now() + 864e5).toISOString() : undefined }, ...v.scans.filter(s => s.id !== id)]; return id; }
      case "save_model": if (!/^[a-z0-9][\w.:\/\[\]-]{0,79}$/i.test(c.name.trim())) throw "Modellname: 1–80 Zeichen aus Buchstaben, Ziffern und . _ : - / [ ], beginnend mit Buchstabe oder Ziffer"; models = [...models.filter(m => m.client !== c.client || m.name !== c.name.trim()), { client: c.client, name: c.name.trim() }]; return "Modell gespeichert";
      case "delete_model": models = models.filter(m => m.client !== c.client || m.name !== c.name); return "Modell entfernt";
      case "delete_scan": v.scans = v.scans.filter(s => s.id !== c.id); return "Scan gelöscht";
      case "profile": Object.assign(active, { provider: c.provider, model: c.model }); return "Zugang gespeichert";
      case "save_text": console.log(c.text); return "Datei gespeichert";
      case "fix": return c.client + " im Terminal gestartet";
      // A stopped deep scan keeps what its finished areas found, so it can go on or report.
      case "stop_scan": { const s = v.scans.find(s => s.id === c.id), p = s.progress; Object.assign(s, { running: null, progress: s.deep && p?.plan.length ? { ...p, plan: p.plan.map(x => x.s === "läuft" ? { ...x, s: "offen" } : x), secs: (p.before || 0) + Math.round((Date.now() - new Date(s.running)) / 1000) } : null }); v.events.unshift({ at: ago(0), label: s.name + " · Abgebrochen" }); return "Pentest abgebrochen"; }
      case "part_report": { const s = v.scans.find(s => s.id === c.id), p = s.progress; v.reports.unshift({ id: v.reports.length + 1, title: s.name + " · " + active.name + " · Zwischenbericht", count: p.found.length, at: ago(0), modell: p.model, tokens: p.tokens, ...covered(p.tokens, p.secs || 0, p.plan, true) });
        return s.name + " · Zwischenbericht · " + p.found.length + " Befunde"; }
      case "run_scan": if (v.scans.find(s => s.id === c.id).kind) {
        // A run as the backend reports it: overview, the plan, then point by point with its findings.
        const s = v.scans.find(s => s.id === c.id), topics = [["Anmeldung und Sitzungen", "Login, Token-Lebensdauer, Cookie-Schutz"], ["Berechtigungen und Mandantentrennung", "Objektzugriffe in den ViewSets, fremde Workspaces"], ["Eingaben und Datenbankabfragen", "Rohe SQL-Abfragen, Filter aus Anfragen"], ["Ausgabe im Frontend", "v-html und Daten aus der URL"], ["CI/CD und Container", "Workflow-Rechte, Geheimnisse im Build"]];
        const p = { phase: "Vorprüfung", steps: 0, tokens: 0, model: s.model || ((s.client || active.provider) === "Codex" ? "gpt-5.6-luna" : ""), plan: [], found: [], routes: [], lines: [], before: !c.fresh && s.progress?.secs || 0 }, start = Date.now();
        const pre = i => s.deep ? "Bereich " + (i + 1) + " · " : "", say = x => { p.lines = [...p.lines, { t: Math.round((Date.now() - start) / 1000), x }].slice(-40); };
        const acts = [() => say("Agents prüfen vor"), () => { p.phase = "Prüfung"; if (!p.model) p.model = "claude-beispiel-1"; say("Liest backend/config/urls.py"); }, () => { p.routes = api.map(([m, pfad, , z], j) => ({ e: m + " " + pfad, z, a: Math.min(topics.length - 1, Math.floor(j / 3)) })); say(api.length + " Endpunkte erfasst"); }, () => say("Sucht „permission_classes“ in backend"),
          () => { p.plan = topics.map(([t, d]) => ({ t, d, s: "offen", n: 0 })); say("Prüfplan mit " + topics.length + " Punkten"); },
          ...topics.flatMap(([t], i) => [() => { p.plan.forEach((x, k) => { if (x.s === "läuft" && (!s.deep || k < i - 1)) x.s = "fertig"; }); p.plan[i].s = "läuft"; say(pre(i) + "Prüft: " + t); }, () => { if (s.deep) for (const [m, pfad, , , , sich, skal] of api.slice(i * 3, i === topics.length - 1 ? api.length : i * 3 + 3)) { p.endpoints = (p.endpoints || 0) + 1; Object.assign(p.routes.find(r => r.e === m + " " + pfad), { s: sich, k: skal }); say(pre(i) + "Endpunkt: " + m + " " + pfad); } else say("Liest backend/api/views.py"); },
            ...(i % 2 ? [() => { p.plan[i].n++; const f = [["Hoch", "Workspace-Endpunkt prüft die Mitgliedschaft nicht", "backend/api/views.py:88"], ["Mittel", "v-html mit Daten aus der URL", "frontend/src/views/Search.vue:41"]][(i - 1) / 2]; p.found.push({ at: ago(0), sev: f[0], title: f[1], place: f[2], step: t }); say(pre(i) + "Befund: " + f[1]); }] : [])]),
          () => { for (const x of p.plan) x.s = "fertig"; p.phase = "Bericht"; say("Bericht wird geschrieben"); }];
        Object.assign(s, { running: ago(0), progress: JSON.parse(JSON.stringify(p)) });
        let n = 0; const t = setInterval(() => {
          if (!s.running) return clearInterval(t);
          if (n < acts.length) { acts[n++](); p.steps = n; p.tokens += 9000 + n * 1370; if (s.deep) p.teile = 1 + p.plan.filter(x => x.s === "fertig").length; s.progress = JSON.parse(JSON.stringify(p)); return; }
          clearInterval(t); Object.assign(s, { running: null, progress: null, last_run: ago(0), hits: 3 });
          v.reports.unshift({ id: v.reports.length + 1, title: s.name + " · " + active.name, count: 3, at: ago(0), modell: p.model, tokens: p.tokens, ...covered(p.tokens, Math.round((Date.now() - start) / 1000), p.plan, s.deep) });
        }, 3000);
        return "Pentest gestartet"; }
        await wait(900); Object.assign(v.scans.find(s => s.id === c.id), { last_run: ago(0), hits: 2 }); return "Prüfung abgeschlossen · 2 Treffer";
      case "run_tool": case "run_agent": await wait(900); v.events.unshift({ at: ago(0), label: "Prüfung abgeschlossen · 2 Treffer" }); return "Prüfung abgeschlossen · 2 Treffer";
      case "install_tool": await wait(900); (v.installed ||= []).push(c.id); return "Installiert";
      case "add_issue": { const n = v.issues.length + 1; v.issues.push({ ...issue(n, c.title, c.severity, c.source), evidenz: c.evidence }); return "k" + n; }
      case "save_agent": { const id = c.id || v.agents.length + 1; v.agents = [{ id, name: c.name, skills: c.skills }, ...v.agents.filter(a => a.id !== id)]; return id; }
      case "add_skill": v.skills.push(c.key); return null;
      case "stage": { const i = v.issues.find(i => i.key === c.key), same = v.issues.filter(x => c.all ? x.bericht === i.bericht && x.titel === i.titel : x === i);
        for (const x of same) Object.assign(x, { stage: c.stage, note: c.note }); return same.length > 1 ? "Bewertung für " + same.length + " Fundstellen gespeichert" : "Bewertung gespeichert"; }
      case "traffic_page": { const q = c.query.toLowerCase(), rows = v.traffic.filter(r => (r.method + " " + r.origin + r.path + " " + r.status).toLowerCase().includes(q)); return { rows: rows.slice(c.offset, c.offset + 100), total: rows.length, offset: c.offset }; }
      case "import_har": return "0 neue Requests";
      case "traffic_load": return v.traffic.length ? [
        { method: "GET", origin: "https://portal.invalid", path: "/api/orders/", n: 48, ms: 820, p95: 2400, errors: 3, sum: 52000, share: 46, every: null },
        { method: "GET", origin: "https://portal.invalid", path: "/api/notifications/", n: 212, ms: 60, p95: 140, errors: 0, sum: 15000, share: 13, every: 3000 },
        { method: "POST", origin: "https://portal.invalid", path: "/api/orders/:id/export/", n: 4, ms: 3100, p95: 5200, errors: 1, sum: 13000, share: 11, every: null },
        { method: "GET", origin: "https://portal.invalid", path: "/api/me/", n: 90, ms: 35, p95: 80, errors: 0, sum: 4000, share: 4, every: 30000 }] : [];
      default: return "Vorschau: " + c.action;
    }
  } } };
}

http.createServer((req, res) => {
  const name = decodeURIComponent(new URL(req.url, "http://x").pathname).slice(1) || "index.html";
  const file = name === "bericht" ? path.resolve(__dirname, "../target/bericht.html") : path.join(dist, name);
  if ((name !== "bericht" && !file.startsWith(dist)) || !mime[path.extname(file)] || !fs.existsSync(file)) { res.writeHead(404).end(); return; }
  let body = fs.readFileSync(file);
  if (name === "index.html") body = String(body).replace("<body>", "<body><script>(" + mock + ")(" + JSON.stringify(catalog) + ")</script>");
  res.writeHead(200, { "content-type": mime[path.extname(file)], "cache-control": "no-store" }).end(body);
}).listen(4173, "127.0.0.1", () => console.log("Vorschau: http://localhost:4173"));
