package io.github.damorisu.gazette;

final class Native {
    static { System.loadLibrary("gazette"); }
    static native byte[] feed(byte[] directory, byte[] query);
    static native byte[] event(byte[] directory, byte[] event);
    static native byte[] exportBackup(byte[] directory);
    static native byte[] importBackup(byte[] directory, byte[] backup);
}
