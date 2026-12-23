//! JNI-Anbindung des RingRTC-Kerns für 1:1-Anrufe auf der Desktop-JVM.
//!
//! Vorlage: `src/rust/src/electron.rs` in RingRTC 2.78.2. Wie dort gibt es eine
//! Ereigniswarteschlange: der Kern schreibt Ereignisse hinein, die JVM holt sie
//! mit `pollEvent` ab (je Aufruf eine Zeile, Felder durch Tab getrennt, Bytes hex).
//! Nur Direktanrufe; Gruppenanrufe und Anruflinks sind nicht angebunden.
//! Copyright 2019-2021 Signal Messenger, LLC (Vorlage `electron.rs`)
//! Copyright 2026 Mitwirkende von ringrtc-jvm (seit 17.12.2026 für JNI umgebaut und gekürzt)
//! SPDX-License-Identifier: AGPL-3.0-only

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex},
    time::Duration,
};

use jni::{
    EnvUnowned,
    objects::{JByteArray, JClass, JObjectArray, JString},
    sys::{jboolean, jint, jlong},
};
use ringrtc::{
    common::{CallConfig, CallId, CallMediaType, DataMode, DeviceId, Result as RResult},
    core::{
        call_manager::CallManager,
        endpoint::{IceConfig, LocalMedia},
        group_call::{GroupId, SignalingMessageUrgency},
        signaling,
    },
    lite::{
        http,
        sfu::UserId,
    },
    native::{
        CallState, CallStateHandler, GroupUpdate, GroupUpdateHandler, NativeCallContext,
        NativePlatform, PeerId, SignalingSender,
    },
    webrtc::{
        media::{AudioTrack, VideoFrame, VideoPixelFormat, VideoSink, VideoSource, VideoTrack},
        peer_connection_factory::{
            self as pcf, AudioDevice, AudioDeviceList, AudioDeviceObserver, DefaultAudioDevice, IceServer,
            IceServers, PeerConnectionFactory,
        },
        peer_connection_observer::NetworkRoute,
    },
};

mod kamera;

type Queue = Arc<Mutex<VecDeque<String>>>;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

// Sammelt Ereignisse als Textzeilen.
#[derive(Clone)]
struct Reporter {
    queue: Queue,
}

impl Reporter {
    fn push(&self, line: String) {
        self.queue.lock().unwrap().push_back(line);
    }
}

impl SignalingSender for Reporter {
    fn send_signaling(
        &self,
        recipient_id: &str,
        call_id: CallId,
        receiver_device_id: Option<DeviceId>,
        msg: signaling::Message,
    ) -> RResult<()> {
        let dev = receiver_device_id.map(|d| d as i64).unwrap_or(-1);
        let head = format!("{recipient_id}\t{dev}\t{}", call_id.as_u64());
        let line = match msg {
            signaling::Message::Offer(o) => {
                format!("OFFER\t{head}\t{}\t{}", o.call_media_type as i32, hex(&o.opaque))
            }
            signaling::Message::Answer(a) => format!("ANSWER\t{head}\t{}", hex(&a.opaque)),
            signaling::Message::Ice(i) => {
                let c: Vec<String> = i.candidates.iter().map(|c| hex(&c.opaque)).collect();
                format!("ICE\t{head}\t{}", c.join(","))
            }
            signaling::Message::Hangup(h) => {
                let (t, d) = h.to_type_and_device_id();
                format!("HANGUP\t{head}\t{}\t{}", t as i32, d.map(|d| d as i64).unwrap_or(-1))
            }
            signaling::Message::Busy => format!("BUSY\t{head}"),
        };
        self.push(line);
        Ok(())
    }
    fn send_call_message(&self, _: UserId, _: Vec<u8>, _: SignalingMessageUrgency) -> RResult<()> {
        Ok(())
    }
    fn send_call_message_to_group(
        &self,
        _: GroupId,
        _: Vec<u8>,
        _: SignalingMessageUrgency,
        _: HashSet<UserId>,
    ) -> RResult<()> {
        Ok(())
    }
    fn send_call_message_to_adhoc_group(
        &self,
        _: Vec<u8>,
        _: SignalingMessageUrgency,
        _: u64,
        _: HashMap<UserId, Vec<u8>>,
    ) -> RResult<()> {
        Ok(())
    }
}

impl CallStateHandler for Reporter {
    fn handle_call_state(&self, peer: &str, call_id: CallId, state: CallState) -> RResult<()> {
        let id = call_id.as_u64();
        let what = match state {
            CallState::Incoming(t) => {
                format!("incoming\t{}", (t == CallMediaType::Video) as i32)
            }
            CallState::Outgoing(_) => "outgoing".into(),
            CallState::Ringing => "ringing".into(),
            CallState::Connected => "connected".into(),
            CallState::Connecting => "connecting".into(),
            CallState::Ended(reason, _) => format!("ended\t{reason:?}"),
            CallState::Rejected(reason) => format!("rejected\t{reason:?}"),
            CallState::Concluded => "concluded".into(),
        };
        self.push(format!("STATE\t{peer}\t{id}\t{what}"));
        Ok(())
    }
    fn handle_remote_audio_state(&self, peer: &str, enabled: bool) -> RResult<()> {
        self.push(format!("REMOTE_AUDIO\t{peer}\t{}", enabled as i32));
        Ok(())
    }
    fn handle_remote_video_state(&self, peer: &str, enabled: bool) -> RResult<()> {
        self.push(format!("REMOTE_VIDEO\t{peer}\t{}", enabled as i32));
        Ok(())
    }
    fn handle_remote_sharing_screen(&self, peer: &str, enabled: bool) -> RResult<()> {
        self.push(format!("REMOTE_SCREEN\t{peer}\t{}", enabled as i32));
        Ok(())
    }
    fn handle_network_route(&self, _: &str, _: NetworkRoute) -> RResult<()> {
        Ok(())
    }
    fn handle_audio_levels(
        &self,
        _: &str,
        _: ringrtc::webrtc::peer_connection::AudioLevel,
        _: ringrtc::webrtc::peer_connection::AudioLevel,
    ) -> RResult<()> {
        Ok(())
    }
    fn handle_low_bandwidth_for_video(&self, _: &str, _: bool) -> RResult<()> {
        Ok(())
    }
}

impl GroupUpdateHandler for Reporter {
    fn handle_group_update(&self, _: GroupUpdate) -> RResult<()> {
        Ok(())
    }
}

impl http::Delegate for Reporter {
    fn send_request(&self, _request_id: u32, _request: http::Request) {}
}

#[derive(Clone, Default)]
struct LastFrame(Arc<Mutex<Option<VideoFrame>>>);

impl VideoSink for LastFrame {
    fn on_video_frame(&self, _demux_id: u32, frame: VideoFrame) {
        *self.0.lock().unwrap() = Some(frame);
    }
    fn box_clone(&self) -> Box<dyn VideoSink> {
        Box::new(self.clone())
    }
}

/// Meldet Änderungen an den Tongeräten (Faden von cubeb, darum nur in die Warteschlange schreiben).
/// Zeilen nennen nie Namen oder Kennungen der Geräte, nur Art und Zahlen (docs/SCHNITTSTELLE.md).
#[derive(Debug)]
struct Tonmelder {
    queue: Queue,
}

impl Tonmelder {
    fn push(&self, line: String) {
        self.queue.lock().unwrap().push_back(line);
    }
}

impl AudioDeviceObserver for Tonmelder {
    fn output_changed(&self, devices: AudioDeviceList) {
        self.push(format!("AUDIO_DEVICES\toutput\t{}", devices.list.len()));
    }
    fn input_changed(&self, devices: AudioDeviceList) {
        self.push(format!("AUDIO_DEVICES\tinput\t{}", devices.list.len()));
    }
    fn settle_promise(&self, success: bool, _: Option<AudioDevice>, request_id: u32) {
        self.push(format!("AUDIO_SET\t{request_id}\t{}", success as i32));
    }
    fn settle_start_recording_via_callback(&self, success: bool, _: Option<AudioDevice>) {
        self.push(format!("AUDIO_START\tinput\t{}", success as i32));
    }
    fn settle_start_playback_via_callback(&self, success: bool, _: Option<AudioDevice>) {
        self.push(format!("AUDIO_START\toutput\t{}", success as i32));
    }
}

/// Feld ohne Tab und Zeilenwechsel (Gerätenamen sind Fremdtext).
fn feld(s: &str) -> String {
    s.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect()
}

/// Geräteliste als Text: erste Zeile `DEFAULT\tKommunikation\tKonsole` (Kennungen, leer wenn keins),
/// dann je Gerät `Kennung\tName`.
fn geraeteliste(l: &AudioDeviceList) -> String {
    let id = |d: &Option<AudioDevice>| d.as_ref().map(|d| feld(&d.unique_id)).unwrap_or_default();
    let (komm, konsole) = match &l.default {
        DefaultAudioDevice::Windows(w) => (id(&w.communications_device), id(&w.console_device)),
        DefaultAudioDevice::NonWindows(d) => (id(d), id(d)),
    };
    let mut zeilen = vec![format!("DEFAULT\t{komm}\t{konsole}")];
    for d in &l.list {
        zeilen.push(format!("{}\t{}", feld(&d.unique_id), feld(&d.name)));
    }
    zeilen.join("\n")
}

struct Endpoint {
    call_manager: CallManager<NativePlatform>,
    factory: PeerConnectionFactory,
    queue: Queue,
    incoming: LastFrame,
    video_source: VideoSource,
    audio_track: AudioTrack,
    video_track: VideoTrack,
    kamera: Option<kamera::Kamera>,
    eigen: kamera::EigenesBild,
}

struct StderrLog;
impl log::Log for StderrLog {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, r: &log::Record) {
        // Nie Inhalte oder Schlüssel loggen; RingRTC loggt nur Ablauf.
        eprintln!("[ringrtc {}] {}", r.level(), r.args());
    }
    fn flush(&self) {}
}
static LOG: StderrLog = StderrLog;

impl Endpoint {
    fn new() -> anyhow::Result<Self> {
        if log::set_logger(&LOG).is_ok() {
            log::set_max_level(log::LevelFilter::Info);
        }
        let queue: Queue = Arc::new(Mutex::new(VecDeque::new()));
        let reporter = Reporter { queue: queue.clone() };
        let tonmelder: Box<dyn AudioDeviceObserver> = Box::new(Tonmelder { queue: queue.clone() });
        let factory = PeerConnectionFactory::new(&pcf::AudioConfig::default(), false, "", Some(tonmelder))?;
        let audio_track = factory.create_outgoing_audio_track()?;
        audio_track.set_enabled(false);
        let video_source = factory.create_outgoing_video_source()?;
        let video_track = factory.create_outgoing_video_track(&video_source)?;
        video_track.set_enabled(false);
        let platform = NativePlatform::new(
            Box::new(reporter.clone()),
            false,
            Box::new(reporter.clone()),
            Box::new(reporter.clone()),
        );
        let http_client = http::DelegatingClient::new(reporter);
        let call_manager = CallManager::new(platform, http_client, factory.clone(), None)?;
        Ok(Self {
            call_manager,
            factory,
            queue,
            incoming: LastFrame::default(),
            video_source,
            audio_track,
            video_track,
            kamera: None,
            eigen: Default::default(),
        })
    }
}

// Fehlerbehandlung: Java-Ausnahme `RuntimeException` mit der Meldung des Kerns.
struct ThrowRuntime;
impl<T: Default> jni::errors::ErrorPolicy<T, anyhow::Error> for ThrowRuntime {
    type Captures<'unowned_env_local: 'native_method, 'native_method> = ();
    fn on_error<'unowned_env_local: 'native_method, 'native_method>(
        env: &mut jni::Env<'unowned_env_local>,
        _cap: &mut Self::Captures<'unowned_env_local, 'native_method>,
        err: anyhow::Error,
    ) -> jni::errors::Result<T> {
        let _ = env.throw_new(
            jni::jni_str!("java/lang/RuntimeException"),
            jni::strings::JNIString::new(format!("{err:#}")),
        );
        Ok(T::default())
    }
    fn on_panic<'unowned_env_local: 'native_method, 'native_method>(
        env: &mut jni::Env<'unowned_env_local>,
        _cap: &mut Self::Captures<'unowned_env_local, 'native_method>,
        _payload: Box<dyn std::any::Any + Send>,
    ) -> jni::errors::Result<T> {
        let _ = env.throw_new(
            jni::jni_str!("java/lang/RuntimeException"),
            jni::jni_str!("Panik im RingRTC-Kern"),
        );
        Ok(T::default())
    }
}

fn ep<'a>(h: jlong) -> &'a Mutex<Endpoint> {
    // SAFETY: h stammt aus `create` (Box::into_raw) und wird erst in `destroy` freigegeben.
    unsafe { &*(h as *const Mutex<Endpoint>) }
}

macro_rules! jni_fn {
    ($name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, |$env:ident| $body:block) => {
        #[unsafe(no_mangle)]
        #[allow(non_snake_case, unused_mut)]
        pub extern "system" fn $name<'local>(
            mut unowned: EnvUnowned<'local>,
            _class: JClass<'local>,
            $($arg: $ty),*
        ) -> $ret {
            unowned
                .with_env(|$env| -> anyhow::Result<$ret> { $body })
                .resolve::<ThrowRuntime>()
        }
    };
}

jni_fn!(Java_de_m3n5ch_ringrtc_Native_create, () -> jlong, |_env| {
    let e = Endpoint::new()?;
    Ok(Box::into_raw(Box::new(Mutex::new(e))) as jlong)
});

jni_fn!(Java_de_m3n5ch_ringrtc_Native_destroy, (h: jlong) -> (), |_env| {
    if h != 0 {
        // SAFETY: siehe `ep`; die JVM-Seite ruft destroy genau einmal.
        drop(unsafe { Box::from_raw(h as *mut Mutex<Endpoint>) });
    }
    Ok(())
});

// Nächstes Ereignis oder null.
jni_fn!(Java_de_m3n5ch_ringrtc_Native_pollEvent, (h: jlong) -> JString<'local>, |env| {
    let line = ep(h).lock().unwrap().queue.lock().unwrap().pop_front();
    match line {
        Some(l) => Ok(env.new_string(l)?),
        None => Ok(JString::null()),
    }
});

jni_fn!(Java_de_m3n5ch_ringrtc_Native_createOutgoingCall,
    (h: jlong, peer: JString<'local>, video: jboolean, local_device: jint) -> jlong, |env| {
    let peer: PeerId = peer.try_to_string(env)?;
    let media = if video { CallMediaType::Video } else { CallMediaType::Audio };
    let call_id = CallId::random();
    ep(h).lock().unwrap().call_manager
        .create_outgoing_call(peer, call_id, media, local_device as DeviceId);
    Ok(call_id.as_u64() as jlong)
});

// `servers`: je Eintrag `Benutzer \u{1} Kennwort \u{1} Hostname \u{1} url1,url2`.
jni_fn!(Java_de_m3n5ch_ringrtc_Native_proceed,
    (h: jlong, call_id: jlong, hide_ip: jboolean, servers: JObjectArray<'local, JString<'local>>, data_mode: jint) -> (), |env| {
    let mut ice = Vec::new();
    for i in 0..servers.len(env)? {
        let s = servers.get_element(env, i)?.try_to_string(env)?;
        let p: Vec<&str> = s.split('\u{1}').collect();
        if p.len() != 4 { anyhow::bail!("ICE-Server-Eintrag ungültig"); }
        let urls = p[3].split(',').filter(|u| !u.is_empty()).map(String::from).collect();
        ice.push(IceServer::new(p[0].into(), p[1].into(), p[2].into(), urls));
    }
    let mut e = ep(h).lock().unwrap();
    let local_media = LocalMedia {
        outgoing_audio_track: e.audio_track.clone(),
        outgoing_video_track: Some(e.video_track.clone()),
    };
    e.video_track.set_content_hint(false);
    e.video_source.adapt_output_format(960, 720, 30);
    let config = CallConfig::default().with_data_mode(DataMode::from_i32(data_mode));
    let sink = e.incoming.clone();
    e.call_manager.proceed(
        CallId::new(call_id as u64),
        NativeCallContext,
        config,
        None,
        local_media,
        IceConfig { hide_ip, ice_servers: IceServers::new(ice) },
        Some(Box::new(sink)),
    );
    Ok(())
});

jni_fn!(Java_de_m3n5ch_ringrtc_Native_accept, (h: jlong, call_id: jlong) -> (), |_env| {
    ep(h).lock().unwrap().call_manager.accept_call(CallId::new(call_id as u64));
    Ok(())
});
jni_fn!(Java_de_m3n5ch_ringrtc_Native_ignore, (h: jlong, call_id: jlong) -> (), |_env| {
    ep(h).lock().unwrap().call_manager.drop_call(CallId::new(call_id as u64));
    Ok(())
});
jni_fn!(Java_de_m3n5ch_ringrtc_Native_hangup, (h: jlong) -> (), |_env| {
    ep(h).lock().unwrap().call_manager.hangup();
    Ok(())
});
jni_fn!(Java_de_m3n5ch_ringrtc_Native_messageSent, (h: jlong, call_id: jlong) -> (), |_env| {
    ep(h).lock().unwrap().call_manager.message_sent(CallId::new(call_id as u64));
    Ok(())
});
jni_fn!(Java_de_m3n5ch_ringrtc_Native_messageSendFailed, (h: jlong, call_id: jlong) -> (), |_env| {
    ep(h).lock().unwrap().call_manager.message_send_failure(CallId::new(call_id as u64));
    Ok(())
});

jni_fn!(Java_de_m3n5ch_ringrtc_Native_receivedOffer,
    (h: jlong, peer: JString<'local>, sender_device: jint, receiver_device: jint, age_sec: jlong,
     call_id: jlong, offer_type: jint, opaque: JByteArray<'local>,
     sender_key: JByteArray<'local>, receiver_key: JByteArray<'local>) -> (), |env| {
    let peer: PeerId = peer.try_to_string(env)?;
    let media = if offer_type == 1 { CallMediaType::Video } else { CallMediaType::Audio };
    let offer = signaling::Offer::new(media, env.convert_byte_array(opaque)?)?;
    let received = signaling::ReceivedOffer {
        offer,
        age: Duration::from_secs(age_sec as u64),
        sender_device_id: sender_device as DeviceId,
        receiver_device_id: receiver_device as DeviceId,
        sender_identity_key: env.convert_byte_array(sender_key)?,
        receiver_identity_key: env.convert_byte_array(receiver_key)?,
    };
    ep(h).lock().unwrap().call_manager
        .received_offer(peer, CallId::new(call_id as u64), received);
    Ok(())
});

jni_fn!(Java_de_m3n5ch_ringrtc_Native_receivedAnswer,
    (h: jlong, peer: JString<'local>, sender_device: jint, call_id: jlong,
     opaque: JByteArray<'local>, sender_key: JByteArray<'local>, receiver_key: JByteArray<'local>) -> (), |env| {
    let peer: PeerId = peer.try_to_string(env)?;
    let answer = signaling::Answer::new(env.convert_byte_array(opaque)?)?;
    ep(h).lock().unwrap().call_manager.received_answer(
        peer,
        CallId::new(call_id as u64),
        signaling::ReceivedAnswer {
            answer,
            sender_device_id: sender_device as DeviceId,
            sender_identity_key: env.convert_byte_array(sender_key)?,
            receiver_identity_key: env.convert_byte_array(receiver_key)?,
        },
    );
    Ok(())
});

jni_fn!(Java_de_m3n5ch_ringrtc_Native_receivedIce,
    (h: jlong, peer: JString<'local>, sender_device: jint, call_id: jlong,
     candidates: JObjectArray<'local, JByteArray<'local>>) -> (), |env| {
    let peer: PeerId = peer.try_to_string(env)?;
    let mut list = Vec::new();
    for i in 0..candidates.len(env)? {
        let c = candidates.get_element(env, i)?;
        list.push(signaling::IceCandidate::new(env.convert_byte_array(c)?));
    }
    ep(h).lock().unwrap().call_manager.received_ice(
        peer,
        CallId::new(call_id as u64),
        signaling::ReceivedIce {
            ice: signaling::Ice { candidates: list },
            sender_device_id: sender_device as DeviceId,
        },
    );
    Ok(())
});

jni_fn!(Java_de_m3n5ch_ringrtc_Native_receivedHangup,
    (h: jlong, peer: JString<'local>, sender_device: jint, call_id: jlong,
     hangup_type: jint, hangup_device: jint) -> (), |env| {
    let peer: PeerId = peer.try_to_string(env)?;
    let t = signaling::HangupType::from_i32(hangup_type).unwrap_or(signaling::HangupType::Normal);
    let hangup = signaling::Hangup::from_type_and_device_id(t, hangup_device.max(0) as DeviceId);
    ep(h).lock().unwrap().call_manager.received_hangup(
        peer,
        CallId::new(call_id as u64),
        signaling::ReceivedHangup { hangup, sender_device_id: sender_device as DeviceId },
    );
    Ok(())
});

jni_fn!(Java_de_m3n5ch_ringrtc_Native_receivedBusy,
    (h: jlong, peer: JString<'local>, sender_device: jint, call_id: jlong) -> (), |env| {
    let peer: PeerId = peer.try_to_string(env)?;
    ep(h).lock().unwrap().call_manager.received_busy(
        peer,
        CallId::new(call_id as u64),
        signaling::ReceivedBusy { sender_device_id: sender_device as DeviceId },
    );
    Ok(())
});

jni_fn!(Java_de_m3n5ch_ringrtc_Native_setOutgoingAudioEnabled, (h: jlong, on: jboolean) -> (), |_env| {
    let mut e = ep(h).lock().unwrap();
    e.audio_track.set_enabled(on);
    if let Ok(mut c) = e.call_manager.active_connection() {
        c.update_sender_status(signaling::SenderStatus { audio_enabled: Some(on), ..Default::default() })?;
    }
    Ok(())
});

// Meldet `SENDER_STATUS video 0/1 sent|none`: `none` heißt, es gab noch keine Verbindung (vor dem Annehmen),
// dann muss die App den Stand nach `connected` noch einmal setzen (wie Signal-Desktop).
jni_fn!(Java_de_m3n5ch_ringrtc_Native_setOutgoingVideoEnabled, (h: jlong, on: jboolean) -> (), |_env| {
    let mut e = ep(h).lock().unwrap();
    e.video_track.set_enabled(on);
    let gesendet = if let Ok(mut c) = e.call_manager.active_connection() {
        c.update_sender_status(signaling::SenderStatus { video_enabled: Some(on), ..Default::default() })?;
        "sent"
    } else {
        "none"
    };
    e.queue.lock().unwrap().push_back(format!("SENDER_STATUS\tvideo\t{}\t{gesendet}", on as i32));
    Ok(())
});

// `format`: Zahl wie `VideoPixelFormat` (0 I420, 1 NV12, 2 RGBA).
jni_fn!(Java_de_m3n5ch_ringrtc_Native_sendVideoFrame,
    (h: jlong, width: jint, height: jint, format: jint, data: JByteArray<'local>) -> (), |env| {
    let fmt = VideoPixelFormat::from_i32(format)
        .ok_or_else(|| anyhow::anyhow!("Pixelformat ungültig"))?;
    let bytes = env.convert_byte_array(data)?;
    let frame = VideoFrame::copy_from_slice(width as u32, height as u32, fmt, &bytes);
    ep(h).lock().unwrap().video_source.push_frame(frame);
    Ok(())
});

// Letztes empfangenes Bild als RGBA nach `out`; gibt `[Breite, Höhe]` zurück oder null.
jni_fn!(Java_de_m3n5ch_ringrtc_Native_receiveVideoFrame,
    (h: jlong, out: JByteArray<'local>, max_w: jint, max_h: jint) -> jni::objects::JIntArray<'local>, |env| {
    let frame = ep(h).lock().unwrap().incoming.0.lock().unwrap().take();
    let Some(frame) = frame else { return Ok(jni::objects::JIntArray::null()); };
    let frame = frame.apply_rotation();
    if frame.width() > max_w as u32 || frame.height() > max_h as u32 {
        return Ok(jni::objects::JIntArray::null());
    }
    let mut rgba = vec![0u8; (frame.width() * frame.height() * 4) as usize];
    if !frame.to_rgba(&mut rgba) {
        return Ok(jni::objects::JIntArray::null());
    }
    let signed: Vec<i8> = rgba.iter().map(|b| *b as i8).collect();
    out.set_region(env, 0, &signed)?;
    let dims = env.new_int_array(2)?;
    dims.set_region(env, 0, &[frame.width() as i32, frame.height() as i32])?;
    Ok(dims)
});

// Zahl der Kameras (nur Windows), -1 wenn unbekannt.
jni_fn!(Java_de_m3n5ch_ringrtc_Native_cameraCount, () -> jint, |_env| {
    Ok(kamera::anzahl())
});

// Startet die Kamera (erste gefundene) und gibt ihre Bilder an die ausgehende Videoquelle.
// Läuft sie schon, passiert nichts. Ergebnis kommt als Ereignis `CAMERA …`.
jni_fn!(Java_de_m3n5ch_ringrtc_Native_startCamera,
    (h: jlong, width: jint, height: jint, fps: jint) -> (), |_env| {
    kamera_starten(h, 0, width, height, fps);
    Ok(())
});

// Wie `startCamera`, aber mit der Kamera Nummer `index` aus `cameraList` (gibt es sie nicht, die erste).
jni_fn!(Java_de_m3n5ch_ringrtc_Native_startCameraAt,
    (h: jlong, index: jint, width: jint, height: jint, fps: jint) -> (), |_env| {
    kamera_starten(h, index.max(0) as u32, width, height, fps);
    Ok(())
});

// Kameras als Text, je Zeile `Nummer\tName`; leer ohne Kamera oder ausserhalb von Windows.
jni_fn!(Java_de_m3n5ch_ringrtc_Native_cameraList, () -> JString<'local>, |env| {
    let zeilen: Vec<String> = kamera::liste().into_iter().map(|(i, n)| format!("{i}\t{}", feld(&n))).collect();
    Ok(env.new_string(zeilen.join("\n"))?)
});

// Tongeräte als Text (siehe `geraeteliste`), `input` true = Mikrofone, sonst Lautsprecher.
jni_fn!(Java_de_m3n5ch_ringrtc_Native_audioDevices, (h: jlong, input: jboolean) -> JString<'local>, |env| {
    let mut e = ep(h).lock().unwrap();
    let liste = if input { e.factory.get_audio_recording_devices()? } else { e.factory.get_audio_playout_devices()? };
    drop(e);
    Ok(env.new_string(geraeteliste(&liste))?)
});

// Wählt ein Tongerät nach Kennung. Das Ergebnis kommt als Ereignis `AUDIO_SET requestId 0/1`;
// läuft der Ton schon, startet RingRTC ihn auf dem neuen Gerät neu.
jni_fn!(Java_de_m3n5ch_ringrtc_Native_setAudioDevice,
    (h: jlong, input: jboolean, id: JString<'local>, request_id: jint) -> (), |env| {
    let id = id.try_to_string(env)?;
    let mut e = ep(h).lock().unwrap();
    if input {
        e.factory.set_audio_recording_device_by_id(&id, request_id as u32)?;
    } else {
        e.factory.set_audio_playout_device_by_id(&id, request_id as u32)?;
    }
    Ok(())
});

fn kamera_starten(h: jlong, index: u32, width: jint, height: jint, fps: jint) {
    let mut e = ep(h).lock().unwrap();
    if e.kamera.is_none() {
        let k = kamera::Kamera::starten(
            index,
            e.video_source.clone(),
            e.queue.clone(),
            e.eigen.clone(),
            width.max(1) as u32,
            height.max(1) as u32,
            fps.max(1) as u32,
        );
        e.kamera = Some(k);
    }
}

// Hält die Kamera an (wartet auf ihren Faden), meldet `CAMERA STOPPED …`.
jni_fn!(Java_de_m3n5ch_ringrtc_Native_stopCamera, (h: jlong) -> (), |_env| {
    let k = ep(h).lock().unwrap().kamera.take();
    drop(k);
    Ok(())
});

// Letztes eigenes Kamerabild als RGBA nach `out`; gibt `[Breite, Höhe]` zurück oder null.
jni_fn!(Java_de_m3n5ch_ringrtc_Native_ownVideoFrame,
    (h: jlong, out: JByteArray<'local>, max_w: jint, max_h: jint) -> jni::objects::JIntArray<'local>, |env| {
    let bild = ep(h).lock().unwrap().eigen.lock().unwrap().take();
    let Some((w, hh, rgba)) = bild else { return Ok(jni::objects::JIntArray::null()); };
    if w > max_w as u32 || hh > max_h as u32 {
        return Ok(jni::objects::JIntArray::null());
    }
    let signed: Vec<i8> = rgba.iter().map(|b| *b as i8).collect();
    out.set_region(env, 0, &signed)?;
    let dims = env.new_int_array(2)?;
    dims.set_region(env, 0, &[w as i32, hh as i32])?;
    Ok(dims)
});
