//! Kamera am PC (seit 19.12.2026): nokhwa liest das Bild (Windows: Media Foundation) in einem
//! eigenen Faden, wandelt es in RGBA und gibt es an die ausgehende Videoquelle von RingRTC.
//! Das letzte gesendete Bild bleibt für die eigene Vorschau liegen.
//!
//! Ereignisse gehen in dieselbe Warteschlange wie die Anrufereignisse (Zeilen `CAMERA …`, siehe
//! docs/SCHNITTSTELLE.md). Sie nennen nur Stufe, Fehlerart, Größe, Format und Zahlen, nie den
//! Namen der Kamera und nie den Text einer Fehlermeldung.
//! SPDX-License-Identifier: AGPL-3.0-only

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

use ringrtc::webrtc::media::VideoSource;

use crate::Queue;

/// Letztes eigenes Bild: Breite, Höhe, RGBA.
pub type EigenesBild = Arc<Mutex<Option<(u32, u32, Vec<u8>)>>>;

pub struct Kamera {
    stopp: Arc<AtomicBool>,
    faden: Option<JoinHandle<()>>,
}

impl Kamera {
    /// Startet den Faden. Ob die Kamera wirklich läuft, melden die Ereignisse
    /// (`CAMERA STARTED …` oder `CAMERA ERROR …`).
    pub fn starten(
        index: u32,
        quelle: VideoSource,
        queue: Queue,
        eigen: EigenesBild,
        breite: u32,
        hoehe: u32,
        fps: u32,
    ) -> Self {
        let stopp = Arc::new(AtomicBool::new(false));
        let s = stopp.clone();
        let faden = std::thread::Builder::new()
            .name("rohrpost-kamera".into())
            .spawn(move || lauf(index, quelle, queue, eigen, s, breite, hoehe, fps))
            .ok();
        Self { stopp, faden }
    }

}

impl Drop for Kamera {
    /// Hält den Faden an und wartet auf ihn (höchstens ein Bild lang).
    fn drop(&mut self) {
        self.stopp.store(true, Ordering::SeqCst);
        if let Some(f) = self.faden.take() {
            let _ = f.join();
        }
    }
}

fn melden(queue: &Queue, zeile: String) {
    queue.lock().unwrap().push_back(zeile);
}

#[cfg(windows)]
fn fehlerart(e: &nokhwa::NokhwaError) -> &'static str {
    use nokhwa::NokhwaError as E;
    match e {
        E::UnitializedError => "Uninitialized",
        E::InitializeError { .. } => "Initialize",
        E::ShutdownError { .. } => "Shutdown",
        E::GeneralError(_) => "General",
        E::StructureError { .. } => "Structure",
        E::OpenDeviceError(..) => "OpenDevice",
        E::GetPropertyError { .. } => "GetProperty",
        E::SetPropertyError { .. } => "SetProperty",
        E::OpenStreamError(_) => "OpenStream",
        E::ReadFrameError(_) => "ReadFrame",
        E::ProcessFrameError { .. } => "ProcessFrame",
        E::StreamShutdownError(_) => "StreamShutdown",
        E::UnsupportedOperationError(_) => "Unsupported",
        E::NotImplementedError(_) => "NotImplemented",
    }
}

/// Anzahl der Kameras, oder -1, wenn die Abfrage scheitert.
#[cfg(windows)]
pub fn anzahl() -> i32 {
    match nokhwa::query(nokhwa::utils::ApiBackend::MediaFoundation) {
        Ok(l) => l.len() as i32,
        Err(_) => -1,
    }
}

#[cfg(not(windows))]
pub fn anzahl() -> i32 {
    -1
}

/// Kameras mit Nummer und Name (nur für die Auswahl in der App, nie fürs Log).
#[cfg(windows)]
pub fn liste() -> Vec<(u32, String)> {
    match nokhwa::query(nokhwa::utils::ApiBackend::MediaFoundation) {
        Ok(l) => l
            .iter()
            .enumerate()
            .map(|(i, k)| (k.index().as_index().unwrap_or(i as u32), k.human_name()))
            .collect(),
        Err(_) => Vec::new(),
    }
}

#[cfg(not(windows))]
pub fn liste() -> Vec<(u32, String)> {
    Vec::new()
}

/// Wählt das Kameraformat: nur Formate, die nokhwa in RGBA wandeln kann; höchstens die
/// Wunschgröße; zuerst eine flüssige Bildrate (mindestens 15 oder die gewünschte, falls kleiner,
/// und nicht über der gewünschten), dann die größte Fläche, dann die höhere Rate, dann
/// NV12 vor YUYV vor MJPEG (weniger Rechenarbeit).
#[cfg(windows)]
fn waehlen(
    alle: &[nokhwa::utils::CameraFormat],
    breite: u32,
    hoehe: u32,
    fps: u32,
) -> Option<nokhwa::utils::CameraFormat> {
    use nokhwa::{
        pixel_format::RgbAFormat,
        utils::FrameFormat,
    };
    use nokhwa::FormatDecoder;
    let rang = |f: FrameFormat| match f {
        FrameFormat::NV12 => 3,
        FrameFormat::YUYV => 2,
        FrameFormat::MJPEG => 1,
        _ => 0,
    };
    let fluessig = 15.min(fps);
    alle.iter()
        .filter(|f| RgbAFormat::FORMATS.contains(&f.format()))
        .filter(|f| f.width() <= breite && f.height() <= hoehe && f.frame_rate() <= fps)
        .max_by_key(|f| {
            (
                f.frame_rate() >= fluessig,
                f.width() * f.height(),
                f.frame_rate(),
                rang(f.format()),
            )
        })
        .copied()
}

#[cfg(not(windows))]
fn lauf(_: u32, _: VideoSource, queue: Queue, _: EigenesBild, _: Arc<AtomicBool>, _: u32, _: u32, _: u32) {
    melden(&queue, "CAMERA\tERROR\tplatform\tUnsupported".into());
}

#[cfg(windows)]
fn lauf(
    index: u32,
    quelle: VideoSource,
    queue: Queue,
    eigen: EigenesBild,
    stopp: Arc<AtomicBool>,
    breite: u32,
    hoehe: u32,
    fps: u32,
) {
    use std::time::{Duration, Instant};

    use nokhwa::{
        Camera,
        pixel_format::RgbAFormat,
        utils::{CameraIndex, RequestedFormat, RequestedFormatType},
    };
    use ringrtc::webrtc::media::{VideoFrame, VideoPixelFormat};

    let zahl = anzahl();
    if zahl == 0 {
        melden(&queue, "CAMERA\tNONE".into());
        return;
    }
    if zahl < 0 {
        melden(&queue, "CAMERA\tERROR\tquery\tQuery".into());
    }

    // Media Foundation will die Kamera im selben Faden öffnen und lesen, darum alles hier.
    // Format selbst wählen (nokhwas `Closest` sucht nur ein Pixelformat und griff beim ersten
    // Versuch zu 1 Bild/s): siehe `waehlen`.
    // Die gewählte Kamera, gibt es sie nicht (mehr), die erste: Ein Anruf soll nie an der Wahl scheitern.
    let index = if (index as i32) < zahl || zahl < 0 { index } else { 0 };
    let oeffnen = |i: u32| {
        Camera::new(CameraIndex::Index(i), RequestedFormat::new::<RgbAFormat>(RequestedFormatType::None))
    };
    let mut kamera = match oeffnen(index).or_else(|e| if index != 0 { oeffnen(0) } else { Err(e) }) {
        Ok(k) => k,
        Err(e) => {
            melden(&queue, format!("CAMERA\tERROR\topen\t{}", fehlerart(&e)));
            return;
        }
    };
    let mut gewaehlt = None;
    match kamera.compatible_camera_formats() {
        Ok(alle) => {
            if let Some(f) = waehlen(&alle, breite, hoehe, fps) {
                gewaehlt = Some(f);
                if let Err(e) = kamera.set_camera_requset(RequestedFormat::new::<RgbAFormat>(
                    RequestedFormatType::Exact(f),
                )) {
                    melden(&queue, format!("CAMERA\tERROR\tformat\t{}", fehlerart(&e)));
                }
            } else {
                melden(&queue, format!("CAMERA\tERROR\tformat\tNoMatch\t{}", alle.len()));
            }
        }
        Err(e) => melden(&queue, format!("CAMERA\tERROR\tformats\t{}", fehlerart(&e))),
    }
    if let Err(e) = kamera.open_stream() {
        melden(&queue, format!("CAMERA\tERROR\tstream\t{}", fehlerart(&e)));
        return;
    }
    // Media Foundation meldet nach dem Öffnen die Bildrate falsch (1), darum die gewählte nennen.
    let f = gewaehlt.unwrap_or_else(|| kamera.camera_format());
    melden(
        &queue,
        format!(
            "CAMERA\tSTARTED\t{}\t{}\t{}\t{:?}",
            f.width(),
            f.height(),
            f.frame_rate(),
            f.format()
        ),
    );

    let mut bilder: u64 = 0;
    let mut fehler_frame: u64 = 0;
    let mut fehler_decode: u64 = 0;
    let mut letzte_meldung = Instant::now();
    let mut rgba = Vec::new();
    while !stopp.load(Ordering::SeqCst) {
        let roh = match kamera.frame() {
            Ok(b) => b,
            Err(e) => {
                fehler_frame += 1;
                if fehler_frame == 1 {
                    melden(&queue, format!("CAMERA\tERROR\tframe\t{}", fehlerart(&e)));
                }
                if fehler_frame >= 50 {
                    melden(&queue, "CAMERA\tERROR\tframe\tGiveUp".into());
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        let r = roh.resolution();
        let (w, h) = (r.width(), r.height());
        rgba.resize((w * h * 4) as usize, 0);
        if let Err(e) = roh.decode_image_to_buffer::<RgbAFormat>(&mut rgba) {
            fehler_decode += 1;
            if fehler_decode == 1 {
                melden(&queue, format!("CAMERA\tERROR\tdecode\t{}", fehlerart(&e)));
            }
            continue;
        }
        quelle.push_frame(VideoFrame::copy_from_slice(w, h, VideoPixelFormat::Rgba, &rgba));
        bilder += 1;
        if bilder == 1 {
            melden(&queue, format!("CAMERA\tFIRST_FRAME\t{w}\t{h}"));
        }
        *eigen.lock().unwrap() = Some((w, h, rgba.clone()));
        if letzte_meldung.elapsed() >= Duration::from_secs(10) {
            melden(
                &queue,
                format!("CAMERA\tFRAMES\t{bilder}\t{fehler_frame}\t{fehler_decode}"),
            );
            letzte_meldung = Instant::now();
        }
    }
    let _ = kamera.stop_stream();
    *eigen.lock().unwrap() = None;
    melden(
        &queue,
        format!("CAMERA\tSTOPPED\t{bilder}\t{fehler_frame}\t{fehler_decode}"),
    );
}
