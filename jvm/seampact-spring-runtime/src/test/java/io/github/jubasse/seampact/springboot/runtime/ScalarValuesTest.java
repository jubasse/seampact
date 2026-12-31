package io.github.jubasse.seampact.springboot.runtime;

import static org.junit.jupiter.api.Assertions.assertEquals;

import java.math.BigDecimal;
import java.time.LocalDate;
import org.junit.jupiter.api.Test;
import tools.jackson.databind.json.JsonMapper;

/** The Java value a hook receives for a scope id or a subject id: the type its generated class declares. */
class ScalarValuesTest {
    private static final JsonMapper MAPPER = JsonMapper.shared();

    @Test
    void givesADateAndADecimalTheirOwnJavaType() {
        assertEquals(LocalDate.of(2026, 11, 6), valueOf("2026-11-06", "date"));
        assertEquals(new BigDecimal("12.50"), valueOf("12.50", "decimal"));
    }

    private static Object valueOf(String text, String format) {
        return ScalarValues.of(
                MAPPER.valueToTree(text),
                MAPPER.readTree("{\"kind\": \"scalar\", \"type\": \"string\", \"format\": \"" + format + "\"}"));
    }
}
