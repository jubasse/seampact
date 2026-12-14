package io.github.jubasse.seampact.springboot.runtime;

import org.springframework.core.ResolvableType;
import org.springframework.validation.Errors;
import org.springframework.validation.Validator;

/**
 * The app's input rules of one operation (ADR 0028 "Per family"), typed over the operation's input record: a bean
 * implementing the interface the api generates for the operation, written as any Spring {@link Validator}. The
 * boundary runs it at step 8b, after the contract's checks and the idempotency claim, on the immutable record the
 * handler will receive; it can only refuse, with {@code errors.rejectValue("body.end", "endAfterStart")}, whose code
 * is the rule's name (the client reads {@code app.endAfterStart}). The first segment of a field path names the part
 * ({@code path}, {@code query}, {@code headers} or {@code body}); a global error ({@code errors.reject}) refuses the
 * whole body.
 *
 * @param <I> the operation's input record
 */
public interface InputRules<I extends Record> extends Validator {
    /** Refuses [input] through [errors], or leaves them empty. */
    void check(I input, Errors errors);

    @Override
    default boolean supports(Class<?> type) {
        Class<?> inputType = ResolvableType.forClass(getClass()).as(InputRules.class).resolveGeneric(0);

        return inputType != null && inputType.isAssignableFrom(type);
    }

    @Override
    @SuppressWarnings("unchecked") // `supports` held the target to the input record the interface is typed over
    default void validate(Object target, Errors errors) {
        check((I) target, errors);
    }
}
