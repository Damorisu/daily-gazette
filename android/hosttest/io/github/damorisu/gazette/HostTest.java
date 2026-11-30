package io.github.damorisu.gazette;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

public final class HostTest {
    private static final long NOW = 1_795_928_400L;

    private static byte[] bytes(String value) {
        return value.getBytes(StandardCharsets.UTF_8);
    }

    private static String call(long handle, int op, String argument, byte[] body) {
        byte[] result = Core.call(handle, op, bytes(argument), body, NOW, false);
        require(result != null, "JNI 응답이 null이다: " + op);
        return new String(result, StandardCharsets.UTF_8);
    }

    private static String call(long handle, int op, String argument) {
        return call(handle, op, argument, new byte[0]);
    }

    private static void require(boolean condition, String message) {
        if (!condition) {
            throw new AssertionError(message);
        }
    }

    private static void contains(String value, String expected) {
        require(value.contains(expected), "응답에 " + expected + "이 없다: " + value);
    }

    private static void run(String[] args) throws Exception {
        require(args.length == 2, "샘플 경로와 임시 폴더가 필요하다");
        long handle = Core.open(bytes(Path.of(args[1]).toAbsolutePath().toString()));
        require(handle != 0, "코어를 열 수 없다");
        try {
            contains(call(handle, Core.FETCH_PLAN, ""), "\"id\":\"hn\"");
            byte[] body = Files.readAllBytes(Path.of(args[0], "hn_front.json"));
            String report = call(handle, Core.INGEST,
                    "{\"request_id\":\"hn\",\"status\":200,\"final_url\":\"\",\"headers\":{}}", body);
            contains(report, "\"new\":30");
            contains(report, "\"error\":null");
            String feed = call(handle, Core.FEED, "");
            contains(feed, "\"items\":[{");
            Matcher first = Pattern.compile("\"id\":\"([^\"]+)\"").matcher(feed);
            require(first.find(), "피드에 항목 ID가 없다: " + feed);
            String id = first.group(1);
            contains(call(handle, Core.EVENT,
                    "{\"item_id\":\"" + id + "\",\"action\":\"save\"}"), "\"recorded\":true");
            String saved = call(handle, Core.FEED, "{\"tab\":\"saved\"}");
            contains(saved, "\"count\":1");
            contains(saved, "\"id\":\"" + id + "\"");
            contains(saved, "\"saved\":true");
            contains(call(handle, Core.SET_CONFIG, "{\"keywords\":[\"에이전트😀\"]}"),
                    "\"keywords\":[\"에이전트😀\"]");
            contains(call(handle, Core.CONFIG, ""), "\"keywords\":[\"에이전트😀\"]");
            String unknown = call(handle, 99, "");
            contains(unknown, "\"error\":");
            contains(unknown, "99");
            contains(call(0, Core.CONFIG, ""), "\"error\":\"NULL 코어\"");
        } finally {
            Core.close(handle);
        }
    }

    public static void main(String[] args) {
        try {
            run(args);
            System.out.println("JNI 호스트 테스트 통과");
        } catch (Throwable failure) {
            failure.printStackTrace(System.err);
            System.exit(1);
        }
    }
}
