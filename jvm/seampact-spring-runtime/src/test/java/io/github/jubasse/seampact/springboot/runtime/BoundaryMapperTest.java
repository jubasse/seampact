package io.github.jubasse.seampact.springboot.runtime;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.fasterxml.jackson.annotation.JsonFormat;
import io.github.jubasse.seampact.hooks.Field;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;
import java.math.BigDecimal;
import java.time.LocalDate;
import java.util.List;
import java.util.Optional;
import java.util.Map;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.support.StaticListableBeanFactory;
import org.springframework.core.env.StandardEnvironment;
import org.springframework.mock.web.MockHttpServletRequest;
import org.springframework.mock.web.MockHttpServletResponse;
import org.springframework.web.context.request.ServletWebRequest;
import org.springframework.web.method.support.ModelAndViewContainer;
import tools.jackson.databind.json.JsonMapper;
import tools.jackson.databind.node.JsonNodeFactory;

/** The boundary mapper's reading and writing of a generated record: its three-state members, dates and decimals. */
class BoundaryMapperTest {
    record Draft(Field<String> publishOn) {}

    // Written as the generated records are.
    record Priced(
            LocalDate day,
            @JsonFormat(shape = JsonFormat.Shape.STRING) BigDecimal price,
            @JsonFormat(shape = JsonFormat.Shape.STRING) Optional<BigDecimal> discount,
            @JsonFormat(shape = JsonFormat.Shape.STRING) List<BigDecimal> parts,
            @JsonFormat(shape = JsonFormat.Shape.STRING) Field<BigDecimal> fee,
            @JsonFormat(shape = JsonFormat.Shape.STRING) Field<List<BigDecimal>> shares) {}

    // Result arms as generated: the response body itself carries no format annotation.
    record PriceOk(BigDecimal body) {}

    record PricesOk(List<BigDecimal> body) {}

    private static final String PRICE_TABLE = """
            {"api": {"id": "tasks", "surfaces": {"app": {"prefix": "/v1"}}},
             "errors": {},
             "formats": {"bare": {"success": {"item": {"body": {"kind": "slot", "slot": "payload", "path": []}}}}},
             "operations": [
               {"id": "getPrice", "method": "get", "path": "/v1/price", "surface": "app", "safe": true, "format": "bare",
                "params": {"path": [], "query": [], "header": []},
                "responses": [{"status": 200, "shape": "item", "media": "application/json", "headers": []}],
                "errors": []}],
             "settings": {}}
            """;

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
        String json = "{\"day\":\"2026-11-06\",\"price\":\"12.50\",\"discount\":\"0.10\",\"parts\":[\"10.00\",\"2.50\"],"
                + "\"fee\":\"-1.25\",\"shares\":[\"0.50\"]}";
        Priced priced = MAPPER.readValue(json, Priced.class);

        assertEquals(LocalDate.of(2026, 11, 6), priced.day());
        assertEquals(new BigDecimal("12.50"), priced.price());
        assertEquals(json, MAPPER.writeValueAsString(priced));
    }

    @Test
    void writesADecimalTheAppBuiltInPlainNotationInEveryMember() {
        assertDecimalText("0.0000001", "0.0000001");
        assertDecimalText("0.0000000", "0.0000000");
        assertDecimalText("1E+3", "1000");
        assertDecimalText("-0.0000001", "-0.0000001");
    }

    @Test
    void writesANullOrAbsentDecimalFieldAsItsState() {
        Priced priced = new Priced(null, BigDecimal.ONE, Optional.empty(), List.of(), Field.ofNull(), Field.absent());

        assertEquals("{\"day\":null,\"price\":\"1\",\"discount\":null,\"parts\":[],\"fee\":null}", MAPPER.writeValueAsString(priced));
    }

    @Test
    void leavesAJsonNumberAsItIs() {
        BigDecimal small = new BigDecimal("0.0000001");

        assertEquals("1E-7", MAPPER.writeValueAsString(JsonNodeFactory.instance.numberNode(small)));
        assertTrue(MAPPER.valueToTree(JsonNodeFactory.instance.numberNode(small)).isNumber());
        assertEquals("1.5", MAPPER.writeValueAsString(1.5));
    }

    @Test
    void repliesADecimalBodyAsItsPlainText() throws Exception {
        assertEquals("\"0.0000001\"", replyBody(new PriceOk(new BigDecimal("0.0000001"))));
        assertEquals("[\"12.50\",\"1000\"]", replyBody(new PricesOk(List.of(new BigDecimal("12.50"), new BigDecimal("1E+3")))));
    }

    private static void assertDecimalText(String built, String written) {
        BigDecimal value = new BigDecimal(built);
        Priced priced = new Priced(null, value, Optional.of(value), List.of(value), Field.of(value), Field.of(List.of(value)));
        String text = "\"" + written + "\"";

        assertTrue(StructuralValidator.DECIMAL_TEXT.matcher(written).matches(), written);
        assertEquals(text, MAPPER.writeValueAsString(value));
        assertEquals("{\"day\":null,\"price\":" + text + ",\"discount\":" + text + ",\"parts\":[" + text + "],"
                + "\"fee\":" + text + ",\"shares\":[" + text + "]}", MAPPER.writeValueAsString(priced));
    }

    private static String replyBody(Object result) throws Exception {
        ApiBinding binding = new TasksTestBinding(Map.of(), Map.of(), Map.of(PriceOk.class, 200, PricesOk.class, 200));
        SeampactBoundary boundary = new SeampactBoundary(PRICE_TABLE, binding, new StaticListableBeanFactory(), new StandardEnvironment());
        MockHttpServletResponse response = new MockHttpServletResponse();

        new BoundaryFilter(boundary).doFilter(new MockHttpServletRequest("GET", "/v1/price"), response, (passed, reply) ->
                new ContractReplyHandler(boundary).handleReturnValue(result, null, new ModelAndViewContainer(),
                        new ServletWebRequest((HttpServletRequest) passed, (HttpServletResponse) reply)));
        assertEquals(200, response.getStatus());

        return response.getContentAsString();
    }
}
