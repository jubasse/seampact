package com.example.consumer;

import com.example.inputrules.api.AppEndpoints;
import com.example.inputrules.api.ScheduleTaskInput;
import com.example.inputrules.api.ScheduleTaskResult;
import com.example.inputrules.api.schemas.ScheduledTask;
import com.example.inputrules.api.spring.ScheduleTask;
import java.util.UUID;
import org.springframework.web.bind.annotation.RestController;

/** The `inputRules` api's controller: it schedules the window the app's input rules let through. */
@RestController
final class InputRulesControllers implements AppEndpoints {
    private static final UUID SCHEDULED_TASK_ID = UUID.fromString("40000000-0000-4000-8000-000000000001");

    @Override
    @ScheduleTask
    public ScheduleTaskResult scheduleTask(ScheduleTaskInput input) {
        return new ScheduleTaskResult.Status201(new ScheduledTask(SCHEDULED_TASK_ID, input.body().start(), input.body().end()));
    }
}
