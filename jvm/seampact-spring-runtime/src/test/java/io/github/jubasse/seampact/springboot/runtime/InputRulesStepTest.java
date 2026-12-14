package io.github.jubasse.seampact.springboot.runtime;

import static org.junit.jupiter.api.Assertions.assertDoesNotThrow;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.fasterxml.jackson.annotation.JsonProperty;
import io.github.jubasse.seampact.hooks.IdempotencyBegin;
import io.github.jubasse.seampact.hooks.IdempotencyClaim;
import io.github.jubasse.seampact.hooks.IdempotencyStore;
import io.github.jubasse.seampact.hooks.StoredResponse;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.function.BiConsumer;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.support.StaticListableBeanFactory;
import org.springframework.core.env.StandardEnvironment;
import org.springframework.mock.web.MockHttpServletResponse;
import org.springframework.validation.Errors;
import tools.jackson.databind.JsonNode;

/** Step 8b (ADR 0028): the answer of an app input rule, where its issues point and what a fault of the rule does. */
class InputRulesStepTest {
    private static final String SCHEMA_INVALID_TEMPLATE = """
            {"kind": "object", "members": [{"name": {"kind": "text", "text": "issues"}, "value": {"kind": "each", "of": "issues",
              "as": {"kind": "object", "members": [
                {"name": {"kind": "text", "text": "in"}, "value": {"kind": "slot", "slot": "item", "path": ["in"]}},
                {"name": {"kind": "text", "text": "pointer"}, "value": {"kind": "slot", "slot": "item", "path": ["pointer"]}},
                {"name": {"kind": "text", "text": "rule"}, "value": {"kind": "slot", "slot": "item", "path": ["rule"]}}]}}}]}
            """;

    private static final String TABLE = """
            {"api": {"id": "tasks"},
             "errors": {"api.invalid": {"code": "api.invalid", "family": "api", "nature": "refused", "http": {"status": 400}, "default": "schemaInvalid"}},
             "operations": [
               {"id": "createWindow", "method": "post", "path": "/windows", "safe": false,
                "errors": [{"code": "api.invalid", "roles": [{"role": "schemaInvalid", "params": %TEMPLATE%}]}]},
               {"id": "probe", "method": "get", "path": "/probe", "safe": true,
                "errors": [{"code": "api.invalid", "roles": [{"role": "schemaInvalid", "params": %TEMPLATE%}]}]}]}
            """.replace("%TEMPLATE%", SCHEMA_INVALID_TEMPLATE.replaceAll("\\s+", " "));

    record WindowPath(UUID channelId) {}

    record WindowQuery(Optional<Integer> limit) {}

    record WindowHeaders(@JsonProperty("X-Trace-Id") Optional<String> traceId) {}

    record Item(String label) {}

    record WindowBody(String start, @JsonProperty("end_date") String endDate, List<Item> items) {}

    record WindowInput(WindowPath path, WindowQuery query, WindowHeaders headers, WindowBody body) {}

    record ProbeInput(WindowQuery query) {}

    interface WindowInputRules extends InputRules<WindowInput> {}

    interface ProbeInputRules extends InputRules<ProbeInput> {}

    private static final WindowInput WINDOW = new WindowInput(
            new WindowPath(UUID.fromString("10000000-0000-4000-8000-000000000001")),
            new WindowQuery(Optional.of(5)),
            new WindowHeaders(Optional.of("trace")),
            new WindowBody("2026-01-02", "2026-01-01", List.of(new Item("a"), new Item("b"))));

    @Test
    void aRuleThatRefusesNothingLetsTheRequestThroughAndKeepsTheClaim() {
        Fixture fixture = new Fixture(WINDOW, (input, errors) -> {});

        assertDoesNotThrow(() -> InputRulesStep.run(fixture.boundary, fixture.exchange));
        assertEquals("claim", fixture.exchange.idempotencyKey);
        assertTrue(fixture.store.abandoned.isEmpty());
    }

    @Test
    void aMemberErrorAnswersTheNamedIssueAtTheWireMemberAndReleasesTheClaim() {
        Fixture fixture = new Fixture(WINDOW, (input, errors) -> errors.rejectValue("body.endDate", "endAfterStart"));

        assertEquals(List.of(issue("body", "/end_date", "app.endAfterStart")), fixture.refusedIssues());
        assertEquals(List.of("claim"), fixture.store.abandoned);
        assertNull(fixture.exchange.idempotencyKey, "the settle of the reply stores nothing");
    }

    @Test
    void anArrayIndexIsKeptInThePointer() {
        Fixture fixture = new Fixture(WINDOW, (input, errors) -> errors.rejectValue("body.items[1].label", "tooLong"));

        assertEquals(List.of(issue("body", "/items/1/label", "app.tooLong")), fixture.refusedIssues());
    }

    @Test
    void aGlobalErrorPointsAtTheBodyRoot() {
        Fixture fixture = new Fixture(WINDOW, (input, errors) -> errors.reject("windowTooLong"));

        assertEquals(List.of(issue("body", "", "app.windowTooLong")), fixture.refusedIssues());
    }

    @Test
    void severalCodesOnOneFieldAreAllAnswered() {
        Fixture fixture = new Fixture(WINDOW, (input, errors) -> {
            errors.rejectValue("body.start", "tooEarly");
            errors.rejectValue("body.start", "weekend");
        });

        assertEquals(List.of(issue("body", "/start", "app.tooEarly"), issue("body", "/start", "app.weekend")), fixture.refusedIssues());
    }

    @Test
    void issuesComeInTheOrderOfTheParts() {
        Fixture fixture = new Fixture(WINDOW, (input, errors) -> {
            errors.rejectValue("body.start", "a");
            errors.rejectValue("headers.traceId", "b");
            errors.rejectValue("query.limit", "c");
            errors.rejectValue("path.channelId", "d");
        });

        assertEquals(List.of(issue("path", "/channelId", "app.d"), issue("query", "/limit", "app.c"), issue("header", "/x-trace-id", "app.b"),
                issue("body", "/start", "app.a")), fixture.refusedIssues());
    }

    @Test
    void aCodeThatIsNoUsableNameAnswersAppInvalid() {
        Fixture fixture = new Fixture(WINDOW, (input, errors) -> {
            errors.rejectValue("body.start", "has a space");
            errors.rejectValue("body.start", "9starts-with-a-digit");
            errors.rejectValue("body.start", "a0000000-0000-4000-8000-000000000001");
            errors.rejectValue("body.start", "x".repeat(65));
        });

        assertEquals(List.of(issue("body", "/start", "app.invalid"), issue("body", "/start", "app.invalid"), issue("body", "/start", "app.invalid"),
                issue("body", "/start", "app.invalid")), fixture.refusedIssues());
    }

    @Test
    void aRuleThatThrowsIsAFaultOfTheAppNamingTheOperationAndKeepingTheCause() {
        RuntimeException thrown = new IllegalArgumentException("the rule store is down");
        Fixture fixture = new Fixture(WINDOW, (input, errors) -> {
            throw thrown;
        });

        IllegalStateException failure = assertThrows(IllegalStateException.class, () -> InputRulesStep.run(fixture.boundary, fixture.exchange));

        assertTrue(failure.getMessage().contains("'createWindow'"), failure.getMessage());
        assertEquals(thrown, failure.getCause());
    }

    @Test
    void aFieldTheInputRecordLacksIsAFaultOfTheRule() {
        Fixture fixture = new Fixture(WINDOW, (input, errors) -> errors.rejectValue("body.nothing", "x"));

        assertThrows(IllegalStateException.class, () -> InputRulesStep.run(fixture.boundary, fixture.exchange));
    }

    @Test
    void aGlobalErrorOnAnOperationWithoutABodyIsAFaultNamingTheFix() {
        Fixture fixture = new Fixture("probe", new ProbeInput(new WindowQuery(Optional.empty())), ProbeInputRules.class, new ProbeRules((input, errors) -> errors.reject("x")));

        IllegalStateException failure = assertThrows(IllegalStateException.class, () -> InputRulesStep.run(fixture.boundary, fixture.exchange));

        assertTrue(failure.getMessage().contains("rejectValue"), failure.getMessage());
    }

    @Test
    void anOperationWithNoRuleBeanRunsNothing() {
        Fixture fixture = new Fixture("probe", new ProbeInput(new WindowQuery(Optional.empty())), ProbeInputRules.class);

        assertDoesNotThrow(() -> InputRulesStep.run(fixture.boundary, fixture.exchange));
    }

    @Test
    void theRuleSeesTheRecordTheHandlerWillReceive() {
        List<Object> seen = new ArrayList<>();
        Fixture fixture = new Fixture(WINDOW, (input, errors) -> seen.add(input));

        InputRulesStep.run(fixture.boundary, fixture.exchange);

        assertEquals(1, seen.size());
        assertTrue(seen.getFirst() == fixture.exchange.input, "the rule got another record than the handler's");
        assertNotNull(seen.getFirst());
    }

    private static Map<String, Object> issue(String in, String pointer, String rule) {
        Map<String, Object> issue = new LinkedHashMap<>();
        issue.put("in", in);
        issue.put("pointer", pointer);
        issue.put("rule", rule);

        return issue;
    }

    /** The rule bean of `probe`, which has no body. */
    private static final class ProbeRules implements ProbeInputRules {
        private final BiConsumer<ProbeInput, Errors> check;

        ProbeRules(BiConsumer<ProbeInput, Errors> check) {
            this.check = check;
        }

        @Override
        public void check(ProbeInput input, Errors errors) {
            check.accept(input, errors);
        }
    }

    private static final class WindowRules implements WindowInputRules {
        private final BiConsumer<WindowInput, Errors> check;

        WindowRules(BiConsumer<WindowInput, Errors> check) {
            this.check = check;
        }

        @Override
        public void check(WindowInput input, Errors errors) {
            check.accept(input, errors);
        }
    }

    private static final class RecordingStore implements IdempotencyStore {
        final List<String> abandoned = new ArrayList<>();

        @Override
        public IdempotencyBegin begin(IdempotencyClaim claim) {
            return new IdempotencyBegin.Started();
        }

        @Override
        public void complete(String key, StoredResponse response) {}

        @Override
        public void abandon(String key) {
            abandoned.add(key);
        }
    }

    private static final class Fixture {
        final RecordingStore store = new RecordingStore();
        final SeampactBoundary boundary;
        final BoundaryExchange exchange;

        Fixture(WindowInput input, BiConsumer<WindowInput, Errors> check) {
            this("createWindow", input, WindowInputRules.class, new WindowRules(check));
        }

        Fixture(String operationId, Object input, Class<?> rulesType, Object... rules) {
            StaticListableBeanFactory beans = new StaticListableBeanFactory();
            beans.addBean("store", store);
            for (int index = 0; index < rules.length; index++) beans.addBean("rules" + index, rules[index]);

            Map<String, Class<?>> inputTypes = Map.of("createWindow", WindowInput.class, "probe", ProbeInput.class);
            TasksTestBinding binding = new TasksTestBinding(Map.of(), inputTypes, Map.of()).withInputRules(Map.of(operationId, rulesType));
            boundary = new SeampactBoundary(TABLE, binding, beans, new StandardEnvironment());
            ContractRoute route = boundary.table().routes().stream().filter(candidate -> candidate.id().equals(operationId)).findFirst().orElseThrow();
            exchange = new BoundaryExchange(new ContractTable.RouteMatch(route, Map.of()), route.operation().path("path").asString(),
                    new CheckingResponse(new MockHttpServletResponse(), false));
            exchange.input = input;
            exchange.idempotencyKey = "claim";
        }

        /** The issues of the refusal the step throws, as the reply's params carry them. */
        List<Map<String, Object>> refusedIssues() {
            ContractRefusal refusal = assertThrows(ContractRefusal.class, () -> InputRulesStep.run(boundary, exchange));
            JsonNode issues = refusal.params().path("issues");
            List<Map<String, Object>> answered = new ArrayList<>();

            for (JsonNode issue : issues) answered.add(issue(issue.path("in").asString(), issue.path("pointer").asString(), issue.path("rule").asString()));

            return answered;
        }
    }
}
