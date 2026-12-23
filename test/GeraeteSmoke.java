// SPDX-License-Identifier: AGPL-3.0-only
import de.m3n5ch.ringrtc.Native;

/**
 * Rauchtest Gerätewahl: listet Mikrofone, Lautsprecher und Kameras (nur Anzahl, keine Namen), wählt das
 * Kommunikationsgerät und zeigt die Ereignisse `AUDIO_*`. Aufruf wie `Smoke`.
 */
public class GeraeteSmoke {
    public static void main(String[] a) throws Exception {
        Native.load(a[0]);
        long h = Native.create();
        Thread.sleep(1500); // cubeb füllt die Liste im eigenen Faden
        int anfrage = 1;
        for (boolean input : new boolean[] {true, false}) {
            String[] zeilen = Native.audioDevices(h, input).split("\n");
            String[] def = zeilen[0].split("\t", -1);
            System.out.println((input ? "Mikrofone " : "Lautsprecher ") + (zeilen.length - 1)
                + " Standard " + (def.length > 1 && !def[1].isEmpty() ? "ja" : "nein"));
            String ziel = def.length > 1 && !def[1].isEmpty() ? def[1] : (zeilen.length > 1 ? zeilen[1].split("\t")[0] : null);
            if (ziel != null) Native.setAudioDevice(h, input, ziel, anfrage++);
        }
        String kameras = Native.cameraList();
        System.out.println("Kameras " + (kameras.isEmpty() ? 0 : kameras.split("\n").length));
        Thread.sleep(1000);
        String e;
        while ((e = Native.pollEvent(h)) != null) System.out.println("EVENT " + e.replace('\t', '|'));
        Native.destroy(h);
        System.out.println("OK");
    }
}
