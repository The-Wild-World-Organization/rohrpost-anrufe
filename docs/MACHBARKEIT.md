# Machbarkeit (Notiz vom Projektbeginn, überholt, Stand 17.12.2026, Lesetest gegen RingRTC 2.78.2, Commit ad6559b)

## Befund

- Der Rust-Kern hat zwei Anbindungen: `android` (JNI, nur für `target_os = "android"`) und `electron` (Neon für Node). Beide stützen sich auf dieselben Schnittstellen im Kern (`core::platform`, `native.rs` mit `SignalingSender`, `CallStateHandler`, `GroupUpdateHandler`).
- Das Feature `native` ist plattformneutral (cubeb für Audio, Windows-Abhängigkeiten, vorgebautes WebRTC). Die Electron-Anbindung (`electron.rs`, ca. 3500 Zeilen, rund 120 Funktionen) ist die Vorlage für eine JNI-Anbindung auf dem Desktop.
- Vorgebautes WebRTC gibt es für `windows-x64` (`config/webrtc_artifact_checksums.json`, Feature `prebuilt_webrtc`), also kein eigener WebRTC-Bau mit gclient nötig.
- Die `jni`-Abhängigkeit (0.22) ist schon im Kern, aber nur für Android eingeschaltet.

## Messung

Linux x64, Rust 1.97.1: `cargo build --release -p ringrtc --features prebuilt_webrtc` baut durch (23 s, `libringrtc.so` und `.a`), nach `libpulse-dev`, `libasound2-dev`, `protobuf-compiler`. Die Bibliothek enthält keine JNI-Einsprünge (`Java_*`), die muss diese Anbindung liefern. Windows x64 (MSVC, Build Tools 2022, Windows SDK 10.0.26100, Rust 1.97.1): derselbe Befehl baut durch, `ringrtc.dll` ca. 1,2 MiB, ca. 95 s beim ersten Mal. Nötig: cmake, protoc und ein `python3` im PATH (Microsoft-Store-Alias reicht nicht, das Fetch-Skript für WebRTC ruft `python3` auf). Auch die Windows-DLL enthält keine JNI-Einsprünge.

## Plan

1. Neues Rust-Crate hier, das `ringrtc` mit `native` einbindet und per `jni` die Aufrufe von `electron.rs` für die JVM nachbildet.
2. Kleine Kotlin/Java-Schicht darüber.
3. Windows-Bau (MSVC) automatisieren, danach Probeanruf PC gegen Handy (`ringrtc-android`).

Offen: Signaturen der Aufrufe, ob RingRTC-Fassung von Rohrpost-Android und Desktop gleich sein müssen (sollten sie).
