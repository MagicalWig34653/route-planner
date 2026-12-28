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
