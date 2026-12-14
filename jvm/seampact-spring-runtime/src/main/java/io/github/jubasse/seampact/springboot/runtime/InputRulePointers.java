package io.github.jubasse.seampact.springboot.runtime;

import com.fasterxml.jackson.annotation.JsonProperty;
import io.github.jubasse.seampact.hooks.Field;
import java.lang.reflect.RecordComponent;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import org.springframework.core.ResolvableType;

/**
 * Where an input rule's field path points (ADR 0028 "Pointers"): the first segment names the input part, the rest
 * walks the generated records by member name and answers the wire pointer, with each array index kept. A segment no
 * generated record member matches points at the nearest mapped parent.
 */
final class InputRulePointers {
    /** The parts of an input record a rule can refuse, in the order their issues are answered. */
    static final List<String> PARTS = List.of("path", "query", "headers", "body");

    private static final String HEADERS_PART = "headers";
    private static final String HEADER_ISSUE_PART = "header";

    private InputRulePointers() {}

    /** The part of an issue and the JSON pointer inside it. */
    record Location(String part, String in, String pointer) {}

    /**
     * The location of [fieldPath], such as `body.tags[2].name`; empty when its first segment is none of the parts
     * [inputType] holds as a component.
     */
    static Optional<Location> locate(Class<?> inputType, String fieldPath) {
        int partEnd = firstSeparator(fieldPath, 0);
        String part = fieldPath.substring(0, partEnd);
        Optional<RecordComponent> component = component(inputType, part);
        if (!PARTS.contains(part) || component.isEmpty()) return Optional.empty();

        String in = HEADERS_PART.equals(part) ? HEADER_ISSUE_PART : part;
        ResolvableType type = ResolvableType.forType(component.get().getGenericType());

        return Optional.of(new Location(part, in, pointerBelow(type, fieldPath.substring(partEnd), HEADERS_PART.equals(part))));
    }

    // The pointer of the rest of a path (`.name`, `[2].name`, `.tags[2]`) below a member of type [type].
    private static String pointerBelow(ResolvableType type, String rest, boolean lowerCased) {
        String pointer = "";
        ResolvableType current = type;
        int at = 0;

        while (at < rest.length()) {
            if (rest.charAt(at) == '[') {
                int close = rest.indexOf(']', at);
                if (close < 0) return pointer;

                Optional<ResolvableType> element = elementOf(unwrapped(current));
                if (element.isEmpty()) return pointer;

                pointer = InputIssue.below(pointer, rest.substring(at + 1, close));
                current = element.get();
                at = close + 1;
                continue;
            }

            int nameEnd = firstSeparator(rest, at + 1);
            String name = rest.substring(at + 1, nameEnd);
            Optional<RecordComponent> member = memberOf(unwrapped(current), name);
            if (member.isEmpty()) return pointer;

            pointer = InputIssue.below(pointer, wireName(member.get(), lowerCased));
            current = ResolvableType.forType(member.get().getGenericType());
            at = nameEnd;
        }

        return pointer;
    }

    // The next `.` or `[` of [text] from [from], or its end.
    private static int firstSeparator(String text, int from) {
        for (int index = from; index < text.length(); index++) {
            if (text.charAt(index) == '.' || text.charAt(index) == '[') return index;
        }

        return text.length();
    }

    // An `Optional` or a `Field` holds the member's value: the path walks through it.
    private static ResolvableType unwrapped(ResolvableType type) {
        Class<?> raw = type.resolve(Object.class);
        if (Optional.class.equals(raw) || Field.class.equals(raw)) return unwrapped(type.getGeneric(0));

        return type;
    }

    private static Optional<ResolvableType> elementOf(ResolvableType type) {
        if (type.isArray()) return Optional.of(type.getComponentType());

        Class<?> raw = type.resolve(Object.class);
        if (Map.class.isAssignableFrom(raw)) return Optional.of(type.asMap().getGeneric(1));
        if (Iterable.class.isAssignableFrom(raw)) return Optional.of(type.as(Iterable.class).getGeneric(0));

        return Optional.empty();
    }

    private static Optional<RecordComponent> memberOf(ResolvableType type, String name) {
        Class<?> raw = type.resolve(Object.class);

        return raw.isRecord() ? component(raw, name) : Optional.empty();
    }

    private static Optional<RecordComponent> component(Class<?> record, String name) {
        if (!record.isRecord()) return Optional.empty();

        return Arrays.stream(record.getRecordComponents()).filter(component -> component.getName().equals(name)).findFirst();
    }

    // The member's name on the wire: the `@JsonProperty` Java copies onto its accessor, else its own name; a header is matched in
    // lower case.
    private static String wireName(RecordComponent component, boolean lowerCased) {
        JsonProperty annotation = component.getAccessor().getAnnotation(JsonProperty.class);
        String name = annotation != null && !annotation.value().isEmpty() ? annotation.value() : component.getName();

        return lowerCased ? name.toLowerCase(Locale.ROOT) : name;
    }
}
