"""Step 8b's shared parts (ADR 0028): the rendered rule name and its log-once fix, the refusal with its cap and its
release of the idempotency claim, and a rule that raises; then the Pydantic check of one part."""

import asyncio
import logging
import uuid
from collections.abc import Sequence

import pydantic
import pytest
from pydantic_core import PydanticCustomError

from seampact.codegen.runtime.contract import ApiContract
from seampact.codegen.runtime.failures import BoundaryFailureError, ContractRefusal
from seampact.codegen.runtime.input_decoding import Issue
from seampact.codegen.runtime.input_rules import (
    INVALID_RULE,
    MAX_RENDERED_ISSUES,
    PartCheck,
    RuleNameLog,
    refuse_by_rules,
)
from seampact.codegen.runtime.pydantic.input_rules import PydanticPartCheck

_OPERATION = "createTask"
_LOGGER_NAME = "seampact.test"


class _Issues:
    def __init__(self, issues: list[Issue]) -> None:
        self._issues = issues

    def issues(self, value: object) -> list[Issue]:
        return self._issues


class _Raising:
    def issues(self, value: object) -> list[Issue]:
        raise RuntimeError("secret detail of the rule")


class _Abandon:
    def __init__(self) -> None:
        self.calls = 0

    async def __call__(self) -> None:
        self.calls += 1


def _issues_of(refusal: ContractRefusal) -> list[dict[str, str]]:
    assert refusal.params is not None
    issues = refusal.params["issues"]
    assert isinstance(issues, list)

    return [dict(issue) for issue in issues]


@pytest.mark.parametrize("reported", ["endAfterStart", "a", "end-after.start_1", "A" + "b" * 63])
def test_a_usable_name_is_rendered_under_app(reported: str) -> None:
    assert RuleNameLog(logging.getLogger(_LOGGER_NAME)).rendered(_OPERATION, "body", reported) == f"app.{reported}"


@pytest.mark.parametrize("reported", ["1start", "has space", "a" * 65, str(uuid.uuid4()), ""])
def test_an_unusable_name_is_app_invalid_and_its_fix_is_logged_once(
    reported: str, caplog: pytest.LogCaptureFixture
) -> None:
    names = RuleNameLog(logging.getLogger(_LOGGER_NAME))

    with caplog.at_level(logging.WARNING, logger=_LOGGER_NAME):
        first = names.rendered(_OPERATION, "body", reported)
        second = names.rendered(_OPERATION, "body", reported)

    assert first == second == INVALID_RULE
    assert [record.getMessage().startswith("seampact: an input rule") for record in caplog.records] == [True]


def test_a_library_default_name_is_app_invalid() -> None:
    names = RuleNameLog(logging.getLogger(_LOGGER_NAME))

    assert names.rendered(_OPERATION, "body", "value_error", frozenset({"value_error"})) == INVALID_RULE


def test_a_refusal_releases_the_claim_then_answers_every_issue_capped(tasks_contract: ApiContract) -> None:
    issues = [Issue("body", f"/field{index}", "app.rule") for index in range(MAX_RENDERED_ISSUES + 5)]
    abandon = _Abandon()
    checks: dict[str, PartCheck] = {"body": _Issues(issues)}

    with pytest.raises(ContractRefusal) as refused:
        asyncio.run(refuse_by_rules(tasks_contract, _OPERATION, checks, {"body": object()}, abandon))

    assert abandon.calls == 1
    assert len(_issues_of(refused.value)) == MAX_RENDERED_ISSUES
    # The reference contract's error template writes the pointer and the rule, not the part.
    assert _issues_of(refused.value)[0] == {"pointer": "/field0", "rule": "app.rule"}


def test_rules_that_report_no_issue_leave_the_claim_alone(tasks_contract: ApiContract) -> None:
    abandon = _Abandon()
    checks: dict[str, PartCheck] = {"body": _Issues([]), "query": _Issues([])}

    asyncio.run(refuse_by_rules(tasks_contract, _OPERATION, checks, {"body": object(), "query": object()}, abandon))

    assert abandon.calls == 0


def test_a_rule_that_raises_fails_the_boundary_without_its_message(tasks_contract: ApiContract) -> None:
    abandon = _Abandon()
    checks: dict[str, PartCheck] = {"body": _Raising()}

    with pytest.raises(BoundaryFailureError) as failed:
        asyncio.run(refuse_by_rules(tasks_contract, _OPERATION, checks, {"body": object()}, abandon))

    assert "secret detail" not in str(failed.value)
    assert _OPERATION in str(failed.value)
    assert isinstance(failed.value.__cause__, RuntimeError)


class _Channel(pydantic.BaseModel):
    channel_id: str


class _ChannelRules(_Channel):
    note: str = ""

    @pydantic.model_validator(mode="after")
    def _channel_is_not_archived(self) -> "_ChannelRules":
        if self.channel_id == "archived":
            raise PydanticCustomError("channelArchived", "refused")

        return self

    @pydantic.field_validator("note")
    @classmethod
    def _note_is_not_a_plain_error(cls, note: str) -> str:
        if note == "plain":
            raise ValueError("refused")

        return note


def _check(names: RuleNameLog) -> PydanticPartCheck:
    def pointer(location: Sequence[int | str]) -> str:
        return "/channelId" if location and location[0] == "channel_id" else ""

    return PydanticPartCheck(_OPERATION, "path", _ChannelRules, pointer, names)


def test_a_model_validator_refuses_under_its_error_type_at_the_part_root() -> None:
    check = _check(RuleNameLog(logging.getLogger(_LOGGER_NAME)))

    assert check.issues(_Channel(channel_id="archived")) == [Issue("path", "", "app.channelArchived")]
    assert check.issues(_Channel(channel_id="open")) == []


def test_a_plain_error_of_an_app_member_is_app_invalid_at_the_nearest_mapped_parent() -> None:
    check = _check(RuleNameLog(logging.getLogger(_LOGGER_NAME)))
    refused = _ChannelRules.model_construct(channel_id="open", note="plain")

    assert check.issues(refused) == [Issue("path", "", INVALID_RULE)]


def test_a_part_that_is_no_model_fails_the_boundary() -> None:
    with pytest.raises(BoundaryFailureError):
        _check(RuleNameLog(logging.getLogger(_LOGGER_NAME))).issues({"channelId": "open"})
