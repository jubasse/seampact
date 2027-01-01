package io.github.jubasse.seampact.springboot.runtime;

import static org.junit.jupiter.api.Assertions.assertEquals;

import io.github.jubasse.seampact.hooks.Decision;
import io.github.jubasse.seampact.hooks.Purpose;
import io.github.jubasse.seampact.hooks.RequestView;
import io.github.jubasse.seampact.hooks.SubjectRef;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.function.Predicate;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.ValueSource;
import org.springframework.beans.factory.support.StaticListableBeanFactory;
import org.springframework.core.env.StandardEnvironment;
import tools.jackson.databind.JsonNode;
import tools.jackson.databind.json.JsonMapper;

/** Restricted output members: each use site of a right is decided with its own params and pointer. */
class OutputFieldRightsTest {
    private static final JsonMapper MAPPER = JsonMapper.builder().build();

    // `getTask` restricts `/effort` to owners and `/title` to owners and editors, both through the right `roles`;
    // `listTasks` restricts both to owners.
    private static final String TABLE = """
            {"api": {"id": "tasks"},
             "rights": {"roles": {"params": "RolesParams", "errors": ["api.forbidden"]}},
             "operations": [{"id": "getTask", "method": "get", "path": "/tasks/{taskId}", "fieldRights": [
               {"direction": "output", "schema": "Task", "pointer": "/effort", "right": "roles", "params": {"allowed": ["owner"]}},
               {"direction": "output", "schema": "Task", "pointer": "/title", "right": "roles", "params": {"allowed": ["owner", "editor"]}}
             ]},
             {"id": "listTasks", "method": "get", "path": "/tasks", "fieldRights": [
               {"direction": "output", "schema": "Task", "pointer": "/effort", "right": "roles", "params": {"allowed": ["owner"]}},
               {"direction": "output", "schema": "Task", "pointer": "/title", "right": "roles", "params": {"allowed": ["owner"]}}
             ]}]}
            """;

    // Each operation restricts `/effort` to `tasks.readEffort` another way: on the holder's `ownerId`, without subject,
    // open to guests, after a right on `/ownerId` itself, or on a scope. `oddNames` restricts members whose names a
    // pointer escapes, `x/y` and `a~b`.
    private static final String DOUBT_TABLE = """
            {"api": {"id": "tasks"},
             "rights": {"tasks.readEffort": {"errors": ["api.forbidden"], "subject": {"type": {"segments": ["Task"]}}}},
             "operations": [
               {"id": "onOwner", "method": "get", "path": "/on-owner", "fieldRights": [
                 {"direction": "output", "schema": "Task", "pointer": "/effort", "right": "tasks.readEffort", "subject": {"source": {"in": "holderField", "name": "ownerId"}}}]},
               {"id": "withoutSubject", "method": "get", "path": "/without-subject", "fieldRights": [
                 {"direction": "output", "schema": "Task", "pointer": "/effort", "right": "tasks.readEffort"}]},
               {"id": "forGuests", "method": "get", "path": "/for-guests", "fieldRights": [
                 {"direction": "output", "schema": "Task", "pointer": "/effort", "right": "tasks.readEffort", "subject": {"source": {"in": "holderField", "name": "ownerId"}}, "guest": true}]},
               {"id": "ownerThenEffort", "method": "get", "path": "/owner-then-effort", "fieldRights": [
                 {"direction": "output", "schema": "Task", "pointer": "/ownerId", "right": "tasks.readEffort", "subject": {"source": {"in": "holderField", "name": "ownerId"}}},
                 {"direction": "output", "schema": "Task", "pointer": "/effort", "right": "tasks.readEffort", "subject": {"source": {"in": "holderField", "name": "ownerId"}}}]},
               {"id": "onScope", "method": "get", "path": "/on-scope", "fieldRights": [
                 {"direction": "output", "schema": "Task", "pointer": "/effort", "right": "tasks.readEffort", "subject": {"source": {"in": "scope", "name": "channel"}}}]},
               {"id": "oddNames", "method": "get", "path": "/odd-names", "fieldRights": [
                 {"direction": "output", "schema": "Task", "pointer": "/x~1y", "right": "tasks.readEffort"},
                 {"direction": "output", "schema": "Task", "pointer": "/a~0b", "right": "tasks.readEffort"},
                 {"direction": "output", "schema": "Task", "pointer": "/notes/*/x~1y", "right": "tasks.readEffort"}]}
             ]}
            """;

    private static final String TASK = "{\"id\": \"a\", \"ownerId\": \"me\", \"effort\": 3}";
    private static final String OTHERS_TASK = "{\"id\": \"a\", \"ownerId\": \"other\", \"effort\": 3}";
    private static final String KNOWN_CALLER = "caller";

    record RolesParams(List<String> allowed) {}

    @Test
    void decidesTwoMembersOfOneRightWithOtherParamsApart() {
        assertEquals(MAPPER.readTree("{\"taskId\": \"t1\", \"title\": \"Write\"}"), visibleTask("getTask", new EditorDecider()));
    }

    @Test
    void decidesTwoMembersOfOneRightWithEqualParamsByPointer() {
        assertEquals(MAPPER.readTree("{\"taskId\": \"t1\", \"title\": \"Write\"}"), visibleTask("listTasks", new TitleDecider()));
    }

    @ParameterizedTest
    @ValueSource(strings = {"onOwner", "withoutSubject"})
    void aCallerWithoutAPrincipalNeverGetsItAndTheRightIsNotAsked(String operationId) {
        RecordingDecider decider = new RecordingDecider(id -> true);

        assertEquals(MAPPER.readTree("{\"id\": \"a\", \"ownerId\": \"me\"}"), visibleEffort(operationId, TASK, null, decider));
        assertEquals(List.of(), decider.askedIds);
    }

    @Test
    void aGuestEnabledRightIsAskedForACallerWithoutAPrincipal() {
        RecordingDecider decider = new RecordingDecider("me"::equals);

        assertEquals(MAPPER.readTree(TASK), visibleEffort("forGuests", TASK, null, decider));
        assertEquals(MAPPER.readTree("{\"id\": \"a\", \"ownerId\": \"other\"}"), visibleEffort("forGuests", OTHERS_TASK, null, decider));
        assertEquals(List.of("me", "other"), decider.askedIds);
    }

    // The members of a holder that name no subject: absent, null, a boolean, an array, an object, a number with a fraction.
    @ParameterizedTest
    @ValueSource(strings = {"", ", \"ownerId\": null", ", \"ownerId\": true", ", \"ownerId\": [\"me\"]", ", \"ownerId\": {\"value\": \"me\"}",
            ", \"ownerId\": 1.5"})
    void aHolderWithoutASubjectIdLosesItAndTheRightIsNotAsked(String owner) {
        RecordingDecider decider = new RecordingDecider(id -> true);
        String holder = "{\"id\": \"a\", \"effort\": 3" + owner + "}";
        JsonNode visible = MAPPER.readTree("{\"id\": \"a\"" + owner + "}");

        assertEquals(visible, visibleEffort("forGuests", holder, KNOWN_CALLER, decider));
        assertEquals(visible, visibleEffort("forGuests", holder, null, decider));
        assertEquals(List.of(), decider.askedIds);
    }

    @Test
    void anIntegerSubjectIdIsASubject() {
        RecordingDecider decider = new RecordingDecider(id -> true);
        String holder = "{\"id\": \"a\", \"ownerId\": 7, \"effort\": 3}";

        assertEquals(MAPPER.readTree(holder), visibleEffort("onOwner", holder, KNOWN_CALLER, decider));
        assertEquals(List.of("7"), decider.askedIds);
    }

    @Test
    void aSubjectIdThatAFirstRightHidesTakesTheFieldsItDecidesWithIt() {
        RecordingDecider decider = new RecordingDecider(id -> !"other".equals(id));

        assertEquals(MAPPER.readTree("{\"id\": \"a\"}"), visibleEffort("ownerThenEffort", OTHERS_TASK, KNOWN_CALLER, decider));
        assertEquals(List.of("other"), decider.askedIds);
    }

    @Test
    void aRightWithoutSubjectIsAskedForAKnownCaller() {
        RecordingDecider decider = new RecordingDecider(id -> true);

        assertEquals(MAPPER.readTree(TASK), visibleEffort("withoutSubject", TASK, KNOWN_CALLER, decider));
        assertEquals(Arrays.asList((Object) null), decider.askedIds);
    }

    @Test
    void aRightOnAScopeIsAskedForAKnownCallerWhateverTheHolderHas() {
        RecordingDecider decider = new RecordingDecider(id -> true);
        String holder = "{\"id\": \"a\", \"effort\": 3}";

        assertEquals(MAPPER.readTree(holder), visibleEffort("onScope", holder, KNOWN_CALLER, decider));
        assertEquals(1, decider.askedIds.size());
    }

    @Test
    void asksOnceAndRemovesAMemberWhoseNameAPointerEscapes() {
        RecordingDecider decider = new RecordingDecider(id -> false);
        String holder = "{\"id\": \"a\", \"x/y\": 1, \"a~b\": 2, \"notes\": [{\"id\": \"n1\", \"x/y\": 3}, {\"id\": \"n2\", \"x/y\": 4}]}";
        JsonNode visible = MAPPER.readTree("{\"id\": \"a\", \"notes\": [{\"id\": \"n1\"}, {\"id\": \"n2\"}]}");

        assertEquals(visible, visibleEffort("oddNames", holder, KNOWN_CALLER, decider));
        assertEquals(Arrays.asList(null, null, null), decider.askedIds);
    }

    private static JsonNode visibleEffort(String operationId, String holder, Object principal, Decider decider) {
        StaticListableBeanFactory beans = new StaticListableBeanFactory();
        beans.addBean("decider", decider);
        SeampactBoundary boundary = new SeampactBoundary(DOUBT_TABLE, new TasksTestBinding(Map.of()), beans, new StandardEnvironment());

        return visible(boundary, operationId, principal, MAPPER.readTree(holder));
    }

    private static JsonNode visibleTask(String operationId, Decider decider) {
        StaticListableBeanFactory beans = new StaticListableBeanFactory();
        beans.addBean("decider", decider);
        SeampactBoundary boundary = new SeampactBoundary(TABLE, new TasksTestBinding(Map.of("roles", RolesParams.class)), beans, new StandardEnvironment());

        return visible(boundary, operationId, KNOWN_CALLER, MAPPER.readTree("{\"taskId\": \"t1\", \"effort\": 3, \"title\": \"Write\"}"));
    }

    private static JsonNode visible(SeampactBoundary boundary, String operationId, Object principal, JsonNode task) {
        ContractRoute route = boundary.table().routes().stream().filter(candidate -> candidate.id().equals(operationId)).findFirst().orElseThrow();
        BoundaryExchange exchange = new BoundaryExchange(new ContractTable.RouteMatch(route, Map.of()), "/tasks",
                new CheckingResponse(TestServletProxies.unusedResponse(), false));
        exchange.principal = principal;

        OutputFieldRights.apply(boundary, exchange, new RequestView("GET", "/tasks", Map.of(), Optional.empty()),
                MAPPER.readTree("{\"body\": {\"schema\": \"Task\"}, \"shape\": \"object\"}"), task);

        return task;
    }

    /** A decider of `tasks.readEffort` that notes the subject id of each question, null without subject. */
    private static final class RecordingDecider implements Decider {
        private final List<Object> askedIds = new ArrayList<>();
        private final Predicate<Object> allows;

        private RecordingDecider(Predicate<Object> allows) {
            this.allows = allows;
        }

        @Override
        public Set<String> names() {
            return Set.of("tasks.readEffort");
        }

        @Override
        public Decision<Denial> decide(RequirementCall call) {
            Object id = call.subject().map(SubjectRef::id).orElse(null);
            askedIds.add(id);

            return allows.test(id) ? new Decision.Allowed<>() : new Decision.Denied<>(Denial.of("api.forbidden"));
        }
    }

    /** Allows `roles` when its params let an editor in. */
    private static final class EditorDecider implements Decider {
        @Override
        public Set<String> names() {
            return Set.of("roles");
        }

        @Override
        public Decision<Denial> decide(RequirementCall call) {
            boolean editorAllowed = call.params().filter(RolesParams.class::isInstance).map(RolesParams.class::cast)
                    .map(params -> params.allowed().contains("editor")).orElse(false);

            return editorAllowed ? new Decision.Allowed<>() : new Decision.Denied<>(Denial.of("api.forbidden"));
        }
    }

    /** Allows `roles` for the field `/title` only, whatever the params. */
    private static final class TitleDecider implements Decider {
        @Override
        public Set<String> names() {
            return Set.of("roles");
        }

        @Override
        public Decision<Denial> decide(RequirementCall call) {
            boolean titleField = call.purpose() instanceof Purpose.Field field && field.pointer().equals("/title");

            return titleField ? new Decision.Allowed<>() : new Decision.Denied<>(Denial.of("api.forbidden"));
        }
    }
}
