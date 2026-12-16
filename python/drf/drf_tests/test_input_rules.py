"""The app's input rules on DRF (ADR 0028), through the boundary of the reference contract's generated package: the
rule serializers the app registers in `settings.SEAMPACT["tasks"]["input_rules"]` run at step 8b, after the idempotency
claim, answer `schemaInvalid` with `app.<name>` rules at wire pointers, and release the claim; the boot check lists what
the registration gets wrong."""

import logging
from http import HTTPStatus
from typing import Final

import pytest
from django.http import HttpResponseBase
from django.test import override_settings
from rest_framework import serializers
from rest_framework.exceptions import ErrorDetail

from seampact.codegen.runtime.contract import ApiContract
from seampact.drf.runtime.input_rules import input_rules_problems

from .test_drf_boundary import (  # noqa: F401  (the fixtures and helpers of the boundary's harness)
    _CHANNEL_ID,
    _issues,
    _module,
    _post,
    _settings,
    _task,
    answers,
    idempotency_records,
    package,
    served,
)

_CREATE_TASK: Final = "createTask"
_URL: Final = f"/v1/channels/{_CHANNEL_ID}/tasks"
_BLOCKED_CHANNEL: Final = "0a2c3b7e-1d4f-4e8a-9c1b-2e3d4f5a6b7d"
_BODY_RULES: Final = "BodyRules"
_PATH_RULES: Final = "PathRules"

# What the rule serializers saw, so a test can tell that a rule ran, and with which title.
calls: list[object] = []
_built: dict[str, type] = {}


def _body_rules() -> type:
    """The app's rules on the body of `createTask`: a subclass of the generated serializer, the title choosing what the
    rule does."""
    base = _module("drf").CreateTaskSerializer

    class BodyRules(base):  # type: ignore[misc, valid-type]
        def validate_title(self, value: str) -> str:
            calls.append(value)

            if value == "taken":
                raise serializers.ValidationError("The title is taken.", code="titleTaken")

            if value == "bare":
                raise serializers.ValidationError("No code.")

            if value == "twice":
                raise serializers.ValidationError(
                    [ErrorDetail("one", code="firstRule"), ErrorDetail("two", code="secondRule")]
                )

            if value == "boom":
                raise RuntimeError("the secret of the rule")

            return value

        def validate(self, attrs: dict[str, object]) -> dict[str, object]:
            if attrs.get("title") == "mutate":
                attrs["title"] = "changed by the rule"

            if attrs.get("effort") == 99:
                raise serializers.ValidationError("Too much effort.", code="effortTooHigh")

            return attrs

    return BodyRules


def _path_rules() -> type:
    base = _module("drf").CreateTaskPathSerializer

    class PathRules(base):  # type: ignore[misc, valid-type]
        def validate_channel_id(self, value: object) -> object:
            if str(value) == _BLOCKED_CHANNEL:
                raise serializers.ValidationError("Blocked.", code="channelBlocked")

            return value

    return PathRules


_FACTORIES: Final = {_BODY_RULES: _body_rules, _PATH_RULES: _path_rules}


def __getattr__(name: str) -> type:
    """The dotted paths of the app's rule serializers, built once from the generated ones."""
    if name not in _FACTORIES:
        raise AttributeError(name)

    return _built.setdefault(name, _FACTORIES[name]())


def _registered(**parts: str) -> dict[str, object]:
    return {
        "tasks": {
            **_settings(),
            "input_rules": {_CREATE_TASK: {part: f"{__name__}.{path}" for part, path in parts.items()}},
        }
    }


def _created(body: dict[str, object], url: str = _URL) -> tuple[HTTPStatus, HttpResponseBase]:
    answers["create_task"] = lambda _: _module("operations").CreateTaskResponse201(body=_task())
    response = _post(url, body)

    return HTTPStatus(response.status_code), response


@pytest.fixture(autouse=True)
def _clean() -> None:
    calls.clear()


def test_a_rule_refusal_answers_the_wire_pointer_and_releases_the_claim_for_a_corrected_retry() -> None:
    with override_settings(SEAMPACT=_registered(body=_BODY_RULES)):
        refused_status, refused = _created({"title": "taken"})
        released = dict(idempotency_records)
        corrected_status, _ = _created({"title": "free"})

    assert refused_status == HTTPStatus.BAD_REQUEST
    assert _issues(refused) == [{"pointer": "/title", "rule": "app.titleTaken"}]
    assert released == {}
    assert corrected_status == HTTPStatus.CREATED
    assert calls == ["taken", "free"]


def test_a_rule_that_never_met_the_contract_does_not_run_on_a_contract_issue() -> None:
    with override_settings(SEAMPACT=_registered(body=_BODY_RULES)):
        status, refused = _created({"title": ""})

    assert status == HTTPStatus.BAD_REQUEST
    assert _issues(refused) == [{"pointer": "/title", "rule": "minLength"}]
    assert calls == []


def test_a_cross_member_error_points_at_the_root_of_its_part() -> None:
    with override_settings(SEAMPACT=_registered(body=_BODY_RULES)):
        status, refused = _created({"title": "ok", "effort": 99})

    assert status == HTTPStatus.BAD_REQUEST
    assert _issues(refused) == [{"pointer": "", "rule": "app.effortTooHigh"}]


def test_every_code_of_one_field_is_kept() -> None:
    with override_settings(SEAMPACT=_registered(body=_BODY_RULES)):
        _, refused = _created({"title": "twice"})

    assert _issues(refused) == [
        {"pointer": "/title", "rule": "app.firstRule"},
        {"pointer": "/title", "rule": "app.secondRule"},
    ]


def test_an_error_without_a_code_is_app_invalid_and_logged_once_per_rule(caplog: pytest.LogCaptureFixture) -> None:
    with override_settings(SEAMPACT=_registered(body=_BODY_RULES)), caplog.at_level(logging.WARNING, "seampact.tasks"):
        _, first = _created({"title": "bare"})
        _, second = _created({"title": "bare"})

    assert _issues(first) == _issues(second) == [{"pointer": "/title", "rule": "app.invalid"}]
    assert len([record for record in caplog.records if "reports no usable name" in record.getMessage()]) == 1


def test_a_rule_that_changes_its_copy_leaves_the_handlers_input_unchanged() -> None:
    seen: list[str] = []

    def create_task(request: object) -> object:
        seen.append(request.input.body.title)  # type: ignore[attr-defined]
        return _module("operations").CreateTaskResponse201(body=_task())

    answers["create_task"] = create_task

    with override_settings(SEAMPACT=_registered(body=_BODY_RULES)):
        response = _post(_URL, {"title": "mutate"})

    assert (response.status_code, seen) == (HTTPStatus.CREATED, ["mutate"])


def test_a_rule_that_raises_is_a_500_without_its_message_and_releases_the_claim() -> None:
    with override_settings(SEAMPACT=_registered(body=_BODY_RULES)):
        status, response = _created({"title": "boom"})

    assert status == HTTPStatus.INTERNAL_SERVER_ERROR
    assert b"secret" not in response.content  # type: ignore[attr-defined]
    assert idempotency_records == {}


def test_a_rule_on_the_path_points_at_the_wire_name_of_the_member() -> None:
    with override_settings(SEAMPACT=_registered(path=_PATH_RULES)):
        status, refused = _created({"title": "ok"}, f"/v1/channels/{_BLOCKED_CHANNEL}/tasks")

    assert status == HTTPStatus.BAD_REQUEST
    assert _issues(refused) == [{"pointer": "/channelId", "rule": "app.channelBlocked"}]


def test_an_operation_without_registered_rules_runs_none() -> None:
    status, _ = _created({"title": "taken"})

    assert (status, calls) == (HTTPStatus.CREATED, [])


def _problems(registration: object) -> list[str]:
    contract: ApiContract = _module("contract").CONTRACT

    return input_rules_problems(contract, {"input_rules": registration})


def test_the_boot_check_accepts_a_registration_of_serializer_classes() -> None:
    assert _problems({_CREATE_TASK: {"body": f"{__name__}.{_BODY_RULES}", "path": f"{__name__}.{_PATH_RULES}"}}) == []


@pytest.mark.parametrize(
    ("registration", "fragment"),
    [
        ("a string", "is a str; set a dict keyed by operation id"),
        ({_CREATE_TASK: "a string"}, "is a str; set a dict keyed by input part"),
        ({"noSuchOperation": {"body": "x"}}, "the api keeps no such operation"),
        ({"health": {"body": "x"}}, "the operation has no 'body' input an object serializer can check"),
        ({_CREATE_TASK: {"query": "x"}}, "the operation has no 'query' input an object serializer can check"),
        ({_CREATE_TASK: {"cookie": "x"}}, "part 'cookie' is none of path, query, headers, body"),
        ({_CREATE_TASK: {"body": ["a", "b"]}}, "not a dotted path; name one serializer"),
        ({_CREATE_TASK: {"body": "no.such.module.Rules"}}, "does not import"),
        ({_CREATE_TASK: {"body": "rest_framework.serializers.ValidationError"}}, "no Serializer subclass"),
    ],
)
def test_the_boot_check_lists_what_a_registration_gets_wrong(registration: object, fragment: str) -> None:
    [problem] = _problems(registration)

    assert fragment in problem, problem


def test_the_boot_check_refuses_an_async_validator() -> None:
    class AsyncRules(serializers.Serializer[object]):
        async def validate_title(self, value: str) -> str:
            return value

    _built["AsyncRules"] = AsyncRules
    _FACTORIES["AsyncRules"] = lambda: AsyncRules

    [problem] = _problems({_CREATE_TASK: {"body": f"{__name__}.AsyncRules"}})

    assert "async methods validate_title" in problem, problem


def test_the_boot_check_refuses_rules_on_a_relay_operation(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setitem(_module("contract").CONTRACT.operation(_CREATE_TASK), "relays", {"api": "tasks", "id": "x"})

    [problem] = _problems({_CREATE_TASK: {"body": f"{__name__}.{_BODY_RULES}"}})

    assert "relays another api's operation" in problem, problem
