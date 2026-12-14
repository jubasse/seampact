package com.example.consumer;

import com.example.inputrules.api.ScheduleTaskInput;
import com.example.inputrules.api.ScheduleTaskInputRules;
import com.example.inputrules.api.schemas.ScheduleTask;
import java.time.LocalDate;
import java.time.format.DateTimeParseException;
import java.time.temporal.ChronoUnit;
import org.springframework.stereotype.Component;
import org.springframework.validation.Errors;

/**
 * The app's rules of `scheduleTask`, written as any Spring validator: the end comes after the start (a member rule), the
 * window is at most 90 days (a rule on the whole body) and a note of `unnamed` is refused by a rule with no usable name.
 * Each call is recorded and can be made to fail by the suite's script.
 */
@Component
final class ScheduleTaskRules implements ScheduleTaskInputRules {
    private static final String API = "inputRules";
    private static final String END_AFTER_START_HOOK = "input-rule:endAfterStart";
    private static final long MAX_DAYS = 90;
    private static final String UNNAMED_NOTE = "unnamed";

    @Override
    public void check(ScheduleTaskInput input, Errors errors) {
        SuiteControl.recordHookCall(END_AFTER_START_HOOK, API, "scheduleTask");
        SuiteControl.throwScriptedHookFailure(END_AFTER_START_HOOK);

        ScheduleTask window = input.body();

        try {
            LocalDate start = LocalDate.parse(window.start());
            LocalDate end = LocalDate.parse(window.end());

            if (!end.isAfter(start)) errors.rejectValue("body.end", "endAfterStart");
            else if (ChronoUnit.DAYS.between(start, end) > MAX_DAYS) errors.reject("windowTooLong");
        } catch (DateTimeParseException notADate) {
            errors.rejectValue("body.start", "notADate");
        }

        // A code with a space is no usable rule name: the reply says `app.invalid`.
        if (window.note().filter(UNNAMED_NOTE::equals).isPresent()) errors.reject("an unnamed rule");
    }
}
