package io.github.jubasse.seampact.springboot.runtime;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.fasterxml.jackson.annotation.JsonProperty;
import io.github.jubasse.seampact.hooks.Field;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import org.junit.jupiter.api.Test;

/** Where an input rule's field path points (ADR 0028 "Pointers"): the wire name of each generated member, indices kept. */
class InputRulePointersTest {
    record Tag(@JsonProperty("tag_name") String tagName) {}

    record Address(String street, Optional<Tag> tag) {}

    record Body(@JsonProperty("end_date") String endDate, List<Tag> tags, Map<String, Tag> labels, Field<Address> address, Tag[] spares) {}

    record Headers(@JsonProperty("X-Trace-Id") Optional<String> traceId) {}

    record Input(Headers headers, Body body, String principal) {}

    private static InputRulePointers.Location located(String fieldPath) {
        return InputRulePointers.locate(Input.class, fieldPath).orElseThrow();
    }

    @Test
    void aMemberTakesItsWireName() {
        assertEquals(new InputRulePointers.Location("body", "body", "/end_date"), located("body.endDate"));
    }

    @Test
    void thePartAloneIsItsRoot() {
        assertEquals("", located("body").pointer());
    }

    @Test
    void anArrayIndexAndTheMemberBelowAreKept() {
        assertEquals("/tags/2/tag_name", located("body.tags[2].tagName").pointer());
        assertEquals("/spares/0/tag_name", located("body.spares[0].tagName").pointer());
    }

    @Test
    void aMapKeyIsEscapedAsAPointerSegment() {
        assertEquals("/labels/a~1b/tag_name", located("body.labels[a/b].tagName").pointer());
    }

    @Test
    void anOptionalAndAFieldAreWalkedThrough() {
        assertEquals("/address/tag/tag_name", located("body.address.tag.tagName").pointer());
    }

    @Test
    void aHeaderIsAnIssueOfThePartHeaderWithItsNameInLowerCase() {
        assertEquals(new InputRulePointers.Location("headers", "header", "/x-trace-id"), located("headers.traceId"));
    }

    @Test
    void aSegmentNoMemberMatchesPointsAtTheNearestMappedParent() {
        assertEquals("/tags/1", located("body.tags[1].missing").pointer());
        assertEquals("", located("body.missing").pointer());
        assertEquals("/end_date", located("body.endDate.deeper").pointer());
    }

    @Test
    void aFirstSegmentThatIsNoPartOfTheRecordHasNoLocation() {
        assertTrue(InputRulePointers.locate(Input.class, "principal").isEmpty());
        assertTrue(InputRulePointers.locate(Input.class, "query.limit").isEmpty());
    }
}
