---
name: pharen-audit
description: Read-only white-box review of your own repository that ends in a report for developers and management. Five topics - security (default), scalability, AI slop, reliability, data protection (GDPR basics). Use for "audit this repo", "white-box pentest", "security review", "does this scale", "find AI slop", "check reliability", "GDPR check", or in German "Pentest", "Sicherheitsprüfung", "Skalierung prüfen", "AI-Slop finden", "Zuverlässigkeit prüfen", "Datenschutz prüfen". Works on any stack, with extra depth for Django, Vue, Python, TypeScript, CI/CD and containers.
license: PolyForm-Noncommercial-1.0.0
metadata:
  author: Pharen
  homepage: https://github.com/PharenIT/Security
---

# Pharen Audit

The review brief that the Pharen Security desktop app runs, usable on its own in Claude Code, Codex or any agent that reads skills.

## Rules

- Review only a repository the user owns or is authorised to review. If that is unclear, ask first.
- Read only: change no files, install nothing, use no network, touch no running system.
- Report only what the code proves, with file and line. Verification steps describe which call reaches which code path and which check is missing - never a ready-made attack.
- Never repeat a secret in clear text.

## How to run it

1. Pick the topic from the request. Without one, the topic is security.

   | Topic | Brief |
   | --- | --- |
   | Security | [AUFTRAG.md](AUFTRAG.md) alone |
   | Scalability | [themen/skalierung.md](themen/skalierung.md) |
   | AI slop | [themen/slop.md](themen/slop.md) |
   | Reliability | [themen/zuverlaessigkeit.md](themen/zuverlaessigkeit.md) |
   | Data protection | [themen/datenschutz.md](themen/datenschutz.md) |

2. Read [AUFTRAG.md](AUFTRAG.md) completely. It sets the procedure, the plan and the fields of the result.
3. For a topic other than security, read its brief as well. The topic then replaces security as the subject: findings, plan and coverage are about that topic, and CVSS is left out.
4. Work through the plan to the end. In a large repository, split the work into areas (apps, packages, services) and review them one after another.
5. Write the result as a Markdown report with the fields AUFTRAG.md lists under "Ergebnis": summary, three improvements, conclusion, scope, endpoint inventory, coverage, findings.

The briefs are written in German. Write the report in the language the user writes in.

The status lines (`ROUTE:`, `PLAN:`, `SCHRITT:`, `BEFUND:`) feed the app's live view. Outside the app they are optional; a short progress note per plan item is enough.

## Going deeper on security

For a full audit with attack classes, a candidate gate and validated findings, use the `security-audit` skill in this repository.
