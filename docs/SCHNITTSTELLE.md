# Schnittstelle (JNI, nur 1:1-Anrufe)

Klasse `de.m3n5ch.ringrtc.Native` (java/), Bibliothek `ringrtc_jvm` (native/, RingRTC 2.78.2 fest per Git-Tag).
Aufrufe sind Entsprechungen von `electron.rs`: createOutgoingCall, proceed, accept, ignore, hangup,
messageSent/messageSendFailed, received{Offer,Answer,Ice,Hangup,Busy}, setOutgoing{Audio,Video}Enabled,
sendVideoFrame, receiveVideoFrame. Dazu die Kamera am PC (cameraCount, startCamera, stopCamera, ownVideoFrame,
siehe unten) und die Wahl der Tongeräte (audioDevices, setAudioDevice). Nicht angebunden: Gruppenanrufe, Anruflinks.

## Ereignisse (`pollEvent`, eine Zeile je Aufruf, Felder durch Tab, Bytes hex, Kennung = vorzeichenlose 64 Bit)

| Zeile | Bedeutung |
|---|---|
| `OFFER peer dev callId typ opaqueHex` | Angebot senden (dev -1 = an alle Geräte). Danach `messageSent`/`messageSendFailed`. |
| `ANSWER peer dev callId opaqueHex` | Antwort senden |
| `ICE peer dev callId hex,hex,…` | ICE-Kandidaten senden |
| `HANGUP peer dev callId typ gerät` | Auflegen senden (gerät -1 = keins) |
| `BUSY peer dev callId` | „Besetzt“ senden |
| `STATE peer callId incoming 0/1` | eingehender Anruf (1 = Video); App entscheidet, dann `proceed` |
| `STATE peer callId outgoing` | ausgehender Anruf angelegt; App holt ICE-Server, dann `proceed` |
| `STATE peer callId ringing/connecting/connected/concluded` | Verlauf |
| `STATE peer callId ended Grund` / `rejected Grund` | Ende |
| `REMOTE_AUDIO/REMOTE_VIDEO/REMOTE_SCREEN peer 0/1` | Gegenstelle schaltet um |
| `CAMERA STARTED breite höhe fps format` | Kamera läuft (format: NV12, YUYV, MJPEG …) |
| `CAMERA FIRST_FRAME breite höhe` | erstes Bild an RingRTC gegeben |
| `CAMERA FRAMES bilder lesefehler wandelfehler` | Zwischenstand alle 10 s |
| `CAMERA STOPPED bilder lesefehler wandelfehler` | Kamera angehalten |
| `CAMERA NONE` | keine Kamera gefunden |
| `CAMERA ERROR stufe art` | Stufe: platform, query, open, formats, format, stream, frame, decode; Art: Variante von `NokhwaError` (nie deren Text), `NoMatch`, `GiveUp` (50 Lesefehler in Folge) |
| `AUDIO_DEVICES input/output anzahl` | Tongeräte haben sich geändert (an- oder abgesteckt); App holt `audioDevices` neu und wählt neu |
| `AUDIO_SET requestId 0/1` | Ergebnis von `setAudioDevice` |
| `AUDIO_START input/output 0/1` | Ton startet (1) oder scheitert (0) auf dem gewählten Gerät |

## Kamera (seit 19.12.2026, nur Windows)

[nokhwa](https://github.com/l1npengtul/nokhwa) 0.10 (Apache-2.0) mit Media Foundation.
`startCamera(h, breite, höhe, fps)` öffnet in eigenem Faden die erste Kamera, wählt das Format selbst
(höchstens Wunschgröße und -rate, zuerst mindestens 15 Bilder/s, dann größte Fläche, NV12 vor YUYV vor MJPEG),
wandelt jedes Bild in RGBA und gibt es an die ausgehende Videoquelle. Senden muss die App wie bisher mit
`setOutgoingVideoEnabled(h, true)` einschalten. `ownVideoFrame` liefert das letzte eigene Bild für die Vorschau.
`stopCamera` hält an, `destroy` auch. Ereignisse nennen nie den Namen der Kamera und nie Fehlertexte.
Rauchtest: `test/KameraSmoke.java` (wie `Smoke`), am Windows-PC 19.12.: 1280×720 NV12, rund 28 Bilder/s.

## Tongeräte (seit 19.12.2026)

Der Ton läuft über das Audiomodul von RingRTC (cubeb, unter Windows WASAPI). Es startet Mikrofon und Lautsprecher
**nur, wenn die App vorher ein Gerät gewählt hat** (`setAudioDevice`), sonst bleibt der Anruf stumm. `audioDevices`
liefert die Liste samt Windows-Standardgerät für Kommunikation, die App wählt vor jedem Anruf und nach jedem
`AUDIO_DEVICES` neu (fehlt das gewünschte Gerät, das Standardgerät). Läuft der Ton, startet RingRTC ihn auf dem neuen
Gerät neu. Die Liste ist kurz nach `create` noch leer (cubeb füllt sie im eigenen Faden), `AUDIO_DEVICES` meldet, wenn
sie da ist. Ereignisse nennen nie Namen oder Kennungen von Geräten. Kameras: `cameraList` und `startCameraAt`.

Die Signalnachrichten gehen als Rohrpost-Inhalt über die vorhandene Zustellung (wie bei Android).
`messageSent` ist nach jedem gesendeten Signal nötig (Kern sendet das nächste erst danach).

## Bauen

`cargo build --release --locked` (Linux: protobuf-compiler, libpulse-dev, libasound2-dev, cmake;
Windows: VS-2022-Build-Tools, cmake, protoc, `python3` im PATH). Rauchtest: `test/Smoke.java`
(`javac -d out java/de/m3n5ch/ringrtc/Native.java test/Smoke.java && java -cp out Smoke <Pfad zur Bibliothek>`).
Linux-Rauchtest 17.12.: Kern entsteht, Angebot (`OFFER`) mit echtem Peer-Connection-SDP wird erzeugt, Auflegen endet mit `LocalHangup`.
