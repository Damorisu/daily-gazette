package io.github.damorisu.gazette;

import java.nio.charset.StandardCharsets;
import java.nio.file.Path;

public final class HostTest {
    private static byte[] bytes(String value) { return value.getBytes(StandardCharsets.UTF_8); }
    private static void contains(byte[] value, String expected) {
        if (value == null || !new String(value, StandardCharsets.UTF_8).contains(expected)) throw new AssertionError(expected);
    }
    public static void main(String[] args) {
        byte[] directory = bytes(Path.of(args[0]).toAbsolutePath().toString());
        contains(Native.feed(directory, bytes("{}")), "\"items\":[]");
        contains(Native.event(directory, bytes("{\"item_id\":\"한글😀\",\"action\":\"save\"}")), "\"recorded\":true");
        byte[] backup = Native.exportBackup(directory);
        contains(backup, "한글😀");
        contains(Native.importBackup(directory, backup), "\"ok\":true");
        contains(Native.importBackup(directory, bytes("{}")), "\"error\":");
        contains(Native.feed(bytes(""), bytes("{}")), "\"error\":");
        System.out.println("JNI 호스트 테스트 통과");
    }
}
