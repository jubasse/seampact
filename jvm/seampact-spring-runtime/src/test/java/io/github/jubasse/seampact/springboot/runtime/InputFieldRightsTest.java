package io.github.jubasse.seampact.springboot.runtime;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;

import io.github.jubasse.seampact.hooks.Decision;
import io.github.jubasse.seampact.hooks.Purpose;
import io.github.jubasse.seampact.hooks.RequestView;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.support.StaticListableBeanFactory;
import org.springframework.core.env.StandardEnvironment;
import tools.jackson.databind.JsonNode;
import tools.jackson.databind.json.JsonMapper;

/** Restricted input members: refused with the contract's pointer or stripped, in the body or in each item of a list body. */
class InputFieldRightsTest {
    private static final JsonMapper MAPPER = JsonMapper.builder().build();

    // `/effort` is refused without its right, `/note` is stripped.
    private static final String TABLE = """
            {"api": {"id": "tasks"},
             "errors": {"api.forbidden": {"code": "api.forbidden", "family": "api", "nature": "refused", "http": {"status": 403}}},
             "rights": {"canEdit": {"errors": ["api.forbidden"]}},
             "operations": [{"id": "createTasks", "method": "post", "path": "/tasks",
               "errors": [{"code": "api.forbidden", "roles": [{"role": "forbidden", "params": {"kind": "object", "members": [
                 {"name": {"kind": "text", "text": "field"}, "value": {"kind": "slot", "slot": "pointer", "path": []}}]}}]}],
               "fieldRights": [
                 {"direction": "input", "schema": "Task", "pointer": "/effort", "right": "canEdit"},
                 {"direction": "input", "schema": "Task", "pointer": "/note", "right": "canEdit", "inputPolicy": "strip"}
               ]}]}
            """;

    @Test
    void refusesADeniedMemberOfAnObjectBodyWithItsPointer() {
        ScriptedDecider decider = new ScriptedDecider(Set.of("/effort"));

        assertRefusedForEffort("{\"title\": \"Write\", \"effort\": 3}", decider);
    }

    @Test
    void refusesADeniedMemberInAnyItemOfAListBodyWithTheContractsPointer() {
        ScriptedDecider decider = new ScriptedDecider(Set.of("/effort"));

        assertRefusedForEffort("[{\"title\": \"Write\"}, {\"effort\": 3}, {\"effort\": 5}]", decider);
        assertEquals(List.of("/effort"), decider.asked);
    }

    @Test
    void refusesADeniedMemberInAListInsideAListBody() {
        assertRefusedForEffort("[[{\"effort\": 3}]]", new ScriptedDecider(Set.of("/effort")));
    }

    @Test
    void stripsADeniedMemberFromEveryItemOfAListBodyAfterOneDecision() {
        ScriptedDecider decider = new ScriptedDecider(Set.of("/note"));

        JsonNode checked = checkedBody("[{\"title\": \"Write\", \"note\": \"a\"}, {\"title\": \"Read\"}, {\"note\": \"b\"}]", decider);

        assertEquals(MAPPER.readTree("[{\"title\": \"Write\"}, {\"title\": \"Read\"}, {}]"), checked);
        assertEquals(List.of("/note"), decider.asked);
    }

    @Test
    void keepsAnAllowedMemberInEveryItemOfAListBodyAfterOneDecision() {
        ScriptedDecider decider = new ScriptedDecider(Set.of());
        String sent = "[{\"effort\": 3}, {\"effort\": 5}]";

        assertEquals(MAPPER.readTree(sent), checkedBody(sent, decider));
        assertEquals(List.of("/effort"), decider.asked);
    }

    @Test
    void asksNothingOfABodyWithoutAnObject() {
        for (String sent : List.of("null", "\"effort\"", "[\"effort\", 1, null]", "[]")) {
            ScriptedDecider decider = new ScriptedDecider(Set.of("/effort"));

            assertEquals(MAPPER.readTree(sent), checkedBody(sent, decider));
            assertEquals(List.of(), decider.asked);
        }
    }

    @Test
    void failsTheRequestWhenTheDeciderFailsInsteadOfKeepingTheMember() {
        ScriptedDecider failing = new ScriptedDecider(Set.of()) {
            @Override
            public Decision<Denial> decide(RequirementCall call) {
                throw new IllegalStateException("policy down");
            }
        };

        assertThrows(IllegalStateException.class, () -> checkedBody("[{\"note\": \"a\"}]", failing));
    }

    private static void assertRefusedForEffort(String sent, Decider decider) {
        ContractRefusal refusal = assertThrows(ContractRefusal.class, () -> checkedBody(sent, decider));

        assertEquals("api.forbidden", refusal.code());
        assertEquals(MAPPER.readTree("{\"field\": \"/effort\"}"), refusal.params());
    }

    private static JsonNode checkedBody(String sent, Decider decider) {
        StaticListableBeanFactory beans = new StaticListableBeanFactory();
        beans.addBean("decider", decider);
        SeampactBoundary boundary = new SeampactBoundary(TABLE, new TasksTestBinding(Map.of()), beans, new StandardEnvironment());
        ContractRoute route = boundary.table().routes().getFirst();
        BoundaryExchange exchange = new BoundaryExchange(new ContractTable.RouteMatch(route, Map.of()), "/tasks",
                new CheckingResponse(TestServletProxies.unusedResponse(), false));
        JsonNode body = MAPPER.readTree(sent);

        InputFieldRights.apply(boundary, exchange, new RequestView("POST", "/tasks", Map.of(), Optional.empty()), body);

        return body;
    }

    /** Denies `canEdit` for the pointers in `denied`; records each pointer it is asked about. */
    private static class ScriptedDecider implements Decider {
        final List<String> asked = new ArrayList<>();
        private final Set<String> denied;

        ScriptedDecider(Set<String> denied) {
            this.denied = denied;
        }

        @Override
        public Set<String> names() {
            return Set.of("canEdit");
        }

        @Override
        public Decision<Denial> decide(RequirementCall call) {
            String pointer = call.purpose() instanceof Purpose.Field field ? field.pointer() : "";
            asked.add(pointer);

            return denied.contains(pointer) ? new Decision.Denied<>(Denial.of("api.forbidden")) : new Decision.Allowed<>();
        }
    }
}
