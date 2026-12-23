# ringrtc-jvm

Anbindung von [RingRTC](https://github.com/signalapp/ringrtc) für die JVM auf dem Desktop: Sprach- und Videoanrufe
zu zweit, aus Java oder Kotlin heraus. Entstanden für den Messenger Rohrpost.

*English: JNI bindings that expose RingRTC's native core (1:1 voice and video calls) to a desktop JVM. Not affiliated
with or supported by Signal. Documentation is in German.*

Dieses Projekt ist nicht von Signal und wird von Signal nicht unterstützt. Signal sagt selbst, dass RingRTC außerhalb
von Signal nicht unterstützt wird und sich Schnittstellen ohne Ankündigung ändern können.

## Was geht

- Anrufe zu zweit mit Ton und Bild, mit RingRTC 2.78.2 (fest per Git-Tag)
- Mikrofon und Lautsprecher wählen, unter Windows auch die Kamera
- Windows x64 im Einsatz. Linux x64 baut und besteht den Rauchtest, dort ohne Kamera.

Nicht angebunden sind Gruppenanrufe und Anruflinks. Das Zustellen der Anrufsignale (Angebot, Antwort, ICE, Auflegen)
und die TURN-Zugänge sind Sache der Anwendung.

## Aufbau

- `native/`: Rust-Bibliothek `ringrtc_jvm` (JNI)
- `java/`: Klasse `de.m3n5ch.ringrtc.Native`, die rohe Schicht darüber
- `test/`: Rauchtests ohne Gegenstelle
- `docs/SCHNITTSTELLE.md`: Aufrufe, Ereignisse, Kamera und Tongeräte
- `lizenzen/`: Lizenzhinweise der enthaltenen Fremdteile

## Bauen

Nötig sind Rust (Fassung in `rust-toolchain.toml`), ein JDK, cmake, protoc und `python3` im PATH.

- Linux zusätzlich: `libpulse-dev`, `libasound2-dev`
- Windows zusätzlich: Visual Studio 2022 Build Tools mit Windows SDK. Der `python3`-Alias aus dem Microsoft Store reicht nicht.

```
cargo build --release --locked
```

Das Ergebnis liegt in `target/release/` (`ringrtc_jvm.dll` oder `libringrtc_jvm.so`). Der Bau lädt ein vorgebautes
WebRTC von Signal (`build-artifacts.signal.org`), dessen Prüfsumme RingRTC festlegt.

Rauchtest unter Linux:

```
javac -d out java/de/m3n5ch/ringrtc/Native.java test/Smoke.java
java -cp out Smoke "$PWD/target/release/libringrtc_jvm.so"
```

Der Rauchtest nennt der Bibliothek einen öffentlichen STUN-Server von Google.

## Lizenz

GNU Affero General Public License, Version 3 (`AGPL-3.0-only`), Text in `LICENSE`. RingRTC und die enthaltenen Teile
von libsignal stehen unter derselben Lizenz. `native/src/lib.rs` ist nach `src/rust/src/electron.rs` aus RingRTC
gebaut (Copyright Signal Messenger, LLC).

Wer die Bibliothek oder ein Programm damit weitergibt, muss den Empfängern den Quelltext anbieten, siehe Abschnitt 6
der Lizenz. Die Hinweise der übrigen Fremdteile stehen in `lizenzen/rust.md`, `lizenzen/rust-std.html` und
`lizenzen/webrtc.md` und gehören mit in jede Weitergabe der Bibliothek. This software is based in part on the work of the
Independent JPEG Group (mozjpeg, nur unter Windows).

Quelltext der Bestandteile: [RingRTC](https://github.com/signalapp/ringrtc),
[WebRTC in der Fassung von Signal](https://github.com/signalapp/webrtc),
[libsignal](https://github.com/signalapp/libsignal), alle anderen laut `Cargo.lock`.
