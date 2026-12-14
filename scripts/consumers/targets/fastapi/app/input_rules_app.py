"""The `inputRules` api of the http suite's `input-rules` case, for the Pydantic consumers (FastAPI and Ninja): the
developer's rules on the body of `scheduleTask`, registered through `bind_input_rules(input_rules=...)`, the handler
that schedules the window the rules let through, and the `user` hook of this api's credentials."""

import uuid
from datetime import date
from typing import Final, Self

from generated.input_rules.operations import ScheduleTaskRequest, ScheduleTaskResponse201, ScheduleTaskResult, UserCredentials
from generated.input_rules.schemas import ScheduledTask, ScheduleTask, UserPrincipal
from hook_doubles import TokenUser, UNAUTHENTICATED
from pydantic import ValidationInfo, field_validator, model_validator
from pydantic_core import PydanticCustomError
from seampact_consumer_suite.control_state import record_hook_call
from seampact_consumer_suite.scripted_answers import raise_scripted_hook_failure

from seampact.hooks import (
    AuthenticateRequest,
    AuthenticateResult,
    ErrorCodeWithParams,
    authenticate_result,
)

SCHEDULED_TASK_ID: Final = uuid.UUID("40000000-0000-4000-8000-000000000001")
MAX_WINDOW_DAYS: Final = 90
_API: Final = "inputRules"
_OPERATION: Final = "scheduleTask"
# The script gives this hook a failure to prove that a rule that throws answers the api's 500.
_END_AFTER_START_HOOK: Final = "input-rule:endAfterStart"
_UNNAMED_NOTE: Final = "unnamed"


class ScheduleTaskBodyRules(ScheduleTask):
    """The rules of the body of `scheduleTask`: the end comes after the start (named `app.endAfterStart`, on `/end`),
    a window of more than 90 days is refused on the whole body (`app.windowTooLong`), and a bare `ValueError` names
    no rule, so the note `unnamed` answers `app.invalid`."""

    @field_validator("end")
    @classmethod
    def end_comes_after_start(cls, end: str, info: ValidationInfo) -> str:
        record_hook_call(_END_AFTER_START_HOOK, _API, _OPERATION)
        raise_scripted_hook_failure(_END_AFTER_START_HOOK)
        start = info.data.get("start")

        if isinstance(start, str) and end <= start:
            raise PydanticCustomError("endAfterStart", "The end must come after the start.")

        return end

    @model_validator(mode="after")
    def window_is_not_too_long(self) -> Self:
        days = _days_between(self.start, self.end)

        if days is not None and days > MAX_WINDOW_DAYS:
            raise PydanticCustomError("windowTooLong", "The window is longer than 90 days.")

        return self

    @model_validator(mode="after")
    def note_is_not_unnamed(self) -> Self:
        if self.note == _UNNAMED_NOTE:
            raise ValueError("The note is refused.")

        return self


def _days_between(start: str, end: str) -> int | None:
    try:
        return (date.fromisoformat(end) - date.fromisoformat(start)).days
    except ValueError:
        return None


INPUT_RULES: Final = {_OPERATION: {"body": ScheduleTaskBodyRules}}


class InputRulesHandlers:
    """The `app` group of the `inputRules` api: it schedules the window the app's input rules let through."""

    def schedule_task(self, request: ScheduleTaskRequest, /) -> ScheduleTaskResult:
        window = request.input.body

        return ScheduleTaskResponse201(ScheduledTask(task_id=SCHEDULED_TASK_ID, start=window.start, end=window.end))


class InputRulesUserHook:
    """The `user` identity of the `inputRules` api: the bearer token the framework's authentication signed in."""

    def __init__(self, signed_in: object) -> None:
        self._signed_in = signed_in

    def authenticate(self, request: AuthenticateRequest) -> AuthenticateResult:
        record_hook_call("authenticate:user", request.operation.api, request.operation.id)
        raise_scripted_hook_failure("authenticate:user")
        credentials = request.credentials
        bearer = credentials.bearer if isinstance(credentials, UserCredentials) else None
        user = self._signed_in

        if bearer is None or not isinstance(user, TokenUser) or user.token != bearer:
            return authenticate_result.Denied(deny=ErrorCodeWithParams(code=UNAUTHENTICATED))

        return authenticate_result.Authenticated(principal=UserPrincipal(user_id=uuid.UUID(user.user_id)))
