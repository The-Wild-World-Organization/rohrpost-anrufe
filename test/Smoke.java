// SPDX-License-Identifier: AGPL-3.0-only
import de.m3n5ch.ringrtc.Native;

/** Rauchtest ohne Gegenstelle: Kern anlegen, Anruf beginnen, Ereignisse lesen, auflegen. */
public class Smoke {
    public static void main(String[] a) throws Exception {
        Native.load(a[0]);
        long h = Native.create();
        long id = Native.createOutgoingCall(h, "peer-test", false, 2);
        System.out.println("callId=" + Long.toHexString(id));
        for (int i = 0; i < 10; i++) {
            String e;
            while ((e = Native.pollEvent(h)) != null) System.out.println("EVENT " + e.replace('\t', '|'));
            Thread.sleep(100);
        }
        Native.proceed(h, id, false, new String[] {"\u0001\u0001\u0001stun:stun.l.google.com:19302"}, 0);
        for (int i = 0; i < 30; i++) {
            String e;
            while ((e = Native.pollEvent(h)) != null) {
                String s = e.replace('\t', '|');
                System.out.println("EVENT " + (s.length() > 100 ? s.substring(0, 100) + "..." : s));
            }
            Thread.sleep(100);
        }
        Native.hangup(h);
        Thread.sleep(500);
        String e;
        while ((e = Native.pollEvent(h)) != null) System.out.println("EVENT " + e.replace('\t', '|').substring(0, Math.min(100, e.length())));
        Native.destroy(h);
        System.out.println("OK");
    }
}
