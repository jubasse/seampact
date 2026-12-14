package io.github.jubasse.seampact.springboot.runtime;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.regex.Pattern;
import org.springframework.validation.BeanPropertyBindingResult;
import org.springframework.validation.Errors;
import org.springframework.validation.FieldError;
import org.springframework.validation.ObjectError;
import org.springframework.validation.ValidationUtils;
import org.springframework.validation.Validator;

/**
 * Step 8b (ADR 0028): the app's input rules of the operation, run on the immutable input record after the idempotency
 * claim. A rule only refuses: the answer is the operation's `schemaInvalid` role with an `app.<code>` issue per error,
 * and the claim is released so a corrected retry is checked again. A rule that throws, or that points outside the
 * record, is a fault of the app: the boundary's 500, logged with the operation.
 */
final class InputRulesStep {
    private static final String OBJECT_NAME = "input";
    private static final String APP_PREFIX = "app.";
    private static final String UNNAMED_RULE = "invalid";
    private static final String BODY_PART = "body";
    private static final Pattern RULE_NAME = Pattern.compile("[A-Za-z][A-Za-z0-9_.-]{0,63}");
    private static final Pattern UUID_SHAPE = Pattern.compile("[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}");
    // The rules already reported as unnamed, so each is logged once.
    private static final Set<String> UNNAMED_REPORTED = ConcurrentHashMap.newKeySet();

    private InputRulesStep() {}

    /** Runs the operation's rule bean, if the api generated one and the app registered it; throws the refusal of its errors. */
    static void run(SeampactBoundary boundary, BoundaryExchange exchange) {
        ContractRoute route = exchange.route();
        Class<?> rulesType = boundary.binding().inputRulesTypes().get(route.id());
        if (rulesType == null) return;

        Map<String, Validator> rules = ApiHookBeans.of(boundary.beans(), rulesType.asSubclass(Validator.class));
        if (rules.isEmpty()) return;

        Errors errors = new BeanPropertyBindingResult(exchange.input, OBJECT_NAME);
        try {
            for (Validator rule : rules.values()) ValidationUtils.invokeValidator(rule, exchange.input, errors);
        } catch (RuntimeException failure) {
            throw new IllegalStateException("seampact: the input rules of '" + route.id() + "' failed; fix: a rule refuses with"
                    + " errors.rejectValue(\"<part>.<member>\", \"<name>\") on a member of the input record, and never throws", failure);
        }

        if (!errors.hasErrors()) return;

        List<InputIssue> issues = issuesOf(boundary, route, errors);
        IdempotencyStep.abandon(boundary, exchange);

        throw InputStep.schemaInvalid(route, issues);
    }

    // The issues in the order of the parts (path, query, headers, body), each part in the order its rules reported.
    private static List<InputIssue> issuesOf(SeampactBoundary boundary, ContractRoute route, Errors errors) {
        Class<?> inputType = boundary.binding().inputTypes().get(route.id());
        List<Located> located = new ArrayList<>();

        for (FieldError error : errors.getFieldErrors()) {
            InputRulePointers.Location location = InputRulePointers.locate(inputType, error.getField()).orElseThrow(() -> unknownPart(route, error.getField()));
            located.add(new Located(location, ruleOf(boundary, route, error)));
        }

        for (ObjectError error : errors.getGlobalErrors()) {
            if (InputRulePointers.locate(inputType, BODY_PART).isEmpty()) throw noBodyForGlobalError(route);
            located.add(new Located(new InputRulePointers.Location(BODY_PART, BODY_PART, ""), ruleOf(boundary, route, error)));
        }

        located.sort(Comparator.comparingInt(entry -> InputRulePointers.PARTS.indexOf(entry.location().part())));

        return located.stream().map(entry -> new InputIssue(entry.location().in(), entry.location().pointer(), entry.rule())).toList();
    }

    private record Located(InputRulePointers.Location location, String rule) {}

    // `app.<code>`, or `app.invalid` for a code that is no usable name, reported once per rule.
    private static String ruleOf(SeampactBoundary boundary, ContractRoute route, ObjectError error) {
        String code = error.getCode();
        if (code != null && RULE_NAME.matcher(code).matches() && !UUID_SHAPE.matcher(code).matches()) return APP_PREFIX + code;

        if (UNNAMED_REPORTED.add(boundary.apiId() + "." + route.id() + "." + code)) {
            SeampactBoundary.LOG.warn("seampact: an input rule of {}.{} refused with the code '{}', which is no usable rule name, so the reply says '{}{}';"
                    + " fix: use a code of 1 to 64 letters, digits, '_', '.' or '-' that starts with a letter and is no UUID.",
                    boundary.apiId(), route.id(), code, APP_PREFIX, UNNAMED_RULE);
        }

        return APP_PREFIX + UNNAMED_RULE;
    }

    private static IllegalStateException unknownPart(ContractRoute route, String field) {
        return new IllegalStateException("seampact: an input rule of '" + route.id() + "' refused the field '" + field + "', whose first segment is no part the"
                + " operation has; fix: start the field with path, query, headers or body, on a part the input record holds.");
    }

    private static IllegalStateException noBodyForGlobalError(ContractRoute route) {
        return new IllegalStateException("seampact: an input rule of '" + route.id() + "' refused the whole input with errors.reject, but the operation has no"
                + " body; fix: use errors.rejectValue on a part member, such as \"query.limit\".");
    }
}
