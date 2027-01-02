# Sicherheitsprüfung: Anmeldung und Rechte

Stand 29.12.2026. Geprüft wurde der Dienst in `crates/server` mit den Seiten für Konto, Einladung und KI-Verbindung.

## Wie geprüft wurde

Vier Prüfer haben unabhängig voneinander nur den Quelltext gelesen, jeder einen Bereich: Anmelden und Sitzungen, Konten und Adminrechte, KI-Verbindungen, Daten und fremde Eingaben. Jeder Fund wurde danach im Code nachvollzogen und mit einem Test gegen den laufenden Dienst nachgestellt, der vor der Behebung fehlschlug (`crates/server/tests/security.rs`). Dazu kam ein Abgleich der Abhängigkeiten mit den bekannten Schwachstellen (`cargo audit`, `npm audit`).

Angenommen wurden als Angreifer: Fremde ohne Konto, eingeladene Personen, jemand mit gestohlener Sitzung, gestohlenem Link oder KI-Schlüssel, eine bösartige Webseite oder KI und jemand mit einer Kopie der Datenbank ohne Datenschlüssel. Wer den Server selbst betreibt, gilt als vertrauenswürdig.

## Ergebnis

Niemand fand einen Weg, sich als jemand anderes anzumelden oder fremde Routen, Ordner und Bilder zu sehen oder zu ändern. Gefunden wurden 17 schwächere Stellen, keine davon kritisch oder hoch. Alle sind behoben.

### Mittel

| Fund | Behoben durch |
|---|---|
| Eine Anfrage, deren zweiter Teil absichtlich später kam, galt noch, nachdem die Sitzung beendet war. So ließ sich zum Beispiel noch eine KI verbinden | Nach dem vollständigen Empfang wird die Sitzung noch einmal geprüft |
| Eine KI mit Adminrecht konnte die Registrierung für alle öffnen | Das Werkzeug gibt es nicht mehr. Einladen verlangt bei einer KI jetzt eine Rückfrage |
| Beim Ändern einer Route wurde der Platz des Kontos nicht geprüft. Eine Person konnte die Datenbank füllen | Dieselbe Grenze wie beim Sichern, auch bei gleichzeitigen Anfragen |
| Fremde konnten den Platz für Links auf Radcomputer aufbrauchen, dann bekam niemand mehr einen | Höchstens 100 MB je Absender, Fremde zusammen höchstens die Hälfte |
| Nach Sperren und Entsperren galten alte KI-Verbindungen wieder | Sperren beendet sie endgültig |

### Niedrig

| Fund | Behoben durch |
|---|---|
| Einladen ging ohne frische Bestätigung, mit einer gestohlenen alten Sitzung | Verlangt jetzt wie die anderen wichtigen Änderungen eine Bestätigung |
| Links eines Admins galten weiter, wenn die Person kein Admin mehr war | Sie enden mit dem Adminrecht, dem Sperren oder Löschen |
| Wer Admin wurde, behielt Sitzungen, die mit Passwort begonnen hatten | Alle Geräte und KIs werden abgemeldet, danach geht es nur mit Passkey |
| Schon verschickte Links zum Zurücksetzen galten nach neuem Passwort oder neuer Adresse weiter | Sie enden sofort |
| Mit Konto oder Einladung ließ sich ohne Grenze ausprobieren, welche E-Mail-Adressen ein Konto haben | Höchstens 5 Versuche je Stunde und Konto, 20 je Einladung |
| Die Antwort auf ein falsches Passwort dauerte mit Konto minimal länger | Gleicher Aufwand in beiden Fällen |
| Codes der Authenticator-App ließen sich mit bekanntem Passwort auf Dauer durchprobieren | Höchstens 100 am Tag |
| Ein kopierter KI-Schlüssel fiel nicht auf, wenn er zweimal erneuert wurde | Jeder alte Schlüssel einer Verbindung beendet sie |
| Eine KI konnte Leute über die Zustimmungsseite ohne Klick auf eine fremde Seite schicken | Fehler stehen auf der Seite, es geht nirgendwohin |
| Eine Person konnte mit vielen Anfragen die Streckenberechnung für alle blockieren | Eine Berechnung je Person, höchstens 20 Sekunden Wartezeit |
| Grenzen für Ordner und KI-Verbindungen ließen sich mit gleichzeitigen Anfragen umgehen | Anfragen eines Kontos warten aufeinander |
| Ungewöhnliche Zeichen in der Absenderangabe verdeckten die echte Adresse. In der Datenbank ließen sich Adressen von Absendern erraten | Die Angabe des Proxys zählt immer. Gespeichert wird nur noch ein mit dem Datenschlüssel gebildeter Wert |

## Bewusst so

- **Ohne Mailserver** sieht ein Admin den Link, mit dem jemand die Anmeldung neu einrichtet, und könnte ihn selbst benutzen. Mit Mailserver geht er nur an die Person.
- **Beim Umzug auf eine andere Adresse** meldet ein Link einmalig für eine Minute dort an. Die neue Seite zeigt den Namen des Kontos.
- **Der Name einer KI** ist frei gewählt. Die Zustimmungsseite sagt das und zeigt, wohin die Antwort geht.
- **Links für Radcomputer** kann öffnen, wer sie kennt. Sie lassen sich nicht zurückziehen und verschwinden nach 30 Tagen.
- **Grenzen gelten je Absender.** Gegen sehr viele Absender gleichzeitig hilft nur der Schutz vor dem Server.

## Nicht geprüft

- Der Betrieb mit einer echten Domain, echtem Reverse Proxy und echtem S3-Anbieter. Geprüft ist nur der örtliche Aufbau.
- Das Innere der Bibliotheken, etwa `webauthn-rs`. Eine bekannte Schwachstelle hat keine der 434 Rust-Abhängigkeiten und keines der npm-Pakete; `chrono`, das andere Pakete mitbringen, wird nicht mehr gepflegt (RUSTSEC-2026-0543).

## Nachtrag 29.12.2026: Ausfahrten, gemeinsames Planen, ohne Netz

Zwei Prüfer haben unabhängig voneinander nur den Quelltext gelesen: einer die Einladungen zur Ausfahrt, einer das gemeinsame Planen und was auf dem Gerät bleibt. Die Behebungen haben Tests, die vorher fehlschlugen (`crates/server/tests/rides.rs`, `together.rs`, `app/tests/service/together.spec.ts`, `app/tests/unit/meeting.test.ts`), außer wo unten „ohne eigenen Test“ steht.

| Stufe | Fund | Behoben durch |
|---|---|---|
| Hoch | Das versteckte Zuhause ließ sich aus dem Anfang der Strecke zurückrechnen (Kreis mit genau 500 m) | Kreis versetzt, Größe 750 bis 1.000 m, für denselben Ort gleich, nur mit dem Datenschlüssel zu berechnen |
| Hoch | Wer mitplant, konnte zur fremden Route eine Ausfahrt oder einen GPX-Link anlegen und sie damit veröffentlichen | Nur noch die Person, der die Route gehört |
| Mittel | „Nächster Punkt an der Strecke“ zeigte allen fast die Haustür | Auf 500 m gerundet |
| Mittel | Wer mitplant, bekam die geöffnete Originaldatei und konnte sie ersetzen | Er bekommt sie nicht, die gespeicherte bleibt |
| Mittel | Nach dem Abmelden blieben Ausfahrten und die Kopie der Route auf dem Gerät; ein laufendes Speichern schrieb Gelöschtes zurück | Abmelden und Kontowechsel löschen beides; Gelöschtes wird nicht mehr geschrieben (letzteres ohne eigenen Test) |
| Mittel | Eine KI, die nur ansehen darf, bekam den Einladungslink; Ausfahrten anlegen ging ohne Rückfrage | Link nur mit Änderungsrecht, Anlegen mit Rückfrage |
| Niedrig | Ein Link zum Mitplanen trat ohne Frage bei | Erst nach „Mitplanen“ |
| Niedrig | Ohne Anmeldung fragte die App beim gemeinsamen Planen weiter nach | Sie hört auf (ohne eigenen Test) |
| Niedrig | Unsichtbare oder umdrehende Zeichen in Namen | Werden abgelehnt |
| Niedrig | Öffnen einer Ausfahrt ohne Grenze, teure Arbeit vor der Bremse, eine Person konnte eine Ausfahrt schnell füllen, sehr lange Strecken | Grenzen vor der Arbeit, 100 Zusagen je Ausfahrt und Tag, höchstens 10.000 Punkte (ohne eigenen Test) |
| Niedrig | Entfernte Mitplanende behielten ihre Kopie, Ausfahrten blieben für immer auf dem Gerät | Beides wird gelöscht (ohne eigenen Test) |

### Bewusst so

- Gäste ohne Konto haben auf ihrem Gerät Start und Weg zum Treffpunkt, damit er ohne Netz da ist. Wer das Gerät in die Hand bekommt, sieht ihn. „Ich komme nicht mit“ löscht alles, sonst 14 Tage nach der Ausfahrt beim Öffnen der Liste.
- Der Betreiber des Servers kann aus den angeforderten Karten- und Wegestücken ungefähr sehen, wo jemand startet. Die anderen Teilnehmer können das nicht.
- Eine Strecke, die unterwegs noch einmal am Zuhause vorbeiführt, zeigt diese Stelle wie jede andere.
- Gleiche Namen in einer Ausfahrt sind möglich.
- Texte, die andere schreiben (Namen, Routennamen), kommen auch bei einer KI an. Schwere Änderungen verlangen dort eine Rückfrage, die aber die KI selbst bestätigt.

### Nicht geprüft

- iPhone und Safari: Service Worker, Speichern ohne Netz und die neuen Seiten liefen nur in Chromium.
- Echte Geräte im Flugmodus, echte Domain mit HTTPS.
- Ob ein Browser den Speicher nach längerer Zeit selbst leert.
- Ein gleichzeitiges „Beenden“ und Sichern durch Mitplanende unter Last.

## Nachtrag 29.12.2026: Einladungen und Rechte mit dem Skill `security-audit`

Gezielte Prüfung (keine volle Prüfung des ganzen Projekts) nach dem Zusammenführen mit `main`, nur am Quelltext: Einladungen zur Ausfahrt, Links zum Mitplanen, Rechte an Routen, Konto-Einladungen, Rechte der KI-Anbindung und was auf dem Gerät bleibt.

Keine Funde mit hoher oder mittlerer Stufe.

| Stufe | Fund | Behoben durch |
|---|---|---|
| Niedrig | Namen von Ausfahrten und Konten durften Text umdrehende oder unsichtbare Zeichen enthalten, Namen von Mitfahrenden nicht. Gäste und Mitplanende lesen beide | Gleiche Regel für alle drei (`crates/server/tests/rides.rs`). Verbindungszeichen, die manche Schriften und Bilder brauchen, bleiben jetzt erlaubt |

Außerdem gefunden, kein Sicherheitsproblem: Schlug beim Speichern für ohne Netz ein einzelner Kartenabruf fehl, ging die ganze Karte verloren. Jetzt wird bis zu dreimal gefragt (`app/tests/unit/keep.test.ts`).

Von den oben „ohne eigenen Test“ geführten Behebungen haben jetzt Tests: Gelöschtes wird nicht zurückgeschrieben (`keep.test.ts`), ohne Anmeldung hört das Nachfragen auf und Entfernte verlieren ihre Kopie (`together.spec.ts`), 100 Zusagen je Ausfahrt und Tag (`rides.rs`), höchstens 10.000 Punkte (`rides.rs` im Quelltext). Weiter ohne Test: alte Ausfahrten werden vom Gerät gelöscht.

## Nachtrag 31.12.2026: Gruppen

Gezielte Prüfung der Rechte an Gruppen und Touren: eigene Durchsicht und ein zweiter Prüfer, der nur den Quelltext las. Keine Lücke, durch die jemand mehr sieht oder ändert, als die Rolle erlaubt. Die Tests stehen in `crates/server/tests/groups.rs` und `app/tests/service/groups.spec.ts`.

| Stufe | Fund | Behoben durch |
|---|---|---|
| Mittel | Der vorausgefüllte Name einer Tour kam von der Route und konnte die Straße des Starts enthalten | Der Name wird neu eingegeben |
| Mittel | Ein Treffpunkt ohne Ortsnamen hieß „An der Strecke, km 2“ und verriet den Abstand zum Start | Er heißt „Punkt an der Strecke“ |
| Niedrig | Eine KI konnte ohne Rückfrage Text für alle sichtbar machen (Gruppe anlegen, Tour zurückgeben) | Beides verlangt eine Rückfrage |
| Niedrig | War die einzige verantwortliche Person gesperrt und allein, konnten weiter Leute in eine führungslose Gruppe kommen | Beitreten wird abgelehnt |
| Niedrig | Überschneiden sich die Kreise um Start und Ziel, konnte das Ende der Kopie wieder in einem liegen | Gekürzt wird, bis beide eingehalten sind (ohne eigenen Test) |

### Bewusst so

- Führt eine Strecke nach dem Treffpunkt noch einmal am Zuhause vorbei, zeigt die Kopie diese Stelle wie jede andere (wie bei Ausfahrten).
- Die Enden vieler Touren derselben Person liegen auf einem Kreis, dessen Mitte höchstens 250 m neben dem Zuhause liegt (wie bei Ausfahrten).
- Wer aus einer Gruppe entfernt wird, kommt mit einem noch gültigen Link oder in eine offene Gruppe wieder hinein. Eine Sperrliste gibt es nicht; die App sagt es beim Entfernen.
- Was der Name einer Tour oder eines Treffpunkts verrät, liegt in der Hand der Person, die ihn schreibt.

### Nicht geprüft

- iPhone und Safari (WebKit startet auf der Prüfmaschine nicht), echte Geräte, echte Domain mit HTTPS.
- Das Image und die Deploy-Prüfungen (kein Docker).
- Gleichzeitiges Kontolöschen und Verlassen unter Last.

## Nachtrag 01.01.2027: Gruppen „Nur mit Einladungslink“, neue Fassungen, Übersicht

Eigene Durchsicht der neuen Wege. Die Tests stehen in `crates/server/tests/groups.rs`.

| Stufe | Fund | Behoben durch |
|---|---|---|
| Mittel | Gruppen „Nur mit Einladungslink“ standen für alle Konten in der Liste | Sie sieht nur, wer dabei ist, angefragt hat oder den Link öffnet |
| Niedrig | „Verlassen“ verriet Außenstehenden, ob es eine Gruppe gibt | Ohne Platz oder Anfrage heißt die Antwort „gibt es nicht“ |

Geprüft: Die Übersicht aller Touren zeigt nur Gruppen, in denen man Mitglied ist, und darin dieselben Touren wie die Gruppenseite. Eine neue Fassung schlägt nur vor, wer die Tour vorgeschlagen hat, in derselben Gruppe; dass eine wartet, sehen nur diese Person und die Verantwortlichen.

## Nachtrag 31.12.2026: Runde finden, KI-Grenze und ihre Rechte

Eigene Prüfung durch die bauende Sitzung am Quelltext, keine unabhängigen Prüfer. Tests: `crates/server/tests/rounds.rs`.

| Frage | Stand |
|---|---|
| Kommt man an der Monatsgrenze vorbei? | Nein in den Tests: auch bei gleichzeitigen Wünschen, gleiche Zählung über App und KI-Verbindung. Der Zähler wird unter Sperre der Kontozeile gesetzt, bevor gefragt wird |
| Wer ändert die Grenze? | Nur ein Admin in der App mit frischer Bestätigung. Eine KI-Verbindung kann die Zahlen lesen, nicht ändern |
| Kommt man an fremde Vorschläge? | Nein: sie hängen am Konto. Speichern über MCP braucht Schreibrecht und Rückfrage |
| Was erfahren Admins? | Summen je Monat, weder wer gefragt hat noch was |
| Was geht an den Anbieter? | Wunschtext und Ortsnamen im Umkreis. Schlüssel und Adresse kommen nur aus der Umgebung, Weiterleitungen werden nicht befolgt, der Schlüssel steht in keinem Log |
| Kann ein Wunsch die KI zu etwas bringen? | Die Antwort hat ein festes Format; Orte außerhalb der Liste werden verworfen; Zahlen kommen immer vom Streckenrechner |
| Kann jemand den Server beschäftigen? | Eine Suche je Person, höchstens zwei Berechnungen zugleich (mit dem Planen geteilt), 45 Sekunden je Frage, 60 Fragen je Stunde |

Dabei gefunden und behoben:

| Fund | Behoben durch |
|---|---|
| Während die KI antwortete (bis 30 Sekunden), war ein Rechenplatz belegt, auf den auch das Planen wartet | Der Platz wird erst nach der Antwort belegt (ohne eigenen Test) |
| Wer währenddessen die Seite schloss, hinterließ einen Wunsch ohne Kosten | Die Anfrage an die KI läuft zu Ende und wird notiert |
| Antwortet statt des eingestellten Modells ein Ersatzmodell, wurde es womöglich zu billig gerechnet | Unbekannte Modelle zählen zum höheren Preis |

Bleibt so:

- Antwortet die KI erst nach 30 Sekunden oder gar nicht, zählt der Wunsch nicht und es stehen keine Kosten da, auch wenn der Anbieter etwas berechnet.
- Die Grenze gilt je Konto. Wer mehrere Konten hat, hat mehrere Grenzen; ein Gesamtdeckel für den Server fehlt.
- Der KI-Schlüssel ist eine Umgebungsvariable (`.env`, sichtbar für die, die den Server verwalten), kein Docker-Secret. `ROUTE_PLANNER_AI_KEY_FILE` geht, ist in den Skripten aber nicht verdrahtet.

Nachtrag 01.01.2027: Punkte tragen jetzt Name und Öffnungszeit ihres Stopps. Beides kommt vom Client und wird begrenzt (100 und 300 Zeichen, keine unsichtbaren Zeichen), nur als Text angezeigt und nicht in GPX-Dateien geschrieben. Wer gemeinsam plant, sieht es wie den Rest der Route. Abbrechen in der App setzt keinen Zähler zurück. Der Speicherbedarf je Route bleibt unter derselben Obergrenze.

Nicht geprüft: ein echter Aufruf der Claude API, das Verhalten unter vielen gleichzeitigen Suchen, ein Abgleich der Abhängigkeiten (`cargo audit`, `npm audit`; neue Abhängigkeiten gibt es nicht).

## Nachtrag 01.01.2027: Trainingskalender

Am Quelltext geprüft: Anfragen der App und Werkzeuge für KI rund um Trainings und Vorlagen. Keine Funde.

- Jede Abfrage ist an das angemeldete Konto gebunden. Fremde Trainings und fremde Routen gelten als „gibt es nicht“ (`crates/server/tests/training.rs`, `nobody_gets_to_the_training_of_somebody_else`).
- Eine KI, die nur ansehen darf, kann nichts anlegen, ändern oder löschen (`an_assistant_reads_and_changes_the_plan`).
- Anzahl, Länge und Inhalt sind begrenzt; gleichzeitige Anfragen eines Kontos warten aufeinander, sodass die Grenzen halten.
- Mit dem Konto verschwinden auch Trainings und Vorlagen. Wer alles mitnimmt, bekommt sie als Textdatei.
