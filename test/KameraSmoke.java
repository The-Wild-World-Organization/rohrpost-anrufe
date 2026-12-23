// SPDX-License-Identifier: AGPL-3.0-only
import de.m3n5ch.ringrtc.Native;

/** Rauchtest Kamera ohne Anruf: zählen, starten, 3 s Ereignisse und eigenes Bild lesen, anhalten. */
public class KameraSmoke {
    public static void main(String[] a) throws Exception {
        Native.load(a[0]);
        System.out.println("cameras=" + Native.cameraCount());
        long h = Native.create();
        Native.startCamera(h, 1280, 720, 30);
        byte[] puffer = new byte[1920 * 1080 * 4];
        int bilder = 0;
        for (int i = 0; i < 30; i++) {
            String e;
            while ((e = Native.pollEvent(h)) != null) System.out.println("EVENT " + e.replace('\t', '|'));
            int[] d = Native.ownVideoFrame(h, puffer, 1920, 1080);
            if (d != null) bilder++;
            Thread.sleep(100);
        }
        Native.stopCamera(h);
        String e;
        while ((e = Native.pollEvent(h)) != null) System.out.println("EVENT " + e.replace('\t', '|'));
        System.out.println("ownFrames=" + bilder);
        Native.destroy(h);
        System.out.println("OK");
    }
}
