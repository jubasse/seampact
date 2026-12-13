package io.github.jubasse.seampact.springboot.runtime;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.zip.GZIPOutputStream;
import org.junit.jupiter.api.Test;
import org.springframework.mock.web.MockHttpServletRequest;

/** The `gzip` body of step 1 is read member after member, and bytes after its last member are refused. */
class GzipBodyMembersTest {
    private static final long LIMIT_BYTES = 1024;

    @Test
    void aBodyOfSeveralMembersIsReadWhole() throws Exception {
        byte[] members = concat(gzip("{\"title\":"), gzip("\"two members\"}"));

        byte[] read = BodyReader.read(gzipRequest(members), LIMIT_BYTES);

        assertArrayEquals("{\"title\":\"two members\"}".getBytes(StandardCharsets.UTF_8), read);
    }

    @Test
    void bytesAfterTheLastMemberAreCorrupt() throws Exception {
        byte[] stray = concat(gzip("{}"), "xx".getBytes(StandardCharsets.UTF_8));

        assertEquals(BodyReader.Refused.CORRUPT, refusalOf(stray));
    }

    @Test
    void aSecondMemberCutBeforeItsEndIsCorrupt() throws Exception {
        byte[] second = gzip("{}");
        byte[] cut = concat(gzip("{}"), Arrays.copyOf(second, second.length - 4));

        assertEquals(BodyReader.Refused.CORRUPT, refusalOf(cut));
    }

    @Test
    void severalMembersInflatingPastTheLimitAreTooLarge() throws Exception {
        byte[] members = concat(gzip("x".repeat(600)), gzip("y".repeat(600)));

        assertEquals(BodyReader.Refused.TOO_LARGE, refusalOf(members));
    }

    private static BodyReader.Refused refusalOf(byte[] body) {
        return assertThrows(BodyReader.BodyRefusedException.class, () -> BodyReader.read(gzipRequest(body), LIMIT_BYTES))
                .reason();
    }

    private static MockHttpServletRequest gzipRequest(byte[] body) {
        MockHttpServletRequest request = new MockHttpServletRequest("POST", "/v1/tasks");
        request.setContentType("application/json");
        request.addHeader("Content-Encoding", "gzip");
        request.setContent(body);

        return request;
    }

    private static byte[] gzip(String text) throws IOException {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        try (GZIPOutputStream gzip = new GZIPOutputStream(bytes)) {
            gzip.write(text.getBytes(StandardCharsets.UTF_8));
        }

        return bytes.toByteArray();
    }

    private static byte[] concat(byte[] first, byte[] second) {
        byte[] joined = Arrays.copyOf(first, first.length + second.length);
        System.arraycopy(second, 0, joined, first.length, second.length);

        return joined;
    }
}
