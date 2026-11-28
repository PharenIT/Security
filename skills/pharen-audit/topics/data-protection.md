Geprüft wird der Umgang mit personenbezogenen Daten im Code, als technische Grundlage für die DSGVO. Eine Rechtsberatung ist das nicht; sage das im Fazit. Prüfe am Code, unabhängig vom Stack:
- Bestand: welche personenbezogenen Daten gespeichert werden, in welchen Modellen und Feldern, und ob jedes Feld einen erkennbaren Zweck hat (Datenminimierung).
- Protokolle und Fehlerberichte: personenbezogene Daten, Tokens oder Inhalte in Logs, Fehlermeldungen, Analyse- und Tracking-Aufrufen.
- Weitergabe: welche Daten an fremde Dienste gehen (E-Mail, Zahlung, Analyse, KI-Dienste, Fehlerdienste), in welchem Umfang und in welches Land, soweit erkennbar.
- Löschung und Aufbewahrung: ob sich ein Konto mit allen abhängigen Daten löschen lässt, Fristen, Reste in Dateien, Caches und Sicherungen, weiches Löschen ohne spätere Bereinigung.
- Auskunft und Export: ob sich die Daten einer Person vollständig ausgeben lassen.
- Einwilligung: Tracking und Cookies vor der Einwilligung, Newsletter ohne Bestätigung, fehlender Widerruf.
- Zugriff: wer intern welche personenbezogenen Daten sieht (Admin-Oberflächen, Exporte, Support-Zugänge), Trennung zwischen Mandanten.
- Schutz: Verschlüsselung besonders schützenswerter Felder, echte Daten in Test- und Beispieldateien.
Endpunkte gehst du durch, wie der Auftrag es vorsieht; unter hinweis steht, welche personenbezogenen Daten der Endpunkt annimmt oder ausgibt. schweregrad: Kritisch und Hoch, wenn personenbezogene Daten ohne Grundlage Dritten zugänglich werden oder sich nicht löschen lassen; Mittel bei fehlender Auskunft, fehlendem Export oder fehlenden Fristen; Niedrig bei kleineren Lücken.
Für die Einteilung in Bereiche: Pflicht ist, was personenbezogene Daten speichert, ausgibt, protokolliert oder an fremde Dienste gibt.
