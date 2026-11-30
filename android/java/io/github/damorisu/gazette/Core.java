package io.github.damorisu.gazette;

final class Core {
    static final int FETCH_PLAN = 1;
    static final int INGEST = 2;
    static final int FEED = 3;
    static final int EVENT = 4;
    static final int CONFIG = 5;
    static final int SET_CONFIG = 6;

    static {
        System.loadLibrary("gazette_core");
    }

    private Core() {
    }

    static native long open(byte[] directory);

    static native void close(long handle);

    static native byte[] call(long handle, int op, byte[] argument, byte[] body, long now, boolean flag);
}
