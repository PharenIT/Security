# Pharen Security

**KI-Sicherheitsprüfung und White-Box-Pentest für den eigenen Code – als native Desktop-App, als Claude-Code-Plugin und als Agent-Skills für Codex.**

[English](README.md) · [Website](https://pharenit.github.io/Security/) · Privat kostenlos, im Unternehmen einmalig 100 € · von [Pharen](https://pharen.de)

Pharen Security liest euer Repository, ändert nichts und liefert einen Bericht, mit dem Entwicklung und Geschäftsführung arbeiten können: jeder Endpunkt, jeder Befund mit Datei und Zeile, dazu die Schritte zum Nachvollziehen und Beheben. Es läuft über das KI-Abo, das ihr schon habt (Claude Code oder Codex): kein API-Schlüssel und kein weiterer Dienst, der euren Code bekommt.

![Übersicht der offenen Befunde nach Schweregrad](docs/overview.png)

<sub>Alle Bilder zeigen Beispieldaten.</sub>

## Was geprüft wird

| Prüfung | Ergebnis |
| --- | --- |
| **Pentest** | White-Box-Sicherheitsprüfung: Anmeldung, Berechtigungen und Mandantentrennung, Eingaben, Geheimnisse, Konfiguration, CI/CD und Container. Befunde mit CVSS 4.0. |
| **Security-Audit** | Dieselbe Prüfung nach den Angriffsklassen und Belegregeln des `security-audit`-Skills von Cloudflare. |
| **Skalierung** | N+1-Abfragen, fehlende Indizes, Listen ohne Grenze, langsame Arbeit im Aufruf. Bewertet jeden Endpunkt. |
| **AI-Slop** | Toter, doppelter und halbfertiger Code, der plausibel aussieht, aber nirgends verdrahtet ist. |
| **Zuverlässigkeit** | Fehlende Zeitlimits, unsichere Wiederholungen, Wettläufe, verschluckte Fehler, Jobs, die doppelt laufen können. |
| **Datenschutz** | Wo personenbezogene Daten gespeichert, protokolliert und weitergegeben werden – die technische Grundlage für die DSGVO. Keine Rechtsberatung. |
| **Code-Review** | Geplante Scans mit mitgelieferten Open-Source-Scannern: Semgrep, Ruff, Gitleaks, Hadolint, actionlint, zizmor und ast-grep-Regeln für Django, DRF, Vue und Compose. |

Gebaut für Django, Vue, Python, TypeScript, CI/CD und Container; die KI-Prüfungen arbeiten mit jedem Stack.

## Die App

Eine native Desktop-App (Rust und Tauri) für macOS, mit einem Build-Skript für Windows.

- **Deep Scan** teilt ein großes Repository in Bereiche und prüft mehrere gleichzeitig. Ein Lauf, der stoppt – Nutzungsgrenze, zugeklappter Laptop, anderes Modell –, macht dort weiter, wo er stand.
- **Live-Ansicht** von Plan, Bereichen, jedem gefundenen Endpunkt und jedem Befund in dem Moment, in dem er belegt ist.
- **Endpunkte als Tabelle und Karte**: jede Route mit Zugriff, Urteil zur Sicherheit und Urteil zur Skalierung.
- **Berichte** als lesbares Dokument mit Zusammenfassung, Umfang, Abdeckung und Befunden im Detail; ein Zwischenbericht geht jederzeit.
- **Befunde** aus allen Prüfungen in einer Liste, mit Einordnung, Nachtest und Export.
- **Projekte**: Alles gehört zu einem Projekt; den Rechner verlässt nur, was euer KI-Client sendet.

| | |
| --- | --- |
| ![Ein Deep Scan mit Laufzeit, Tokens, Bereichen und Befunden](docs/check.png) | ![Tabelle der Endpunkte mit Urteil zu Sicherheit und Skalierung](docs/endpoints.png) |
| ![Karte der Endpunkte nach Sicherheit und Skalierung](docs/map.png) | ![Alle Befunde mit Schweregrad und Status](docs/findings.png) |

### Aus dem Quelltext bauen

Voraussetzung: Rust, Python 3 und macOS auf Apple Silicon. Der erste Build lädt die Scanner in festen Versionen von ihren Herstellern und prüft ihre Prüfsummen.

```bash
git clone https://github.com/PharenIT/Security.git && cd Security
```

```bash
sh scripts/package-mac.sh
```

```bash
open "bundles/Pharen Security.app"
```

Danach einen Projektordner wählen und unter *Einstellungen → KI-Zugang* Claude Code oder Codex verbinden.

## Terminal und MCP

Derselbe Arbeitsbereich geht auch ohne Fenster. `pharen` liegt neben der App; es gibt kein Konto und keinen Server.

```bash
pharen scan                        # den aktuellen Ordner prüfen
pharen scan --diff origin/main     # nur, was ein Branch geändert hat
pharen findings                    # offene Befunde, schwere zuerst
pharen finding PT-3                # Beleg und Behebung
pharen report --format pdf         # der letzte Bericht
```

Mit `--fail-on hoch` endet der Befehl mit Exit-Code 2, wenn offene Befunde ab dieser Schwere bleiben. `pharen findings --format sarif` liefert die Befunde für GitHub Code Scanning. Alle Befehle zeigt `pharen help`.

Als MCP-Server kann euer Coding-Agent damit Prüfungen starten, Befunde lesen und Entscheidungen festhalten:

```bash
claude mcp add pharen -- pharen mcp
```

Hier gestartete Prüfungen erscheinen in der App und umgekehrt.

## Die Skills

Die Aufträge, die die App ausführt, liegen als Agent-Skills in [`skills/`](skills):

- **`pharen-audit`** – die lesende Prüfung mit den fünf Themen von oben.
- **`security-audit`** – der Audit-Ablauf von Cloudflare in sechs Phasen, unverändert übernommen.

### Claude-Code-Plugin

```text
/plugin marketplace add PharenIT/Security
/plugin install pharen-security@pharen
```

Danach nach einem Audit fragen oder einen Skill direkt aufrufen: `/pharen-security:pharen-audit` oder `/pharen-security:security-audit`.

### Codex und andere Agents

Codex liest Skills aus `.agents/skills` im Repository oder im Benutzerordner:

```bash
git clone https://github.com/PharenIT/Security.git && mkdir -p ~/.agents/skills && cp -R Security/skills/* ~/.agents/skills/
```

Oder mit der Skills-CLI, für jeden Agent, den sie unterstützt:

```bash
npx skills add PharenIT/Security
```

## So läuft eine Prüfung

1. **Überblick** – der Agent erfasst Routen, Views, Jobs und das Frontend und listet jeden Endpunkt.
2. **Plan** – er schreibt einen Prüfplan aus dem, was er gefunden hat, nicht aus einer festen Liste.
3. **Prüfung** – er arbeitet den Plan ab und meldet einen Befund nur, wenn der Code ihn belegt.
4. **Bericht** – Zusammenfassung, drei Verbesserungen, Umfang, Endpunkte, Abdeckung, Befunde mit Schritten zum Nachvollziehen und Behebung.

Der Agent arbeitet nur lesend: Claude Code ausschließlich mit den Werkzeugen `Read`, `Grep` und `Glob`, Codex in seiner Nur-Lese-Sandbox. Die Schritte zum Nachvollziehen nennen, welcher Aufruf welchen Codepfad erreicht und welche Prüfung fehlt; fertige Angriffe stehen in keinem Bericht.

Nur für Code verwenden, der euch gehört oder den ihr prüfen dürft.

## Entwicklung

Die Tests nutzen die mitgelieferten Scanner. Einmal laden; das Build-Skript oben erledigt das ebenfalls.

```bash
python3 scripts/prepare-scanners.py macos
```

```bash
cargo test --locked -p pharen-security
```

```bash
node scripts/preview.cjs
```

Die Vorschau zeigt die Oberfläche mit Beispieldaten unter `http://localhost:4173`. `scripts/ui-smoke.cjs` ist der Oberflächentest, `scripts/screenshots.cjs` erzeugt die Bilder oben neu; beide brauchen Playwright.

## Dank

- [`skills/security-audit`](skills/security-audit) ist der security-audit-Skill von Cloudflare, Inc., MIT-Lizenz, siehe [LICENSE](skills/security-audit/LICENSE).
- Die mitgelieferten Scanner behalten ihre eigenen Lizenzen; der Build legt jeden Lizenztext in die App. Die PDF-Anzeige nutzt PDF.js (Apache 2.0).

## Lizenz

Pharen Security ist quelloffen einsehbar unter der [PolyForm Noncommercial License 1.0.0](LICENSE.md): kostenlos für private und andere nicht kommerzielle Nutzung. Für die Nutzung im Unternehmen braucht es eine kommerzielle Lizenz für einmalig 100 € – [Pharen kontaktieren](https://pharen.de/kontakt).

`skills/security-audit` bleibt unter seiner MIT-Lizenz, die mitgelieferten Scanner behalten ihre eigenen.

## Von Pharen

Wir bauen Pharen Security für unsere eigenen Projekte und geben es weiter.

- [Pharen](https://pharen.de) – KI-Agentur aus Leipzig: Agenten, Automation und Workshops.
- [Pharen Hub](https://hub.pharen.de) – der KI-Workspace für euer ganzes Unternehmen.
