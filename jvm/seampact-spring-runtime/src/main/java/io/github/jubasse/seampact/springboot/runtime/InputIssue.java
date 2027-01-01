package io.github.jubasse.seampact.springboot.runtime;

/** One `schemaInvalid` issue: the input part, the JSON pointer inside it and the contract's rule name. */
public record InputIssue(String in, String pointer, String rule) {
    /** The pointer of [name] below [parent], escaped as RFC 6901 says. */
    static String below(String parent, String name) {
        return parent + "/" + name.replace("~", "~0").replace("/", "~1");
    }

    /** The names [pointer] goes through, unescaped as RFC 6901 says. */
    static String[] segments(String pointer) {
        String[] segments = pointer.substring(1).split("/", -1);
        for (int index = 0; index < segments.length; index++) {
            segments[index] = segments[index].replace("~1", "/").replace("~0", "~");
        }

        return segments;
    }
}
