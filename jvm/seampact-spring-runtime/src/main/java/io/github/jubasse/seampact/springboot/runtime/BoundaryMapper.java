package io.github.jubasse.seampact.springboot.runtime;

import java.math.BigDecimal;
import java.time.OffsetDateTime;
import java.time.format.DateTimeFormatter;
import java.time.format.DateTimeFormatterBuilder;
import java.time.temporal.ChronoField;
import tools.jackson.core.JsonGenerator;
import tools.jackson.databind.DeserializationFeature;
import tools.jackson.databind.SerializationContext;
import tools.jackson.databind.ValueSerializer;
import tools.jackson.databind.cfg.DateTimeFeature;
import tools.jackson.databind.json.JsonMapper;
import tools.jackson.databind.module.SimpleModule;

/**
 * The boundary's own Jackson 3 mapper, never the app's bean (ADR 0012 section 5, The check order): a date-time
 * keeps the offset it was sent with and is written with its seconds (RFC 3339), a {@code BigDecimal} (the generated
 * type of {@code format: decimal}) is written as a string in plain notation, a number never binds to a string, and an
 * optional nullable member keeps its three states ({@link FieldMembers}).
 */
final class BoundaryMapper {
    private static final DateTimeFormatter RFC_3339 = new DateTimeFormatterBuilder()
            .append(DateTimeFormatter.ISO_LOCAL_DATE)
            .appendLiteral('T')
            .appendPattern("HH:mm:ss")
            .optionalStart()
            .appendFraction(ChronoField.NANO_OF_SECOND, 0, 9, true)
            .optionalEnd()
            .appendOffset("+HH:MM", "Z")
            .toFormatter();

    private BoundaryMapper() {}

    static JsonMapper create() {
        SimpleModule scalarTexts = new SimpleModule("seampact-scalar-texts");
        scalarTexts.addSerializer(OffsetDateTime.class, new OffsetDateTimeWriter());
        scalarTexts.addSerializer(BigDecimal.class, new DecimalWriter());

        JsonMapper.Builder builder = JsonMapper.builder()
                .disable(DateTimeFeature.ADJUST_DATES_TO_CONTEXT_TIME_ZONE)
                .disable(DateTimeFeature.WRITE_DATES_AS_TIMESTAMPS)
                .enable(DeserializationFeature.FAIL_ON_UNKNOWN_PROPERTIES)
                .addModule(scalarTexts);
        FieldMembers.register(builder);

        return builder.build();
    }

    private static final class OffsetDateTimeWriter extends ValueSerializer<OffsetDateTime> {
        @Override
        public void serialize(OffsetDateTime value, JsonGenerator generator, SerializationContext context) {
            generator.writeString(RFC_3339.format(value));
        }
    }

    // Here and not on the generated `@JsonFormat`, which a `Field` value and a bare response body do not get. A number
    // of an opaque value is a `JsonNode`, which writes itself.
    private static final class DecimalWriter extends ValueSerializer<BigDecimal> {
        @Override
        public void serialize(BigDecimal value, JsonGenerator generator, SerializationContext context) {
            generator.writeString(value.toPlainString());
        }
    }
}
