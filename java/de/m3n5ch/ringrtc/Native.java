// SPDX-License-Identifier: AGPL-3.0-only
package de.m3n5ch.ringrtc;

/**
 * Rohe JNI-Schicht zum RingRTC-Kern (nur 1:1-Anrufe). Alle Aufrufe brauchen das Handle aus
 * {@link #create()}. Ereignisse kommen als Textzeilen aus {@link #pollEvent(long)}, Felder durch
 * Tab getrennt, Bytes hexadezimal. Zeilenformate stehen in docs/SCHNITTSTELLE.md.
 */
public final class Native {
    private Native() {}

    /** Name der Bibliothek ohne Endung: ringrtc_jvm (.dll / lib….so). */
    public static void load(String pfad) { System.load(pfad); }

    public static native long create();
    public static native void destroy(long h);
    /** Nächstes Ereignis oder null. */
    public static native String pollEvent(long h);

    public static native long createOutgoingCall(long h, String peer, boolean video, int localDevice);
    /** servers: "Benutzer\u0001Kennwort\u0001Hostname\u0001url1,url2". dataMode: 0 normal, 1 niedrig. */
    public static native void proceed(long h, long callId, boolean hideIp, String[] servers, int dataMode);
    public static native void accept(long h, long callId);
    public static native void ignore(long h, long callId);
    public static native void hangup(long h);
    public static native void messageSent(long h, long callId);
    public static native void messageSendFailed(long h, long callId);

    public static native void receivedOffer(long h, String peer, int senderDevice, int receiverDevice,
            long ageSec, long callId, int offerType, byte[] opaque, byte[] senderKey, byte[] receiverKey);
    public static native void receivedAnswer(long h, String peer, int senderDevice, long callId,
            byte[] opaque, byte[] senderKey, byte[] receiverKey);
    public static native void receivedIce(long h, String peer, int senderDevice, long callId, byte[][] candidates);
    public static native void receivedHangup(long h, String peer, int senderDevice, long callId,
            int hangupType, int hangupDevice);
    public static native void receivedBusy(long h, String peer, int senderDevice, long callId);

    public static native void setOutgoingAudioEnabled(long h, boolean on);
    public static native void setOutgoingVideoEnabled(long h, boolean on);
    /** format: 0 I420, 1 NV12, 2 RGBA (Zahlen von VideoPixelFormat). */
    public static native void sendVideoFrame(long h, int width, int height, int format, byte[] data);
    /** Füllt out mit RGBA, liefert {Breite, Höhe} oder null, wenn kein neues Bild da ist. */
    public static native int[] receiveVideoFrame(long h, byte[] out, int maxWidth, int maxHeight);

    /** Zahl der Kameras (nur Windows, Media Foundation), -1 wenn unbekannt. */
    public static native int cameraCount();
    /**
     * Startet die erste Kamera in eigenem Faden (Wunschgröße und Bildrate, die Kamera nimmt die nächstliegende)
     * und gibt ihre Bilder an die ausgehende Videoquelle. Ergebnis als Ereignis CAMERA (docs/SCHNITTSTELLE.md).
     */
    public static native void startCamera(long h, int width, int height, int fps);
    /** Hält die Kamera an, meldet CAMERA STOPPED. */
    public static native void stopCamera(long h);
    /** Letztes eigenes Kamerabild als RGBA, {Breite, Höhe} oder null, wenn kein neues da ist. */
    public static native int[] ownVideoFrame(long h, byte[] out, int maxWidth, int maxHeight);

    /** Kameras, je Zeile {@code Nummer<TAB>Name}; leer ohne Kamera (nur Windows). */
    public static native String cameraList();

    /** Wie {@link #startCamera}, mit Kamera Nummer {@code index} aus {@link #cameraList} (fehlt sie, die erste). */
    public static native void startCameraAt(long h, int index, int width, int height, int fps);

    /**
     * Tongeräte ({@code input}: Mikrofone, sonst Lautsprecher). Erste Zeile {@code DEFAULT<TAB>Kommunikation<TAB>Konsole}
     * (Kennungen der Windows-Standardgeräte, leer wenn keins), dann je Gerät {@code Kennung<TAB>Name}.
     */
    public static native String audioDevices(long h, boolean input);

    /** Wählt ein Tongerät nach Kennung; Ergebnis als Ereignis {@code AUDIO_SET requestId 0/1}. */
    public static native void setAudioDevice(long h, boolean input, String id, int requestId);
}
