# Entscheidungen

Neueste oben. Jede Zeile: was gilt, warum, wann.

| Datum | Entscheidung | Grund |
|---|---|---|
| 28.12.2026 | Höhenmeter: Gelände bis Kachelstufe 11, alle 20 m ein Wert, Auf und Ab unter 5 m zählt nicht. Weicht die Straße mehr als 20 m vom Gelände ab, gilt die Höhe aus dem Wegenetz | Gelände allein zählt an Tunneln den Berg mit (Timmelsjoch 2.149 statt rund 1.800 m), das Wegenetz allein liegt in Hügelland bis 36 % zu niedrig. Zusammen: Ötztaler Radmarathon 5.506 m, veröffentlicht 5.500 m |
| 28.12.2026 | Gelände nur bis Stufe 11 (2,9 GB), nicht 12 (12 GB) | Gegenüber Laserdaten im Mittel 1,0 % statt 0,5 % Abweichung, das rechtfertigt den vierfachen Platz nicht |
| 28.12.2026 | Vorgeladen wird eine Ellipse um Start und Ziel in Stücken von 32 KB | Der Rechner sucht in dieser Form; ein gleich breiter Streifen führte zu vielen einzelnen Nachladungen |
| 28.12.2026 | Die Karte enthält nur Landes- und Ländergrenzen | Gemeindegrenzen machten sie unleserlich und im Test 14 % größer |
| 28.12.2026 | Die EU-Karte wird in Blöcken der Kachelstufe 6 gebaut | Passt auf eine kleine Platte, keine Kachel liegt doppelt, einzelne Blöcke lassen sich neu bauen |
| 28.12.2026 | Suchdateien sind einfache Namenslisten, das Wichtigste zuerst: eine für alle Orte der EU, dazu je Kachel der Stufe 8 (rund 100 km) eine mit Straßen und Zielen. Geladen werden alle Kacheln, die der Ausschnitt berührt | Der Browser durchsucht den Text direkt in wenigen Millisekunden, ein eigener Suchindex ist nicht nötig. Größere Gebiete wären bis 10 MB groß, so sind es höchstens rund 1 MB |
| 28.12.2026 | Streckenrechner ist brouter-rust als WebAssembly, auf einen Commit festgelegt | Gleiche Ergebnisse wie BRouter, läuft im Browser und auf dem Server |
| 28.12.2026 | Ohne Konto rechnet und sucht der Server nie | Er liefert nur Dateien aus und bleibt damit klein und kostenlos zu betreiben |
| 28.12.2026 | Lizenz AGPL-3.0, neutraler Arbeitsname `route-planner` | Der endgültige Name ist offen; vorher erscheint kein Image |
