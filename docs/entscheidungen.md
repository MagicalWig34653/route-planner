# Entscheidungen

Neueste oben. Jede Zeile: was gilt, warum, wann.

| Datum | Entscheidung | Grund |
|---|---|---|
| 29.12.2026 | KI-Programme verbinden sich über OAuth mit PKCE und melden sich selbst an. Die Person wählt: nur ansehen, ansehen und ändern, oder als Admin auch den Server verwalten | So machen es Claude und ChatGPT. Niemand muss Schlüssel kopieren, und jede Verbindung lässt sich einzeln trennen |
| 29.12.2026 | Eine KI kann nicht: Adminrechte vergeben, Konten sperren oder löschen, neue Zugänge ausstellen, die Registrierung öffnen, S3, Mailserver oder Adresse ändern | Eine fremde Anweisung in einem Text könnte sie dazu bringen. Was entscheidet, wer hereinkommt, macht ein Mensch in der App |
| 29.12.2026 | Admins sehen keine Routen anderer, nur deren Anzahl | Routen zeigen, wo jemand wohnt |
| 29.12.2026 | Sichern überschreibt eine Route nur, wenn sie aus der gesicherten Fassung entstanden ist. Hat ein anderes Gerät sie geändert, fragt die App | Zwei Geräte sollen sich nie still etwas wegnehmen |
| 29.12.2026 | Neue Routenbilder kommen erst in die Datenbank und ziehen von dort nach S3 | Sichern geht auch, wenn S3 gerade nicht antwortet |
| 29.12.2026 | Von der KI geplante Routen rechnet der Server mit demselben Rechner, demselben Wegenetz und derselben Höhenmessung wie die App | Die Zahlen in der Liste und auf der Karte sind gleich |
| 28.12.2026 | Bis der Name feststeht, baut der Server das Image selbst aus dem Quelltext. Deshalb gibt es zuerst nur Docker Compose, noch kein Swarm | Es darf kein Image unter einem vorläufigen Namen erscheinen, und Swarm braucht eines aus einer Registry |
| 28.12.2026 | Vor jeder Umstellung prüft die neue Fassung selbst, ob sie mit den Einstellungen und dem Datenschlüssel startet | Bei einem Fehler läuft die alte Fassung weiter |
| 28.12.2026 | Eine S3-Verbindung für Karten und Bilder, Adresse, Region, Bucket und Schlüssel sind reine Einstellungen. Der Server probiert sie aus, bevor er sie behält | Jeder S3-Anbieter passt, und ein Tippfehler fällt sofort auf statt erst bei der ersten Karte |
| 28.12.2026 | Karten aus S3 laufen durch den Server und werden dort in Stücken von 1 MB zwischengespeichert (Standard höchstens 2 GB) | Der Bucket muss nicht öffentlich sein, und beliebte Gegenden belasten S3 nur einmal |
| 28.12.2026 | Bilder ziehen einzeln um: kopieren, vergleichen, umschalten, dann erst das alte löschen | Der Umzug kann jederzeit abbrechen oder pausieren, ohne dass ein Bild verloren geht |
| 28.12.2026 | Beim Domainumzug fragt der Server die neue Adresse selbst und erkennt sich an einer Antwort, die nur er geben kann. Gibt es noch keinen Passkey, wird die Adresse nur berichtigt | Ein Tippfehler darf niemanden aussperren, und auf eine fremde Adresse darf niemand geführt werden |
| 28.12.2026 | Admins bekommen keine Ersatzcodes. Sind alle Passkeys weg, hilft ein Link vom Server (`admin-link --email`) | Ein Ersatzcode wäre ein zweiter, schwächerer Weg in ein Konto, das alle anderen verwaltet |
| 28.12.2026 | Ein Einrichtungslink ersetzt die ganze Anmeldung: frühere Passkeys, Passwort, Ersatzcodes und Geräte gelten danach nicht mehr | Er ist für verlorene Geräte da. Was verloren ist, soll nichts mehr öffnen |
| 28.12.2026 | Anmelden mit Passwort gibt es erst, wenn ein Mailserver eingetragen ist | Ohne Mail gäbe es weder den Code bei auffälligen Anmeldungen noch einen Weg zu einem neuen Passwort |
| 28.12.2026 | Wichtige Änderungen (Passkeys, Rechte, Adresse, Löschen) verlangen, dass man sich in den letzten 15 Minuten ausgewiesen hat | Ein offen liegendes Handy reicht so nicht, um ein Konto zu übernehmen |
| 28.12.2026 | Der Dienst kennt seine Adressen aus der Datenbank. Schnittstelle, Links und Passkeys nutzen nur diese, nie den Namen aus der Anfrage | Sonst könnte eine fremde Adresse, die auf den Server zeigt, Anmeldungen oder Links unterschieben |
| 28.12.2026 | Links für Radcomputer: höchstens 5 MB, 30 Tage, 30 je Stunde und Absender, nur echte GPX-Strecken, die Datei bleibt Zeichen für Zeichen gleich | Das ist das Einzige, was ohne Konto auf den Server kommt. Es soll kein kostenloser Dateispeicher werden |
| 28.12.2026 | Datenbankänderungen fügen nur hinzu. Eine ältere Fassung läuft mit einer neueren Datenbank weiter | Der Rückweg nach einem Update braucht dann keine Sicherung |
| 28.12.2026 | Mit Konto rechnet der Server ab 50 km Strecke zwischen zwei Punkten, die App entscheidet nach der Luftlinie ab 35 km. Darunter und ohne Konto rechnet immer der Browser | Bis 50 km dauert es auf einem gebremsten Browser (ungefähr ein mittleres Handy) üblich unter 1 s, in 9 von 10 Fällen unter 1,5 s. Darüber sind es schnell über 4 s, ab 100 km bis 19 s und mehr |
| 28.12.2026 | Höhenmeter: Gelände bis Kachelstufe 11, alle 20 m ein Wert, Auf und Ab unter 5 m zählt nicht. Weicht die Straße mehr als 20 m vom Gelände ab, gilt die Höhe aus dem Wegenetz | Gelände allein zählt an Tunneln den Berg mit (Timmelsjoch 2.149 statt rund 1.800 m), das Wegenetz allein liegt in Hügelland bis 36 % zu niedrig. Zusammen: Ötztaler Radmarathon 5.506 m, veröffentlicht 5.500 m |
| 28.12.2026 | Gelände nur bis Stufe 11 (2,9 GB), nicht 12 (12 GB) | Gegenüber Laserdaten im Mittel 1,0 % statt 0,5 % Abweichung, das rechtfertigt den vierfachen Platz nicht |
| 28.12.2026 | Vorgeladen wird eine Ellipse um Start und Ziel in Stücken von 32 KB | Der Rechner sucht in dieser Form; ein gleich breiter Streifen führte zu vielen einzelnen Nachladungen |
| 28.12.2026 | Die Karte enthält nur Landes- und Ländergrenzen | Gemeindegrenzen machten sie unleserlich und im Test 14 % größer |
| 28.12.2026 | Die EU-Karte wird in Blöcken der Kachelstufe 6 gebaut | Passt auf eine kleine Platte, keine Kachel liegt doppelt, einzelne Blöcke lassen sich neu bauen |
| 28.12.2026 | Suchdateien sind einfache Namenslisten, das Wichtigste zuerst: eine für alle Orte der EU, dazu je Kachel der Stufe 8 (rund 100 km) eine mit Straßen und Zielen. Geladen werden alle Kacheln, die der Ausschnitt berührt | Der Browser durchsucht den Text direkt in wenigen Millisekunden, ein eigener Suchindex ist nicht nötig. Größere Gebiete wären bis 10 MB groß, so sind es höchstens rund 1 MB |
| 28.12.2026 | Streckenrechner ist brouter-rust als WebAssembly, auf einen Commit festgelegt | Gleiche Ergebnisse wie BRouter, läuft im Browser und auf dem Server |
| 28.12.2026 | Ohne Konto rechnet und sucht der Server nie | Er liefert nur Dateien aus und bleibt damit klein und kostenlos zu betreiben |
| 28.12.2026 | Lizenz AGPL-3.0, neutraler Arbeitsname `route-planner` | Der endgültige Name ist offen; vorher erscheint kein Image |
