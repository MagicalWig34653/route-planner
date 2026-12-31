# Betrieb

Für den Server genügt der Branch `deploy`. Einrichten: siehe README dort.

Eine ältere Einrichtung aus einem Klon von `main` einmal umstellen: erst `deploy/compose/update.sh` wie bisher, dann in
dem Ordner die drei git-Befehle aus der [README](../README.md#run-your-own-server). Ohne das holt `update.sh` zwar neue
Fassungen, aber keine neuen Skripte mehr.

## Fassungen und Update

- Eine Fassung ist der kurze Commit von `main`, aus dem das Image gebaut wurde, zum Beispiel `1a2b3c4`. `latest` ist die
  neueste, die alle Tests bestanden hat.
- `update.sh` holt zuerst die neuen Skripte (nur Branch `deploy`), dann das Image. Die neue Fassung prüft mit deinen
  Einstellungen, ob sie starten kann. Erst dann wird die Datenbank nach `backups/` gesichert und umgestellt.
- Ohne Terminal (Cron, Skript) fragt `update.sh` nicht und stellt nur mit `--yes` um.
- Wird die neue Fassung nicht bereit, läuft die alte weiter.
- `--rollback` geht zur Fassung davor. Die Daten bleiben, dafür braucht es keine Sicherung.
- Eigene Änderungen an den Skripten bleiben erhalten, solange sie zum neuen Stand passen. Sonst bricht `update.sh` ab,
  ohne etwas zu ändern, und nennt die Dateien.

## Werte in `.env`

Nur was vor dem Start feststehen muss, steht in `.env`; `settings.sh` zeigt und ändert die Werte. Alles andere stellst du
in der App unter „Server verwalten“ ein.

- **Compose:** `.env` enthält den Datenschlüssel und die Passwörter der MariaDB. Bewahre eine Kopie getrennt von den
  Sicherungen auf.
- **Swarm:** Datenbank-Passwort und Datenschlüssel sind Docker-Secrets, nicht in `.env`. Den Datenschlüssel schreibt
  `setup.sh` einmal nach `data-key.txt`. Ohne ihn sind die Geheimnisse einer Sicherung (Mail, S3) nicht lesbar.
- Neues Datenbank-Passwort im Swarm: `deploy/swarm/settings.sh --db-password-file DATEI --apply`.

## Eingebaute KI

„Runde finden“ geht immer ohne KI. Wünsche in Worten beantwortet ohne Schlüssel eine Probe-KI auf dem Server selbst;
sie versteht nur Zeit, Kilometer, Café/Eis/Wasser, Rad und Ortsnamen und kostet nichts.

- **Echte KI:** `ROUTE_PLANNER_AI_KEY=…` in `.env` eintragen (Claude-API-Schlüssel), dann `update.sh --redeploy`.
  `ROUTE_PLANNER_AI_MODEL` wählt das Modell, ohne Angabe `claude-opus-5-6`. Der Schlüssel steht in `.env` und in den
  Einstellungen des Containers: nur wer den Server verwaltet, darf beides lesen.
- **Grenze und Kosten:** „Server verwalten“ → „KI-Wünsche“. Voreingestellt sind 30 Wünsche je Konto und Kalendermonat.
- **Kartendaten:** Die Vorschläge brauchen neben den Wegedaten die Dateien `stops/` (Cafés, Eis, Wasser, Pässe, Orte).
  Sie entstehen mit `tools/search/build_all.sh`; ältere Datenordner einmal neu bauen und zusammensetzen.

## Sicherung und Wiederherstellung

- Compose: `deploy/compose/backup.sh`, zurück mit `deploy/compose/restore.sh DATEI`.
- Swarm: `scripts/backup-db.sh`, zurück mit `scripts/restore-db.sh DATEI`. Beides läuft als kurzer Dienst auf dem
  Manager, auf dem du es aufrufst.
- Bilder in einem S3-Speicher und die Kartendaten sind nicht in der Sicherung.

**Neuer Server (Swarm):** Datenbank anlegen, `setup.sh` mit `--data-key-file DATEI` (der alte Datenschlüssel) aufrufen,
dann `scripts/restore-db.sh DATEI`.

## Swarm: Netz und Node

- Der Dienst läuft auf dem Node, auf dem `setup.sh` lief (`ROUTE_PLANNER_NODE`). Dort liegen die Kartendaten.
- Der Port ist direkt auf diesem Node offen. Sperre ihn nach außen mit der Firewall; nur der TLS-Proxy soll ihn
  erreichen.
- Die Verbindung zur Datenbank ist verschlüsselt, wenn der Server das anbietet; sein Zertifikat wird nicht geprüft.
  Die Datenbank gehört deshalb in ein eigenes, privates Netz.
- Beim Update stoppt die alte Fassung, bevor die neue startet. Der Dienst ist dann einige Sekunden nicht erreichbar.
- Es läuft genau eine Instanz.
- Den Stack nie von Hand mit `docker stack deploy` ausrollen, sondern mit `update.sh --redeploy`.
