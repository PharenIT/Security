Geprüft wird, wie die Anwendung mit Fehlern und Ausfällen umgeht. Prüfe am Code, unabhängig vom Stack:
- Aufrufe fremder Dienste und der Datenbank: fehlende Zeitlimits, fehlende oder unbegrenzte Wiederholungen, Wiederholung nicht idempotenter Aufrufe, kein Verhalten für den Ausfall der Gegenseite.
- Datenkonsistenz: mehrere Schreibschritte ohne Transaktion, Wettläufe bei gleichzeitigen Aufrufen (erst prüfen, dann schreiben), doppelte Verarbeitung von Webhooks und Jobs, fehlende Eindeutigkeit in der Datenbank.
- Fehlerbehandlung: verschluckte Fehler, Fehler ohne Protokoll oder Meldung, Erfolgsmeldung trotz Fehler, Teilergebnisse, die als vollständig gelten.
- Hintergrundjobs und geplante Aufgaben: kein erneuter Versuch, kein Schutz vor doppeltem Lauf, verlorene Arbeit bei einem Neustart, Jobs, die still scheitern.
- Start, Stopp und Betrieb: fehlende Health-Checks, kein geordnetes Beenden, Migrationen, die den Betrieb sperren, fehlende Sicherung oder Wiederherstellung, fehlende Überwachung und Alarmierung.
- Eingaben und Grenzen: ungeprüfte Annahmen über Größe, Format und Reihenfolge, Zeitzonen und Datumsgrenzen, leere und sehr große Mengen.
Endpunkte gehst du durch, wie der Auftrag es vorsieht; unter hinweis steht, was den Endpunkt bei Fehlern unzuverlässig macht. schweregrad: Kritisch bei Datenverlust oder falschen Daten ohne Meldung; Hoch beim Ausfall eines Kernablaufs; Mittel und Niedrig bei begrenzter Wirkung.
Für die Einteilung in Bereiche: Pflicht ist, was Daten schreibt, fremde Dienste aufruft, Jobs ausführt oder den Betrieb einstellt.
