# Changelog

Alle nennenswerten Änderungen an RMC. Das Format folgt [Keep a Changelog](https://keepachangelog.com/de/1.1.0/), die Versionen folgen [Semantic Versioning](https://semver.org/lang/de/).

## [1.0.2] – 2026-12-07

### Hinzugefügt

- **Warten auf den Rechner:** „Automatisch verbinden“ kann warten, bis der Rechner per RDP antwortet (Favorit → Allgemein, mit Höchstdauer). Die Restzeit steht unter „Aktuelle Verbindung“, „Abbrechen“ beendet das Warten.
- **Steuerung von außen:** `rmc connect <Favorit> [--wait[=Sekunden]]`, `rmc disconnect <Favorit>|--all` und `rmc status` (JSON) steuern den laufenden Launcher, z. B. per SSH aus Home Assistant. Läuft kein Launcher, startet `rmc connect` ihn im Tray, auch aus einer SSH-Sitzung. Befehle nur vom eigenen Benutzer.
- **Mit der Anmeldung starten:** Einstellung unter Launcher, startet RMC nach der Anmeldung im Tray.
- `rmc --tray` startet den Launcher ohne Fenster.

### Geändert

- `rmc connect <Favorit>` verbindet jetzt über den Launcher. Die bisherige Sitzung ohne Launcher heißt `rmc connect --standalone <Favorit>`.
- Pfade im persönlichen Ordner zeigt der Launcher als `~/…`.
- Neue Bilder in der Dokumentation.

## [1.0.1] – 2026-11-26

### Hinzugefügt

- Num Lock, Feststelltaste und Rollen-Taste: Windows übernimmt den Zustand des Rechners beim Verbinden, nach einem Reconnect und bei jedem Fokuswechsel ins Sitzungsfenster.

### Behoben

- Horizontales Scrollen kam in Windows seitenverkehrt an.
- Mausräder mit feiner Rasterung (hochauflösende Räder, Freilauf) und Touchpads verloren Bewegungen unter einem Rastschritt.
- Bau mit FFmpeg 9 (z. B. Fedora 45).

## [1.0.0] – 2026-11-25

### Hinzugefügt

- **Erste Version von RMC – Remote Machine Connect.**
- **AppImage** für x86_64 mit FreeRDP, FFmpeg und weiteren Bibliotheken. Läuft auf Ubuntu 22.04 und neuer und anderen aktuellen Distributionen. Startmenü-Eintrag beim ersten Start.
- **Anmeldung:**
  - Entra ID (RDS AAD) mit eigenem Login-Fenster und gespeicherter Anmeldung
  - Benutzer und Passwort (NLA) mit optional gespeichertem Passwort
  - Rückfrage bei unbekannten oder geänderten Zertifikaten
- **GPU-Grafikkern:**
  - H.264/AVC420/AVC444 mit Dekodierung über NVIDIA NVDEC, VA-API (AMD, Intel) oder die CPU, automatisch gewählt oder fest einstellbar
  - Zusammenbau und Farbumrechnung in Vulkan auf jeder Grafikkarte mit Vulkan 1.2
  - Frame-Quittung nach der Anzeige
  - Anzeige der erkannten Grafik im Launcher, `rmc --probe-gpu`
- **Anzeige:**
  - Vollbild über mehrere Monitore mit wählbarem Primärmonitor
  - Fenstermodus als 1:1-Ausschnitt oder skaliert
  - Tastatur-Grab
- **Verbindungsleiste:**
  - Name der Verbindung, Pin, Minimieren, Fenstermodus, Trennen
  - „Aktiv halten“
  - Speichern als Favorit
  - Zahnrad-Menü für Ton, Mikrofon, Zwischenablage, Laufwerke und Drucker während der Sitzung
- **Kanäle:**
  - Ton, Mikrofon, Webcam
  - Laufwerke, Drucker (CUPS)
  - Zwischenablage mit Text, Bildern und Dateien, Fortschrittsanzeige und Bandbreitengrenze
- **Launcher:**
  - Favoriten mit Suche und Erreichbarkeitsleuchte
  - mehrere gleichzeitige Verbindungen
  - Verlauf, Log-Ansicht
  - Einstellungen mit Standardwerten und Ausnahmen je Favorit
  - Tray, Startmenü-Eintrag (`rmc install-desktop`)
- **Speicher für Anmeldedaten:** Secret Service (KWallet, GNOME Keyring, KeePassXC), ohne ihn verschlüsselt mit `systemd-creds`.
- **FreeRDP-Patch:** Die Kamera wird nach einem Videoanruf freigegeben.

[1.0.0]: https://github.com/Meejch/rmc/releases/tag/v1.0.0
