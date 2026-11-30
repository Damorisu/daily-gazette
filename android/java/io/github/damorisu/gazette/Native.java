package io.github.damorisu.gazette;

public final class Native {
    static { System.loadLibrary("gazette"); }
    private Native() {}
    public static native byte[] feed(byte[] dataDir, byte[] queryJson);
    public static native byte[] refresh(byte[] dataDir, boolean force);
    public static native byte[] event(byte[] dataDir, byte[] eventJson);
    public static native byte[] exportBackup(byte[] dataDir);
    public static native byte[] importBackup(byte[] dataDir, byte[] backupJson);
    static byte[] directory(android.content.Context context) {
        return context.getFilesDir().getAbsolutePath().getBytes(java.nio.charset.StandardCharsets.UTF_8);
    }
}
