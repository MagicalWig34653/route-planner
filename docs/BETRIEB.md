# Betrieb

Für den Server genügt der Branch `deploy`. Einrichten: siehe README dort.

## Testfassung einrichten (Swarm, kurz)

1. Unteradresse per DNS auf den TLS-Proxy zeigen lassen; der Proxy reicht sie mit Zertifikat an Port 8080 des Nodes
   weiter (Vorlage `deploy/proxy/nginx.conf.example`). Port 8080 nach außen sperren.
2. Auf der MariaDB eine leere Datenbank und einen Benutzer anlegen (SQL in der README des Branches).
3. Auf einem Swarm-Manager: `git clone --depth 1 --single-branch -b deploy
   https://github.com/MagicalWig34653/route-planner.git && cd route-planner`
4. `deploy/swarm/setup.sh --public-url https://<Adresse> --db-host <Server>`. Es fragt nach drei Dingen: dem Passwort
   der Datenbank, dem Stand (**fortlaufend** wählen, solange es keine Veröffentlichung gibt) und dem Schlüssel der
   Claude API (leer lassen geht, dann antwortet eine Probe-KI; siehe „Eingebaute KI“).
5. Den gezeigten Link öffnen und den Passkey anlegen. `data-key.txt` getrennt aufbewahren, dann löschen.
6. Kartendaten nach `data/` legen oder in der App einen S3-Speicher eintragen.
7. Bevor andere mitmachen: „Server verwalten“ → „Angaben zum Betreiber“ ausfüllen.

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

## Stabil oder fortlaufend

- **Fortlaufend** (`rolling`, Standard): `update.sh` nimmt jeden Stand von `main`, der alle Tests bestanden hat.
- **Stabil** (`stable`): `update.sh` nimmt nur Veröffentlichungen. Solange es keine gibt, lehnt `setup.sh` die Wahl ab.
- Wählen bei der Einrichtung: `setup.sh` fragt im Terminal, sonst `--channel stable` oder `--channel rolling`. Später:
  `settings.sh --set ROUTE_PLANNER_CHANNEL=stable`, es gilt ab dem nächsten `update.sh`.
- Beim Wechsel auf stabil geht es nie von selbst auf eine ältere Fassung zurück. `--tag` und `--rollback` tun das.
- Die Skripte aus dem Branch `deploy` sind in beiden Fällen die neuesten.
- Eine Veröffentlichung anlegen: auf GitHub ein Release auf einen Commit von `main`, dessen Lauf ein Image
  veröffentlicht hat. Der Lauf „stable release“ markiert dieses Image als `stable`, ohne neu zu bauen.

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

- **Echte KI:** `setup.sh` fragt nach dem Schlüssel der Claude API (oder `--ai-key-file DATEI`). Später:
  `settings.sh --ai-key-file DATEI --apply`. `--ai-model` bei `setup.sh` beziehungsweise `ROUTE_PLANNER_AI_MODEL` bei
  `settings.sh` wählt das Modell, ohne Angabe `claude-opus-5-6`. Der Schlüssel steht in `.env` und in den Einstellungen
  des Containers: nur wer den Server verwaltet, darf beides lesen.
- **Datenschutz:** Mit Schlüssel gehen Wünsche an Anthropic in den USA. Trage das unter „Betreiber und Datenschutz“
  bei „Außerhalb der EU“ ein.
- **Grenze und Kosten:** „Server verwalten“ → „KI-Wünsche“. Voreingestellt sind 30 Wünsche je Konto und Kalendermonat.
  Gemessen am 02.01.2027 mit `claude-opus-5-6` und 24 erfundenen Wünschen: im Mittel 0,46 US-Cent je Wunsch,
  der teuerste 0,81 US-Cent. Ein Konto, das alle 30 Wünsche nutzt, kostet damit etwa 14 US-Cent im Monat.
- **Kartendaten:** Die Vorschläge brauchen neben den Wegedaten die Dateien `stops/` (Cafés, Eis, Wasser, Pässe, Orte).
  Sie entstehen mit `tools/search/build_all.sh`; ältere Datenordner einmal neu bauen und zusammensetzen.

## Sicherung und Wiederherstellung

- Compose: `deploy/compose/backup.sh`, zurück mit `deploy/compose/restore.sh DATEI`.
- Swarm: `scripts/backup-db.sh`, zurück mit `scripts/restore-db.sh DATEI`. Beides läuft als kurzer Dienst auf dem
  Manager, auf dem du es aufrufst.
- Bilder in einem S3-Speicher und die Kartendaten sind nicht in der Sicherung.
- Sicherungen enthalten Namen, E-Mail-Adressen und Routen. Lösche sie nach 30 Tagen, wenn es eine neuere gibt, und trag dieselbe
  Frist unter „Server verwalten“ → „Angaben zum Betreiber“ ein. Nach dem Zurückspielen: Lösche Konten noch einmal, die
  seit der Sicherung gelöscht wurden.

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

## Rückmeldungen nach Todolino

- Einrichten: in der App unter „Server verwalten“ → „Rückmeldungen“ die Adresse des eigenen Todolino eintragen, dort den Zugriff erlauben und genau ein Projekt wählen. Der Routenplaner darf dann Projekte lesen und Karten schreiben.
- Die Schlüssel liegen verschlüsselt in der Datenbank (mit `ROUTE_PLANNER_DATA_KEY`). Beenden: in der App „Verbindung trennen“ oder in Todolino bei den Verbindungen.
- Läuft der Zugriff ab (90 Tage ohne Rückmeldung) oder wird er in Todolino beendet, steht auf derselben Seite „Neu verbinden“, und „Server verwalten“ weist oben darauf hin. Dort steht auch, wenn Todolino gerade nicht antwortet.
- Der Server muss Todolino über HTTPS erreichen. Der Text der Leute steht in der Karte als Zitat; er ist eine Meldung, keine Anweisung an Agenten.

## Betreiber und Datenschutz

- Vor dem Start unter „Server verwalten“ → „Angaben zum Betreiber“ ausfüllen: Name, Anschrift, E-Mail, Anbieter und Fristen. Daraus entsteht die Seite „Betreiber und Datenschutz“. Alle können sie lesen, auch ohne Konto. Solange etwas fehlt, steht es oben unter „Server verwalten“.
- Vorher nachsehen, ob der Webserver vor der App ein Zugriffsprotokoll führt und wie lange. nginx schreibt ohne eigene Einstellung eines, mit Internetadressen.
- Wer das Programm ändert, trägt dort die Adresse seines Quellcodes ein. Sie erscheint unter „Über diese App“.
- Die Satellitenbilder von EOX sind nur für nicht gewerbliche Nutzung frei. Wer den Dienst gewerblich betreibt, braucht eine Lizenz von EOX.
