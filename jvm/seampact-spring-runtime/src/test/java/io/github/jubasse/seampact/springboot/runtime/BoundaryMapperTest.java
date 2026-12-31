package io.github.jubasse.seampact.springboot.runtime;

import static org.junit.jupiter.api.Assertions.assertEquals;

import com.fasterxml.jackson.annotation.JsonFormat;
import io.github.jubasse.seampact.hooks.Field;
import java.math.BigDecimal;
import java.time.LocalDate;
import java.util.List;
import java.util.Optional;
import org.junit.jupiter.api.Test;
import tools.jackson.databind.json.JsonMapper;

/** The boundary mapper's reading and writing of a generated record: its three-state members, dates and decimals. */
class BoundaryMapperTest {
    record Draft(Field<String> publishOn) {}

    // Written as the generated records are.
    record Priced(
            LocalDate day,
            @JsonFormat(shape = JsonFormat.Shape.STRING) BigDecimal price,
            @JsonFormat(shape = JsonFormat.Shape.STRING) Optional<BigDecimal> discount,
            @JsonFormat(shape = JsonFormat.Shape.STRING) List<BigDecimal> parts) {}

    record Tagged(Field<List<Integer>> ranks) {}

    private static final JsonMapper MAPPER = BoundaryMapper.create();

    @Test
    void readsAbsentNullAndAValueAsThreeStates() {
        assertEquals(Field.absent(), MAPPER.readValue("{}", Draft.class).publishOn());
        assertEquals(Field.ofNull(), MAPPER.readValue("{\"publishOn\":null}", Draft.class).publishOn());
        assertEquals(Field.of("2026-11-06"), MAPPER.readValue("{\"publishOn\":\"2026-11-06\"}", Draft.class).publishOn());
    }

    @Test
    void readsTheValueWithItsDeclaredType() {
        assertEquals(Field.of(List.of(1, 2)), MAPPER.readValue("{\"ranks\":[1,2]}", Tagged.class).ranks());
    }

    @Test
    void writesAbsentAsNoMemberNullAsNullAndAValueAsItself() {
        assertEquals("{}", MAPPER.writeValueAsString(new Draft(Field.absent())));
        assertEquals("{\"publishOn\":null}", MAPPER.writeValueAsString(new Draft(Field.ofNull())));
        assertEquals("{\"publishOn\":\"2026-11-06\"}", MAPPER.writeValueAsString(new Draft(Field.of("2026-11-06"))));
    }

    @Test
    void readsAndWritesADateAndADecimalAsTheirText() {
        String json = "{\"day\":\"2026-11-06\",\"price\":\"12.50\",\"discount\":\"0.10\",\"parts\":[\"10.00\",\"2.50\"]}";
        Priced priced = MAPPER.readValue(json, Priced.class);

        assertEquals(LocalDate.of(2026, 11, 6), priced.day());
        assertEquals(new BigDecimal("12.50"), priced.price());
        assertEquals(json, MAPPER.writeValueAsString(priced));
    }
}
